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
const IS_PED_RUNNING_MOBILE_PHONE_TASK: u64 = 0x7D0D_A88A_D501_AD08;
const IS_PED_MOBILE_PHONE_ACTIVE: u64 = 0x7030_AF24_5D52_AA90;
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
const PLAYBACK_GRACE: Duration = Duration::from_millis(500);
const MAX_FAILED_PLAYS: usize = 3;

type Invoke<'a> = dyn FnMut(u64, &[u64]) -> Option<[u64; 4]> + 'a;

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
    last_seen: Instant,
}

#[derive(Clone, Copy)]
enum JamHold {
    Ready,
    Phone,
    Until(Instant),
    Suspended,
}

struct HeadbangState {
    active: Option<ActiveAnim>,
    pending: Option<(Seat, ClipChoice)>,
    pending_since: Option<Instant>,
    requested_dicts: Vec<u32>,
    bad_dicts: Vec<u32>,
    failed_plays: Vec<ClipChoice>,
    seated_key: Option<([u64; 2], [u64; 2])>,
    seated_since: Option<Instant>,
    hold: JamHold,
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
            failed_plays: Vec::new(),
            seated_key: None,
            seated_since: None,
            hold: JamHold::Ready,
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
            stale = self.clear_seating();
            self.seated_key = Some(key);
            self.seated_since = Some(now);
        }
        let since = *self.seated_since.get_or_insert(now);
        (stale, now.saturating_duration_since(since) < ENTRY_JAM_HOLD)
    }

    fn cancel_animation(&mut self) -> Option<([u64; 2], ClipChoice)> {
        self.pending = None;
        self.pending_since = None;
        self.active.take().map(|a| (a.ped, a.clip))
    }

    fn yield_animation(&mut self, invoke: &mut Invoke) {
        if let Some((ped, clip)) = self.cancel_animation() {
            stop_anim_on_script_thread(invoke, ped, clip, FAST_BLEND_OUT);
        }
    }

    fn clear_seating(&mut self) -> Option<([u64; 2], ClipChoice)> {
        self.seated_key = None;
        self.seated_since = None;
        self.hold = JamHold::Ready;
        self.reset_failures();
        self.cancel_animation()
    }

    fn reset_failures(&mut self) {
        self.failed_plays.clear();
        self.bad_dicts.clear();
        if matches!(self.hold, JamHold::Suspended) {
            self.hold = JamHold::Ready;
        }
    }

    fn failed_play(&mut self, clip: ClipChoice, now: Instant) {
        // A competing task can reject even a valid clip. Skip it temporarily
        // and stop trying after repeated failures in the same seating.
        self.failed_plays.push(clip);
        self.hold = if self.failed_plays.len() >= MAX_FAILED_PLAYS {
            JamHold::Suspended
        } else {
            JamHold::Until(now + INTERRUPT_COOLDOWN)
        };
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
/// hand-tuned pool; generic/techno follow the same naming ladder.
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
) -> Option<ClipChoice> {
    let usable = |st: &HeadbangState, s: JamStyle| -> Vec<ClipChoice> {
        build_pool(s, seat)
            .into_iter()
            .filter(|c| !st.bad_dicts.contains(&c.dict_hash) && !st.failed_plays.contains(c))
            .collect()
    };
    let mut pool = usable(state, style);
    // A loaded dictionary can still lack the selected clips. Leave room for
    // the known Rap fallback without extending the limit on play attempts.
    let last_try = state.failed_plays.len() + 1 == MAX_FAILED_PLAYS;
    if style != JamStyle::Rap && (pool.is_empty() || last_try) {
        let fallback = usable(state, JamStyle::Rap);
        if !fallback.is_empty() {
            if !state.logged_fallback {
                state.logged_fallback = true;
                log!("custom_radio: jam style {} unavailable, trying rap", style.label());
            }
            pool = fallback;
        }
    }
    if pool.is_empty() {
        return None;
    }
    for _ in 0..8 {
        let idx = (state.next_u32() as usize) % pool.len();
        if Some(pool[idx]) != avoid {
            return Some(pool[idx]);
        }
    }
    Some(pool[0])
}

fn stop_anim_on_script_thread(invoke: &mut Invoke, ped: [u64; 2], clip: ClipChoice, blend_out: f32) {
    let _ = invoke(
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

fn is_playing_anim(invoke: &mut Invoke, ped: [u64; 2], clip: ClipChoice) -> bool {
    invoke(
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

fn phone_out(invoke: &mut Invoke, ped: [u64; 2]) -> bool {
    // Include the extra task phase and the player's separate phone child task.
    let running = invoke(IS_PED_RUNNING_MOBILE_PHONE_TASK, &[ped[0], ped[1], 1])
        .map(|r| r[0] & 0xff != 0);
    if running == Some(true) {
        return true;
    }
    // If neither native is available, leave the character's pose alone.
    invoke(IS_PED_MOBILE_PHONE_ACTIVE, &ped)
        .map(|r| r[0] & 0xff != 0)
        .or(running)
        .unwrap_or(true)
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
        stop_anim_on_script_thread(&mut native, ped, clip, FAST_BLEND_OUT);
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
    let enabled = active && !paused && seated.is_some();
    let pad_action = crate::padmenu::take_vehicle_action(enabled);
    let action = enabled && (pad_action || keyboard_action());
    let now = Instant::now();

    let mut st = STATE.lock().unwrap_or_else(|p| p.into_inner());
    let (Some(seat), Some(ped), Some(veh)) = (seated, ped, veh) else {
        if let Some((old_ped, old_clip)) = st.clear_seating() {
            stop_anim_on_script_thread(&mut native, old_ped, old_clip, FAST_BLEND_OUT);
        }
        return;
    };

    // Keep the original entry time through pauses and gaps in playback.
    let (stale, entering) = st.note_seating(ped, veh, now);
    if let Some((old_ped, old_clip)) = stale {
        stop_anim_on_script_thread(&mut native, old_ped, old_clip, FAST_BLEND_OUT);
    }
    let ready_seat = (enabled && !entering).then_some(seat);
    st.tick_seated(&mut native, now, ped, ready_seat, style, action);
}

impl HeadbangState {
    fn tick_seated(
        &mut self,
        invoke: &mut Invoke,
        now: Instant,
        ped: [u64; 2],
        seat: Option<Seat>,
        style: JamStyle,
        action: bool,
    ) {
        // Phone use can outlast the opening input, or start without any
        // input. Check before polling playback or advancing a streamed clip.
        if style != JamStyle::None && !matches!(self.hold, JamHold::Suspended) {
            if phone_out(invoke, ped) {
                self.hold = JamHold::Phone;
            } else if action || matches!(self.hold, JamHold::Phone) {
                self.hold = JamHold::Until(now + INTERRUPT_COOLDOWN);
            } else if matches!(self.hold, JamHold::Until(until) if now >= until) {
                self.hold = JamHold::Ready;
            }
        }
        let Some(seat) = seat.filter(|_| matches!(self.hold, JamHold::Ready)) else {
            self.yield_animation(invoke);
            return;
        };

        // A rotation may already be streaming when the game interrupts us.
        // Don't let that pending replacement bypass the interruption check.
        if let Some(cur) = &mut self.active {
            if cur.seat != seat {
                self.yield_animation(invoke);
            } else if is_playing_anim(invoke, ped, cur.clip) {
                cur.last_seen = now;
                if now.duration_since(cur.started_at) >= INTERRUPT_COOLDOWN {
                    self.failed_plays.clear();
                }
                if now < cur.next_rotate_at {
                    return;
                }
            } else {
                if now.duration_since(cur.last_seen) >= PLAYBACK_GRACE {
                    let clip = cur.clip;
                    self.yield_animation(invoke);
                    self.failed_play(clip, now);
                }
                return;
            }
        }

        let target = if let Some((_, clip)) = self.pending.filter(|(s, _)| *s == seat) {
            clip
        } else {
            let avoid = self.active.as_ref().map(|a| a.clip);
            let Some(choice) = pick_clip(self, style, seat, avoid) else {
                self.hold = JamHold::Suspended;
                return;
            };
            self.pending = Some((seat, choice));
            self.pending_since = Some(now);
            self.record_dict(choice.dict_hash);
            choice
        };

        let _ = invoke(REQUEST_ANIM_DICT, &[u64::from(target.dict_hash)]);
        let loaded = invoke(HAS_ANIM_DICT_LOADED, &[u64::from(target.dict_hash)])
            .is_some_and(|r| r[0] & 0xff != 0);
        if !loaded {
            let since = *self.pending_since.get_or_insert(now);
            if now.duration_since(since) >= DICT_LOAD_TIMEOUT {
                self.bad_dicts.push(target.dict_hash);
                self.pending = None;
                self.pending_since = None;
            }
            return;
        }

        if let Some((old_ped, old_clip)) = self.cancel_animation() {
            if old_ped != ped || old_clip != target {
                stop_anim_on_script_thread(invoke, old_ped, old_clip, BLEND_OUT);
            }
        }

        let args = ScriptedAnimArgs::new(target.dict_hash, target.clip_hash);
        if invoke(
            PLAY_ENTITY_SCRIPTED_ANIM,
            &[ped[0], ped[1], (&args as *const ScriptedAnimArgs) as u64],
        )
        .is_none()
        {
            self.failed_play(target, now);
            return;
        }
        self.active = Some(ActiveAnim {
            ped,
            seat,
            clip: target,
            started_at: now,
            next_rotate_at: now + self.next_rotation(),
            last_seen: now,
        });
        if !self.logged_once {
            self.logged_once = true;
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
        // Turning the source off or changing style can retry. Keep the entry
        // timestamp and any phone hold or interaction cooldown.
        st.reset_failures();
        st.logged_once = false;
        let active = st.cancel_animation();
        let dicts = std::mem::take(&mut st.requested_dicts);
        (active, dicts)
    };
    if active.is_none() && dicts.is_empty() {
        return;
    }
    let _ = call(move || {
        if let Some((ped, clip)) = active {
            stop_anim_on_script_thread(&mut native, ped, clip, FAST_BLEND_OUT);
        }
        for dict in dicts {
            let _ = native(REMOVE_ANIM_DICT, &[u64::from(dict)]);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    const PED: [u64; 2] = [10, 11];
    const DRIVER: Option<Seat> = Some(Seat::Driver);

    #[derive(Default)]
    struct Game {
        phone_task: bool,
        phone_active: bool,
        loading: bool,
        playing: bool,
        fail_call: bool,
        requests: usize,
        plays: usize,
        stops: Vec<(u32, u32)>,
    }

    impl Game {
        fn tick(&mut self, st: &mut HeadbangState, now: Instant, seat: Option<Seat>, action: bool) {
            let mut invoke = |id, args: &[u64]| {
                let result = match id {
                    IS_PED_RUNNING_MOBILE_PHONE_TASK => {
                        assert_eq!(args, &[PED[0], PED[1], 1]);
                        self.phone_task
                    }
                    IS_PED_MOBILE_PHONE_ACTIVE => {
                        assert_eq!(args, &PED);
                        self.phone_active
                    }
                    REQUEST_ANIM_DICT => {
                        self.requests += 1;
                        true
                    }
                    HAS_ANIM_DICT_LOADED => !self.loading,
                    PLAY_ENTITY_SCRIPTED_ANIM => {
                        self.plays += 1;
                        if self.fail_call { return None; }
                        true
                    }
                    IS_ENTITY_PLAYING_ANIM => self.playing,
                    STOP_ANIM_TASK => {
                        assert_eq!(&args[..2], &PED);
                        self.stops.push((args[2] as u32, args[3] as u32));
                        true
                    }
                    _ => panic!("unexpected jam native {id:#x}"),
                };
                Some([u64::from(result), 0, 0, 0])
            };
            st.tick_seated(&mut invoke, now, PED, seat, JamStyle::Generic, action);
        }
    }

    #[test]
    fn phone_checks_use_the_available_native_and_hold_if_both_are_unknown() {
        assert!(phone_out(&mut |_, _| None, PED));
        for available in [IS_PED_RUNNING_MOBILE_PHONE_TASK, IS_PED_MOBILE_PHONE_ACTIVE] {
            for value in [0, 1] {
                let mut invoke = |id, _: &[u64]| (id == available).then_some([value, 0, 0, 0]);
                assert_eq!(phone_out(&mut invoke, PED), value == 1);
            }
        }
    }

    #[test]
    fn phone_suspends_until_both_signals_clear_then_waits_through_radio_gaps() {
        let mut st = HeadbangState::new();
        let mut game = Game::default();
        let start = Instant::now();
        game.tick(&mut st, start, DRIVER, false);
        let clip = st.active.as_ref().unwrap().clip;

        // No input event. The phone interrupts before the first confirmation.
        game.phone_task = true;
        game.tick(&mut st, start + PLAYBACK_GRACE, DRIVER, false);
        game.phone_active = true;
        game.phone_task = false;
        game.tick(&mut st, start + Duration::from_secs(30), DRIVER, false);
        game.tick(&mut st, start + Duration::from_secs(31), None, false);
        assert_eq!(game.stops, [(clip.dict_hash, clip.clip_hash)]);
        assert!(st.active.is_none() && st.failed_plays.is_empty());

        game.phone_active = false;
        let down = start + Duration::from_secs(40);
        game.tick(&mut st, down, DRIVER, false);
        game.tick(&mut st, down + Duration::from_secs(1), None, false);
        game.tick(&mut st, down + Duration::from_millis(1499), DRIVER, false);
        assert_eq!((game.requests, game.plays), (1, 1));
        game.tick(&mut st, down + Duration::from_millis(1500), DRIVER, false);
        assert_eq!(game.plays, 2);
    }

    #[test]
    fn phone_already_out_blocks_first_play_and_reopening_restarts_the_full_wait() {
        let mut st = HeadbangState::new();
        let mut game = Game { phone_active: true, ..Game::default() };
        let start = Instant::now();
        let seat = Some(Seat::Passenger);
        game.tick(&mut st, start, seat, false);
        game.phone_active = false;
        game.tick(&mut st, start + Duration::from_secs(1), seat, false);
        game.phone_task = true;
        game.tick(&mut st, start + Duration::from_secs(2), seat, false);
        game.phone_task = false;
        let down = start + Duration::from_secs(20);
        game.tick(&mut st, down, seat, false);
        game.tick(&mut st, down + Duration::from_millis(1499), seat, false);
        assert_eq!((game.requests, game.plays, game.stops.len()), (0, 0, 0));
        game.tick(&mut st, down + INTERRUPT_COOLDOWN, seat, false);
        assert_eq!(game.plays, 1);
    }

    #[test]
    fn phone_cancels_streaming_rotation_and_survives_the_input_cooldown() {
        let mut st = HeadbangState::new();
        let mut game = Game { playing: true, ..Game::default() };
        game.tick(&mut st, Instant::now(), DRIVER, false);
        let rotate = st.active.as_ref().unwrap().next_rotate_at;
        game.loading = true;
        game.tick(&mut st, rotate, DRIVER, false);
        assert!(st.pending.is_some());
        game.loading = false;
        game.phone_active = true;
        game.tick(&mut st, rotate + Duration::from_millis(25), DRIVER, true);
        game.tick(&mut st, rotate + Duration::from_secs(20), DRIVER, false);
        assert!(st.pending.is_none() && st.pending_since.is_none() && st.active.is_none());
        assert!(st.failed_plays.is_empty() && st.bad_dicts.is_empty());
        assert_eq!((game.requests, game.plays, game.stops.len()), (2, 1, 1));
    }

    #[test]
    fn failed_and_unconfirmed_starts_are_bounded_until_a_fresh_entry() {
        for fail_call in [false, true] {
            let mut st = HeadbangState::new();
            let mut game = Game { fail_call, ..Game::default() };
            let start = Instant::now();
            st.note_seating(PED, [1, 0], start);
            for ms in (0..=60_000).step_by(25) {
                game.tick(&mut st, start + Duration::from_millis(ms), DRIVER, false);
                if ms < 1500 {
                    assert_eq!(game.plays, 1);
                }
            }
            assert_eq!((game.requests, game.plays), (3, 3));
            assert!(matches!(st.hold, JamHold::Suspended));
            assert!(build_pool(JamStyle::Rap, Seat::Driver).contains(&st.failed_plays[2]));
            let later = start + Duration::from_secs(61);
            st.note_seating(PED, [2, 0], later);
            game.fail_call = false;
            game.tick(&mut st, later + ENTRY_JAM_HOLD, DRIVER, false);
            assert_eq!(game.plays, 4);
            assert!(st.failed_plays.is_empty());
        }
    }

    #[test]
    fn interrupted_rotation_cannot_retry_until_cooldown_and_recovers_on_stable_play() {
        let mut st = HeadbangState::new();
        let mut game = Game { playing: true, ..Game::default() };
        game.tick(&mut st, Instant::now(), DRIVER, false);
        let rotate = st.active.as_ref().unwrap().next_rotate_at;
        game.loading = true;
        game.tick(&mut st, rotate, DRIVER, false);
        game.playing = false;
        game.loading = false;
        game.tick(&mut st, rotate + Duration::from_millis(25), DRIVER, false);
        assert!(st.active.is_some());
        let interrupted = rotate + PLAYBACK_GRACE;
        game.tick(&mut st, interrupted, DRIVER, false);
        assert!(st.active.is_none() && st.pending.is_none());
        game.tick(&mut st, interrupted + Duration::from_millis(1499), DRIVER, false);
        assert_eq!(game.plays, 1);
        let retry = interrupted + INTERRUPT_COOLDOWN;
        game.tick(&mut st, retry, DRIVER, false);
        assert_eq!(game.plays, 2);
        assert!(!st.failed_plays.contains(&st.active.as_ref().unwrap().clip));
        game.playing = true;
        game.tick(&mut st, retry + INTERRUPT_COOLDOWN, DRIVER, false);
        assert!(st.failed_plays.is_empty());
    }

    #[test]
    fn exhausted_fallback_never_reuses_rejected_dictionaries() {
        let mut st = HeadbangState::new();
        st.bad_dicts.extend(build_pool(JamStyle::Generic, Seat::Driver).iter().map(|c| c.dict_hash));
        let rap = build_pool(JamStyle::Rap, Seat::Driver);
        let fallback = pick_clip(&mut st, JamStyle::Generic, Seat::Driver, None).unwrap();
        assert!(rap.contains(&fallback));
        st.bad_dicts.extend(rap.iter().map(|c| c.dict_hash));
        assert!(pick_clip(&mut st, JamStyle::Generic, Seat::Driver, None).is_none());
    }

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
