//! Criminal profiles use two independent game values. A score of -100 is
//! still Psycho. Only condition 3 means Irredeemable.
use crate::character::LEADS;
use crate::lang::tr;
use crate::scriptthread::{PLAYER_PED_ID, has_native, native};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const SCORE: u64 = 0xDBC5_FD94_E329_B1B7;
const SET_SCORE: u64 = 0x4FA3_A918_D3A6_2600;
const LEVEL: u64 = 0x6FD0_83FF_CF8D_1155;
const CONDITION: u64 = 0x8E7E_5529_D775_CC9F;
const SET_CONDITION: u64 = 0xB99B_A0E3_611E_FFBB;
const LEVELS: [i32; 4] = [2, 4, 5, 7];
pub const TIERS: [&str; 4] = ["Psycho", "Violent", "Hardened", "Professional"];
pub const PRESETS: [i32; 4] = [-86, -56, -26, 4];
pub const NAMES: [&str; 2] = ["Jason", "Lucia"];

// Kerosene research/temperament/NOTES.md. Check against the game's
// own level on every read so changed thresholds cannot silently mislead.
pub fn tier(score: f32) -> usize {
    [-71.0, -41.0, -11.0].into_iter().filter(|&boundary| score > boundary).count()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Live {
    pub who: usize,
    pub(crate) ped: [u64; 2],
    pub score: f32,
    pub condition: u32,
}

impl Live {
    pub fn label(self) -> &'static str {
        match self.condition {
            3 => "Irredeemable",
            1 | 2 => tr("Psycho (cracked)"),
            _ => TIERS[tier(self.score)],
        }
    }
}

type Invoke<'a> = dyn FnMut(u64, &[u64]) -> Option<[u64; 4]> + 'a;

fn read_with(call: &mut Invoke, who: usize, ped: [u64; 2]) -> Option<Live> {
    let key = [u64::from(*LEADS.get(who)?)];
    let score = f32::from_bits(call(SCORE, &key)?[0] as u32);
    let condition = call(CONDITION, &key)?[0] as u32;
    let level = call(LEVEL, &key)?[0] as i32;
    if ped[0] == 0 || !(-100.0..=10.0).contains(&score) || condition > 3 || LEVELS[tier(score)] != level {
        return None;
    }
    Some(Live { who, ped, score, condition })
}

pub fn read(who: usize, ped: [u64; 2]) -> Option<Live> {
    read_with(&mut native, who, ped)
}

// A menu read does not authorize a write. Require a live story player,
// available transition checks, and the same player handle on the script tick.
pub(crate) fn ready_ped() -> Option<[u64; 2]> {
    if crate::swap::is_borrowed() { return None; }
    crate::character::lead()?;
    let p = native(PLAYER_PED_ID, &[])?;
    let ped = [p[0], p[1]];
    if ped[0] == 0 || native(0xD1F0_E988_2BD4_2914, &ped)?[0] & 0xff == 0 { return None; }
    for id in [
        0xAD68_86E2_12DF_34E0, // player switch
        0xDDDB_538E_4C47_4272, // character switch
        0x5729_0336_25ED_A6F2, // cutscene
        0x20D0_07B8_0AB8_D37F, // faded out
    ] {
        if native(id, &[])?[0] & 0xff != 0 { return None; }
    }
    Some(ped)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Apply(i32),
    Clear,
    Block,
    Hold,
}

#[derive(Clone, Copy)]
struct Control {
    last_check: Instant,
    anchor: Live,
    action: Action,
}

// Never serialize a captured score or replay it on disable, reset or unload.
// Controls expire on a transition, a player change or a gap in script ticks.
static CONTROLS: Mutex<[Option<Control>; 2]> = Mutex::new([None; 2]);

pub fn mode(who: usize) -> Option<Action> {
    CONTROLS.lock().unwrap_or_else(|p| p.into_inner()).get(who)?.map(|c| c.action)
}

pub fn stop_all() {
    *CONTROLS.lock().unwrap_or_else(|p| p.into_inner()) = [None; 2];
}

pub fn stop(who: usize) {
    if let Some(slot) = CONTROLS.lock().unwrap_or_else(|p| p.into_inner()).get_mut(who) {
        *slot = None;
    }
}

// Change the score first. If that fails, leave the original condition alone.
// Never write an Irredeemable condition, even as a rollback. A failed
// readback may indicate a partial change, so the caller must not claim success.
fn write(call: &mut Invoke, before: Live, score: f32) -> Option<Live> {
    if !(-100.0..=10.0).contains(&score) { return None; }
    let ch = u64::from(*LEADS.get(before.who)?);
    let mut now = before;
    if score != before.score {
        call(SET_SCORE, &[ch, u64::from(score.to_bits())])?;
        now = read_with(call, before.who, before.ped)?;
        if now.score != score { return None; }
    }
    if now.condition != 0 {
        call(SET_CONDITION, &[ch, 0])?;
        now = read_with(call, before.who, before.ped)?;
    }
    (now.score == score && now.condition == 0).then_some(now)
}

fn perform(before: Live, action: Action) -> String {
    let who = before.who;
    let name = NAMES[who];
    if ready_ped() != Some(before.ped) || read(who, before.ped) != Some(before) {
        return tr("Player or profile changed. Check again in free roam.").into();
    }
    if !has_native(SET_CONDITION) || (matches!(action, Action::Apply(_) | Action::Hold) && !has_native(SET_SCORE)) {
        return tr("Profile controls unavailable").into();
    }
    let mut controls = CONTROLS.lock().unwrap_or_else(|p| p.into_inner());
    let score = match action {
        Action::Block | Action::Hold => {
            if before.condition == 3 || (action == Action::Hold && before.condition != 0) {
                return tr("Clear the condition before enabling this control.").into();
            }
            controls[who] = Some(Control { last_check: Instant::now(), anchor: before, action });
            return if action == Action::Block {
                format!("{name} · {}", tr("Block Irredeemable enabled"))
            } else {
                format!("{name} · {} {}", tr("Holding"), before.label())
            };
        }
        Action::Apply(v) => v as f32,
        Action::Clear if before.condition == 3 => before.score,
        Action::Clear => return tr("Already unlocked").into(),
    };
    if controls[who].is_some_and(|c| c.action == Action::Hold) { controls[who] = None; }
    let Some(after) = write(&mut native, before, score) else {
        controls[who] = None;
        return tr("Edit unverified. Check the profile before saving.").into();
    };
    format!("{name} · {} ({:+}) · {}", after.label(), after.score, tr("Save in a separate slot."))
}

pub fn submit(before: Live, action: Action) -> String {
    // Cancel late script jobs, just as we do for character switches.
    crate::swap::switch_call(move || perform(before, action))
        .unwrap_or_else(|| tr("Profile edit unavailable. Try again in free roam.").into())
}

impl Control {
    fn valid(self, ped: Option<[u64; 2]>) -> bool {
        ped == Some(self.anchor.ped) && self.last_check.elapsed() <= Duration::from_secs(3)
    }

    fn correction(self, now: Live) -> Option<f32> {
        match self.action {
            Action::Block if now.condition == 3 => Some(now.score),
            Action::Hold if now.condition != 0 || tier(now.score) != tier(self.anchor.score) => Some(self.anchor.score),
            _ => None,
        }
    }
}

pub fn tick() {
    let mut controls = CONTROLS.lock().unwrap_or_else(|p| p.into_inner());
    if !controls.iter().flatten().any(|c| c.last_check.elapsed() >= Duration::from_millis(250)) { return; }
    let ped = ready_ped();
    for slot in controls.iter_mut() {
        let Some(mut c) = slot.take() else { continue };
        if !c.valid(ped) { continue; }
        let Some(live) = read(c.anchor.who, c.anchor.ped) else { continue };
        if let Some(score) = c.correction(live) && write(&mut native, live, score).is_none() {
            crate::log!("profile: stopped unverified control for {}", NAMES[live.who]);
            continue;
        }
        c.last_check = Instant::now();
        *slot = Some(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(score: f32, condition: u32) -> Live {
        Live { who: 1, ped: [1, 2], score, condition }
    }

    #[test]
    fn thresholds_and_safe_presets() {
        for (score, expected) in [(-100., 0), (-71., 0), (-70.99, 1), (-41., 1), (-40.99, 2), (-11., 2), (-10.99, 3), (10., 3)] {
            assert_eq!(tier(score), expected);
        }
        for (k, v) in PRESETS.into_iter().enumerate() {
            assert_eq!(tier(v as f32), k);
        }
    }

    #[test]
    fn bad_or_missing_reads_are_never_an_unlocked_profile() {
        for (score, condition, level) in [(f32::NAN, 0, 2), (f32::INFINITY, 0, 7), (-101., 0, 2), (11., 0, 7), (0., 4, 7), (0., 0, 6), (0., 0, 2)] {
            let mut call = |id, _: &[u64]| Some([match id {
                SCORE => score.to_bits() as u64,
                CONDITION => condition,
                LEVEL => level,
                _ => panic!(),
            }, 0, 0, 0]);
            assert!(read_with(&mut call, 0, [1, 0]).is_none());
        }
        for missing in [SCORE, LEVEL, CONDITION] {
            let mut call = |id, _: &[u64]| (id != missing).then_some([if id == LEVEL { 7 } else { 0 }, 0, 0, 0]);
            assert!(read_with(&mut call, 0, [1, 0]).is_none());
        }
        assert!(read_with(&mut |_, _| panic!(), 2, [1, 0]).is_none());
    }

    #[test]
    fn one_shot_in_both_directions_and_unlock_only() {
        for (before, target, expected) in [
            (live(-93.625, 3), -93.625, vec![SET_CONDITION]),
            (live(-100., 3), 4., vec![SET_SCORE, SET_CONDITION]),
            (live(10., 0), -100., vec![SET_SCORE]),
            (live(-56., 0), -26., vec![SET_SCORE]),
            (live(4., 0), 4., vec![]),
        ] {
            let mut writes = vec![];
            let mut state = before;
            let result = write(&mut |id, args| {
                assert_eq!(args[0], u64::from(LEADS[1]));
                let value = match id {
                    SET_SCORE => { writes.push(id); state.score = f32::from_bits(args[1] as u32); 0 }
                    SET_CONDITION => { writes.push(id); assert_eq!(args[1], 0); state.condition = 0; 0 }
                    SCORE => state.score.to_bits() as u64,
                    CONDITION => state.condition as u64,
                    LEVEL => LEVELS[tier(state.score)] as u64,
                    _ => panic!(),
                };
                Some([value, 0, 0, 0])
            }, before, target);
            assert_eq!(result, Some(live(target, 0)));
            assert_eq!(writes, expected);
        }
    }

    #[test]
    fn refused_writes_and_bad_targets_fail_closed() {
        for bad in [f32::NAN, -100.01, 10.01] {
            assert!(write(&mut |_, _| panic!(), live(0., 0), bad).is_none());
        }
        let mut ignored = |id, _: &[u64]| Some([match id {
            SET_SCORE | SCORE => 0,
            CONDITION => 3,
            LEVEL => 7,
            _ => panic!("must not clear condition after failed score change"),
        }, 0, 0, 0]);
        assert!(write(&mut ignored, live(0., 3), -86.).is_none());
        assert!(write(&mut |_, _| None, live(0., 3), 0.).is_none());
    }

    #[test]
    fn session_controls_expire_on_transition_or_long_gap() {
        let mut c = Control { anchor: live(-26., 0), last_check: Instant::now(), action: Action::Hold };
        assert!(c.valid(Some([1, 2])));
        assert!(!c.valid(None));
        assert!(!c.valid(Some([1, 3])));
        c.last_check -= Duration::from_secs(4);
        assert!(!c.valid(Some([1, 2])));
    }

    #[test]
    fn protection_preserves_progression_and_hold_only_corrects_drift() {
        let block = Control { anchor: live(-26., 0), last_check: Instant::now(), action: Action::Block };
        for cond in 0..=2 {
            assert_eq!(block.correction(live(-98., cond)), None);
        }
        assert_eq!(block.correction(live(-98.5, 3)), Some(-98.5));
        let hold = Control { action: Action::Hold, ..block };
        assert_eq!(hold.correction(live(-35., 0)), None);
        assert_eq!(hold.correction(live(-42., 0)), Some(-26.));
        assert_eq!(hold.correction(live(-26., 3)), Some(-26.));
    }
}
