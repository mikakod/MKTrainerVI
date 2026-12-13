//! NPC Inspector: select a nearby ped and run director actions.
//! Play-as refuses mission / story cast / cutscene (same gates as Character swap).

use crate::lang::tr;
use crate::locate::Game;
use crate::log;
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const IS_PED_DEAD_OR_DYING: u64 = 0x7736_AFC7_CCE8_2124;
const IS_PED_HUMAN: u64 = 0x566D_8862_467F_F9E2;
const FREEZE_ENTITY_POSITION: u64 = 0x294E_68AB_8261_0485;
const SET_ENTITY_INVINCIBLE: u64 = 0x3BD9_0347_5A3C_78C9;
const CLEAR_PED_TASKS: u64 = 0xE950_0D32_1E10_C3ED;
const TASK_FLEE_PED: u64 = 0x9202_8316_02BA_E8A5;
const TASK_COMBAT_PED: u64 = 0xF845_3B7B_0E99_1B7B;
const SET_PED_KEEP_TASK: u64 = 0xF043_FD10_68E2_C789;
const SET_BLOCKING_OF_NON_TEMPORARY_EVENTS: u64 = 0x9268_240B_6075_56B2;
const SET_ENTITY_COORDS: u64 = crate::scriptthread::SET_ENTITY_COORDS;
const GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS: u64 = 0x4F1E_D7B7_E766_0CD7;
const GET_PERSCHAR_INDEX_FROM_PED_INDEX: u64 = 0xC2AF_EF69_CD5E_1C47;
const GET_PERSCHAR_INFO_HASH: u64 = 0xE14D_40F7_F7B2_B95D;
const DELETE_PED: u64 = 0x066C_9A3A_33F1_0EBF;
const SET_ENTITY_AS_MISSION_ENTITY: u64 = 0xF7D1_A791_23E6_3D77;

const RADIUS: f32 = 40.0;

pub const ACTIONS: [&str; 12] = [
    "Freeze",
    "Unfreeze",
    "Flee",
    "Attack You",
    "Bring to Me",
    "Go to Ped",
    "Play As",
    "Clone",
    "Delete",
    "Take Clothes Off",
    "Put Clothes Back",
    "Next Character Look",
];

pub static ACT: AtomicUsize = AtomicUsize::new(0);
static SEL: Mutex<Option<u64>> = Mutex::new(None);
static LIST: Mutex<Vec<u64>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn ped_exists(h: [u64; 2]) -> bool {
    h[0] != 0 && native(DOES_ENTITY_EXIST, &h).is_some_and(|r| r[0] & 0xff != 0)
}

fn yes(id: u64, h: [u64; 2], rest: &[u64]) -> bool {
    native(id, &[&h[..], rest].concat()).is_some_and(|r| r[0] & 0xff != 0)
}

fn story_cast(h: [u64; 2]) -> bool {
    native(GET_PERSCHAR_INDEX_FROM_PED_INDEX, &h)
        .filter(|r| r[0] != 0)
        .and_then(|i| native(GET_PERSCHAR_INFO_HASH, &[i[0], i[1]]))
        .is_some_and(|r| r[0] as u32 != 0)
}

fn rescan(g: &Game) -> Vec<u64> {
    let Ok(me) = crate::game::player_ped(g) else { return Vec::new() };
    let Some(p) = crate::game::world_position(me) else { return Vec::new() };
    let mut near = crate::people::peds_near(g, me, p, RADIUS);
    near.sort_by(|&a, &b| {
        let da = crate::game::world_position(a).map_or(f32::MAX, |q| (q[0] - p[0]).hypot(q[1] - p[1]));
        let db = crate::game::world_position(b).map_or(f32::MAX, |q| (q[0] - p[0]).hypot(q[1] - p[1]));
        da.total_cmp(&db)
    });
    near
}

pub fn selected() -> Option<u64> {
    lock(&SEL).clone()
}

pub fn select_next(g: &Game) -> String {
    select_step(g, true)
}

pub fn select_prev(g: &Game) -> String {
    select_step(g, false)
}

fn select_step(g: &Game, fwd: bool) -> String {
    let list = rescan(g);
    if list.is_empty() {
        *lock(&SEL) = None;
        *lock(&LIST) = Vec::new();
        return format!("{} {RADIUS:.0} m", tr("no peds within"));
    }
    let cur = lock(&SEL).clone();
    let n = list.len();
    let i = match cur.and_then(|e| list.iter().position(|&x| x == e)) {
        Some(pos) if fwd => (pos + 1) % n,
        Some(pos) => (pos + n - 1) % n,
        None if fwd => 0,
        None => n - 1,
    };
    let e = list[i];
    *lock(&SEL) = Some(e);
    *lock(&LIST) = list.clone();
    let name = crate::people::name_of(g, crate::people::ped_model_key(e).unwrap_or(0));
    let dist = crate::game::player_ped(g)
        .ok()
        .and_then(|me| crate::game::world_position(me))
        .and_then(|p| crate::game::world_position(e).map(|q| (q[0] - p[0]).hypot(q[1] - p[1])))
        .unwrap_or(0.0);
    format!("{}: {name} ({:.0} m) {}/{}", tr("Selected NPC"), dist, i + 1, n)
}

pub fn sel_slider() -> (Option<usize>, usize) {
    let list = lock(&LIST);
    let n = list.len();
    if n == 0 {
        return (None, 0);
    }
    let idx = selected().and_then(|e| list.iter().position(|&x| x == e));
    (idx, n)
}

pub fn select_label() -> String {
    match selected() {
        Some(e) if crate::people::valid_ped_ptr(e) => {
            let key = crate::people::ped_model_key(e).unwrap_or(0);
            // name_of ignores Game; pass a dummy via locate when available is unnecessary.
            let name = crate::people::name_of_key(key);
            format!("{}: {name}", tr("Selected NPC"))
        }
        _ => format!("{}: {}", tr("Selected NPC"), tr("none")),
    }
}

pub fn action_label() -> String {
    let a = ACTIONS[ACT.load(Ordering::Relaxed) % ACTIONS.len()];
    format!("{}: {}", tr("NPC Action"), tr(a))
}

pub fn cycle_action() -> String {
    ACT.store((ACT.load(Ordering::Relaxed) + 1) % ACTIONS.len(), Ordering::Relaxed);
    action_label()
}

pub fn prev_action() -> String {
    let n = ACTIONS.len();
    ACT.store((ACT.load(Ordering::Relaxed) + n - 1) % n, Ordering::Relaxed);
    action_label()
}

fn need_sel(g: &Game) -> Result<(u64, [u64; 2]), String> {
    let e = selected()
        .filter(|&e| crate::people::valid_ped_ptr(e))
        .ok_or_else(|| tr("select a ped first (Selected NPC)").to_string())?;
    let g2 = *g;
    crate::scriptthread::call(move || {
        if !crate::spawn::is_live_ped(&g2, e) || !crate::people::valid_ped_ptr(e) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, e);
        if !ped_exists(h) || yes(IS_PED_DEAD_OR_DYING, h, &[1]) {
            return None;
        }
        Some((e, h))
    })
    .flatten()
    .ok_or_else(|| tr("selected ped is gone").into())
}

pub fn act(g: &Game) -> String {
    let act = ACT.load(Ordering::Relaxed) % ACTIONS.len();
    let Ok((e, h)) = need_sel(g) else {
        // Auto-pick nearest if nothing selected.
        let _ = select_next(g);
        let Ok((e, h)) = need_sel(g) else { return tr("no ped selected").into() };
        return run(g, act, e, h);
    };
    run(g, act, e, h)
}

fn run(g: &Game, act: usize, e: u64, h: [u64; 2]) -> String {
    match act {
        0 => {
            crate::scriptthread::call(move || {
                native(FREEZE_ENTITY_POSITION, &[h[0], h[1], 1]);
            });
            tr("frozen").into()
        }
        1 => {
            crate::scriptthread::call(move || {
                native(FREEZE_ENTITY_POSITION, &[h[0], h[1], 0]);
            });
            tr("unfrozen").into()
        }
        2 => {
            crate::scriptthread::call(move || {
                let me = native(PLAYER_PED_ID, &[]).map_or([0, 0], |r| [r[0], r[1]]);
                native(CLEAR_PED_TASKS, &[h[0], h[1], 1, 0]);
                native(SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[h[0], h[1], 0]);
                native(TASK_FLEE_PED, &[h[0], h[1], me[0], me[1], 5, 0]);
                native(SET_PED_KEEP_TASK, &[h[0], h[1], 1]);
            });
            tr("fleeing").into()
        }
        3 => {
            crate::scriptthread::call(move || {
                let me = native(PLAYER_PED_ID, &[]).map_or([0, 0], |r| [r[0], r[1]]);
                native(SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[h[0], h[1], 0]);
                native(TASK_COMBAT_PED, &[h[0], h[1], me[0], me[1], 0, 0, 0xffff_ffff, 0]);
                native(SET_PED_KEEP_TASK, &[h[0], h[1], 1]);
            });
            tr("attacking you").into()
        }
        4 => bring_to_me(g, e, h),
        5 => go_to_ped(g, e),
        6 => crate::swap::play_entity(g, e),
        7 => clone_ped(g, e),
        8 => delete_ped(g, e, h),
        9 => {
            let n = crate::outfit::undress(g, e, h);
            format!("{n} {}", tr("pieces off"))
        }
        10 => {
            let n = crate::outfit::dress_back(g, h);
            format!("{n} {}", tr("pieces back"))
        }
        11 => {
            *crate::people::LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
            crate::outfit::next_outfit(g)
        }
        _ => String::new(),
    }
}

fn bring_to_me(_g: &Game, _e: u64, h: [u64; 2]) -> String {
    let ok = crate::scriptthread::call(move || {
        let me = native(PLAYER_PED_ID, &[]).map_or([0, 0], |r| [r[0], r[1]]);
        let side = crate::scriptthread::v3([0.0, 2.0, 0.0]);
        let Some(w) = native(GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS, &[me[0], me[1], side[0], side[1]]) else {
            return false;
        };
        native(SET_ENTITY_COORDS, &[h[0], h[1], w[0], w[1], 0, 1, 1, 0, u64::from((-1.0f32).to_bits())]).is_some()
    })
    .unwrap_or(false);
    if ok { tr("brought to you").into() } else { tr("could not move ped").into() }
}

fn go_to_ped(g: &Game, e: u64) -> String {
    let Some(q) = crate::game::world_position(e) else { return tr("no position").into() };
    let Ok(me) = crate::game::player_ped(g) else { return tr("no player").into() };
    if crate::spawn::teleport(g, me, [q[0], q[1] - 2.0, q[2] + 0.5]) {
        tr("moved to ped").into()
    } else {
        tr("teleport failed").into()
    }
}

fn clone_ped(g: &Game, e: u64) -> String {
    let Some(key) = crate::people::ped_model_key(e) else { return tr("no model").into() };
    crate::people::choose(key, &crate::people::name_of(g, key));
    crate::people::spawn(g)
}

fn delete_ped(_g: &Game, e: u64, h: [u64; 2]) -> String {
    let ok = crate::scriptthread::call(move || {
        if !ped_exists(h) {
            return Ok(true);
        }
        if story_cast(h) {
            return Err(tr("mission / story cast can refuse"));
        }
        native(SET_ENTITY_AS_MISSION_ENTITY, &[h[0], h[1], 1, 1]);
        let mut cell = h;
        native(DELETE_PED, &[cell.as_mut_ptr() as u64]);
        Ok(cell[0] == 0 || !ped_exists(h))
    });
    match ok {
        Some(Ok(true)) => {
            *lock(&SEL) = None;
            log!("inspector: deleted {e:#x}");
            tr("deleted").into()
        }
        Some(Ok(false)) => tr("the game kept this ped").into(),
        Some(Err(why)) => why.into(),
        None => tr("script thread not ready").into(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn actions_cover_basics() {
        assert!(super::ACTIONS.contains(&"Play As"));
        assert!(super::ACTIONS.contains(&"Delete"));
    }
}
