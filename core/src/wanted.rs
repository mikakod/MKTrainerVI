
use crate::locate::Game;
use crate::mem::{ptr_ok, read};
use crate::scriptthread::cmd;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

const MAX_LEVEL: i32 = 6;
const MAX_LEVEL_GLOBAL: u64 = 0x0a02_06cc;
const CLEAR_PLAYER_WANTED_LEVEL: u64 = 0x6D73_8559_B1B4_6693;
const GET_PLAYER_WANTED_LEVEL: u64 = 0xF674_0262_543A_CD06;
const SET_WANTED_LEVEL_FOR_PED: u64 = 0x88C9_7E5E_37D8_2C5F;
const SET_MAX_WANTED_LEVEL: u64 = 0x11DC_91E6_D75B_42D3;
const _GET_WANTED_INCIDENT_FOR_PED: u64 = 0xC608_3B9E_AAA4_6238;
const _RESET_WANTED_ESCAPE_TIME: u64 = 0xE6A5_4FA3_7EBE_EFF1;
const DELETE_INCIDENT: u64 = 0x9551_F511_A302_F0F2;
const IS_INCIDENT_VALID: u64 = 0x2BED_DB95_C60D_4E45;
const _CLEAR_PED_LAW_RECORDS_FOR_FACTION: u64 = 0xA69A_47FF_7FAC_E4E7;
const _CLEAR_PED_CRIMES_FOR_FACTION: u64 = 0xD2E3_70F7_8B14_A944;
const _ABSOLVE_PED_FROM_WITNESSES: u64 = 0x18C6_0475_1D80_CE34;
const _ABSOLVE_PED_CRIMES: u64 = 0x86C2_F731_EA52_8E4D;
const _CLEAR_CRIME_RECORD_FOR_PED: u64 = 0xDE5E_897C_7604_1647;
const _CLEAR_PED_LAW_JURISDICTION: u64 = 0x0E31_A388_B191_3533;
const CANCEL_ALL_POLICE_REPORTS: u64 = 0x898F_4E90_4B06_F050;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const RESET_WANTED_LEVEL_DIFFICULTY: u64 = 0x7174_F351_F9D2_EB0E;

pub static NEVER: AtomicBool = AtomicBool::new(false);
/// Keep stomping heat until this Instant (as millis since start). Dispatch and
/// witnesses often re-raise the stars for a beat after a one-shot clear.
static CLEAR_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
/// Sticky mode: 0 = full Clear Wanted; 1 = Frame-safe (no cancel-all reports).
static CLEAR_FRAME_SAFE: AtomicBool = AtomicBool::new(false);
/// Incident id to protect while Frame-safe sticky clear runs (as u32; -1 → none).
static CLEAR_PROTECT_ID: AtomicU64 = AtomicU64::new(0xffff_ffff);
static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn hold_clear_full(for_ms: u64) {
    CLEAR_FRAME_SAFE.store(false, Ordering::Relaxed);
    CLEAR_PROTECT_ID.store(u64::from(u32::MAX), Ordering::Relaxed);
    CLEAR_UNTIL_MS.store(now_ms().saturating_add(for_ms), Ordering::Relaxed);
}

fn hold_clear_frame(for_ms: u64, protect: i32) {
    CLEAR_FRAME_SAFE.store(true, Ordering::Relaxed);
    CLEAR_PROTECT_ID.store(u64::from(protect as u32), Ordering::Relaxed);
    CLEAR_UNTIL_MS.store(now_ms().saturating_add(for_ms), Ordering::Relaxed);
}

fn sticky_how() -> Scrub {
    if !CLEAR_FRAME_SAFE.load(Ordering::Relaxed) {
        return Scrub::FULL;
    }
    let id = CLEAR_PROTECT_ID.load(Ordering::Relaxed) as u32 as i32;
    Scrub::FRAME.protect(id)
}

pub fn clear(g: &Game, ped: u64) -> bool {
    if !crate::spawn::is_live_ped(g, ped) {
        return false;
    }
    let g2 = *g;
    if crate::scriptthread::call(move || {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, ped);
        if h[0] == 0 {
            return None;
        }
        crate::scriptthread::native(CLEAR_PLAYER_WANTED_LEVEL, &h)
    })
    .flatten()
    .is_some()
    {
        return true;
    }
    let g2 = *g;
    crate::gamethread::call(move || unsafe {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return false;
        }
        let f: unsafe extern "system" fn(u64) = std::mem::transmute(g2.base + 0x03eb_8530);
        f(ped);
        true
    })
    .unwrap_or(false)
}

pub fn level(g: &Game, ped: u64) -> Option<i32> {
    if !crate::spawn::is_live_ped(g, ped) {
        return None;
    }
    let g2 = *g;
    if let Some(r) = crate::scriptthread::call(move || {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, ped);
        if h[0] == 0 {
            return None;
        }
        crate::scriptthread::native(GET_PLAYER_WANTED_LEVEL, &h)
    })
    .flatten()
    {
        return Some(r[0] as i32);
    }
    let (base, id) = (g.base, read::<u32>(ped + 0x9c)?);
    let comp = crate::gamethread::call(move || unsafe {
        let f: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(base + 0x00d0_1e10);
        f(id)
    })?;
    ptr_ok(comp).then(|| read::<i32>(comp + 0x5f2c)).flatten()
}

pub fn set_level(g: &Game, ped: u64, n: i32) -> bool {
    if !crate::spawn::is_live_ped(g, ped) {
        return false;
    }
    let n = n.clamp(0, MAX_LEVEL);
    let g2 = *g;
    if crate::scriptthread::call(move || {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, ped);
        if h[0] == 0 {
            return None;
        }
        crate::scriptthread::native(SET_WANTED_LEVEL_FOR_PED, &[h[0], h[1], n as u64])
    })
    .flatten()
    .is_some()
    {
        return true;
    }
    let g2 = *g;
    crate::gamethread::call(move || unsafe {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return false;
        }
        let f: unsafe extern "system" fn(u64, i32, u8, u8, u8) = std::mem::transmute(g2.base + 0x0236_7480);
        f(ped, n, 1, 1, 1);
        true
    })
    .unwrap_or(false)
}

pub fn max_out(g: &Game, ped: u64) -> String {
    if NEVER.load(Ordering::Relaxed) {
        return "never wanted is on".into();
    }
    let max = read::<i32>(g.base + MAX_LEVEL_GLOBAL).filter(|m| (1..=MAX_LEVEL).contains(m)).unwrap_or(MAX_LEVEL);
    if !set_level(g, ped, max) {
        return "could not set the wanted level".into();
    }
    crate::nap(std::time::Duration::from_millis(500));
    match level(g, ped).unwrap_or(0) {
        0 => "wanted level stays 0 (police ignore me is on)".into(),
        n => format!("wanted level {n} of {max}"),
    }
}

fn set_max(g: &Game, max: i32) {
    if cmd(SET_MAX_WANTED_LEVEL, &[max as u64]).is_some() {
        return;
    }
    let base = g.base;
    crate::gamethread::call(move || unsafe {
        let f: unsafe extern "system" fn(i32) = std::mem::transmute(base + 0x0582_f080);
        f(max);
    });
}

pub fn set_never(g: &Game, ped: u64, on: bool) {
    NEVER.store(on, Ordering::Relaxed);
    set_max(g, if on { 0 } else { MAX_LEVEL });
    if on {
        clear(g, ped);
    }
}

pub fn tick(g: &Game) {
    if NEVER.load(Ordering::Relaxed) && read::<i32>(g.base + MAX_LEVEL_GLOBAL).is_some_and(|m| m != 0) {
        set_max(g, 0);
    }
    // Re-clear for a couple of seconds after Clear Wanted / Frame. Without
    // this the stars drop, then witnesses / the old incident put them back.
    // Only stomp when heat actually returns — slamming every tick fights the
    // engine and made the chase flicker on/off.
    if now_ms() < CLEAR_UNTIL_MS.load(Ordering::Relaxed) {
        let how = sticky_how();
        let _ = crate::scriptthread::call(move || {
            use crate::scriptthread::{PLAYER_PED_ID, native};
            let Some(r) = native(PLAYER_PED_ID, &[]) else { return };
            let p = [r[0], r[1]];
            let stars = native(GET_PLAYER_WANTED_LEVEL, &p).map(|r| r[0] as i32).unwrap_or(0);
            if stars > 0 || heat_left(p) {
                scrub_player_heat(p, native, how);
            }
        });
    }
}

const LAW: u64 = 0x11CA_4541;
fn records(p: [u64; 2]) -> (u64, u64) {
    use crate::scriptthread::native;
    let cat = |c: u64| native(0x15FA_506F_F1BA_23FF, &[p[0], p[1], c, 0, 0, 1]).map_or(0, |r| r[0] & 0xff);
    let standing = native(0x1DF6_3224_85C7_15F2, &[p[0], p[1], LAW, p[0], p[1], 1]).map_or(0, |r| r[0] & 0xffff_ffff);
    (cat(0) | cat(4), standing)
}

pub(crate) fn heat_left(p: [u64; 2]) -> bool {
    records(p) != (0, 0)
}

/// How hard to scrub. Full clear kills the player's incident and the global
/// police-report queue. Frame must not: a shared incident id or
/// CANCEL_ALL_POLICE_REPORTS would wipe the ped we just reported.
#[derive(Clone, Copy)]
pub(crate) struct Scrub {
    pub delete_incidents: bool,
    pub cancel_reports: bool,
    /// Incident ids owned by someone else (the framed ped). Never delete these.
    pub protect: i32,
}

impl Scrub {
    pub const FULL: Self = Self { delete_incidents: true, cancel_reports: true, protect: -1 };
    pub const FRAME: Self = Self { delete_incidents: true, cancel_reports: false, protect: -1 };

    pub fn protect(mut self, id: i32) -> Self {
        self.protect = id;
        self
    }
}

/// Drop the player's stars / witnesses / law standing. Options control whether
/// we delete the live incident and flush the global report queue.
pub(crate) fn scrub_player_heat(p: [u64; 2], native: impl Fn(u64, &[u64]) -> Option<[u64; 4]>, how: Scrub) {
    // End the player's own incident first: reset escape + delete. Skip any
    // id the framed ped still holds (shared under heat).
    if how.delete_incidents {
        for &faction in &[0u64, LAW] {
            let Some(id) = native(_GET_WANTED_INCIDENT_FOR_PED, &[p[0], p[1], faction, 0]).map(|r| r[0] as i32) else {
                continue;
            };
            if id == -1 || id == how.protect {
                // Protected ids are shared with a framed ped. Do not call
                // `_RESET_WANTED_ESCAPE_TIME` (Instant Escape) or delete —
                // that stands the whole chase down so cops stop arresting
                // the civilian. Player heat is scrubbed below instead.
                continue;
            }
            let _ = native(_RESET_WANTED_ESCAPE_TIME, &[u64::from(id as u32), 1]);
            if native(IS_INCIDENT_VALID, &[u64::from(id as u32), 0]).is_some_and(|r| r[0] & 0xff != 0) {
                let _ = native(DELETE_INCIDENT, &[u64::from(id as u32)]);
            }
        }
    }
    let _ = native(CLEAR_PLAYER_WANTED_LEVEL, &p);
    let _ = native(SET_WANTED_LEVEL_FOR_PED, &[p[0], p[1], 0]);
    let _ = native(_CLEAR_PED_LAW_RECORDS_FOR_FACTION, &[p[0], p[1], LAW, 0, 1]);
    let _ = native(_CLEAR_PED_CRIMES_FOR_FACTION, &[p[0], p[1], LAW, 0, 0]);
    if let Some(f) = native(0x9AB9_EA8A_6F08_65EC, &[0, 0]).map(|r| r[0] & 0xffff_ffff).filter(|&f| f != 0 && f != LAW) {
        let _ = native(_CLEAR_PED_CRIMES_FOR_FACTION, &[p[0], p[1], f, 0, 0]);
    }
    let veh = native(GET_VEHICLE_PED_IS_USING, &[p[0], p[1], 0]).map(|r| [r[0], r[1]]).filter(|v| v[0] != 0);
    for e in std::iter::once(p).chain(veh) {
        for c in 0..5u64 {
            let _ = native(_ABSOLVE_PED_CRIMES, &[e[0], e[1], c, 0, 0]);
        }
    }
    if let Some(v) = veh {
        let _ = native(_CLEAR_PED_CRIMES_FOR_FACTION, &[v[0], v[1], LAW, 0, 0]);
        let _ = native(CLEAR_PLAYER_WANTED_LEVEL, &v);
    }
    let _ = native(_CLEAR_CRIME_RECORD_FOR_PED, &[p[0], p[1], 1]);
    let _ = native(_CLEAR_CRIME_RECORD_FOR_PED, &[p[0], p[1], 0]);
    let _ = native(_CLEAR_PED_LAW_JURISDICTION, &[p[0], p[1], LAW]);
    let _ = native(0x765E_EACC_6CBC_DD50, &[p[0], p[1], LAW, p[0], p[1]]);
    let _ = native(_ABSOLVE_PED_FROM_WITNESSES, &[p[0], p[1], 0, 0]);
    let _ = native(0x26C0_FED0_9E46_7C98, &p);
    let _ = native(RESET_WANTED_LEVEL_DIFFICULTY, &p);
    let _ = native(0xF503_5A70_634E_D585, &[]);
    if how.cancel_reports {
        let _ = native(CANCEL_ALL_POLICE_REPORTS, &[]);
    }
}

pub fn clear_all() -> String {
    use crate::scriptthread::{PLAYER_PED_ID, native};
    hold_clear_full(3_500);
    crate::scriptthread::call(|| {
        let Some(r) = native(PLAYER_PED_ID, &[]) else { return "no player".to_string() };
        let p = [r[0], r[1]];
        let before = records(p);
        scrub_player_heat(p, native, Scrub::FULL);
        // Same-tick re-reports (witness + dispatch) often fire once more.
        scrub_player_heat(p, native, Scrub::FULL);
        let after = records(p);
        let stars = native(GET_PLAYER_WANTED_LEVEL, &p).map(|r| r[0] as i32).unwrap_or(-1);
        crate::log!(
            "wanted: clear records {:x}->{:x} standing {:x}->{:x} stars={stars}",
            before.0, after.0, before.1, after.1
        );
        format!("wanted and heat cleared (records {:x} -> {:x}, law standing {:x} -> {:x})", before.0, after.0, before.1, after.1)
    })
    .unwrap_or_else(|| "script thread not ready".into())
}

/// Clear the player after a successful Frame without wiping the ped's report.
pub(crate) fn clear_player_after_frame(protect_incident: i32) {
    hold_clear_frame(2_500, protect_incident);
    let _ = crate::scriptthread::call(move || {
        use crate::scriptthread::{PLAYER_PED_ID, native};
        let Some(r) = native(PLAYER_PED_ID, &[]) else { return };
        scrub_player_heat([r[0], r[1]], native, Scrub::FRAME.protect(protect_incident));
    });
}

const CRIME_TIERS: [u32; 7] = [0, 0xDCE6_E966, 0xB846_A9F9, 0x7989_9614, 0x622E_EB4E, 0x5D81_EFFB, 0x9326_A70C];
pub static CRIME_LOCK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) fn crime_tier(p: [u64; 2]) -> usize {
    let h = crate::scriptthread::native(0x1DF6_3224_85C7_15F2, &[p[0], p[1], LAW, p[0], p[1], 1]).map_or(0, |r| r[0] as u32);
    CRIME_TIERS.iter().position(|&t| t == h).unwrap_or(0)
}

pub(crate) fn set_crime_tier(p: [u64; 2], n: usize) {
    use crate::scriptthread::native;
    native(0xD2E3_70F7_8B14_A944, &[p[0], p[1], LAW, 0, 0]);
    if n > 0 {
        native(0xBB22_0F65_18A9_D70E, &[p[0], p[1], LAW, p[0], p[1], u64::from(CRIME_TIERS[n % 7]), 1, 1, u64::from((-1.0f32).to_bits()), 0]);
    }
}

/// These hashes describe suspect tiers, not the offense in a script crime
/// report. Use the selected tier's wanted-score threshold, defaulting to one.
pub(crate) fn frame_tier() -> usize {
    CRIME_LOCK.load(Ordering::Relaxed).clamp(1, CRIME_TIERS.len() - 1)
}

pub fn next_crime_tier() -> String {
    step_crime_tier(1)
}

pub fn prev_crime_tier() -> String {
    step_crime_tier(CRIME_TIERS.len() - 1)
}

fn step_crime_tier(d: usize) -> String {
    use crate::scriptthread::{PLAYER_PED_ID, native};
    crate::scriptthread::call(move || {
        let Some(r) = native(PLAYER_PED_ID, &[]) else { return "no player".to_string() };
        let p = [r[0], r[1]];
        let n = (crime_tier(p) + d) % CRIME_TIERS.len();
        set_crime_tier(p, n);
        CRIME_LOCK.store(n, Ordering::Relaxed);
        format!("suspect stars {} (read back {})", n, crime_tier(p))
    })
    .unwrap_or_else(|| "script thread not ready".into())
}
