//! Scenario animations from the shipped catalog (Kerosene animations_data, MIT).

use crate::lang::tr;
use crate::locate::Game;
use crate::log;
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

const TASK_START_SCENARIO_IN_PLACE_HASH: u64 = 0xEDD6_EAB0_ADB4_ABC9;
const CLEAR_PED_TASKS: u64 = 0xE950_0D32_1E10_C3ED;
const SET_PED_KEEP_TASK: u64 = 0xF043_FD10_68E2_C789;
const SET_BLOCKING_OF_NON_TEMPORARY_EVENTS: u64 = 0x9268_240B_6075_56B2;
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;

pub static GROUPS: [&str; 19] = [
    "Stand", "Sit", "Lean", "Lying Down", "Dance", "Smoke & Drink", "Phone & Camera", "Workout", "Work & Chores",
    "Jason", "Lucia", "Buddies", "Kneel & Squat", "Cower", "Props & Items", "Vehicles", "Swim", "Animals", "Other",
];

pub static GROUP: AtomicUsize = AtomicUsize::new(0);
pub static ANIM: AtomicUsize = AtomicUsize::new(0);
static TARGET_NEAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Entry {
    hash: u32,
    group: usize,
    name: String,
}

fn catalog() -> &'static [Entry] {
    static CAT: OnceLock<Vec<Entry>> = OnceLock::new();
    CAT.get_or_init(|| {
        let text = crate::props::data_text("scenarios.txt").unwrap_or_default();
        let mut out = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.splitn(3, ' ');
            let Some(h) = parts.next().and_then(|s| u32::from_str_radix(s, 16).ok()) else { continue };
            let Some(gi) = parts.next().and_then(|s| s.parse::<usize>().ok()) else { continue };
            let name = parts.next().unwrap_or("").to_string();
            if gi < GROUPS.len() {
                out.push(Entry { hash: h, group: gi, name });
            }
        }
        log!("scenarios: {} animations loaded", out.len());
        out
    })
}

fn in_group(g: usize) -> Vec<usize> {
    catalog().iter().enumerate().filter(|(_, e)| e.group == g).map(|(i, _)| i).collect()
}

pub fn group_label() -> String {
    let g = GROUP.load(Ordering::Relaxed) % GROUPS.len();
    let n = in_group(g).len();
    format!("{}: {} ({n})", tr("Scenario Group"), tr(GROUPS[g]))
}

pub fn step_group(fwd: bool) -> String {
    let n = GROUPS.len();
    let cur = GROUP.load(Ordering::Relaxed) % n;
    let next = if fwd { (cur + 1) % n } else { (cur + n - 1) % n };
    GROUP.store(next, Ordering::Relaxed);
    ANIM.store(0, Ordering::Relaxed);
    group_label()
}

pub fn anim_label() -> String {
    let g = GROUP.load(Ordering::Relaxed) % GROUPS.len();
    let idx = in_group(g);
    if idx.is_empty() {
        return format!("{}: {}", tr("Scenario"), tr("none"));
    }
    let i = ANIM.load(Ordering::Relaxed) % idx.len();
    let e = &catalog()[idx[i]];
    format!("{}: {} ({}/{})", tr("Scenario"), e.name, i + 1, idx.len())
}

pub fn anim_count() -> usize {
    let g = GROUP.load(Ordering::Relaxed) % GROUPS.len();
    in_group(g).len()
}

pub fn anim_index() -> usize {
    let n = anim_count();
    if n == 0 {
        0
    } else {
        ANIM.load(Ordering::Relaxed) % n
    }
}

pub fn step_anim(fwd: bool) -> String {
    step_anim_by(if fwd { 1 } else { -1 })
}

pub fn step_anim_by(delta: i32) -> String {
    let g = GROUP.load(Ordering::Relaxed) % GROUPS.len();
    let idx = in_group(g);
    if idx.is_empty() {
        return anim_label();
    }
    let n = idx.len() as i32;
    let cur = (ANIM.load(Ordering::Relaxed) % idx.len()) as i32;
    let next = if delta == i32::MIN {
        0
    } else if delta == i32::MAX {
        n - 1
    } else {
        (cur + delta).rem_euclid(n)
    };
    ANIM.store(next as usize, Ordering::Relaxed);
    anim_label()
}

fn ped_exists(h: [u64; 2]) -> bool {
    h[0] != 0 && native(DOES_ENTITY_EXIST, &h).is_some_and(|r| r[0] & 0xff != 0)
}

fn current_hash() -> Option<(u32, String)> {
    let g = GROUP.load(Ordering::Relaxed) % GROUPS.len();
    let idx = in_group(g);
    if idx.is_empty() {
        return None;
    }
    let i = ANIM.load(Ordering::Relaxed) % idx.len();
    let e = &catalog()[idx[i]];
    Some((e.hash, e.name.clone()))
}

fn player_handle() -> Option<[u64; 2]> {
    crate::scriptthread::call(|| native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]]).filter(|&p| ped_exists(p))).flatten()
}

/// Selected NPC when that target mode is on and a valid ped is selected; else You.
/// Returns `Err` when Selected NPC is chosen but nobody is selected, so play/stop
/// do not silently land on the player.
fn target_handle(g: &Game) -> Result<[u64; 2], String> {
    if TARGET_NEAR.load(Ordering::Relaxed) {
        let Some(e) = crate::inspector::selected().filter(|&e| crate::people::valid_ped_ptr(e)) else {
            return Err(tr("select a ped first (Selected NPC)").into());
        };
        let g2 = *g;
        return crate::scriptthread::call(move || {
            if !crate::spawn::is_live_ped(&g2, e) || !crate::people::valid_ped_ptr(e) {
                return None;
            }
            let h = crate::scriptthread::handle_of(g2.base, e);
            ped_exists(h).then_some(h)
        })
        .flatten()
        .ok_or_else(|| tr("selected ped is gone").into());
    }
    player_handle().ok_or_else(|| tr("no ped").into())
}

pub fn target_label() -> String {
    format!(
        "{}: {}",
        tr("Scenario Target"),
        if TARGET_NEAR.load(Ordering::Relaxed) { tr("Selected NPC") } else { tr("You") }
    )
}

pub fn toggle_target() -> String {
    let on = !TARGET_NEAR.load(Ordering::Relaxed);
    TARGET_NEAR.store(on, Ordering::Relaxed);
    target_label()
}

pub fn play(g: &Game) -> String {
    let Some((hash, name)) = current_hash() else { return tr("no scenarios loaded").into() };
    let h = match target_handle(g) {
        Ok(h) => h,
        Err(why) => return why,
    };
    let ok = crate::scriptthread::call(move || {
        native(SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[h[0], h[1], 1]);
        // duration -1 (loop), playEnter true, conditionalAnim 0, heading -1, unknown false
        native(
            TASK_START_SCENARIO_IN_PLACE_HASH,
            &[
                h[0],
                h[1],
                u64::from(hash),
                u64::from((-1i32) as u32),
                1,
                0,
                u64::from((-1.0f32).to_bits()),
                0,
            ],
        );
        native(SET_PED_KEEP_TASK, &[h[0], h[1], 1]);
        true
    })
    .unwrap_or(false);
    if ok {
        log!("scenarios: play {name} ({hash:08x})");
        format!("{} {name}", tr("playing"))
    } else {
        tr("could not start scenario").into()
    }
}

pub fn stop(g: &Game) -> String {
    let h = match target_handle(g) {
        Ok(h) => h,
        Err(why) => return why,
    };
    crate::scriptthread::call(move || {
        native(CLEAR_PED_TASKS, &[h[0], h[1], 1, 0]);
        native(SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[h[0], h[1], 0]);
        native(SET_PED_KEEP_TASK, &[h[0], h[1], 0]);
    });
    tr("stopped").into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn group_count_matches() {
        assert_eq!(super::GROUPS.len(), 19);
    }
}
