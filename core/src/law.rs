
// The law beyond the wanted stars: the escape timer, the response difficulty,
// random cop spawning, and what the law currently knows about you.
//
// Natives and semantics from the openrage merged table for build 1.0.2.1
// (research/FEATURES.md §1; Frame wire in research/GUIDE.md). The wanted incident id comes from the
// same command wanted.rs already uses; the difficulty float is clamped to
// 0..=1 by the engine (mission scripts pass 0.55/0.8/0.85); the readouts are
// cheap queries run on the script thread about once a second while the menu
// is open.

use crate::lang::tr;
use crate::locate::Game;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const _GET_WANTED_INCIDENT_FOR_PED: u64 = 0xC608_3B9E_AAA4_6238;
const _RESET_WANTED_ESCAPE_TIME: u64 = 0xE6A5_4FA3_7EBE_EFF1;
const _SET_WANTED_LEVEL_DIFFICULTY_FOR_PED: u64 = 0x6A7E_CA88_BD12_56CE;
const RESET_WANTED_LEVEL_DIFFICULTY: u64 = 0x7174_F351_F9D2_EB0E;
const SET_CREATE_RANDOM_COPS: u64 = 0xFDB2_AC92_EFD1_974D;
const GET_WANTED_SCORE: u64 = 0xB7E0_9B74_22A0_29FE;
const _GET_NUM_LAW_PURSUERS: u64 = 0x6CD3_654A_4EA3_2D06;
const _ARE_ANY_LAW_PEDS_AWARE_OF_PED: u64 = 0xCCDE_4ED7_62A3_65A5;
const _HAS_LAW_LOST_TRACK_OF_PED: u64 = 0x67F5_50CE_A206_9617;
const _GET_TIME_SINCE_LAST_SEEN_BY_LAW: u64 = 0xE206_F7AA_8E82_5DD7;
const REPORT_CRIME: u64 = 0xF787_5670_09FC_7988;
const GET_LAST_CRIME_REPORT: u64 = 0x69AA_4118_9543_AF68;
const GET_WANTED_LEVEL_THRESHOLD: u64 = 0x7082_70F8_E4E5_C4CA;
const IS_INCIDENT_VALID: u64 = 0x2BED_DB95_C60D_4E45;
const LAW_FACTION: u64 = 0x11CA_4541;
const CRIME_ASSAULT: u32 = 0x0BAD_C882;
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const IS_PED_HUMAN: u64 = 0x566D_8862_467F_F9E2;
const IS_PED_DEAD_OR_DYING: u64 = 0x7736_AFC7_CCE8_2124;
const IS_PED_A_PLAYER: u64 = 0x7393_4974_EDAC_B3CB;
const IS_PED_A_COP: u64 = 0xCC53_2654_BF7A_E433;
const IS_ENTITY_A_MISSION_ENTITY: u64 = 0xB24B_442E_EC7E_6F09;
const GET_PERSCHAR_INDEX_FROM_PED_INDEX: u64 = 0xC2AF_EF69_CD5E_1C47;
const GET_PERSCHAR_INFO_HASH: u64 = 0xE14D_40F7_F7B2_B95D;

/// Response difficulty steps. "Game" hands the value back (the reset the
/// game's own scripts call); the engine keeps the float in 0..=1.
pub const DIFFS: [(&str, f32); 4] = [("Game", -1.0), ("Relaxed", 0.25), ("Normal", 0.55), ("Brutal", 1.0)];
pub static DIFFICULTY: AtomicUsize = AtomicUsize::new(0);
pub static COPS: AtomicBool = AtomicBool::new(true);

#[derive(Default)]
struct Heat {
    incident: bool,
    score: i32,
    pursuers: i32,
    aware: bool,
    lost: bool,
    seen: Option<f32>,
}
static HEAT: Mutex<Heat> = Mutex::new(Heat { incident: false, score: 0, pursuers: 0, aware: false, lost: false, seen: None });

fn player() -> Option<[u64; 2]> {
    crate::scriptthread::call(|| {
        crate::scriptthread::native(crate::scriptthread::PLAYER_PED_ID, &[]).filter(|r| r[0] != 0).map(|r| [r[0], r[1]])
    })
    .flatten()
}

/// Force the active chase to stand down (same native Clear uses on a live
/// incident). This is not Clear Wanted: stars/records can stay, and if law
/// can still see you they often re-engage right away. Check both the default
/// jurisdiction and the LAW faction — heat may live on either.
pub fn escape() -> String {
    crate::scriptthread::call(|| {
        use crate::scriptthread::native;
        let Some(p) = player() else { return "no player".into() };
        let mut ids = Vec::new();
        for &faction in &[0u64, LAW_FACTION] {
            let Some(inc) = native(_GET_WANTED_INCIDENT_FOR_PED, &[p[0], p[1], faction, 0]).map(|r| r[0] as i32) else {
                continue;
            };
            if inc != -1 && !ids.contains(&inc) {
                ids.push(inc);
            }
        }
        if ids.is_empty() {
            return tr("the law is not after you").into();
        }
        let mut ok = 0usize;
        for &inc in &ids {
            if native(_RESET_WANTED_ESCAPE_TIME, &[u64::from(inc as u32), 1]).is_some() {
                ok += 1;
            }
        }
        if ok == 0 {
            return tr("could not reach the escape timer").into();
        }
        let aware = native(_ARE_ANY_LAW_PEDS_AWARE_OF_PED, &[p[0], p[1]]).is_some_and(|r| r[0] & 0xff != 0);
        if aware {
            tr("escape timer reset; leave their sight or they keep after you").into()
        } else {
            tr("escape timer reset; the law stands down").into()
        }
    })
    .unwrap_or_else(|| "script thread not ready".into())
}

fn apply_difficulty(k: usize) {
    let (_, f) = DIFFS[k % DIFFS.len()];
    let _ = crate::scriptthread::call(move || {
        use crate::scriptthread::native;
        let Some(p) = player() else { return };
        if f < 0.0 {
            native(RESET_WANTED_LEVEL_DIFFICULTY, &p);
        } else {
            native(_SET_WANTED_LEVEL_DIFFICULTY_FOR_PED, &[p[0], p[1], u64::from(f.to_bits())]);
        }
    });
}

/// Left / Right on the Wanted Difficulty row. Every step applies at once,
/// including the step back to the game's own value.
pub fn step_difficulty(fwd: bool) -> String {
    let n = DIFFS.len();
    let v = DIFFICULTY.load(Ordering::Relaxed);
    let k = if fwd { (v + 1) % n } else { (v + n - 1) % n };
    DIFFICULTY.store(k, Ordering::Relaxed);
    apply_difficulty(k);
    format!("{}: {}", tr("Wanted Difficulty"), tr(DIFFS[k].0))
}

/// Settings restore. Index 0 leaves the game's own difficulty alone (a
/// mission may have tuned it); any other index is applied.
pub fn restore_difficulty(k: usize) {
    let k = k % DIFFS.len();
    DIFFICULTY.store(k, Ordering::Relaxed);
    if k != 0 {
        apply_difficulty(k);
    }
}

/// Back to the game's own difficulty, applied now (Reset Everything, unload).
pub fn reset_difficulty() {
    DIFFICULTY.store(0, Ordering::Relaxed);
    apply_difficulty(0);
}

pub fn set_cops(on: bool) {
    COPS.store(on, Ordering::Relaxed);
    let _ = crate::scriptthread::cmd(SET_CREATE_RANDOM_COPS, &[u64::from(on)]);
}

pub fn toggle_cops() -> String {
    let on = !COPS.load(Ordering::Relaxed);
    set_cops(on);
    format!("{} {}", tr("Random Cops"), if on { tr("on") } else { tr("off") })
}

type Ped = [u64; 2];
type Native = fn(u64, &[u64]) -> Option<[u64; 4]>;

// Xbox 1.0.2.1: despite the merged table's "int wantedLvlThresh", the
// handler at 0x3e8f370 passes a POINTER to 0x3e99bc0. That routine passes
// arg+8 to 0x5bb2d70 (the wire decoder), which submits to the offender's law
// component via 0x1dd72b0.
//
// The decoder's coordinate copy is `vmovaps xmm0, [wire+0x10]` (0x5bb2ed8):
// an ALIGNED 16-byte load. Since the decoder derives wire = arg+8, the pointer
// handed to the native must be 8 (mod 16), never a 16-aligned base. That
// misalignment was the 0xc0000005 crash in an early playtest log (fault at
// larp-image+0x5bb2ed8). So the wire starts at base+0x10 and we pass base+8.
#[repr(C, align(16))]
struct CrimeReport {
    _lead: u64,       // base+0x00
    _skip: u64,       // base+0x08: the 8 bytes the decoder skips
    wire: [u8; 0xa0], // base+0x10: 16-byte aligned script wire
}

impl CrimeReport {
    fn empty() -> Self {
        Self { _lead: 0, _skip: 0, wire: [0; 0xa0] }
    }

    /// Pointer handed to REPORT_CRIME / GET_LAST_CRIME_REPORT. Both add 8 and
    /// land on `wire`, so this is deliberately 8 (mod 16).
    fn arg(&self) -> u64 {
        std::ptr::addr_of!(*self) as u64 + 8
    }

    fn assault(h: Ped, points: u16) -> Self {
        let mut r = Self::empty();
        // wire+0x20: crime id (decoder 0x5bb2d79 -> report+0xc0; the readback
        // writes it back at out+0x20, 0x3014493).
        r.wire[0x20..0x24].copy_from_slice(&CRIME_ASSAULT.to_le_bytes());
        // wire+0x24 / +0x2c: offender entity, two handle cells. 0x5bb3290
        // resolves this pair and its result becomes report+0x100.
        r.wire[0x24..0x2c].copy_from_slice(&h[0].to_le_bytes());
        r.wire[0x2c..0x34].copy_from_slice(&h[1].to_le_bytes());
        // wire+0x74: faction; the decoder stores the low word at report+0x158.
        r.wire[0x74..0x78].copy_from_slice(&(LAW_FACTION as u32).to_le_bytes());
        // wire+0x7c: severity. The 1.0.2.1 decoder never reads it; kept so a
        // future re-read of the submit path still has the value.
        r.wire[0x7c..0x7e].copy_from_slice(&points.to_le_bytes());
        // Report flags read by 0x5bb2f42..: 0x88 clear adds 0x20000, 0x92 sets
        // bit 0x40, 0x95 sets bit 0x8 (the game's raise-to-tier 0x48 family).
        r.wire[0x88] = 1;
        r.wire[0x92] = 1;
        r.wire[0x95] = 1;
        r
    }

    fn is_assault_by(&self, h: Ped) -> bool {
        self.wire[0x20..0x24] == CRIME_ASSAULT.to_le_bytes()
            && self.wire[0x24..0x2c] == h[0].to_le_bytes()
            && self.wire[0x2c..0x34] == h[1].to_le_bytes()
    }
}

fn incident(n: Native, h: Ped) -> Option<i32> {
    Some(n(_GET_WANTED_INCIDENT_FOR_PED, &[h[0], h[1], LAW_FACTION, 0])?[0] as i32)
}

fn civilian(n: Native, h: Ped, me: Ped, guards: &[Ped]) -> Option<bool> {
    let yes = |id, args: &[u64]| Some(n(id, args)?[0] & 0xff != 0);
    if h[0] == 0 || h == me || guards.contains(&h) || !yes(DOES_ENTITY_EXIST, &h)? || !yes(IS_PED_HUMAN, &h)?
        || yes(IS_PED_DEAD_OR_DYING, &[h[0], h[1], 1])? || yes(IS_PED_A_PLAYER, &h)? || yes(IS_PED_A_COP, &h)?
        || yes(IS_ENTITY_A_MISSION_ENTITY, &h)?
    {
        return Some(false);
    }
    // Same named/persistent character check as world::chaos_tick; doesn't
    // depend on the optional model-name catalog to protect story characters.
    let pc = n(GET_PERSCHAR_INDEX_FROM_PED_INDEX, &h)?;
    Some(pc[0] == 0 || n(GET_PERSCHAR_INFO_HASH, &pc[..2])?[0] as u32 == 0)
}

#[derive(Clone, Copy)]
struct Frame {
    target: Ped,
    player: Ped,
    /// Player's incident before REPORT_CRIME. Used only for logging; under
    /// heat the ped may share this id or get a new one.
    player_incident: i32,
}

impl Frame {
    /// Ok = (confirmed, ped_incident_id). Ped must have a live incident and
    /// an assault report in their name. Player incident may move or match —
    /// under heat the game often reuses / shares the active incident.
    fn confirmed(self, n: Native) -> Option<(bool, i32)> {
        let p = n(crate::scriptthread::PLAYER_PED_ID, &[])?;
        if p[..2] != self.player || n(DOES_ENTITY_EXIST, &self.target)?[0] & 0xff == 0 {
            return None;
        }
        let id = incident(n, self.target)?;
        if id == -1 || n(IS_INCIDENT_VALID, &[u64::from(id as u32), 0])?[0] & 0xff == 0 {
            return Some((false, -1));
        }
        // 0x3eb2f10 with false copies the target's latest accepted report
        // (+0x1460), not its faction standing. It adds 8 to the out pointer
        // before writing, so pass the same 8-mod-16 pointer as REPORT_CRIME.
        // Check offense AND both handle cells. A valid incident alone could
        // have been opened by the game.
        let last = CrimeReport::empty();
        n(GET_LAST_CRIME_REPORT, &[self.target[0], self.target[1], last.arg(), 0])?;
        Some((last.is_assault_by(self.target), id))
    }
}

/// Submit exactly once, then allow time for the script to process the
/// incident. Only read-only verification is repeated, outside the game tick.
pub fn frame_nearest(g: &Game) -> String {
    use crate::scriptthread::{call, native};
    use std::time::{Duration, Instant};
    let g = *g;
    let expires = Instant::now() + Duration::from_secs(5);
    let start = call(move || -> Option<Result<Frame, ()>> {
        let me = player()?;
        let ent = crate::game::player_ped(&g).ok()?;
        let at = crate::game::world_position(ent)?;
        let guards = crate::people::guards();
        let mut near: Vec<_> = crate::people::peds_near(&g, ent, at, 10.0).into_iter().filter_map(|e| {
            let q = crate::game::world_position(e)?;
            let d = (q[0] - at[0]).hypot(q[1] - at[1]).hypot(q[2] - at[2]);
            (d < 10.0).then_some((d, e))
        }).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, e) in near {
            if !crate::spawn::is_live_ped(&g, e) { continue }
            let h = crate::scriptthread::handle_of(g.base, e);
            if !civilian(native, h, me, &guards).unwrap_or(false) || incident(native, h) != Some(-1) {
                continue;
            }
            let Some(player_incident) = incident(native, me) else { continue };
            // Same score delta as 0x2367695 (the game's raise-to-tier path).
            // -1 from GET_WANTED_SCORE means no law component yet; REPORT_CRIME
            // itself initializes that component for a new non-player offender.
            let Some(threshold) = native(GET_WANTED_LEVEL_THRESHOLD, &[crate::wanted::frame_tier() as u64]).map(|r| r[0] as i32) else {
                continue;
            };
            let score = native(GET_WANTED_SCORE, &h).map(|r| r[0] as i32).unwrap_or(-1);
            let Some(points) = u16::try_from(threshold.max(100).saturating_sub(score.max(0))).ok().filter(|&v| v != 0) else {
                continue;
            };
            let report = CrimeReport::assault(h, points);
            if Instant::now() >= expires || crate::stopping() {
                return None;
            }
            // REPORT_CRIME's decoder skips the first 8 bytes of the pointer it
            // is given (0x3e99bc0: lea rsi, [rcx+8]); arg() keeps that landing
            // spot 16-byte aligned for the decoder's vmovaps coordinate copy.
            native(REPORT_CRIME, &[report.arg()])?;
            crate::log!(
                "law: REPORT_CRIME on ped; player_incident={player_incident} points={points}"
            );
            return Some(Ok(Frame { target: h, player: me, player_incident }));
        }
        Some(Err(()))
    }).flatten();
    let frame = match start {
        Some(Ok(frame)) => frame,
        Some(Err(())) => return tr("no eligible civilian within 10 m").into(),
        None => return tr("could not report the closest person").into(),
    };
    for attempt in 0..=16 {
        if attempt != 0 && !crate::nap(Duration::from_millis(100)) { break }
        match call(move || frame.confirmed(native)).flatten() {
            Some((true, ped_incident)) => {
                // Pull dispatch off the player without wiping the ped's new
                // report. clear_all used to CANCEL_ALL_POLICE_REPORTS and
                // DELETE the (sometimes shared) incident — that bounced heat
                // and undid the frame.
                crate::log!(
                    "law: framed ped incident={ped_incident} (player had {}); scrubbing player only",
                    frame.player_incident
                );
                crate::wanted::clear_player_after_frame(ped_incident);
                return tr("framed: the closest person is reported for a crime").into();
            }
            Some((false, _)) => {}
            None => break,
        }
    }
    tr("no new wanted incident confirmed for the closest person").into()
}

/// Reads what the law knows about the player. Cheap; called about once a
/// second while the menu is open.
pub fn refresh() {
    let Some(h) = crate::scriptthread::call(|| {
        use crate::scriptthread::native;
        let Some(p) = player() else { return None };
        let incident = native(_GET_WANTED_INCIDENT_FOR_PED, &[p[0], p[1], 0, 0]).map_or(-1, |r| r[0] as i32);
        let score = native(GET_WANTED_SCORE, &[p[0], p[1]]).map_or(0, |r| r[0] as i32);
        let pursuers = native(_GET_NUM_LAW_PURSUERS, &[p[0], p[1]]).map_or(0, |r| r[0] as i32);
        let aware = native(_ARE_ANY_LAW_PEDS_AWARE_OF_PED, &[p[0], p[1]]).is_some_and(|r| r[0] & 0xff != 0);
        let lost = native(_HAS_LAW_LOST_TRACK_OF_PED, &[p[0], p[1]]).is_some_and(|r| r[0] & 0xff != 0);
        let seen = f32::from_bits(native(_GET_TIME_SINCE_LAST_SEEN_BY_LAW, &[p[0], p[1], 0, 0]).map_or(0, |r| r[0] as u32));
        Some(Heat {
            incident: incident != -1,
            score,
            pursuers,
            aware,
            lost,
            seen: (0.0..=86_400.0).contains(&seen).then_some(seen),
        })
    })
    .flatten()
    else { return };
    *HEAT.lock().unwrap_or_else(|e| e.into_inner()) = h;
}

fn status(h: &Heat) -> &'static str {
    if h.aware { tr("seen") } else if h.lost { tr("lost") } else { tr("hiding") }
}

fn clean(h: &Heat) -> bool {
    !h.incident && h.score == 0 && h.pursuers == 0
}

/// Row label: score, pursuers, and whether the law has eyes on you.
pub fn heat_label() -> String {
    let h = HEAT.lock().unwrap_or_else(|e| e.into_inner());
    if clean(&h) {
        return tr("clean").into();
    }
    format!("{} {} · {} {} · {}", tr("score"), h.score, tr("pursuers"), h.pursuers.max(0), status(&h))
}

#[cfg(test)]
pub(crate) fn set_preview_heat(score: i32, pursuers: i32, aware: bool) {
    *HEAT.lock().unwrap_or_else(|e| e.into_inner()) = Heat {
        incident: score > 0 || pursuers > 0,
        score,
        pursuers,
        aware,
        lost: false,
        seen: None,
    };
}

/// Enter on the Heat row: everything the readouts know, read again first.
pub fn report() -> String {
    refresh();
    let h = HEAT.lock().unwrap_or_else(|e| e.into_inner());
    if clean(&h) {
        return tr("clean").into();
    }
    let mut s = format!("{} {}, {} {}, {}", tr("score"), h.score, tr("pursuers"), h.pursuers.max(0), status(&h));
    if let Some(t) = h.seen.filter(|_| !h.aware) {
        s = format!("{s} ({} {} s)", tr("seen"), t as u32);
    }
    s
}

/// Before the hook goes away: the game's own difficulty back, random cops back.
pub fn shutdown() {
    if DIFFICULTY.load(Ordering::Relaxed) != 0 {
        reset_difficulty();
    }
    if !COPS.load(Ordering::Relaxed) {
        set_cops(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difficulty_steps_wrap_both_ways() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let n = DIFFS.len();
        let v = DIFFICULTY.load(Ordering::Relaxed);
        let fwd = |v: usize| (v + 1) % n;
        let back = |v: usize| (v + n - 1) % n;
        assert_eq!((fwd(0), fwd(n - 1), back(0), back(1)), (1, 0, n - 1, 0));
        assert!(DIFFS.iter().all(|(name, f)| !name.is_empty() && (*f < 0.0 || (0.0..=1.0).contains(f))));
        assert_eq!(DIFFS[0].0, "Game");
        DIFFICULTY.store(v, Ordering::Relaxed);
    }

    #[test]
    fn heat_reads_clean_until_refreshed() {
        assert_eq!(heat_label(), "clean");
        assert_eq!(report(), "clean");
    }

    #[test]
    fn crime_report_keeps_decoder_prefix() {
        // REPORT_CRIME skips 8 bytes before the wire, and the wire must land
        // 16-byte aligned (the decoder's vmovaps coordinate copy).
        assert_eq!(std::mem::offset_of!(CrimeReport, wire), 0x10);
        let h = [0x1111_2222_3333_4444, 0x5555_6666_7777_8888];
        let r = CrimeReport::assault(h, 100);
        assert_eq!((r.arg() + 8) % 16, 0);
        assert!(r.is_assault_by(h));
        assert!(!r.is_assault_by([h[0] ^ 1, h[1]]));
        assert!(!r.is_assault_by([h[0], h[1] ^ 1]));
    }
}
