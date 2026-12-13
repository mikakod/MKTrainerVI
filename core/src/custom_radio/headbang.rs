#![allow(unsafe_op_in_unsafe_fn)]
//! Direct in-seat rap headbanging driver for Custom Radio (Local Folder + Spotify).
//!
//! Stock WKTT has 0 tracks, and Custom Radio plays audio outside the game's
//! engine, so Gate 9 (`0xc04880` -> `0x5103030`) never finds a live music track
//! on WKTT. When Custom Radio or Spotify is actively playing inside a four-wheel
//! vehicle, this module streams and plays the game's native in-seat rap music
//! clips directly as a secondary animation task (`PLAY_ENTITY_SCRIPTED_ANIM`).

use crate::garage::joaat;
use crate::log;
use crate::scriptthread::{IS_PED_IN_VEHICLE, IS_PED_SITTING_IN_ANY_VEHICLE, call, native};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const REQUEST_ANIM_DICT: u64 = 0xCDE0_6B4B_579D_5D52;
const HAS_ANIM_DICT_LOADED: u64 = 0xFF64_BF35_D800_9017;
const REMOVE_ANIM_DICT: u64 = 0xAC5C_C2B9_B89C_EBAF;
const PLAY_ENTITY_SCRIPTED_ANIM: u64 = 0xB818_030E_885E_113A;
const STOP_ANIM_TASK: u64 = 0x2BF1_5FF5_6800_C95E;
const IS_ENTITY_PLAYING_ANIM: u64 = 0x593B_6EB7_211B_62A3;
const GET_PED_IN_VEHICLE_SEAT: u64 = 0x8F49_AC99_44BF_22DD;
const GET_VEHICLE_CLASS: u64 = 0xB9A1_D69F_41F0_839E;

const VEH_CLASS_MOTORCYCLES: u32 = 8;
const VEH_CLASS_CYCLES: u32 = 13;

const AF_LOOPING: u64 = 1;
const AF_SECONDARY: u64 = 1;
const BLEND_IN: f32 = 2.0;
const BLEND_OUT: f32 = -2.0;
const FAST_BLEND_OUT: f32 = -8.0;
const SEATED_SETTLE: Duration = Duration::from_millis(450);
const INTERRUPT_COOLDOWN: Duration = Duration::from_millis(1500);

#[repr(C)]
struct ScriptedAnimArgs {
    header: u64,
    dict_hash: u32,
    clip_hash: u32,
    start_phase: f32,
    rate: f32,
    weight: f32,
    filter_hash: u32,
    blend_in: f32,
    blend_out: f32,
    time_to_play: i32,
    pad_2c: [u32; 2],
    interrupt_flags: u32,
    anim_flags: u64,
    secondary_flags: u64,
    ik_flags: u64,
    blend_out_2: f32,
    pad_54: u32,
    rest: [u8; 0x38],
}

impl ScriptedAnimArgs {
    fn new(dict_hash: u32, clip_hash: u32) -> Self {
        Self {
            header: 0,
            dict_hash,
            clip_hash,
            start_phase: 0.0,
            rate: 1.0,
            weight: 1.0,
            filter_hash: 0,
            blend_in: BLEND_IN,
            blend_out: BLEND_OUT,
            time_to_play: -1,
            pad_2c: [0, 0],
            interrupt_flags: 0,
            anim_flags: AF_LOOPING,
            secondary_flags: AF_SECONDARY,
            ik_flags: 0,
            blend_out_2: BLEND_OUT,
            pad_54: 0,
            rest: [0; 0x38],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Seat {
    Driver,
    Passenger,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ClipChoice {
    dict_hash: u32,
    clip_hash: u32,
}

struct ActiveAnim {
    ped: [u64; 2],
    seat: Seat,
    clip: ClipChoice,
    started_at: Instant,
    next_rotate_at: Instant,
}

struct HeadbangState {
    active: Option<ActiveAnim>,
    pending: Option<(Seat, ClipChoice)>,
    requested_dicts: Vec<u32>,
    seated_since: Option<Instant>,
    interrupted_until: Option<Instant>,
    rng: u32,
    logged_once: bool,
}

impl HeadbangState {
    const fn new() -> Self {
        Self {
            active: None,
            pending: None,
            requested_dicts: Vec::new(),
            seated_since: None,
            interrupted_until: None,
            rng: 0x9e37_79b9,
            logged_once: false,
        }
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.rng;
        if x == 0 {
            x = 0x6d2b_79f5;
        }
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    fn next_rotation(&mut self) -> Duration {
        Duration::from_millis(12_000 + u64::from(self.next_u32() % 6_001))
    }

    fn record_dict(&mut self, dict_hash: u32) {
        if !self.requested_dicts.contains(&dict_hash) {
            self.requested_dicts.push(dict_hash);
        }
    }
}

static STATE: Mutex<HeadbangState> = Mutex::new(HeadbangState::new());

const DRIVER_DICT_HIGH: &str =
    "gameplay@vehicles@car@in_seat@common@default@front_left@normal@music@rap@downbeat@loop@high";
const DRIVER_DICT_DOWN_MED: &str =
    "gameplay@vehicles@car@in_seat@common@default@front_left@normal@music@rap@downbeat@loop@medium";
const DRIVER_DICT_MED_MED: &str =
    "gameplay@vehicles@car@in_seat@common@default@front_left@normal@music@rap@mediumbeat@loop@medium";
const PASSENGER_DICT_HIGH: &str =
    "gameplay@vehicles@car@in_seat@common@default@front_right@normal@music@rap@downbeat@loop@high";

const DRIVER_POOL: &[(&str, &str)] = &[
    // Weight downbeat@loop@high heavier so headbanging stays energetic.
    (DRIVER_DICT_HIGH, "loop_rap_01"),
    (DRIVER_DICT_HIGH, "loop_rap_02"),
    (DRIVER_DICT_HIGH, "loop_rap_03"),
    (DRIVER_DICT_HIGH, "loop_rap_04"),
    (DRIVER_DICT_HIGH, "loop_rap_01"),
    (DRIVER_DICT_HIGH, "loop_rap_02"),
    (DRIVER_DICT_HIGH, "loop_rap_03"),
    (DRIVER_DICT_HIGH, "loop_rap_04"),
    (DRIVER_DICT_DOWN_MED, "loop_rap_01"),
    (DRIVER_DICT_DOWN_MED, "loop_rap_02"),
    (DRIVER_DICT_DOWN_MED, "loop_rap_03"),
    (DRIVER_DICT_DOWN_MED, "loop_rap_04"),
    (DRIVER_DICT_DOWN_MED, "loop_rap_05"),
    (DRIVER_DICT_MED_MED, "loop_rap_01"),
    (DRIVER_DICT_MED_MED, "loop_rap_02"),
    (DRIVER_DICT_MED_MED, "loop_rap_03"),
    (DRIVER_DICT_MED_MED, "loop_rap_04"),
    (DRIVER_DICT_MED_MED, "loop_rap_05"),
];

const PASSENGER_POOL: &[(&str, &str)] = &[
    (PASSENGER_DICT_HIGH, "loop_rap_01"),
    (PASSENGER_DICT_HIGH, "loop_rap_02"),
    (PASSENGER_DICT_HIGH, "loop_rap_03"),
];

fn pick_clip(state: &mut HeadbangState, seat: Seat, avoid: Option<ClipChoice>) -> ClipChoice {
    let pool = match seat {
        Seat::Driver => DRIVER_POOL,
        Seat::Passenger => PASSENGER_POOL,
    };
    for _ in 0..8 {
        let idx = (state.next_u32() as usize) % pool.len();
        let (dict, clip) = pool[idx];
        let choice = ClipChoice {
            dict_hash: joaat(dict),
            clip_hash: joaat(clip),
        };
        if Some(choice) != avoid {
            return choice;
        }
    }
    let (dict, clip) = pool[0];
    ClipChoice {
        dict_hash: joaat(dict),
        clip_hash: joaat(clip),
    }
}

fn stop_anim_on_script_thread(ped: [u64; 2], clip: ClipChoice, blend_out: f32) {
    let _ = native(
        STOP_ANIM_TASK,
        &[
            ped[0],
            ped[1],
            u64::from(clip.dict_hash),
            u64::from(clip.clip_hash),
            u64::from(blend_out.to_bits()),
        ],
    );
}

fn is_playing_anim(ped: [u64; 2], clip: ClipChoice) -> bool {
    native(
        IS_ENTITY_PLAYING_ANIM,
        &[
            ped[0],
            ped[1],
            u64::from(clip.dict_hash),
            u64::from(clip.clip_hash),
            3,
        ],
    )
    .is_some_and(|r| r[0] & 0xff != 0)
}

fn vehicle_eligible(veh: [u64; 2]) -> bool {
    let class = native(GET_VEHICLE_CLASS, &[veh[0], veh[1]]).map_or(0, |r| r[0] as u32);
    class != VEH_CLASS_MOTORCYCLES && class != VEH_CLASS_CYCLES
}

fn seated_front_seat(ped: [u64; 2], veh: [u64; 2]) -> Option<Seat> {
    let sitting = native(IS_PED_SITTING_IN_ANY_VEHICLE, &[ped[0], ped[1]])
        .is_some_and(|r| r[0] & 0xff != 0);
    if !sitting {
        return None;
    }
    let in_veh = native(IS_PED_IN_VEHICLE, &[ped[0], ped[1], veh[0], veh[1], 0])
        .is_some_and(|r| r[0] & 0xff != 0);
    if !in_veh {
        return None;
    }
    let driver = native(
        GET_PED_IN_VEHICLE_SEAT,
        &[veh[0], veh[1], u64::from((-1_i32) as u32)],
    )
    .map_or([0, 0], |r| [r[0], r[1]]);
    if driver == ped {
        return Some(Seat::Driver);
    }
    let passenger = native(GET_PED_IN_VEHICLE_SEAT, &[veh[0], veh[1], 0])
        .map_or([0, 0], |r| [r[0], r[1]]);
    if passenger == ped {
        Some(Seat::Passenger)
    } else {
        None
    }
}

/// Immediately clears any active headbang animation on the first script frame
/// the player begins exiting a vehicle, before the 25 ms radio tick throttle.
pub fn check_exit_fast() {
    let cur = {
        let st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        st.active.as_ref().map(|a| (a.ped, a.clip))
    };
    let Some((ped, clip)) = cur else { return };
    let sitting = native(IS_PED_SITTING_IN_ANY_VEHICLE, &[ped[0], ped[1]])
        .is_some_and(|r| r[0] & 0xff != 0);
    if !sitting {
        {
            let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
            st.active = None;
            st.pending = None;
            st.seated_since = None;
        }
        stop_anim_on_script_thread(ped, clip, FAST_BLEND_OUT);
    }
}

/// Runs on the game script thread from `custom_radio::tick()`.
/// Must remain non-blocking.
pub fn tick(active: bool, ped: Option<[u64; 2]>, veh: Option<[u64; 2]>) {
    let seat = if active && !crate::custom_radio::is_gameplay_paused() {
        ped.zip(veh)
            .filter(|&(_, v)| vehicle_eligible(v))
            .and_then(|(p, v)| seated_front_seat(p, v))
    } else {
        None
    };

    let Some(seat) = seat else {
        let to_stop = {
            let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
            st.pending = None;
            st.seated_since = None;
            st.interrupted_until = None;
            st.active.take().map(|a| (a.ped, a.clip))
        };
        if let Some((old_ped, old_clip)) = to_stop {
            stop_anim_on_script_thread(old_ped, old_clip, FAST_BLEND_OUT);
        }
        return;
    };

    let ped = ped.unwrap();
    let now = Instant::now();

    let (need_pick, old_to_stop, pending_choice) = {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let ped_changed = st.active.as_ref().is_some_and(|a| a.ped != ped);
        if ped_changed {
            let old = st.active.take().map(|a| (a.ped, a.clip));
            st.pending = None;
            st.seated_since = Some(now);
            st.interrupted_until = None;
            (false, old, None)
        } else {
            let since = *st.seated_since.get_or_insert(now);
            if now.saturating_duration_since(since) < SEATED_SETTLE {
                st.pending = None;
                return;
            }
            if st.interrupted_until.is_some_and(|u| now < u) {
                return;
            }
            if let Some(pending) = st.pending {
                if pending.0 != seat {
                    st.pending = None;
                    (true, None, None)
                } else {
                    (false, None, Some(pending.1))
                }
            } else if let Some(cur) = st.active.as_ref() {
                let seat_changed = cur.seat != seat;
                let rotate_due = now >= cur.next_rotate_at;
                let grace_elapsed = now.saturating_duration_since(cur.started_at) >= Duration::from_millis(500);
                let interrupted = grace_elapsed && !is_playing_anim(ped, cur.clip);
                if interrupted && !seat_changed {
                    st.active = None;
                    st.pending = None;
                    st.interrupted_until = Some(now + INTERRUPT_COOLDOWN);
                    return;
                }
                (seat_changed || rotate_due, None, None)
            } else {
                (true, None, None)
            }
        }
    };

    if let Some((old_ped, old_clip)) = old_to_stop {
        stop_anim_on_script_thread(old_ped, old_clip, FAST_BLEND_OUT);
        return;
    }

    if !need_pick && pending_choice.is_none() {
        return;
    }

    let target = if let Some(c) = pending_choice {
        c
    } else {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let avoid = st.active.as_ref().map(|a| a.clip);
        let choice = pick_clip(&mut st, seat, avoid);
        st.pending = Some((seat, choice));
        st.record_dict(choice.dict_hash);
        choice
    };

    let _ = native(REQUEST_ANIM_DICT, &[u64::from(target.dict_hash)]);
    let loaded = native(HAS_ANIM_DICT_LOADED, &[u64::from(target.dict_hash)])
        .is_some_and(|r| r[0] & 0xff != 0);
    if !loaded {
        return;
    }

    let prev = {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        st.pending = None;
        st.active.take().map(|a| (a.ped, a.clip))
    };
    if let Some((old_ped, old_clip)) = prev {
        if old_ped != ped || old_clip != target {
            stop_anim_on_script_thread(old_ped, old_clip, BLEND_OUT);
        }
    }

    let args = ScriptedAnimArgs::new(target.dict_hash, target.clip_hash);
    if native(
        PLAY_ENTITY_SCRIPTED_ANIM,
        &[ped[0], ped[1], (&args as *const ScriptedAnimArgs) as u64],
    )
    .is_some()
    {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let rot = st.next_rotation();
        st.active = Some(ActiveAnim {
            ped,
            seat,
            clip: target,
            started_at: now,
            next_rotate_at: now + rot,
        });
        if !st.logged_once {
            st.logged_once = true;
            log!(
                "custom_radio: headbang active (dict={:#010x}, clip={:#010x})",
                target.dict_hash,
                target.clip_hash
            );
        }
    }
}

/// Stops any active headbang animation and releases requested anim dicts.
pub fn stop() {
    let (active, dicts) = {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        st.pending = None;
        st.seated_since = None;
        st.interrupted_until = None;
        let active = st.active.take().map(|a| (a.ped, a.clip));
        let dicts = std::mem::take(&mut st.requested_dicts);
        (active, dicts)
    };
    if active.is_none() && dicts.is_empty() {
        return;
    }
    let _ = call(move || {
        if let Some((ped, clip)) = active {
            stop_anim_on_script_thread(ped, clip, FAST_BLEND_OUT);
        }
        for dict in dicts {
            let _ = native(REMOVE_ANIM_DICT, &[u64::from(dict)]);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::ScriptedAnimArgs;
    use std::mem::{offset_of, size_of};

    #[test]
    fn scripted_anim_args_layout_matches_engine() {
        assert_eq!(size_of::<ScriptedAnimArgs>(), 0x90);
        assert_eq!(offset_of!(ScriptedAnimArgs, dict_hash), 0x08);
        assert_eq!(offset_of!(ScriptedAnimArgs, clip_hash), 0x0C);
        assert_eq!(offset_of!(ScriptedAnimArgs, blend_in), 0x20);
        assert_eq!(offset_of!(ScriptedAnimArgs, time_to_play), 0x28);
        assert_eq!(offset_of!(ScriptedAnimArgs, anim_flags), 0x38);
        assert_eq!(offset_of!(ScriptedAnimArgs, secondary_flags), 0x40);
        assert_eq!(offset_of!(ScriptedAnimArgs, blend_out_2), 0x50);
    }
}
