
// The world's clock and weather beyond the presets: the calendar the game
// actually keeps, how fast a game minute passes, the season the weather cycle
// runs on, rain and wind intensity, the sea state, and lightning on demand.
//
// Natives and semantics from the openrage merged table for build 1.0.2.1
// (research/FEATURES.md §2; hashes in research/GUIDE.md). The season hashes are the game's own
// literals from the season setter's handler (Spring/Summer/Winter); the
// Beaufort override takes -1..12 where -1 clears; the date setter wants
// (day, month, year).

use crate::lang::tr;
use crate::locate::Game;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

const SET_CLOCK_DATE: u64 = 0xA9D6_BE1D_FD52_CF6D; // (day, month, year)
const GET_CLOCK_DAY_OF_MONTH: u64 = 0x3ABB_7F5A_20D0_2869;
const GET_CLOCK_MONTH: u64 = 0x8615_4E53_D2BB_1703;
const GET_CLOCK_YEAR: u64 = 0x73B5_B745_1EC9_235D;
const _SET_MILLISECONDS_PER_GAME_MINUTE: u64 = 0xB725_3097_FB11_24C7; // ms per game minute
const _RESET_MILLISECONDS_PER_GAME_MINUTE: u64 = 0xD20E_6BAF_34F4_CF18;
const _SET_WEATHER_SEASON: u64 = 0x2976_2119_4AA4_E314; // season hash
const SET_RAIN: u64 = 0xD97C_F029_E6C2_03FA; // intensity float (unused by renderer; kept for reset)
const SET_TRANSITION_TIMECYCLE_MODIFIER: u64 = 0x0B7E_27F3_006D_85F6; // (hash, seconds)
const SET_TIMECYCLE_MODIFIER_STRENGTH: u64 = 0x3AB3_C0C8_0248_B363; // (strength)
const GET_TIMECYCLE_MODIFIER_INDEX: u64 = 0x6C1D_4C2C_58FA_C6BD; // () -> i32
const CLEAR_TIMECYCLE_MODIFIER: u64 = 0x29CB_6E04_F1C0_B50D;
const SET_WIND_SPEED: u64 = 0x23FB_5660_2FF3_D27D;
const _SET_OVERRIDE_BEAUFORT_SCALE: u64 = 0x077E_C096_03F2_1411; // (-1..12, on)
const FORCE_LIGHTNING_FLASH: u64 = 0xAEF0_5F7F_C962_4A4D;
const _FORCE_LIGHTNING_STRIKE_AT_COORDS: u64 = 0x2E86_A683_986B_CAC8; // Vector3
const GET_ENTITY_PLAYER_IS_FREE_AIMING_AT: u64 = 0xF47C_F152_597E_83EE;
const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;

/// How fast a game minute passes. Game hands the rate back (the reset the
/// game's own mission cleanup calls).
pub const FLOWS: [(&str, i64); 5] = [("Game", -1), ("Crawl", 15_000), ("Fast", 1_000), ("Faster", 250), ("Instant", 50)];
pub static FLOW: AtomicUsize = AtomicUsize::new(0);

/// The weather cycle's season. The hashes are the literals the season
/// setter's handler compares against.
pub const SEASONS: [(&str, u32); 4] = [("Game", 0), ("Spring", 0x6A4F_DBC9), ("Summer", 0x91F6_D955), ("Winter", 0x3EAC_282A)];
pub static SEASON: AtomicUsize = AtomicUsize::new(0);

/// Rain intensity via the game's precipitation timecycle modules (Kerosene):
/// SET_RAIN stores a value nothing visible reads, so Rain applies the weather's
/// `w_mod_precip_*` modules as the script timecycle modifier without touching
/// the chosen Weather preset.
pub const RAINS: [(&str, Option<&str>); 5] = [
    ("Game", None),
    ("No Rain", Some("w_mod_precip_0")),
    ("Drizzle", Some("w_mod_precip_100_drizzle")),
    ("Steady", Some("w_mod_precip_100_rain")),
    ("Downpour", Some("w_mod_precip_100_heavyrain")),
];
pub static RAIN: AtomicUsize = AtomicUsize::new(0);
static TC_HASH: AtomicU32 = AtomicU32::new(0);
static TC_INDEX: AtomicI32 = AtomicI32::new(-1);
static NEXT_TC_CHECK: AtomicU64 = AtomicU64::new(0);

/// Wind speed override (m/s). Negative hands wind back to the weather engine.
pub const WINDS: [(&str, f32); 6] = [
    ("Game", -1.0),
    ("Calm", 0.0),
    ("Breeze", 3.0),
    ("Strong", 6.0),
    ("Gale", 9.0),
    ("Storm", 14.0),
];
pub static WIND: AtomicUsize = AtomicUsize::new(0);

/// Sea state on the Beaufort scale the override accepts; -1 clears it.
pub const SEAS: [(&str, i32); 5] = [("Game", -1), ("Calm", 0), ("Fresh", 5), ("Gale", 8), ("Hurricane", 12)];
pub static SEA: AtomicUsize = AtomicUsize::new(0);

pub(crate) const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

#[derive(Default)]
struct Now {
    date: Option<(i32, i32, i32)>, // day, month, year
}
static NOW: Mutex<Now> = Mutex::new(Now { date: None });

fn read_clock() -> Option<(i32, i32, i32)> {
    crate::scriptthread::call(|| {
        use crate::scriptthread::native;
        let day = native(GET_CLOCK_DAY_OF_MONTH, &[])?[0] as i32;
        let month = native(GET_CLOCK_MONTH, &[])?[0] as i32;
        let year = native(GET_CLOCK_YEAR, &[])?[0] as i32;
        Some((day, month, year))
    })
    .flatten()
    .filter(|&(d, m, _)| (1..=31).contains(&d) && (1..=12).contains(&m))
}

/// Reads the calendar. Cheap; called about once a second while the menu is open.
pub fn refresh() {
    if let Some(date) = read_clock() {
        NOW.lock().unwrap_or_else(|e| e.into_inner()).date = Some(date);
    }
}

/// Row label: the in-game date.
pub fn date_line() -> String {
    match NOW.lock().unwrap_or_else(|e| e.into_inner()).date {
        Some((d, m, y)) => format!("{d} {} {y}", tr(MONTHS[(m - 1) as usize % 12])),
        None => tr("reading...").into(),
    }
}

#[cfg(test)]
pub(crate) fn set_preview_date(d: i32, m: i32, y: i32) {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).date = Some((d, m, y));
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

/// Left / Right on the Season row.
pub fn step_season(fwd: bool) -> String {
    let n = SEASONS.len();
    let k = {
        let v = SEASON.load(Ordering::Relaxed);
        if fwd { (v + 1) % n } else { (v + n - 1) % n }
    };
    SEASON.store(k, Ordering::Relaxed);
    let hash = SEASONS[k].1;
    if hash != 0 {
        let _ = crate::scriptthread::cmd(_SET_WEATHER_SEASON, &[u64::from(hash)]);
    }
    format!("{}: {}", tr("Season"), tr(SEASONS[k].0))
}

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

fn tc_apply_on_script_thread(hash: u32, seconds: f32) -> Option<()> {
    use crate::scriptthread::native;
    native(SET_TRANSITION_TIMECYCLE_MODIFIER, &[u64::from(hash), u64::from(seconds.to_bits())])?;
    native(SET_TIMECYCLE_MODIFIER_STRENGTH, &[u64::from(1.0f32.to_bits())]);
    let idx = native(GET_TIMECYCLE_MODIFIER_INDEX, &[]).map_or(-1, |r| r[0] as i32);
    TC_INDEX.store(idx, Ordering::Relaxed);
    Some(())
}

fn tc_clear_on_script_thread() {
    use crate::scriptthread::native;
    let hash = TC_HASH.swap(0, Ordering::Relaxed);
    let ours = TC_INDEX.swap(-1, Ordering::Relaxed);
    if hash != 0 && ours >= 0 {
        let cur = native(GET_TIMECYCLE_MODIFIER_INDEX, &[]).map_or(-1, |r| r[0] as i32);
        if cur == ours {
            native(CLEAR_TIMECYCLE_MODIFIER, &[]);
        }
    }
}

fn apply_rain_on_script_thread(k: usize, seconds: f32) -> Option<()> {
    let k = k % RAINS.len();
    match RAINS[k].1 {
        Some(name) => {
            let hash = crate::garage::joaat(name);
            TC_HASH.store(hash, Ordering::Relaxed);
            tc_apply_on_script_thread(hash, seconds)?;
            NEXT_TC_CHECK.store(now_ms() + 2000, Ordering::Relaxed);
        }
        None => {
            tc_clear_on_script_thread();
            crate::scriptthread::native(SET_RAIN, &[u64::from((-1.0f32).to_bits())]);
        }
    }
    RAIN.store(k, Ordering::Relaxed);
    Some(())
}

/// Called on the script thread right after Weather changes: a weather switch
/// can drop the script timecycle modifier (Rain) and reset wind.
pub(crate) fn reapply_after_weather_on_script_thread() {
    let hash = TC_HASH.load(Ordering::Relaxed);
    if hash != 0 {
        let _ = tc_apply_on_script_thread(hash, 0.5);
        NEXT_TC_CHECK.store(now_ms() + 2000, Ordering::Relaxed);
    }
    let wk = WIND.load(Ordering::Relaxed) % WINDS.len();
    if wk != 0 {
        let f = WINDS[wk].1;
        crate::scriptthread::native(SET_WIND_SPEED, &[u64::from(f.to_bits())]);
    }
}

/// Script-thread tick: every 2 s while a Rain timecycle module is active,
/// put it back if a weather update or script cleared it.
pub fn tick() {
    let hash = TC_HASH.load(Ordering::Relaxed);
    if hash == 0 {
        return;
    }
    let now = now_ms();
    if now < NEXT_TC_CHECK.load(Ordering::Relaxed) {
        return;
    }
    NEXT_TC_CHECK.store(now + 2000, Ordering::Relaxed);
    let ours = TC_INDEX.load(Ordering::Relaxed);
    let cur = crate::scriptthread::native(GET_TIMECYCLE_MODIFIER_INDEX, &[]).map_or(-1, |r| r[0] as i32);
    if cur != ours {
        let _ = tc_apply_on_script_thread(hash, 0.5);
    }
}

pub fn rain_index() -> usize {
    RAIN.load(Ordering::Relaxed) % RAINS.len()
}

pub fn step_rain(fwd: bool) -> String {
    let result = crate::scriptthread::call(move || {
        let n = RAINS.len();
        let k = (rain_index() + if fwd { 1 } else { n - 1 }) % n;
        apply_rain_on_script_thread(k, 1.0)?;
        Some(k)
    })
    .flatten();
    result.map_or_else(|| tr("could not change rain").into(), |k| format!("{}: {}", tr("Rain"), tr(RAINS[k].0)))
}

/// Left / Right on the Wind row.
pub fn step_wind(fwd: bool) -> String {
    let n = WINDS.len();
    let k = {
        let v = WIND.load(Ordering::Relaxed) % n;
        if fwd { (v + 1) % n } else { (v + n - 1) % n }
    };
    WIND.store(k, Ordering::Relaxed);
    let f = WINDS[k].1;
    let _ = crate::scriptthread::cmd(SET_WIND_SPEED, &[u64::from(f.to_bits())]);
    format!("{}: {}", tr("Wind"), tr(WINDS[k].0))
}

/// Left / Right on the Sea State row.
pub fn step_sea(fwd: bool) -> String {
    let n = SEAS.len();
    let k = {
        let v = SEA.load(Ordering::Relaxed);
        if fwd { (v + 1) % n } else { (v + n - 1) % n }
    };
    SEA.store(k, Ordering::Relaxed);
    let level = SEAS[k].1;
    let _ = crate::scriptthread::cmd(_SET_OVERRIDE_BEAUFORT_SCALE, &[level as u64 & 0xffff_ffff, 1]);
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

/// Settings restore: saved Atmosphere rows. Index 0 (Game) applies nothing;
/// the rest run through the same setters the menu rows use.
pub fn restore(flow: Option<usize>, season: Option<usize>, rain: Option<usize>, wind: Option<usize>, sea: Option<usize>) {
    if let Some(k) = flow.filter(|&k| k != 0) {
        let k = k % FLOWS.len();
        FLOW.store(k, Ordering::Relaxed);
        let ms = FLOWS[k].1;
        if ms > 0 {
            let _ = crate::scriptthread::cmd(_SET_MILLISECONDS_PER_GAME_MINUTE, &[ms as u64]);
        }
    }
    if let Some(k) = season.filter(|&k| k != 0) {
        let k = k % SEASONS.len();
        SEASON.store(k, Ordering::Relaxed);
        let hash = SEASONS[k].1;
        if hash != 0 {
            let _ = crate::scriptthread::cmd(_SET_WEATHER_SEASON, &[u64::from(hash)]);
        }
    }
    if let Some(k) = rain.filter(|&k| k != 0) {
        let k = k % RAINS.len();
        let _ = crate::scriptthread::call(move || apply_rain_on_script_thread(k, 1.0));
    }
    if let Some(k) = wind.filter(|&k| k != 0) {
        let k = k % WINDS.len();
        WIND.store(k, Ordering::Relaxed);
        let f = WINDS[k].1;
        let _ = crate::scriptthread::cmd(SET_WIND_SPEED, &[u64::from(f.to_bits())]);
    }
    if let Some(k) = sea.filter(|&k| k != 0) {
        let k = k % SEAS.len();
        SEA.store(k, Ordering::Relaxed);
        let level = SEAS[k].1;
        let _ = crate::scriptthread::cmd(_SET_OVERRIDE_BEAUFORT_SCALE, &[level as u64 & 0xffff_ffff, 1]);
    }
}

/// Before the hook goes away (or Reset Everything): hand time flow, sea state,
/// rain timecycle modifier, and wind speed back to the game.
pub fn shutdown() {
    if FLOW.swap(0, Ordering::Relaxed) != 0 {
        let _ = crate::scriptthread::cmd(_RESET_MILLISECONDS_PER_GAME_MINUTE, &[]);
    }
    if SEA.swap(0, Ordering::Relaxed) != 0 {
        let _ = crate::scriptthread::cmd(_SET_OVERRIDE_BEAUFORT_SCALE, &[(-1i32) as i64 as u64, 1]);
    }
    let had_rain = RAIN.swap(0, Ordering::Relaxed) != 0 || TC_HASH.load(Ordering::Relaxed) != 0;
    let had_wind = WIND.swap(0, Ordering::Relaxed) != 0;
    if had_rain || had_wind {
        let _ = crate::scriptthread::call(move || {
            if had_rain {
                tc_clear_on_script_thread();
                crate::scriptthread::native(SET_RAIN, &[u64::from((-1.0f32).to_bits())]);
            }
            if had_wind {
                crate::scriptthread::native(SET_WIND_SPEED, &[u64::from((-1.0f32).to_bits())]);
            }
        });
    }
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
        let before = RAIN.swap(1, Ordering::Relaxed);
        assert_eq!(RAINS[rain_index()].0, "No Rain");
        RAIN.store(0, Ordering::Relaxed);
        assert_eq!(RAINS[rain_index()].0, "Game");
        RAIN.store(before, Ordering::Relaxed);
    }

    #[test]
    fn tables_are_sane() {
        assert_eq!(FLOWS[0].0, "Game");
        assert!(FLOWS[1..].iter().all(|&(_, ms)| ms > 0));
        assert_eq!(SEASONS[1].1, 0x6A4F_DBC9);
        assert_eq!(SEASONS[3].1, 0x3EAC_282A);
        assert_eq!(RAINS[0], ("Game", None));
        assert_eq!(RAINS[1], ("No Rain", Some("w_mod_precip_0")));
        assert!(RAINS[1..].iter().all(|&(_, m)| m.is_some_and(|s| s.starts_with("w_mod_precip_"))));
        assert_eq!(WINDS[0], ("Game", -1.0));
        assert!(WINDS[1..].iter().all(|&(_, f)| f >= 0.0));
        assert!(SEAS.iter().all(|&(name, l)| !name.is_empty() && (-1..=12).contains(&l)));
    }
}
