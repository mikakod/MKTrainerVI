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
/// Minimum hold-off before jamming after freshly entering a vehicle.
const ENTRY_JAM_HOLD: Duration = Duration::from_secs(5);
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
    confirmed: bool,
}

struct HeadbangState {
    active: Option<ActiveAnim>,
    pending: Option<(Seat, ClipChoice)>,
    pending_since: Option<Instant>,
    requested_dicts: Vec<u32>,
    bad_dicts: Vec<u32>,
    bad_clips: Vec<ClipChoice>,
    seated_key: Option<([u64; 2], [u64; 2])>,
    seated_since: Option<Instant>,
    interrupted_until: Option<Instant>,
    rng: u32,
    logged_once: bool,
    logged_fallback: bool,
}

impl HeadbangState {
    const fn new() -> Self {
        Self {
            active: None,
            pending: None,
            pending_since: None,
            requested_dicts: Vec::new(),
            bad_dicts: Vec::new(),
            bad_clips: Vec::new(),
            seated_key: None,
            seated_since: None,
            interrupted_until: None,
            rng: 0x9e37_79b9,
            logged_once: false,
            logged_fallback: false,
        }
    }

    /// Stamps a fresh seated timestamp only when the seated ped or vehicle
    /// changes, so pause/radio gaps do not restart the entry hold-off.
    fn note_seating(
        &mut self,
        ped: [u64; 2],
        veh: [u64; 2],
        now: Instant,
    ) -> (Option<([u64; 2], ClipChoice)>, bool) {
        let key = (ped, veh);
        let mut stale = None;
        if self.seated_key != Some(key) {
            stale = self.active.take().map(|a| (a.ped, a.clip));
            self.seated_key = Some(key);
            self.seated_since = Some(now);
            self.pending = None;
            self.pending_since = None;
            self.interrupted_until = None;
        }
        let since = *self.seated_since.get_or_insert(now);
        (stale, now.saturating_duration_since(since) < ENTRY_JAM_HOLD)
    }

    fn clear_seating(&mut self) -> Option<([u64; 2], ClipChoice)> {
        self.pending = None;
        self.pending_since = None;
        self.seated_key = None;
        self.seated_since = None;
        self.interrupted_until = None;
        self.active.take().map(|a| (a.ped, a.clip))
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

/// In-car jam animation style chosen in Radio > Custom Radio > Jam Style.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JamStyle {
    None = 0,
    Generic = 1,
    Rap = 2,
    Techno = 3,
}

impl JamStyle {
    pub const COUNT: usize = 4;

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::None,
            2 => Self::Rap,
            3 => Self::Techno,
            _ => Self::Generic,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Generic => "Generic",
            Self::Rap => "Rap",
            Self::Techno => "Techno",
        }
    }

    fn genre(self) -> &'static str {
        match self {
            Self::None | Self::Generic => "generic",
            Self::Rap => "rap",
            Self::Techno => "techno",
        }
    }
}

/// Beat / intensity tiers tried for non-rap genres (`clip_car.rpf` ladder,
/// research/RADIO.md section 13). Weighted toward `downbeat@loop@high`.
const GENRE_TIERS: &[(&str, &str, usize)] = &[
    ("downbeat", "high", 2),
    ("downbeat", "medium", 1),
    ("mediumbeat", "medium", 1),
    ("mediumbeat", "high", 1),
];
const GENRE_CLIPS: usize = 5;
const DICT_LOAD_TIMEOUT: Duration = Duration::from_millis(2500);

fn seat_tag(seat: Seat) -> &'static str {
    match seat {
        Seat::Driver => "front_left",
        Seat::Passenger => "front_right",
    }
}

/// Builds the weighted clip pool for a style/seat. Rap keeps the verified
/// hand-tuned pool; generic/techno follow the same naming ladder and any
/// missing dict/clip is blacklisted at runtime.
fn build_pool(style: JamStyle, seat: Seat) -> Vec<ClipChoice> {
    let mk = |d: &str, c: &str| ClipChoice { dict_hash: joaat(d), clip_hash: joaat(c) };
    if style == JamStyle::Rap {
        let pool = match seat {
            Seat::Driver => DRIVER_POOL,
            Seat::Passenger => PASSENGER_POOL,
        };
        return pool.iter().map(|(d, c)| mk(d, c)).collect();
    }
    let genre = style.genre();
    let mut out = Vec::new();
    for &(beat, intensity, weight) in GENRE_TIERS {
        let dict = format!(
            "gameplay@vehicles@car@in_seat@common@default@{}@normal@music@{genre}@{beat}@loop@{intensity}",
            seat_tag(seat)
        );
        for n in 1..=GENRE_CLIPS {
            let clip = format!("loop_{genre}_{n:02}");
            for _ in 0..weight {
                out.push(mk(&dict, &clip));
            }
        }
    }
    out
}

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

fn pick_clip(
    state: &mut HeadbangState,
    style: JamStyle,
    seat: Seat,
    avoid: Option<ClipChoice>,
) -> ClipChoice {
    let usable = |st: &HeadbangState, s: JamStyle| -> Vec<ClipChoice> {
        build_pool(s, seat)
            .into_iter()
            .filter(|c| !st.bad_dicts.contains(&c.dict_hash) && !st.bad_clips.contains(c))
            .collect()
    };
    let mut pool = usable(state, style);
    if pool.is_empty() {
        if !state.logged_fallback {
            state.logged_fallback = true;
            log!("custom_radio: jam style {} has no playable clips, using rap", style.label());
        }
        pool = usable(state, JamStyle::Rap);
        if pool.is_empty() {
            pool = build_pool(JamStyle::Rap, seat);
        }
    }
    for _ in 0..8 {
        let idx = (state.next_u32() as usize) % pool.len();
        if Some(pool[idx]) != avoid {
            return pool[idx];
        }
    }
    pool[0]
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
            st.clear_seating();
        }
        stop_anim_on_script_thread(ped, clip, FAST_BLEND_OUT);
    }
}

/// Runs on the game script thread from `custom_radio::tick()`.
/// Must remain non-blocking.
pub fn tick(active: bool, ped: Option<[u64; 2]>, veh: Option<[u64; 2]>) {
    let style = crate::custom_radio::jam_style();
    let active = active && style != JamStyle::None;
    let paused = active && crate::custom_radio::is_gameplay_paused();
    let seated = ped
        .zip(veh)
        .filter(|&(_, v)| vehicle_eligible(v))
        .and_then(|(p, v)| seated_front_seat(p, v));
    let seat = if active && !paused { seated } else { None };

    let pad_action = crate::padmenu::take_vehicle_action(seat.is_some());
    let now = Instant::now();

    // Track the seated ped+vehicle even while paused or audio is inactive so
    // the 5 s entry hold starts on entering the car, not on radio resume.
    let (fresh_stop, holding_off) = match (seated, ped, veh) {
        (Some(_), Some(p), Some(v)) => {
            let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
            st.note_seating([p[0], p[1]], [v[0], v[1]], now)
        }
        _ => (None, false),
    };
    if let Some((old_ped, old_clip)) = fresh_stop {
        stop_anim_on_script_thread(old_ped, old_clip, FAST_BLEND_OUT);
    }

    let Some(seat) = seat else {
        let to_stop = {
            let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
            if seated.is_none() {
                st.clear_seating()
            } else {
                st.pending = None;
                st.pending_since = None;
                st.interrupted_until = None;
                st.active.take().map(|a| (a.ped, a.clip))
            }
        };
        if let Some((old_ped, old_clip)) = to_stop {
            stop_anim_on_script_thread(old_ped, old_clip, FAST_BLEND_OUT);
        }
        return;
    };

    let ped = ped.unwrap();

    // A queued interaction may never interrupt the infinite secondary loop.
    // Yield only our clip, including while its replacement is streaming.
    if pad_action || keyboard_action() {
        let old = {
            let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
            st.pending = None;
            st.pending_since = None;
            st.interrupted_until = Some(now + INTERRUPT_COOLDOWN);
            st.active.take()
        };
        if let Some(old) = old {
            stop_anim_on_script_thread(old.ped, old.clip, FAST_BLEND_OUT);
        }
        return;
    }

    if holding_off {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        st.pending = None;
        st.pending_since = None;
        return;
    }

    let (need_pick, pending_choice) = {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        if st.interrupted_until.is_some_and(|u| now < u) {
            return;
        }
        if let Some(pending) = st.pending {
            if pending.0 != seat {
                st.pending = None;
                (true, None)
            } else {
                (false, Some(pending.1))
            }
        } else if let Some(cur) = st.active.as_mut() {
            let seat_changed = cur.seat != seat;
            let rotate_due = now >= cur.next_rotate_at;
            let grace_elapsed = now.saturating_duration_since(cur.started_at) >= Duration::from_millis(500);
            let playing = is_playing_anim(ped, cur.clip);
            if playing {
                cur.confirmed = true;
            }
            let interrupted = grace_elapsed && !playing;
            if interrupted && !seat_changed {
                let never_played = !cur.confirmed;
                let clip = cur.clip;
                st.active = None;
                st.pending = None;
                if never_played {
                    // Clip missing from the dict: blacklist and repick now.
                    if !st.bad_clips.contains(&clip) {
                        st.bad_clips.push(clip);
                    }
                } else {
                    st.interrupted_until = Some(now + INTERRUPT_COOLDOWN);
                }
                return;
            }
            (seat_changed || rotate_due, None)
        } else {
            (true, None)
        }
    };

    if !need_pick && pending_choice.is_none() {
        return;
    }

    let target = if let Some(c) = pending_choice {
        c
    } else {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let avoid = st.active.as_ref().map(|a| a.clip);
        let choice = pick_clip(&mut st, style, seat, avoid);
        st.pending = Some((seat, choice));
        st.pending_since = Some(now);
        st.record_dict(choice.dict_hash);
        choice
    };

    let _ = native(REQUEST_ANIM_DICT, &[u64::from(target.dict_hash)]);
    let loaded = native(HAS_ANIM_DICT_LOADED, &[u64::from(target.dict_hash)])
        .is_some_and(|r| r[0] & 0xff != 0);
    if !loaded {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let since = *st.pending_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= DICT_LOAD_TIMEOUT {
            // Dict does not exist in this build: blacklist and repick next tick.
            if !st.bad_dicts.contains(&target.dict_hash) {
                st.bad_dicts.push(target.dict_hash);
            }
            st.pending = None;
            st.pending_since = None;
        }
        return;
    }

    let prev = {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        st.pending = None;
        st.pending_since = None;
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
            confirmed: false,
        });
        if !st.logged_once {
            st.logged_once = true;
            log!(
                "custom_radio: jam active (style={}, dict={:#010x}, clip={:#010x})",
                style.label(),
                target.dict_hash,
                target.clip_hash
            );
        }
    }
}

fn keyboard_action() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    // Common interaction binds, excluding steering, throttle and braking.
    crate::game_focused() && b"EFGHRQXCTZ".iter().any(|&key| unsafe {
        GetAsyncKeyState(i32::from(key)) < 0
    })
}

/// Stops any active headbang animation and releases requested anim dicts.
pub fn stop() {
    crate::padmenu::take_vehicle_action(false);
    let (active, dicts) = {
        let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
        st.pending = None;
        st.pending_since = None;
        // Keep seated_key/seated_since so a stop/restart is not a fresh entry.
        st.interrupted_until = None;
        st.logged_once = false;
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
    use super::{ENTRY_JAM_HOLD, HeadbangState, ScriptedAnimArgs};
    use std::mem::{offset_of, size_of};
    use std::time::{Duration, Instant};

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

    #[test]
    fn entry_hold_delays_jam_after_fresh_vehicle_entry() {
        let mut st = HeadbangState::new();
        let start = Instant::now();
        let ped = [1, 0];
        let veh_a = [2, 0];
        let veh_b = [3, 0];

        let (_, hold) = st.note_seating(ped, veh_a, start);
        assert!(hold);
        let (_, hold) = st.note_seating(ped, veh_a, start + Duration::from_millis(4_999));
        assert!(hold);
        let (_, hold) = st.note_seating(ped, veh_a, start + ENTRY_JAM_HOLD);
        assert!(!hold);

        // Staying in the same car does not restart the hold (pause/radio gap).
        let later = start + ENTRY_JAM_HOLD + Duration::from_secs(30);
        let (_, hold) = st.note_seating(ped, veh_a, later);
        assert!(!hold);

        // A different vehicle is a fresh entry.
        let (_, hold) = st.note_seating(ped, veh_b, later);
        assert!(hold);
        let (_, hold) = st.note_seating(ped, veh_b, later + Duration::from_millis(4_999));
        assert!(hold);
        let (_, hold) = st.note_seating(ped, veh_b, later + ENTRY_JAM_HOLD);
        assert!(!hold);

        // Leaving and re-entering the same vehicle restarts the hold.
        let _ = st.clear_seating();
        let (_, hold) = st.note_seating(ped, veh_b, later + ENTRY_JAM_HOLD + Duration::from_secs(10));
        assert!(hold);
    }
}

#[cfg(test)]
#[test]
fn jam_style_settings_round_trip() {
    for (index, label) in ["None", "Generic", "Rap", "Techno"].iter().enumerate() {
        let style = JamStyle::from_u8(index as u8);
        assert_eq!(style as usize, index);
        assert_eq!(style.label(), *label);
    }
    assert_eq!(JamStyle::from_u8(u8::MAX), JamStyle::Generic);
}
