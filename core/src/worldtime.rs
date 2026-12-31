// World clock, calendar, time flow, weather/rain/visual mood coordination,
// mission-safe weather yielding, distant-lights blackout, sea state, lightning,
// and nearby world door unlocking.
//
// All native hashes are verified against core/src/, research/FEATURES.md,
// research/GUIDE.md, openrage merged native metadata, and local Kerosene
// weather notes.

use crate::lang::tr;
use crate::locate::Game;
use crate::log;
use crate::mem::{ptr_ok, read, read_bytes};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

// Clock & calendar (CLOCK)
const SET_CLOCK_DATE: u64 = 0xA9D6_BE1D_FD52_CF6D; // (day, month, year)
const GET_CLOCK_DAY_OF_MONTH: u64 = 0x3ABB_7F5A_20D0_2869;
const GET_CLOCK_MONTH: u64 = 0x8615_4E53_D2BB_1703;
const GET_CLOCK_YEAR: u64 = 0x73B5_B745_1EC9_235D;
const PAUSE_CLOCK: u64 = 0x6D40_C881_B2E5_A6F3; // (paused, 0)
const _SET_MILLISECONDS_PER_GAME_MINUTE: u64 = 0xB725_3097_FB11_24C7; // ms per game minute
const _RESET_MILLISECONDS_PER_GAME_MINUTE: u64 = 0xD20E_6BAF_34F4_CF18;

// Weather & atmosphere (MISC / GRAPHICS)
const SET_RAIN: u64 = 0xD97C_F029_E6C2_03FA; // intensity float (unused by renderer; kept for reset)
const SET_TRANSITION_TIMECYCLE_MODIFIER: u64 = 0x0B7E_27F3_006D_85F6; // (hash, seconds)
const SET_TIMECYCLE_MODIFIER_STRENGTH: u64 = 0x3AB3_C0C8_0248_B363; // (strength)
const GET_TIMECYCLE_MODIFIER_INDEX: u64 = 0x6C1D_4C2C_58FA_C6BD; // () -> i32
const CLEAR_TIMECYCLE_MODIFIER: u64 = 0x29CB_6E04_F1C0_B50D;
const _SET_OVERRIDE_BEAUFORT_SCALE: u64 = 0x077E_C096_03F2_1411; // (-1..12, on)
const FORCE_LIGHTNING_FLASH: u64 = 0xAEF0_5F7F_C962_4A4D;
const _FORCE_LIGHTNING_STRIKE_AT_COORDS: u64 = 0x2E86_A683_986B_CAC8; // Vector3

// Verified PostFX / vision moods (GRAPHICS, openrage + local native table)
const SET_NIGHTVISION: u64 = 0x2F40_D851_A5AE_175E; // (bool)
const GET_USINGNIGHTVISION: u64 = 0x52AB_E06D_336C_E110; // () -> bool
const SET_SEETHROUGH: u64 = 0xC9A1_158E_6031_36A2; // (bool)
const GET_USINGSEETHROUGH: u64 = 0x0B15_CA92_A285_6813; // () -> bool
const PLAY_POSTFX: u64 = 0x5EB9_1486_87FC_9B77; // (hash, duration_ms)
const STOP_POSTFX: u64 = 0x0A91_EC79_125A_3413; // (hash)
const SET_POSTFX_STRENGTH: u64 = 0xA4D4_8DB9_354B_22D2; // (hash, strength)
const IS_POSTFX_PLAYING: u64 = 0x651F_95D8_1107_C58A; // (hash) -> bool
const POSTFX_BULLETTIME: u32 = 0x446D_D766; // joaat("bullettime")

// Verified distant-light disable natives (GRAPHICS, openrage + local native table).
// Note: GTA V's full SET_ARTIFICIAL_LIGHTS_STATE does not exist in this build;
// these two natives control distant skyline LOD lights and distant vehicle lights.
const DISABLE_LODLIGHTS: u64 = 0x953D_8116_32D7_B1D0; // (bool disable)
const DISABLE_VEHICLE_DISTANTLIGHTS: u64 = 0x2E0E_737B_E238_08C2; // (bool disable)

// Mission / cutscene detection (shared with swap.rs & mission.rs)
const IS_CUTSCENE_PLAYING: u64 = 0x5729_0336_25ED_A6F2;
const IS_SCREEN_FADED_OUT: u64 = 0x20D0_07B8_0AB8_D37F;
const HAS_ROUTE_IN_GPS_SLOT: u64 = 0xA622_71C0_366E_CBA9;

// World doors (OBJECT, verified in openrage + research/FEATURES.md §6)
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const GET_DOOR_FROM_ENTITY: u64 = 0x00D3_1BCE_4663_9701; // (Object) -> u64 door id
const HAS_DOOR_BEEN_REGISTERED: u64 = 0xFE4F_0AC3_A113_154B; // (door_id) -> bool
const IS_LOCKED_DOOR: u64 = 0x3ADE_A79D_DF95_AD81; // (door_id) -> bool
const IS_BROKEN_DOOR: u64 = 0xDD4A_A653_EA2F_8271; // (door_id) -> bool
const IS_DOOR_CLOSED: u64 = 0xEEBA_5EB6_3ACE_1175; // (door_id) -> bool
const SET_DOOR_FLAG_ENABLED: u64 = 0xE7B4_FE10_ADC1_E3B8; // (door_id, flag, enabled)
const SET_DOOR_OPEN_RATIO: u64 = 0xD861_1357_9EC7_9365; // (door_id, ratio, request_door, flags)
const DOOR_FLAG_LOCKED: u64 = 1;
const OBJECT_POOL: u64 = 4;

// Lightning target helpers
const GET_ENTITY_PLAYER_IS_FREE_AIMING_AT: u64 = 0xF47C_F152_597E_83EE;
const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;

// Slot index of "Freeze Time of Day" in `toggles::NAMES`.
const FREEZE_TOGGLE_IDX: usize = 15;

// Debounce before re-applying weather/mood/sea after a mission or cutscene ends.
const MISSION_RESTORE_SETTLE_MS: u64 = 1500;
const PC_SYNC_POLL_MS: u64 = 500;
const MISSION_POLL_MS: u64 = 500;
const WATCHDOG_POLL_MS: u64 = 2000;

/// Minute increment used by `step_minute` (`00, 05, ..., 55`).
pub const MINUTE_STEP: i32 = 5;

/// Default scan radius (in metres) for `unlock_nearby_doors`.
pub const DOOR_UNLOCK_RADIUS: f32 = 20.0;
const MAX_DOOR_OBJECTS: usize = 128;
const MAX_DOORS_PER_SWEEP: usize = 64;

/// How fast a game minute passes. Game hands the rate back (the reset the
/// game's own mission cleanup calls).
pub const FLOWS: [(&str, i64); 5] = [("Game", -1), ("Crawl", 15_000), ("Fast", 1_000), ("Faster", 250), ("Instant", 50)];
pub static FLOW: AtomicUsize = AtomicUsize::new(0);

/// Rain intensity via the game's precipitation timecycle modules (Kerosene):
/// SET_RAIN stores a value nothing visible reads, so Rain applies the weather's
/// `w_mod_precip_*` modules as the script timecycle modifier on top of the
/// current weather. "No Rain" sits at the end so stepping Right from Game adds
/// rain instead of stripping an active storm.
pub const RAINS: [(&str, Option<&str>); 5] = [
    ("Game", None),
    ("Drizzle", Some("w_mod_precip_100_drizzle")),
    ("Steady", Some("w_mod_precip_100_rain")),
    ("Downpour", Some("w_mod_precip_100_heavyrain")),
    ("No Rain", Some("w_mod_precip_0")),
];
pub const RAIN_NONE: usize = 4;
pub static RAIN: AtomicUsize = AtomicUsize::new(0);

/// Backing mechanism for each curated Visual Mood preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoodKind {
    None,
    /// Shares the game's single script timecycle slot with Rain.
    Timecycle(&'static str),
    /// Built-in Night Vision PostFX (`SET_NIGHTVISION`).
    NightVision,
    /// Built-in Thermal / Heat Vision PostFX (`_SET_SEETHROUGH`).
    SeeThrough,
    /// Built-in stackhash PostFX (`_PLAY_POSTFX` + `_SET_ANIMPOSTFX_STRENGTH`).
    PostFx(u32),
}

/// Curated visual moods built strictly from verified timecycle modifier names
/// (`w_mod_*`) and verified GRAPHICS vision/PostFX natives.
///
/// Precedence with Rain:
/// - PostFX moods (`Night Vision`, `Thermal Vision`, `Focus Tint`) are independent
///   of the script timecycle slot and coexist cleanly with any Rain setting.
/// - Timecycle-backed moods share the single script timecycle slot with Rain.
///   Whichever of Rain or a Timecycle Mood was chosen most recently owns the slot
///   (defaulting to Mood on settings restore), while the other stays remembered
///   and automatically resumes as soon as the active owner is turned off.
pub const MOODS: [(&str, MoodKind); 9] = [
    ("Off", MoodKind::None),
    ("White Flurry", MoodKind::Timecycle("w_mod_misc_hail")),
    ("Light Shower", MoodKind::Timecycle("w_mod_precip_40_rain")),
    ("Soft Mist", MoodKind::Timecycle("w_mod_precip_100_drizzle")),
    ("Storm Wash", MoodKind::Timecycle("w_mod_precip_100_heavyrain")),
    ("Dry Air", MoodKind::Timecycle("w_mod_precip_0")),
    ("Night Vision", MoodKind::NightVision),
    ("Thermal Vision", MoodKind::SeeThrough),
    ("Focus Tint", MoodKind::PostFx(POSTFX_BULLETTIME)),
];
pub static MOOD: AtomicUsize = AtomicUsize::new(0);

/// Strength presets for Timecycle and stackhash PostFX Visual Moods.
pub const MOOD_STRENGTHS: [(&str, f32); 4] = [
    ("25%", 0.25),
    ("50%", 0.50),
    ("75%", 0.75),
    ("100%", 1.00),
];
pub const DEFAULT_MOOD_STRENGTH: usize = 3; // 100%
pub static MOOD_STRENGTH: AtomicUsize = AtomicUsize::new(DEFAULT_MOOD_STRENGTH);

static TC_PREFER_MOOD: AtomicBool = AtomicBool::new(true);
static TC_HASH: AtomicU32 = AtomicU32::new(0);
static TC_STRENGTH: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32
static TC_INDEX: AtomicI32 = AtomicI32::new(-1);
static NV_OWNED: AtomicBool = AtomicBool::new(false);
static THERMAL_OWNED: AtomicBool = AtomicBool::new(false);
static POSTFX_HASH: AtomicU32 = AtomicU32::new(0);
static NEXT_TC_CHECK: AtomicU64 = AtomicU64::new(0);

/// Sea state on the Beaufort scale the override accepts; (-1, 0) clears it.
pub const SEAS: [(&str, i32); 5] = [("Game", -1), ("Calm", 0), ("Fresh", 5), ("Gale", 8), ("Hurricane", 12)];
pub static SEA: AtomicUsize = AtomicUsize::new(0);
static SEA_APPLIED: AtomicBool = AtomicBool::new(false);

/// Sync in-game clock to Windows local time (mutually exclusive with Freeze Time).
static SYNC_PC_CLOCK: AtomicBool = AtomicBool::new(false);
static LAST_PC_HMS: AtomicU32 = AtomicU32::new(u32::MAX);
static NEXT_PC_SYNC: AtomicU64 = AtomicU64::new(0);

/// Mission-Safe Weather Guard (default ON).
static MISSION_SAFE_WEATHER: AtomicBool = AtomicBool::new(true);
static WEATHER_YIELDED: AtomicBool = AtomicBool::new(false);
static NEXT_MISSION_CHECK: AtomicU64 = AtomicU64::new(0);
static MISSION_GUARD: Mutex<MissionGuard> = Mutex::new(MissionGuard { yielded: false, free_since_ms: None });

/// Distant city & vehicle lights blackout (uses verified `DISABLE_LODLIGHTS`
/// and `DISABLE_VEHICLE_DISTANTLIGHTS`).
static BLACKOUT: AtomicBool = AtomicBool::new(false);
static BLACKOUT_APPLIED: AtomicBool = AtomicBool::new(false);
static NEXT_BLACKOUT_CHECK: AtomicU64 = AtomicU64::new(0);

pub(crate) const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

#[derive(Default)]
struct Now {
    date: Option<(i32, i32, i32)>, // day, month, year
    time: Option<(i32, i32)>,      // hour, minute
}
static NOW: Mutex<Now> = Mutex::new(Now { date: None, time: None });

fn f32_bits(v: f32) -> u64 {
    u64::from(v.to_bits())
}

fn yes(id: u64, args: &[u64]) -> bool {
    crate::scriptthread::native(id, args).is_some_and(|r| r[0] & 0xff != 0)
}

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

// ---------------------------------------------------------------------------
// Calendar & Granular Clock (HH:MM) + Sync to PC Clock
// ---------------------------------------------------------------------------

fn read_date_on_script_thread() -> Option<(i32, i32, i32)> {
    use crate::scriptthread::native;
    let day = native(GET_CLOCK_DAY_OF_MONTH, &[])?[0] as i32;
    let month = native(GET_CLOCK_MONTH, &[])?[0] as i32;
    let year = native(GET_CLOCK_YEAR, &[])?[0] as i32;
    ((1..=31).contains(&day) && (1..=12).contains(&month)).then_some((day, month, year))
}

fn read_clock() -> Option<(i32, i32, i32)> {
    crate::scriptthread::call(read_date_on_script_thread).flatten()
}

/// Reads the calendar and clock in one script-thread hop. Cheap; called about
/// once a second while the menu is open.
pub fn refresh() {
    let Some((date, time)) = crate::scriptthread::call(|| {
        let d = read_date_on_script_thread();
        let t = crate::player::read_time_on_script_thread().map(|(h, m, _)| (h, m));
        (d, t)
    }) else {
        return;
    };
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    if date.is_some() {
        now.date = date;
    }
    if time.is_some() {
        now.time = time;
    }
}

/// Row label: the in-game date.
pub fn date_line() -> String {
    match NOW.lock().unwrap_or_else(|e| e.into_inner()).date {
        Some((d, m, y)) => format!("{d} {} {y}", tr(MONTHS[(m - 1) as usize % 12])),
        None => tr("reading...").into(),
    }
}

/// Cached or live `(hour, minute)` of the in-game clock.
pub fn clock_hm() -> Option<(i32, i32)> {
    if let Some(hm) = NOW.lock().unwrap_or_else(|e| e.into_inner()).time {
        return Some(hm);
    }
    let hm = crate::player::read_hm()?;
    NOW.lock().unwrap_or_else(|e| e.into_inner()).time = Some(hm);
    Some(hm)
}

/// Formatted `"HH:MM"` readout of the in-game clock.
pub fn clock_line() -> String {
    match NOW.lock().unwrap_or_else(|e| e.into_inner()).time {
        Some((h, m)) => crate::player::format_hm(h, m),
        None => tr("reading...").into(),
    }
}

/// Formatted two-digit hour (`"00"`..=`"23"`) for a dedicated Hour row.
pub fn hour_line() -> String {
    match NOW.lock().unwrap_or_else(|e| e.into_inner()).time {
        Some((h, _)) => format!("{:02}", h.rem_euclid(24)),
        None => tr("reading...").into(),
    }
}

/// Formatted two-digit minute (`"00"`..=`"59"`) for a dedicated Minute row.
pub fn minute_line() -> String {
    match NOW.lock().unwrap_or_else(|e| e.into_inner()).time {
        Some((_, m)) => format!("{:02}", m.rem_euclid(60)),
        None => tr("reading...").into(),
    }
}

/// Slider index (`0..24`) for the Hour row.
pub fn hour_index() -> usize {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).time.map_or(12, |(h, _)| h.rem_euclid(24) as usize)
}

/// Slider index (`0..12`, in 5-minute steps) for the Minute row.
pub fn minute_index() -> usize {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).time.map_or(0, |(_, m)| (m.rem_euclid(60) / MINUTE_STEP) as usize)
}

#[cfg(test)]
pub(crate) fn set_preview_date(d: i32, m: i32, y: i32) {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).date = Some((d, m, y));
}

#[cfg(test)]
pub(crate) fn set_preview_time(h: i32, m: i32) {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).time = Some((h.rem_euclid(24), m.rem_euclid(60)));
}

/// Sets exact `(hour, minute)` immediately via `SET_CLOCK_TIME` and stops PC clock sync.
pub fn set_clock_hm(g: &Game, hour: i32, minute: i32) -> String {
    let h = hour.rem_euclid(24);
    let m = minute.rem_euclid(60);
    if sync_pc_clock() {
        set_sync_pc_clock(false);
    }
    crate::player::set_time_hms(g, h, m, 0);
    NOW.lock().unwrap_or_else(|e| e.into_inner()).time = Some((h, m));
    format!("{}: {}", tr("Clock"), crate::player::format_hm(h, m))
}

/// Left / Right on the Hour row (`0..=23` wrapping). Preserves the current minute.
pub fn step_hour(g: &Game, fwd: bool) -> String {
    let cur = crate::player::read_hm().or_else(|| NOW.lock().unwrap_or_else(|e| e.into_inner()).time);
    let Some((h, m)) = cur else { return tr("could not read the clock").into() };
    let next = crate::player::step_hour_value(h, fwd);
    set_clock_hm(g, next, m)
}

/// Left / Right on the Minute row (`00..=55` in 5-minute steps, wrapping). Preserves the current hour.
pub fn step_minute(g: &Game, fwd: bool) -> String {
    let cur = crate::player::read_hm().or_else(|| NOW.lock().unwrap_or_else(|e| e.into_inner()).time);
    let Some((h, m)) = cur else { return tr("could not read the clock").into() };
    let next = crate::player::step_minute_value(m, fwd, MINUTE_STEP);
    set_clock_hm(g, h, next)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ClockSyncDecision {
    sync_on: bool,
    disable_freeze: bool,
    apply_pc_time: bool,
}

fn reconcile_clock_sync_on_enable(freeze_currently_on: bool) -> ClockSyncDecision {
    ClockSyncDecision {
        sync_on: true,
        disable_freeze: freeze_currently_on,
        apply_pc_time: true,
    }
}

fn reconcile_clock_sync_on_tick(sync_on: bool, freeze_on: bool) -> ClockSyncDecision {
    if !sync_on || freeze_on {
        return ClockSyncDecision {
            sync_on: false,
            disable_freeze: false,
            apply_pc_time: false,
        };
    }
    ClockSyncDecision {
        sync_on: true,
        disable_freeze: false,
        apply_pc_time: true,
    }
}

fn pack_hms(h: i32, m: i32, s: i32) -> u32 {
    ((h.rem_euclid(24) as u32) << 16) | ((m.rem_euclid(60) as u32) << 8) | (s.rem_euclid(60) as u32)
}

fn local_pc_hms() -> (i32, i32, i32) {
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    (
        i32::from(st.wHour).rem_euclid(24),
        i32::from(st.wMinute).rem_euclid(60),
        i32::from(st.wSecond).rem_euclid(60),
    )
}

pub fn sync_pc_clock() -> bool {
    SYNC_PC_CLOCK.load(Ordering::Relaxed)
}

/// Enables or disables syncing the in-game clock to Windows local time.
/// Enabling turns off "Freeze Time of Day" so the two never fight.
pub fn set_sync_pc_clock(on: bool) {
    if !on {
        SYNC_PC_CLOCK.store(false, Ordering::Relaxed);
        LAST_PC_HMS.store(u32::MAX, Ordering::Relaxed);
        NEXT_PC_SYNC.store(0, Ordering::Relaxed);
        return;
    }
    let decision = reconcile_clock_sync_on_enable(crate::toggles::is_on(FREEZE_TOGGLE_IDX));
    if decision.disable_freeze {
        crate::toggles::toggle(FREEZE_TOGGLE_IDX);
    }
    LAST_PC_HMS.store(u32::MAX, Ordering::Relaxed);
    NEXT_PC_SYNC.store(0, Ordering::Relaxed);
    SYNC_PC_CLOCK.store(decision.sync_on, Ordering::Relaxed);
    let (h, m, s) = local_pc_hms();
    let packed = pack_hms(h, m, s);
    let unpause = decision.disable_freeze;
    if crate::scriptthread::call(move || {
        if unpause {
            crate::scriptthread::native(PAUSE_CLOCK, &[0, 0]);
        }
        crate::player::set_time_on_script_thread(h, m, s)
    }) == Some(true)
    {
        LAST_PC_HMS.store(packed, Ordering::Relaxed);
        NEXT_PC_SYNC.store(now_ms() + PC_SYNC_POLL_MS, Ordering::Relaxed);
        NOW.lock().unwrap_or_else(|e| e.into_inner()).time = Some((h, m));
    }
}

/// Toggles Sync to PC Clock and returns a localized status string for menu rows.
pub fn toggle_sync_pc_clock() -> String {
    let next = !sync_pc_clock();
    set_sync_pc_clock(next);
    format!("{}: {}", tr("Sync to PC Clock"), if next { tr("on") } else { tr("off") })
}

/// Called by menu/toggles when "Freeze Time of Day" is turned on so PC clock
/// sync cleanly yields without overwriting the frozen clock.
pub fn on_freeze_time_enabled() {
    if sync_pc_clock() {
        set_sync_pc_clock(false);
    }
}

fn tick_pc_clock_on_script_thread(now: u64) {
    let sync_on = SYNC_PC_CLOCK.load(Ordering::Relaxed);
    if !sync_on {
        return;
    }
    let decision = reconcile_clock_sync_on_tick(sync_on, crate::toggles::is_on(FREEZE_TOGGLE_IDX));
    if !decision.sync_on {
        SYNC_PC_CLOCK.store(false, Ordering::Relaxed);
        LAST_PC_HMS.store(u32::MAX, Ordering::Relaxed);
        NEXT_PC_SYNC.store(0, Ordering::Relaxed);
        return;
    }
    if now < NEXT_PC_SYNC.load(Ordering::Relaxed) {
        return;
    }
    NEXT_PC_SYNC.store(now + PC_SYNC_POLL_MS, Ordering::Relaxed);
    let (h, m, s) = local_pc_hms();
    let packed = pack_hms(h, m, s);
    if LAST_PC_HMS.load(Ordering::Relaxed) == packed {
        return;
    }
    if crate::player::set_time_on_script_thread(h, m, s) {
        LAST_PC_HMS.store(packed, Ordering::Relaxed);
        if let Ok(mut cached) = NOW.try_lock() {
            cached.time = Some((h, m));
        }
    }
}

fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        _ => 28,
    }
}

fn next_day((mut d, mut m, mut y): (i32, i32, i32), fwd: bool) -> (i32, i32, i32) {
    d += if fwd { 1 } else { -1 };
    if d > days_in_month(y, m) {
        d = 1;
        m += 1;
        if m > 12 {
            m = 1;
            y += 1;
        }
    } else if d < 1 {
        m -= 1;
        if m < 1 {
            m = 12;
            y -= 1;
        }
        d = days_in_month(y, m);
    }
    (d, m, y)
}

/// One calendar day forward or back, through month and year ends.
pub fn step_date(fwd: bool) -> String {
    let Some((d, m, y)) = read_clock() else { return tr("could not read the clock").into() };
    let (d, m, y) = next_day((d, m, y), fwd);
    let ok = crate::scriptthread::cmd(SET_CLOCK_DATE, &[d as u64, m as u64, y as u64]).is_some();
    if !ok {
        return tr("could not set the date").into();
    }
    refresh();
    format!("{d} {} {y}", tr(MONTHS[(m - 1) as usize % 12]))
}

/// Left / Right on the Time Flow row.
pub fn step_flow(fwd: bool) -> String {
    let n = FLOWS.len();
    let k = {
        let v = FLOW.load(Ordering::Relaxed);
        if fwd { (v + 1) % n } else { (v + n - 1) % n }
    };
    FLOW.store(k, Ordering::Relaxed);
    let ms = FLOWS[k].1;
    let _ = if ms < 0 {
        crate::scriptthread::cmd(_RESET_MILLISECONDS_PER_GAME_MINUTE, &[])
    } else {
        crate::scriptthread::cmd(_SET_MILLISECONDS_PER_GAME_MINUTE, &[ms as u64])
    };
    format!("{}: {}", tr("Time Flow"), tr(FLOWS[k].0))
}

// ---------------------------------------------------------------------------
// Timecycle Visual Moods & Rain Overlay Coordination
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
struct VisualPlan {
    timecycle: Option<(&'static str, f32)>,
    night_vision: bool,
    see_through: bool,
    postfx: Option<(u32, f32)>,
}

fn resolve_visual_plan(
    rain_idx: usize,
    mood_idx: usize,
    strength_idx: usize,
    prefer_mood: bool,
    yielded: bool,
) -> VisualPlan {
    if yielded {
        return VisualPlan {
            timecycle: None,
            night_vision: false,
            see_through: false,
            postfx: None,
        };
    }
    let rain_mod = RAINS[rain_idx % RAINS.len()].1;
    let mood = MOODS[mood_idx % MOODS.len()].1;
    let strength = MOOD_STRENGTHS[strength_idx % MOOD_STRENGTHS.len()].1;

    let mood_tc = match mood {
        MoodKind::Timecycle(name) => Some((name, strength)),
        _ => None,
    };
    let rain_tc = rain_mod.map(|name| (name, 1.0));
    let timecycle = if prefer_mood {
        mood_tc.or(rain_tc)
    } else {
        rain_tc.or(mood_tc)
    };

    VisualPlan {
        timecycle,
        night_vision: matches!(mood, MoodKind::NightVision),
        see_through: matches!(mood, MoodKind::SeeThrough),
        postfx: match mood {
            MoodKind::PostFx(hash) => Some((hash, strength)),
            _ => None,
        },
    }
}

fn current_visual_plan() -> VisualPlan {
    resolve_visual_plan(
        rain_index(),
        mood_index(),
        mood_strength_index(),
        TC_PREFER_MOOD.load(Ordering::Relaxed),
        WEATHER_YIELDED.load(Ordering::Relaxed),
    )
}

fn tc_apply_on_script_thread(hash: u32, strength: f32, seconds: f32) -> Option<()> {
    use crate::scriptthread::native;
    native(SET_TRANSITION_TIMECYCLE_MODIFIER, &[u64::from(hash), f32_bits(seconds)])?;
    native(SET_TIMECYCLE_MODIFIER_STRENGTH, &[f32_bits(strength)]);
    let idx = native(GET_TIMECYCLE_MODIFIER_INDEX, &[]).map_or(-1, |r| r[0] as i32);
    TC_INDEX.store(idx, Ordering::Relaxed);
    Some(())
}

fn tc_clear_on_script_thread() {
    use crate::scriptthread::native;
    let hash = TC_HASH.swap(0, Ordering::Relaxed);
    let ours = TC_INDEX.swap(-1, Ordering::Relaxed);
    if hash != 0 {
        let cur = native(GET_TIMECYCLE_MODIFIER_INDEX, &[]).map_or(-1, |r| r[0] as i32);
        if ours < 0 || cur == ours {
            native(CLEAR_TIMECYCLE_MODIFIER, &[]);
        }
    }
}

fn apply_visual_plan_on_script_thread(seconds: f32) -> Option<()> {
    if weather_writes_paused_on_script_thread() {
        return Some(());
    }
    write_visual_plan_on_script_thread(current_visual_plan(), seconds)
}

fn write_visual_plan_on_script_thread(plan: VisualPlan, seconds: f32) -> Option<()> {
    use crate::scriptthread::native;

    // 1. Shared script timecycle slot (Rain or Timecycle-backed Visual Mood)
    match plan.timecycle {
        Some((name, strength)) => {
            let hash = crate::garage::joaat(name);
            tc_apply_on_script_thread(hash, strength, seconds)?;
            TC_HASH.store(hash, Ordering::Relaxed);
            TC_STRENGTH.store(strength.to_bits(), Ordering::Relaxed);
            NEXT_TC_CHECK.store(now_ms() + WATCHDOG_POLL_MS, Ordering::Relaxed);
        }
        None => {
            let had_tc = TC_HASH.load(Ordering::Relaxed) != 0;
            tc_clear_on_script_thread();
            if had_tc {
                native(SET_RAIN, &[f32_bits(-1.0)]);
            }
        }
    }

    // 2. Night Vision PostFX
    if plan.night_vision {
        if !yes(GET_USINGNIGHTVISION, &[]) && native(SET_NIGHTVISION, &[1]).is_some() {
            NV_OWNED.store(true, Ordering::Relaxed);
            NEXT_TC_CHECK.store(now_ms() + WATCHDOG_POLL_MS, Ordering::Relaxed);
        }
    } else if NV_OWNED.swap(false, Ordering::Relaxed) {
        native(SET_NIGHTVISION, &[0]);
    }

    // 3. Thermal / See-Through PostFX
    if plan.see_through {
        if !yes(GET_USINGSEETHROUGH, &[]) && native(SET_SEETHROUGH, &[1]).is_some() {
            THERMAL_OWNED.store(true, Ordering::Relaxed);
            NEXT_TC_CHECK.store(now_ms() + WATCHDOG_POLL_MS, Ordering::Relaxed);
        }
    } else if THERMAL_OWNED.swap(false, Ordering::Relaxed) {
        native(SET_SEETHROUGH, &[0]);
    }

    // 4. Stackhash PostFX (Focus Tint)
    match plan.postfx {
        Some((hash, strength)) => {
            let prev = POSTFX_HASH.load(Ordering::Relaxed);
            if prev != 0 && prev != hash {
                native(STOP_POSTFX, &[u64::from(prev)]);
                POSTFX_HASH.store(0, Ordering::Relaxed);
            }
            if yes(IS_POSTFX_PLAYING, &[u64::from(hash)]) {
                if prev != hash {
                    // This effect was already playing before the trainer selected it.
                    return Some(());
                }
            } else {
                native(PLAY_POSTFX, &[u64::from(hash), 0x7FFF_FFFF])?;
                POSTFX_HASH.store(hash, Ordering::Relaxed);
            }
            native(SET_POSTFX_STRENGTH, &[u64::from(hash), f32_bits(strength)]);
            NEXT_TC_CHECK.store(now_ms() + WATCHDOG_POLL_MS, Ordering::Relaxed);
        }
        None => {
            let prev = POSTFX_HASH.swap(0, Ordering::Relaxed);
            if prev != 0 {
                native(STOP_POSTFX, &[u64::from(prev)]);
            }
        }
    }

    Some(())
}

/// Called on the script thread whenever Weather changes: clear any active Rain
/// override back to Game so the newly chosen weather applies cleanly at full
/// strength, while preserving any active Visual Mood.
pub(crate) fn clear_rain_on_script_thread() {
    let had_rain = RAIN.swap(0, Ordering::Relaxed) != 0;
    if had_rain {
        TC_PREFER_MOOD.store(true, Ordering::Relaxed);
    }
    if had_rain || (TC_HASH.load(Ordering::Relaxed) != 0 && current_visual_plan().timecycle.is_none()) {
        let _ = apply_visual_plan_on_script_thread(0.0);
    }
}

pub fn rain_index() -> usize {
    RAIN.load(Ordering::Relaxed) % RAINS.len()
}

pub fn step_rain(fwd: bool) -> String {
    let n = RAINS.len();
    let prev = rain_index();
    let k = (prev + if fwd { 1 } else { n - 1 }) % n;
    let prev_prefer = TC_PREFER_MOOD.load(Ordering::Relaxed);
    RAIN.store(k, Ordering::Relaxed);
    TC_PREFER_MOOD.store(k == 0, Ordering::Relaxed);
    if WEATHER_YIELDED.load(Ordering::Relaxed) {
        return format!("{}: {}", tr("Rain"), tr(RAINS[k].0));
    }
    let ok = crate::scriptthread::call(move || apply_visual_plan_on_script_thread(0.0)).flatten().is_some();
    if !ok {
        RAIN.store(prev, Ordering::Relaxed);
        TC_PREFER_MOOD.store(prev_prefer, Ordering::Relaxed);
        return tr("could not change rain").into();
    }
    format!("{}: {}", tr("Rain"), tr(RAINS[k].0))
}

pub fn mood_index() -> usize {
    MOOD.load(Ordering::Relaxed) % MOODS.len()
}

pub fn mood_strength_index() -> usize {
    MOOD_STRENGTH.load(Ordering::Relaxed) % MOOD_STRENGTHS.len()
}

pub fn mood_line() -> String {
    tr(MOODS[mood_index()].0).into()
}

pub fn mood_strength_line() -> String {
    tr(MOOD_STRENGTHS[mood_strength_index()].0).into()
}

/// Applies a curated Visual Mood by index (`0` = Off).
pub fn set_mood(k: usize) -> String {
    let k = k % MOODS.len();
    let prev = mood_index();
    let prev_prefer = TC_PREFER_MOOD.load(Ordering::Relaxed);
    MOOD.store(k, Ordering::Relaxed);
    if matches!(MOODS[k].1, MoodKind::Timecycle(_)) {
        TC_PREFER_MOOD.store(true, Ordering::Relaxed);
    }
    if WEATHER_YIELDED.load(Ordering::Relaxed) {
        return format!("{}: {}", tr("Visual Mood"), tr(MOODS[k].0));
    }
    let ok = crate::scriptthread::call(move || apply_visual_plan_on_script_thread(0.5)).flatten().is_some();
    if !ok {
        MOOD.store(prev, Ordering::Relaxed);
        TC_PREFER_MOOD.store(prev_prefer, Ordering::Relaxed);
        return tr("could not change visual mood").into();
    }
    format!("{}: {}", tr("Visual Mood"), tr(MOODS[k].0))
}

/// Left / Right on the Visual Mood row.
pub fn step_mood(fwd: bool) -> String {
    let n = MOODS.len();
    let k = (mood_index() + if fwd { 1 } else { n - 1 }) % n;
    set_mood(k)
}

/// Sets Visual Mood strength preset (`0` = 25%, `1` = 50%, `2` = 75%, `3` = 100%).
pub fn set_mood_strength(k: usize) -> String {
    let k = k % MOOD_STRENGTHS.len();
    MOOD_STRENGTH.store(k, Ordering::Relaxed);
    let strength = MOOD_STRENGTHS[k].1;
    if !WEATHER_YIELDED.load(Ordering::Relaxed) {
        let _ = crate::scriptthread::call(move || {
            if weather_writes_paused_on_script_thread() {
                return;
            }
            let plan = current_visual_plan();
            if let Some((name, s)) = plan.timecycle {
                let hash = crate::garage::joaat(name);
                if TC_HASH.load(Ordering::Relaxed) == hash {
                    TC_STRENGTH.store(s.to_bits(), Ordering::Relaxed);
                    crate::scriptthread::native(SET_TIMECYCLE_MODIFIER_STRENGTH, &[f32_bits(s)]);
                }
            }
            if let Some((hash, _)) = plan.postfx
                && POSTFX_HASH.load(Ordering::Relaxed) == hash
            {
                crate::scriptthread::native(SET_POSTFX_STRENGTH, &[u64::from(hash), f32_bits(strength)]);
            }
        });
    }
    format!("{}: {}", tr("Mood Strength"), tr(MOOD_STRENGTHS[k].0))
}

/// Left / Right on the Mood Strength row (`25%` / `50%` / `75%` / `100%`).
pub fn step_mood_strength(fwd: bool) -> String {
    let n = MOOD_STRENGTHS.len();
    let k = (mood_strength_index() + if fwd { 1 } else { n - 1 }) % n;
    set_mood_strength(k)
}

pub fn reset_mood() -> String {
    let had = mood_index() != 0
        || NV_OWNED.load(Ordering::Relaxed)
        || THERMAL_OWNED.load(Ordering::Relaxed)
        || POSTFX_HASH.load(Ordering::Relaxed) != 0;
    MOOD.store(0, Ordering::Relaxed);
    if had {
        let _ = crate::scriptthread::call(move || apply_visual_plan_on_script_thread(0.0));
    }
    format!("{}: {}", tr("Visual Mood"), tr(MOODS[0].0))
}

// ---------------------------------------------------------------------------
// Mission-Safe Weather Guard
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GuardAction {
    None,
    Yield,
    Restore,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct MissionGuard {
    yielded: bool,
    free_since_ms: Option<u64>,
}

impl MissionGuard {
    fn step(
        &mut self,
        enabled: bool,
        in_mission_or_cutscene: bool,
        has_active_overrides: bool,
        now_ms: u64,
    ) -> GuardAction {
        if !enabled {
            self.free_since_ms = None;
            if self.yielded {
                self.yielded = false;
                return if has_active_overrides { GuardAction::Restore } else { GuardAction::None };
            }
            return GuardAction::None;
        }
        if in_mission_or_cutscene {
            self.free_since_ms = None;
            if !self.yielded && has_active_overrides {
                self.yielded = true;
                return GuardAction::Yield;
            }
            return GuardAction::None;
        }
        if !self.yielded {
            self.free_since_ms = None;
            return GuardAction::None;
        }
        let since = *self.free_since_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) >= MISSION_RESTORE_SETTLE_MS {
            self.yielded = false;
            self.free_since_ms = None;
            return if has_active_overrides { GuardAction::Restore } else { GuardAction::None };
        }
        GuardAction::None
    }

    fn reset(&mut self) {
        self.yielded = false;
        self.free_since_ms = None;
    }
}

pub fn mission_safe_weather() -> bool {
    MISSION_SAFE_WEATHER.load(Ordering::Relaxed)
}

pub fn weather_yielded() -> bool {
    WEATHER_YIELDED.load(Ordering::Relaxed)
}

pub fn mission_safe_weather_line() -> String {
    if !mission_safe_weather() {
        tr("off").into()
    } else if weather_yielded() {
        format!("{} ({})", tr("on"), tr("paused for mission"))
    } else {
        tr("on").into()
    }
}

pub fn set_mission_safe_weather(on: bool) {
    MISSION_SAFE_WEATHER.store(on, Ordering::Relaxed);
    NEXT_MISSION_CHECK.store(0, Ordering::Relaxed);
    if !on {
        let should_restore = {
            let mut guard = MISSION_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            let action = guard.step(false, false, has_weather_overrides(), now_ms());
            WEATHER_YIELDED.store(guard.yielded, Ordering::Relaxed);
            action == GuardAction::Restore
        };
        if should_restore {
            let _ = crate::scriptthread::call(restore_weather_overrides_on_script_thread);
        }
    }
}

pub fn toggle_mission_safe_weather() -> String {
    let next = !mission_safe_weather();
    set_mission_safe_weather(next);
    format!("{}: {}", tr("Mission-Safe Weather"), if next { tr("on") } else { tr("off") })
}

fn has_weather_overrides() -> bool {
    crate::toggles::WEATHER.load(Ordering::Relaxed) != 0
        || crate::toggles::weather_applied()
        || rain_index() != 0
        || mood_index() != 0
        || SEA.load(Ordering::Relaxed) != 0
        || SEA_APPLIED.load(Ordering::Relaxed)
        || TC_HASH.load(Ordering::Relaxed) != 0
        || NV_OWNED.load(Ordering::Relaxed)
        || THERMAL_OWNED.load(Ordering::Relaxed)
        || POSTFX_HASH.load(Ordering::Relaxed) != 0
}

pub(crate) fn in_mission_or_cutscene_on_script_thread() -> bool {
    crate::mission::completing()
        || yes(IS_CUTSCENE_PLAYING, &[])
        || yes(IS_SCREEN_FADED_OUT, &[])
        || crate::spawn::MISSION_GPS_SLOTS.iter().any(|&slot| yes(HAS_ROUTE_IN_GPS_SLOT, &[slot]))
        || crate::mission::has_current_objective()
}

/// Check at dispatch as well as during polling. A new menu choice or a restored
/// setting may be the first override requested in the middle of a mission.
pub(crate) fn weather_writes_paused_on_script_thread() -> bool {
    if weather_yielded() {
        return true;
    }
    if mission_safe_weather() && in_mission_or_cutscene_on_script_thread() {
        step_mission_guard_on_script_thread(true, now_ms());
        return true;
    }
    false
}

fn release_sea_on_script_thread() {
    if SEA_APPLIED.swap(false, Ordering::Relaxed) {
        crate::scriptthread::native(_SET_OVERRIDE_BEAUFORT_SCALE, &[(-1i32) as u32 as u64, 0]);
    }
}

fn apply_sea_on_script_thread() {
    if weather_writes_paused_on_script_thread() {
        return;
    }
    let level = SEAS[SEA.load(Ordering::Relaxed) % SEAS.len()].1;
    if level < 0 {
        release_sea_on_script_thread();
    } else if crate::scriptthread::native(_SET_OVERRIDE_BEAUFORT_SCALE, &[level as u64, 1]).is_some() {
        SEA_APPLIED.store(true, Ordering::Relaxed);
    }
}

fn yield_weather_overrides_on_script_thread() {
    crate::toggles::release_weather_on_script_thread();
    let _ = write_visual_plan_on_script_thread(current_visual_plan(), 0.0);
    release_sea_on_script_thread();
    log!("worldtime: mission-safe weather yielded overrides for mission/cutscene");
}

fn restore_weather_overrides_on_script_thread() {
    let w = crate::toggles::WEATHER.load(Ordering::Relaxed) as usize % crate::toggles::WEATHERS.len();
    if w != 0 {
        crate::toggles::apply_weather_on_script_thread(crate::toggles::WEATHERS[w].1, false);
    }
    let _ = apply_visual_plan_on_script_thread(1.5);
    apply_sea_on_script_thread();
    log!("worldtime: mission-safe weather restored player overrides");
}

fn step_mission_guard_on_script_thread(in_mission_or_cutscene: bool, now: u64) {
    let enabled = MISSION_SAFE_WEATHER.load(Ordering::Relaxed);
    let overrides = has_weather_overrides();
    let yielded_now = WEATHER_YIELDED.load(Ordering::Relaxed);
    if !overrides && !yielded_now {
        return;
    }
    let action = {
        let Ok(mut guard) = MISSION_GUARD.try_lock() else { return };
        let action = guard.step(enabled, in_mission_or_cutscene, overrides, now);
        WEATHER_YIELDED.store(guard.yielded, Ordering::Relaxed);
        action
    };
    match action {
        GuardAction::Yield => yield_weather_overrides_on_script_thread(),
        GuardAction::Restore => restore_weather_overrides_on_script_thread(),
        GuardAction::None => {}
    }
}

// ---------------------------------------------------------------------------
// Distant Lights Blackout (verified DISABLE_LODLIGHTS + DISABLE_VEHICLE_DISTANTLIGHTS)
// ---------------------------------------------------------------------------

fn apply_blackout_on_script_thread(disable: bool) -> bool {
    let arg = u64::from(disable);
    let lod = crate::scriptthread::native(DISABLE_LODLIGHTS, &[arg]).is_some();
    let veh = crate::scriptthread::native(DISABLE_VEHICLE_DISTANTLIGHTS, &[arg]).is_some();
    lod || veh
}

pub fn blackout() -> bool {
    BLACKOUT.load(Ordering::Relaxed)
}

/// Toggles distant city LOD lights and distant vehicle lights off/on using
/// `DISABLE_LODLIGHTS` and `DISABLE_VEHICLE_DISTANTLIGHTS`.
pub fn set_blackout(on: bool) {
    BLACKOUT.store(on, Ordering::Relaxed);
    NEXT_BLACKOUT_CHECK.store(0, Ordering::Relaxed);
    if on {
        BLACKOUT_APPLIED.store(true, Ordering::Relaxed);
        let _ = crate::scriptthread::call(|| apply_blackout_on_script_thread(true));
    } else if BLACKOUT_APPLIED.swap(false, Ordering::Relaxed) {
        let _ = crate::scriptthread::call(|| apply_blackout_on_script_thread(false));
    }
}

pub fn toggle_blackout() -> String {
    let next = !blackout();
    set_blackout(next);
    format!("{}: {}", tr("Distant Lights Blackout"), if next { tr("on") } else { tr("off") })
}

pub fn reset_blackout() -> String {
    set_blackout(false);
    format!("{}: {}", tr("Distant Lights Blackout"), tr("off"))
}

// ---------------------------------------------------------------------------
// Script-thread Tick
// ---------------------------------------------------------------------------

/// Script-thread tick using built-in mission/cutscene detection.
pub fn tick() {
    let now = now_ms();
    tick_pc_clock_on_script_thread(now);

    if (has_weather_overrides() || WEATHER_YIELDED.load(Ordering::Relaxed))
        && now >= NEXT_MISSION_CHECK.load(Ordering::Relaxed)
    {
        NEXT_MISSION_CHECK.store(now + MISSION_POLL_MS, Ordering::Relaxed);
        let busy = in_mission_or_cutscene_on_script_thread();
        step_mission_guard_on_script_thread(busy, now);
    }

    tick_watchdogs_on_script_thread(now);
}

/// Variant of `tick()` accepting an explicit mission/cutscene flag from a caller.
pub fn tick_with_mission_state(in_mission_or_cutscene: bool) {
    let now = now_ms();
    tick_pc_clock_on_script_thread(now);
    step_mission_guard_on_script_thread(in_mission_or_cutscene, now);
    tick_watchdogs_on_script_thread(now);
}

fn tick_watchdogs_on_script_thread(now: u64) {
    if !WEATHER_YIELDED.load(Ordering::Relaxed) {
        let tc_hash = TC_HASH.load(Ordering::Relaxed);
        let nv = NV_OWNED.load(Ordering::Relaxed);
        let thermal = THERMAL_OWNED.load(Ordering::Relaxed);
        let postfx = POSTFX_HASH.load(Ordering::Relaxed);
        if (tc_hash != 0 || nv || thermal || postfx != 0)
            && now >= NEXT_TC_CHECK.load(Ordering::Relaxed)
            && !weather_writes_paused_on_script_thread()
        {
            NEXT_TC_CHECK.store(now + WATCHDOG_POLL_MS, Ordering::Relaxed);
            if tc_hash != 0 {
                let ours = TC_INDEX.load(Ordering::Relaxed);
                let cur = crate::scriptthread::native(GET_TIMECYCLE_MODIFIER_INDEX, &[]).map_or(-1, |r| r[0] as i32);
                if ours < 0 && cur >= 0 {
                    // Transition finished after the initial apply; adopt its settled index.
                    TC_INDEX.store(cur, Ordering::Relaxed);
                } else if cur < 0 || cur != ours {
                    let strength = f32::from_bits(TC_STRENGTH.load(Ordering::Relaxed));
                    let _ = tc_apply_on_script_thread(tc_hash, strength, 0.0);
                }
            }
            if nv && !yes(GET_USINGNIGHTVISION, &[]) {
                crate::scriptthread::native(SET_NIGHTVISION, &[1]);
            }
            if thermal && !yes(GET_USINGSEETHROUGH, &[]) {
                crate::scriptthread::native(SET_SEETHROUGH, &[1]);
            }
            if postfx != 0 && !yes(IS_POSTFX_PLAYING, &[u64::from(postfx)]) {
                let strength = MOOD_STRENGTHS[mood_strength_index()].1;
                crate::scriptthread::native(PLAY_POSTFX, &[u64::from(postfx), 0x7FFF_FFFF]);
                crate::scriptthread::native(SET_POSTFX_STRENGTH, &[u64::from(postfx), f32_bits(strength)]);
            }
        }
    }

    if BLACKOUT.load(Ordering::Relaxed) && now >= NEXT_BLACKOUT_CHECK.load(Ordering::Relaxed) {
        NEXT_BLACKOUT_CHECK.store(now + WATCHDOG_POLL_MS, Ordering::Relaxed);
        BLACKOUT_APPLIED.store(true, Ordering::Relaxed);
        let _ = apply_blackout_on_script_thread(true);
    }
}

// ---------------------------------------------------------------------------
// Sea State, Lightning & Unlock Nearby Doors ("Open Sesame")
// ---------------------------------------------------------------------------

/// Left / Right on the Sea State row.
pub fn step_sea(fwd: bool) -> String {
    let n = SEAS.len();
    let k = {
        let v = SEA.load(Ordering::Relaxed);
        if fwd { (v + 1) % n } else { (v + n - 1) % n }
    };
    SEA.store(k, Ordering::Relaxed);
    if !WEATHER_YIELDED.load(Ordering::Relaxed) {
        let _ = crate::scriptthread::call(apply_sea_on_script_thread);
    }
    format!("{}: {}", tr("Sea State"), tr(SEAS[k].0))
}

/// Lightning: a flash and a strike at what the player is aiming at, or 25 m
/// ahead of them when nothing is.
pub fn lightning(g: &Game) -> String {
    let Ok(ped) = crate::game::player_ped(g) else { return "no player".into() };
    let aimed = crate::scriptthread::call(|| {
        use crate::scriptthread::native;
        let p = native(PLAYER_PED_ID, &[])?;
        let t = native(GET_ENTITY_PLAYER_IS_FREE_AIMING_AT, &[p[0], p[1]]).filter(|r| r[0] != 0)?;
        let c = native(GET_ENTITY_COORDS, &[t[0], t[1]])?;
        Some(crate::scriptthread::v3([
            f32::from_bits(c[0] as u32),
            f32::from_bits((c[0] >> 32) as u32),
            f32::from_bits(c[1] as u32),
        ]))
    })
    .flatten();
    let ahead = crate::game::world_position(ped).map(|p| {
        let fw = crate::mem::read::<[f32; 2]>(ped + 0x50).unwrap_or([0.0, 1.0]);
        crate::scriptthread::v3([p[0] + fw[0] * 25.0, p[1] + fw[1] * 25.0, p[2]])
    });
    let Some(v) = aimed.or(ahead) else { return tr("could not find a spot to strike").into() };
    let struck = crate::scriptthread::call(move || {
        use crate::scriptthread::native;
        native(FORCE_LIGHTNING_FLASH, &[]);
        native(_FORCE_LIGHTNING_STRIKE_AT_COORDS, &v).is_some()
    })
    .unwrap_or(false);
    if struck {
        tr("lightning called down").into()
    } else {
        tr("could not call lightning").into()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct DoorSweep {
    found: usize,
    unlocked: usize,
    open_requests: usize,
    unchanged: usize,
}

fn visit_door(sweep: &mut DoorSweep, door: u64, mut call: impl FnMut(u64, &[u64]) -> Option<[u64; 4]>) {
    sweep.found += 1;
    let flag = |r: [u64; 4]| r[0] & 0xff != 0;
    let locked = call(IS_LOCKED_DOOR, &[door]).map(flag);
    let closed = call(IS_DOOR_CLOSED, &[door]).map(flag);
    let (Some(locked), Some(closed)) = (locked, closed) else {
        sweep.unchanged += 1;
        return;
    };
    if locked {
        // Change just the locked flag. A higher-priority mission request can
        // keep it locked. Never clear or replace another script's flag set.
        if call(SET_DOOR_FLAG_ENABLED, &[door, DOOR_FLAG_LOCKED, 0]).is_none()
            || call(IS_LOCKED_DOOR, &[door]).map(flag) != Some(false)
        {
            sweep.unchanged += 1;
            return;
        }
        sweep.unlocked += 1;
    }
    if closed {
        // The native sets a target ratio. Movement may finish on a later tick.
        if call(SET_DOOR_OPEN_RATIO, &[door, f32_bits(1.0), 1, 0]).is_some() {
            sweep.open_requests += 1;
        } else if !locked {
            sweep.unchanged += 1;
        }
    }
}

fn format_door_sweep(s: DoorSweep) -> String {
    if s.found == 0 {
        return tr("no doors nearby").into();
    }
    let mut details = Vec::new();
    for (count, label) in [
        (s.unlocked, tr("unlocked")),
        (s.open_requests, tr("open requests")),
        (s.unchanged, tr("unchanged")),
    ] {
        if count > 0 {
            details.push(format!("{count} {label}"));
        }
    }
    if details.is_empty() {
        tr("nearby doors are already open").into()
    } else {
        format!("{}: {}", tr("Unlock Nearby Doors"), details.join(", "))
    }
}

fn nearby_object_ptrs(g: &Game, origin: [f32; 3], radius: f32) -> Vec<u64> {
    let ptr = |a: u64| read::<u64>(a).filter(|&v| ptr_ok(v)).unwrap_or(0);
    let pool = ptr(g.base + g.build.offsets.entity_pools + OBJECT_POOL * 8);
    if pool == 0 {
        return Vec::new();
    }
    let storage = ptr(pool);
    let elem = u64::from(read::<u32>(pool + 8).unwrap_or(0));
    let cap = read::<u32>(pool + 0x0c).unwrap_or(0).min(65536);
    let flags = ptr(pool + 0x28);
    let occ = read::<u32>(pool + 0x30).unwrap_or(0);
    if storage == 0 || flags == 0 || occ == 0 || cap == 0 || !(0x80..=0x4_0000).contains(&elem) {
        return Vec::new();
    }
    let Some(fl_bytes) = read_bytes(flags, cap as usize * 4) else {
        return Vec::new();
    };
    let r2 = radius * radius;
    let mut hits: Vec<(f32, u64)> = Vec::new();
    for (i, chunk) in fl_bytes.chunks_exact(4).enumerate() {
        if crate::stopping() {
            break;
        }
        let fl = u32::from_le_bytes(chunk.try_into().unwrap());
        if fl & occ != occ {
            continue;
        }
        let ent = storage + i as u64 * elem;
        let Some(p) = crate::game::world_position(ent) else { continue };
        if !p.iter().all(|v| v.is_finite()) {
            continue;
        }
        let dx = p[0] - origin[0];
        let dy = p[1] - origin[1];
        let dz = p[2] - origin[2];
        let d2 = dx * dx + dy * dy + dz * dz;
        if d2.is_finite() && d2 <= r2 {
            hits.push((d2, ent));
        }
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    hits.into_iter().take(MAX_DOOR_OBJECTS).map(|(_, ent)| ent).collect()
}

/// Unlocks and swings open nearby world doors within `DOOR_UNLOCK_RADIUS` (20 m)
/// using the verified OBJECT door-system natives (runtime session records only;
/// no save-permanent mutation).
pub fn unlock_nearby_doors(g: &Game) -> String {
    unlock_nearby_doors_within(g, DOOR_UNLOCK_RADIUS)
}

pub fn unlock_nearby_doors_within(g: &Game, radius: f32) -> String {
    let radius = if radius.is_finite() { radius.clamp(1.0, 100.0) } else { DOOR_UNLOCK_RADIUS };
    let Ok(ped) = crate::game::player_ped(g) else { return tr("no player").into() };
    let Some(origin) = crate::game::world_position(ped).filter(|p| p.iter().all(|v| v.is_finite())) else {
        return tr("no player").into();
    };
    let g2 = *g;
    let res = crate::scriptthread::call_if_pending(move || {
        use crate::scriptthread::native;
        if ![
            DOES_ENTITY_EXIST, GET_DOOR_FROM_ENTITY, HAS_DOOR_BEEN_REGISTERED, IS_BROKEN_DOOR,
            IS_LOCKED_DOOR, IS_DOOR_CLOSED, SET_DOOR_FLAG_ENABLED, SET_DOOR_OPEN_RATIO,
        ].into_iter().all(crate::scriptthread::has_native) {
            return Err("door controls are unavailable on this build");
        }
        let objects = nearby_object_ptrs(&g2, origin, radius);
        let mut seen: Vec<u64> = Vec::new();
        let mut sweep = DoorSweep::default();
        for ent in objects {
            if seen.len() >= MAX_DOORS_PER_SWEEP {
                break;
            }
            let h = crate::scriptthread::handle_of(g2.base, ent);
            if h[0] == 0 || !yes(DOES_ENTITY_EXIST, &h) {
                continue;
            }
            let Some(door) = native(GET_DOOR_FROM_ENTITY, &h).map(|r| r[0]).filter(|&id| id != 0) else {
                continue;
            };
            if seen.contains(&door) || !yes(HAS_DOOR_BEEN_REGISTERED, &[door]) || yes(IS_BROKEN_DOOR, &[door]) {
                continue;
            }
            seen.push(door);
            visit_door(&mut sweep, door, native);
        }
        Ok(sweep)
    });
    match res {
        Some(Ok(sweep)) => {
            log!("worldtime: doors within {radius:.0} m -> {sweep:?}");
            format_door_sweep(sweep)
        }
        Some(Err(why)) => tr(why).into(),
        None => tr("the game did not answer").into(),
    }
}

// ---------------------------------------------------------------------------
// Settings Restore & Shutdown Cleanup
// ---------------------------------------------------------------------------

/// Settings restore: saved Atmosphere rows. Index 0 (Game) applies nothing;
/// the rest run through the same setters the menu rows use.
pub fn restore(flow: Option<usize>, rain: Option<usize>, sea: Option<usize>) {
    if let Some(k) = flow.filter(|&k| k != 0) {
        let k = k % FLOWS.len();
        FLOW.store(k, Ordering::Relaxed);
        let ms = FLOWS[k].1;
        if ms > 0 {
            let _ = crate::scriptthread::cmd(_SET_MILLISECONDS_PER_GAME_MINUTE, &[ms as u64]);
        }
    }
    if let Some(k) = rain.filter(|&k| k != 0) {
        let k = k % RAINS.len();
        RAIN.store(k, Ordering::Relaxed);
        if mood_index() == 0 {
            TC_PREFER_MOOD.store(false, Ordering::Relaxed);
        }
        if !WEATHER_YIELDED.load(Ordering::Relaxed) {
            let _ = crate::scriptthread::call(move || apply_visual_plan_on_script_thread(0.0));
        }
    }
    if let Some(k) = sea.filter(|&k| k != 0) {
        let k = k % SEAS.len();
        SEA.store(k, Ordering::Relaxed);
        if !WEATHER_YIELDED.load(Ordering::Relaxed) {
            let _ = crate::scriptthread::call(apply_sea_on_script_thread);
        }
    }
}

/// Extended settings restore for 0.3.1 World & Clock options.
pub fn restore_extra(
    sync_pc: Option<bool>,
    mission_safe: Option<bool>,
    mood: Option<usize>,
    mood_strength: Option<usize>,
    blackout_on: Option<bool>,
) {
    if let Some(on) = mission_safe {
        set_mission_safe_weather(on);
    }
    if let Some(k) = mood_strength {
        MOOD_STRENGTH.store(k % MOOD_STRENGTHS.len(), Ordering::Relaxed);
    }
    if let Some(k) = mood.filter(|&k| k != 0) {
        let k = k % MOODS.len();
        MOOD.store(k, Ordering::Relaxed);
        if matches!(MOODS[k].1, MoodKind::Timecycle(_)) {
            TC_PREFER_MOOD.store(true, Ordering::Relaxed);
        }
        if !WEATHER_YIELDED.load(Ordering::Relaxed) {
            let _ = crate::scriptthread::call(move || apply_visual_plan_on_script_thread(0.0));
        }
    }
    if let Some(true) = sync_pc {
        set_sync_pc_clock(true);
    }
    if let Some(true) = blackout_on {
        set_blackout(true);
    }
}

/// Resets user preferences owned by `worldtime` back to defaults (for Reset Everything).
pub fn reset_preferences() {
    MISSION_SAFE_WEATHER.store(true, Ordering::Relaxed);
    MOOD_STRENGTH.store(DEFAULT_MOOD_STRENGTH, Ordering::Relaxed);
}

/// Before the hook goes away (or Turn Off All Cheats / Reset Everything): hand
/// time flow, sea state, rain, visual mood, PC clock sync, and distant-lights
/// blackout back to the game while keeping pure preferences intact.
pub fn reset_flow() -> String {
    if FLOW.swap(0, Ordering::Relaxed) != 0 {
        let _ = crate::scriptthread::cmd(_RESET_MILLISECONDS_PER_GAME_MINUTE, &[]);
    }
    format!("{}: {}", tr("Time Flow"), tr(FLOWS[0].0))
}

pub fn reset_rain() -> String {
    let had_rain = RAIN.swap(0, Ordering::Relaxed) != 0;
    let orphan_tc = TC_HASH.load(Ordering::Relaxed) != 0
        && !matches!(MOODS[mood_index()].1, MoodKind::Timecycle(_));
    if had_rain || orphan_tc {
        TC_PREFER_MOOD.store(true, Ordering::Relaxed);
        let _ = crate::scriptthread::call(move || apply_visual_plan_on_script_thread(0.0));
    }
    format!("{}: {}", tr("Rain"), tr(RAINS[0].0))
}

pub fn reset_sea() -> String {
    if SEA.swap(0, Ordering::Relaxed) != 0 || SEA_APPLIED.load(Ordering::Relaxed) {
        let _ = crate::scriptthread::call(apply_sea_on_script_thread);
    }
    format!("{}: {}", tr("Sea State"), tr(SEAS[0].0))
}

pub fn shutdown() {
    set_sync_pc_clock(false);
    set_blackout(false);
    let _ = reset_flow();
    let _ = reset_sea();
    let had_rain = RAIN.swap(0, Ordering::Relaxed) != 0;
    let had_mood = MOOD.swap(0, Ordering::Relaxed) != 0;
    let had_visual = had_rain
        || had_mood
        || TC_HASH.load(Ordering::Relaxed) != 0
        || NV_OWNED.load(Ordering::Relaxed)
        || THERMAL_OWNED.load(Ordering::Relaxed)
        || POSTFX_HASH.load(Ordering::Relaxed) != 0;
    if had_visual {
        TC_PREFER_MOOD.store(true, Ordering::Relaxed);
        let _ = crate::scriptthread::call(move || apply_visual_plan_on_script_thread(0.0));
    }
    let mut guard = MISSION_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    guard.reset();
    WEATHER_YIELDED.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_roll_through_months_and_years() {
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(next_day((31, 1, 2026), true), (1, 2, 2026));
        assert_eq!(next_day((1, 1, 2026), false), (31, 12, 2025));
        assert_eq!(next_day((28, 2, 2026), true), (1, 3, 2026));
        assert_eq!(next_day((1, 3, 2028), false), (29, 2, 2028));
        assert_eq!(next_day((31, 12, 2026), true), (1, 1, 2027));
    }

    #[test]
    fn rain_index_reads_rain_atomic() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let before = RAIN.swap(RAIN_NONE, Ordering::Relaxed);
        assert_eq!(RAINS[rain_index()].0, "No Rain");
        RAIN.store(0, Ordering::Relaxed);
        assert_eq!(RAINS[rain_index()].0, "Game");
        RAIN.store(before, Ordering::Relaxed);
    }

    #[test]
    fn tables_are_sane() {
        assert_eq!(FLOWS[0].0, "Game");
        assert!(FLOWS[1..].iter().all(|&(_, ms)| ms > 0));
        assert_eq!(RAINS[0], ("Game", None));
        assert_eq!(RAINS[1], ("Drizzle", Some("w_mod_precip_100_drizzle")));
        assert_eq!(RAINS[RAIN_NONE], ("No Rain", Some("w_mod_precip_0")));
        assert!(RAINS[1..].iter().all(|&(_, m)| m.is_some_and(|s| s.starts_with("w_mod_precip_"))));
        assert!(SEAS.iter().all(|&(name, l)| !name.is_empty() && (-1..=12).contains(&l)));
        assert_eq!(MOODS[0], ("Off", MoodKind::None));
        assert!(MOODS[1..].iter().all(|&(name, kind)| !name.is_empty() && kind != MoodKind::None));
        assert_eq!(MOOD_STRENGTHS, [("25%", 0.25), ("50%", 0.50), ("75%", 0.75), ("100%", 1.00)]);
        assert_eq!(crate::garage::joaat("bullettime"), POSTFX_BULLETTIME);
    }

    #[test]
    fn clock_preview_and_formatting_work() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let prev = NOW.lock().unwrap_or_else(|e| e.into_inner()).time;
        set_preview_time(6, 5);
        assert_eq!(clock_line(), "06:05");
        assert_eq!(hour_line(), "06");
        assert_eq!(minute_line(), "05");
        assert_eq!(hour_index(), 6);
        assert_eq!(minute_index(), 1);
        set_preview_time(23, 55);
        assert_eq!(clock_line(), "23:55");
        assert_eq!(hour_index(), 23);
        assert_eq!(minute_index(), 11);
        NOW.lock().unwrap_or_else(|e| e.into_inner()).time = prev;
    }

    #[test]
    fn pc_clock_sync_and_freeze_time_are_mutually_exclusive() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let bits_before = crate::toggles::bits();
        let sync_before = sync_pc_clock();

        // Pure state-machine decisions
        let d_enable = reconcile_clock_sync_on_enable(true);
        assert!(d_enable.sync_on && d_enable.disable_freeze && d_enable.apply_pc_time);
        let d_tick_ok = reconcile_clock_sync_on_tick(true, false);
        assert!(d_tick_ok.sync_on && d_tick_ok.apply_pc_time);
        let d_tick_frozen = reconcile_clock_sync_on_tick(true, true);
        assert!(!d_tick_frozen.sync_on && !d_tick_frozen.apply_pc_time);

        // Live toggle coordination: enabling Sync turns Freeze OFF.
        crate::toggles::set_bits(1 << FREEZE_TOGGLE_IDX);
        assert!(crate::toggles::is_on(FREEZE_TOGGLE_IDX));
        set_sync_pc_clock(true);
        assert!(sync_pc_clock());
        assert!(!crate::toggles::is_on(FREEZE_TOGGLE_IDX));

        // Enabling Freeze turns Sync OFF via explicit callback.
        on_freeze_time_enabled();
        assert!(!sync_pc_clock());

        // Enabling Sync again, then toggling Freeze on directly: tick yields Sync cleanly.
        set_sync_pc_clock(true);
        assert!(sync_pc_clock());
        crate::toggles::set_bits(1 << FREEZE_TOGGLE_IDX);
        tick_pc_clock_on_script_thread(now_ms() + PC_SYNC_POLL_MS);
        assert!(!sync_pc_clock());
        assert!(crate::toggles::is_on(FREEZE_TOGGLE_IDX));

        // Restore test state.
        set_sync_pc_clock(sync_before);
        crate::toggles::set_bits(bits_before);
    }

    #[test]
    fn local_pc_clock_reads_valid_range() {
        let (h, m, s) = local_pc_hms();
        assert!((0..24).contains(&h));
        assert!((0..60).contains(&m));
        assert!((0..60).contains(&s));
    }

    #[test]
    fn mission_safe_weather_yields_debounces_and_restores_cleanly() {
        let mut g = MissionGuard::default();

        // Free roam with active overrides does nothing.
        assert_eq!(g.step(true, false, true, 100), GuardAction::None);
        assert!(!g.yielded);

        // Entering a mission with no active overrides stays idle.
        assert_eq!(g.step(true, true, false, 200), GuardAction::None);
        assert!(!g.yielded);

        // Entering a mission with active overrides yields once.
        assert_eq!(g.step(true, true, true, 300), GuardAction::Yield);
        assert!(g.yielded);
        assert_eq!(g.step(true, true, true, 800), GuardAction::None);
        assert!(g.yielded);

        // Brief free-roam gap shorter than settle window does NOT flicker restore.
        assert_eq!(g.step(true, false, true, 1000), GuardAction::None);
        assert!(g.yielded);
        assert_eq!(g.step(true, false, true, 2499), GuardAction::None);
        assert!(g.yielded);
        // Back into another cutscene resets the settle timer.
        assert_eq!(g.step(true, true, true, 2500), GuardAction::None);
        assert!(g.yielded);

        // Continuous free roam past settle window restores overrides once.
        assert_eq!(g.step(true, false, true, 3000), GuardAction::None);
        assert_eq!(g.step(true, false, true, 4499), GuardAction::None);
        assert_eq!(g.step(true, false, true, 4500), GuardAction::Restore);
        assert!(!g.yielded);
        assert_eq!(g.step(true, false, true, 5000), GuardAction::None);

        // Turning Mission-Safe Weather OFF while yielded restores immediately.
        assert_eq!(g.step(true, true, true, 6000), GuardAction::Yield);
        assert!(g.yielded);
        assert_eq!(g.step(false, true, true, 6100), GuardAction::Restore);
        assert!(!g.yielded);

        // If user cleared overrides during the mission, return to free roam does not restore.
        assert_eq!(g.step(true, true, true, 7000), GuardAction::Yield);
        assert_eq!(g.step(true, false, false, 7100), GuardAction::None);
        assert_eq!(g.step(true, false, false, 8600), GuardAction::None);
        assert!(!g.yielded);
    }

    #[test]
    fn timecycle_mood_and_rain_coordinate_without_clobbering() {
        // Rain alone owns the timecycle slot at strength 1.0.
        let p = resolve_visual_plan(2, 0, 1, false, false);
        assert_eq!(p.timecycle, Some(("w_mod_precip_100_rain", 1.0)));
        assert!(!p.night_vision && !p.see_through && p.postfx.is_none());

        // Timecycle-backed mood takes priority when prefer_mood=true at chosen strength.
        let p = resolve_visual_plan(2, 1, 1, true, false);
        assert_eq!(p.timecycle, Some(("w_mod_misc_hail", 0.50)));

        // Stepping Rain explicitly (prefer_mood=false) lets Rain take the slot without erasing Mood.
        let p = resolve_visual_plan(1, 1, 1, false, false);
        assert_eq!(p.timecycle, Some(("w_mod_precip_100_drizzle", 1.0)));

        // Turning Rain back to Game restores the remembered Timecycle Mood automatically.
        let p = resolve_visual_plan(0, 1, 0, false, false);
        assert_eq!(p.timecycle, Some(("w_mod_misc_hail", 0.25)));

        // PostFX moods coexist cleanly with Rain without touching the timecycle slot!
        let p = resolve_visual_plan(3, 6, 3, true, false);
        assert_eq!(p.timecycle, Some(("w_mod_precip_100_heavyrain", 1.0)));
        assert!(p.night_vision && !p.see_through && p.postfx.is_none());

        let p = resolve_visual_plan(1, 7, 3, true, false);
        assert_eq!(p.timecycle, Some(("w_mod_precip_100_drizzle", 1.0)));
        assert!(p.see_through && !p.night_vision);

        let p = resolve_visual_plan(0, 8, 2, true, false);
        assert_eq!(p.timecycle, None);
        assert_eq!(p.postfx, Some((POSTFX_BULLETTIME, 0.75)));

        // Mission-safe yield suppresses both timecycle and PostFX cleanly.
        let p = resolve_visual_plan(2, 6, 3, true, true);
        assert_eq!(p.timecycle, None);
        assert!(!p.night_vision && !p.see_through && p.postfx.is_none());
    }

    #[test]
    fn blackout_and_shutdown_cleanup_preserve_preferences() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let bits_before = crate::toggles::bits();
        let prev_msw = mission_safe_weather();
        let prev_str = mood_strength_index();

        set_mission_safe_weather(true);
        MOOD_STRENGTH.store(1, Ordering::Relaxed);
        MOOD.store(6, Ordering::Relaxed);
        RAIN.store(2, Ordering::Relaxed);
        SEA.store(3, Ordering::Relaxed);
        FLOW.store(2, Ordering::Relaxed);
        set_sync_pc_clock(true);
        set_blackout(true);
        assert!(blackout());
        assert!(BLACKOUT_APPLIED.load(Ordering::Relaxed));

        // Shutdown clears every active gameplay override, keeps user preferences.
        shutdown();
        assert!(!blackout());
        assert!(!BLACKOUT_APPLIED.load(Ordering::Relaxed));
        assert!(!sync_pc_clock());
        assert_eq!(mood_index(), 0);
        assert_eq!(rain_index(), 0);
        assert_eq!(SEA.load(Ordering::Relaxed), 0);
        assert_eq!(FLOW.load(Ordering::Relaxed), 0);
        assert!(!weather_yielded());
        assert!(mission_safe_weather());
        assert_eq!(mood_strength_index(), 1);

        // Reset preferences restores defaults.
        reset_preferences();
        assert!(mission_safe_weather());
        assert_eq!(mood_strength_index(), DEFAULT_MOOD_STRENGTH);

        // Restore original test environment.
        set_mission_safe_weather(prev_msw);
        MOOD_STRENGTH.store(prev_str, Ordering::Relaxed);
        crate::toggles::set_bits(bits_before);
    }

    #[test]
    fn door_sweep_leaves_open_doors_and_other_scripts_requests_alone() {
        let mut sweep = DoorSweep::default();
        visit_door(&mut sweep, 42, |id, args| {
            assert!(matches!(id, IS_LOCKED_DOOR | IS_DOOR_CLOSED));
            assert_eq!(args, &[42]);
            Some([0; 4])
        });
        assert_eq!(format_door_sweep(sweep), "nearby doors are already open");

        let mut writes = 0;
        visit_door(&mut sweep, 43, |id, args| {
            match id {
                IS_LOCKED_DOOR | IS_DOOR_CLOSED => Some([1; 4]),
                SET_DOOR_FLAG_ENABLED => {
                    writes += 1;
                    assert_eq!(args, &[43, DOOR_FLAG_LOCKED, 0]);
                    Some([0; 4])
                }
                _ => panic!("a door that remains locked must be left alone"),
            }
        });
        assert_eq!(writes, 1);
        assert_eq!(format_door_sweep(sweep), "Unlock Nearby Doors: 1 unchanged");
    }

    #[test]
    fn door_sweep_counts_confirmed_unlocks_and_reports_open_requests() {
        let mut sweep = DoorSweep::default();
        let mut locked = true;
        visit_door(&mut sweep, 42, |id, args| {
            match id {
                IS_LOCKED_DOOR => return Some([u64::from(locked); 4]),
                IS_DOOR_CLOSED => return Some([1; 4]),
                SET_DOOR_FLAG_ENABLED => {
                    assert_eq!(args, &[42, DOOR_FLAG_LOCKED, 0]);
                    locked = false;
                }
                SET_DOOR_OPEN_RATIO => assert!(!locked),
                _ => panic!("unexpected door write"),
            }
            Some([0; 4])
        });
        assert_eq!(sweep, DoorSweep { found: 1, unlocked: 1, open_requests: 1, unchanged: 0 });
    }

    #[test]
    fn door_sweep_messages_cover_all_cases() {
        assert_eq!(format_door_sweep(DoorSweep::default()), "no doors nearby");
        assert_eq!(
            format_door_sweep(DoorSweep { found: 4, unlocked: 2, open_requests: 3, unchanged: 1 }),
            "Unlock Nearby Doors: 2 unlocked, 3 open requests, 1 unchanged"
        );
        assert_eq!(
            format_door_sweep(DoorSweep { found: 2, open_requests: 2, ..DoorSweep::default() }),
            "Unlock Nearby Doors: 2 open requests"
        );
    }
}
