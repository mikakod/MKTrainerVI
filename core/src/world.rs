
use crate::locate::Game;
use crate::log;
use crate::mem::{ptr_ok, read};
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const IS_PED_DEAD_OR_DYING: u64 = 0x7736_AFC7_CCE8_2124;
const IS_PED_A_PLAYER: u64 = 0x7393_4974_EDAC_B3CB;
const IS_ENTITY_A_MISSION_ENTITY: u64 = 0xB24B_442E_EC7E_6F09;
const GET_ENTITY_POPULATION_TYPE: u64 = 0x4928_47A4_521D_779D;
pub(crate) const SET_ENTITY_AS_MISSION_ENTITY: u64 = 0xF7D1_A791_23E6_3D77;
const DELETE_PED: u64 = 0x066C_9A3A_33F1_0EBF;
const DELETE_VEHICLE: u64 = 0x73B5_8F07_1DF5_6F62;
pub(crate) const DELETE_ENTITY: u64 = 0x42E6_5B68_B32C_7387;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const GET_PLAYERS_LAST_VEHICLE: u64 = 0xF4F4_E615_D069_188D;
const GET_PED_IN_VEHICLE_SEAT: u64 = 0x8F49_AC99_44BF_22DD;
const START_ENTITY_FIRE: u64 = 0x5BB2_97DD_3B23_8BE7;
const SET_ENTITY_HEALTH: u64 = 0x7420_54EA_53D8_9812;
const ADD_EXPLOSION: u64 = 0x6256_DACF_8290_A709;
const GET_DRIVER_OF_VEHICLE: u64 = 0x9C81_75D8_D69C_4A3E;
const SET_DRIVER_AGGRESSIVENESS: u64 = 0x35EF_B1C3_58CE_09F7;
const SET_DRIVER_ABILITY: u64 = 0xFBD0_3A3C_4E6A_0057;
const SET_DRIVE_TASK_CRUISE_SPEED: u64 = 0x82CE_26F7_A364_7B42;

const POP_MISSION: u32 = 7;

fn f(x: f32) -> u64 {
    u64::from(x.to_bits())
}

pub(crate) fn entity_exists(h: [u64; 2]) -> bool {
    h[0] != 0 && native(DOES_ENTITY_EXIST, &h).is_some_and(|r| r[0] & 0xff != 0)
}

fn flag_native(id: u64, h: [u64; 2], rest: &[u64]) -> bool {
    native(id, &[&h[..], rest].concat()).is_some_and(|r| r[0] & 0xff != 0)
}

fn story_cast(h: [u64; 2]) -> bool {
    native(GET_PERSCHAR_INDEX_FROM_PED_INDEX, &h)
        .filter(|r| r[0] != 0)
        .and_then(|i| native(GET_PERSCHAR_INFO_HASH, &[i[0], i[1]]))
        .is_some_and(|r| r[0] as u32 != 0)
}

fn pop_type(h: [u64; 2]) -> u32 {
    native(GET_ENTITY_POPULATION_TYPE, &h).map_or(0, |r| r[0] as u32)
}

// Called on the script thread before each crowd wardrobe edit.
pub(crate) fn ambient_human(h: [u64; 2]) -> bool {
    entity_exists(h)
        && native(PLAYER_PED_ID, &[]).is_some_and(|r| [r[0], r[1]] != h)
        && crate::swap::original_ped() != Some(h)
        && flag_native(IS_PED_HUMAN, h, &[])
        && !flag_native(IS_PED_A_PLAYER, h, &[])
        && !flag_native(IS_PED_DEAD_OR_DYING, h, &[1])
        && !flag_native(IS_ENTITY_A_MISSION_ENTITY, h, &[])
        && pop_type(h) != POP_MISSION
        && !story_cast(h)
}

fn seat_ped(veh: [u64; 2], seat: i32) -> [u64; 2] {
    native(GET_PED_IN_VEHICLE_SEAT, &[veh[0], veh[1], u64::from(seat as u32)])
        .map_or([0, 0], |r| [r[0], r[1]])
}

fn in_vehicle_seats(ped: [u64; 2], veh: [u64; 2]) -> bool {
    if ped[0] == 0 || !entity_exists(veh) {
        return false;
    }
    (-1..3).any(|seat| seat_ped(veh, seat) == ped)
}

fn delete_entity_native(h: [u64; 2], me: [u64; 2], is_ped: bool) -> bool {
    if !entity_exists(h) {
        return true;
    }
    if h == me {
        return false;
    }
    native(SET_ENTITY_AS_MISSION_ENTITY, &[h[0], h[1], 1, 1]);
    let mut cell = h;
    native(if is_ped { DELETE_PED } else { DELETE_VEHICLE }, &[cell.as_mut_ptr() as u64]);
    // Deletion is deferred until end-of-frame; on success the native zeroes `cell`
    // even while DOES_ENTITY_EXIST still returns true on the same tick.
    if cell[0] == 0 || !entity_exists(h) {
        return true;
    }
    let mut cell = h;
    native(DELETE_ENTITY, &[cell.as_mut_ptr() as u64]);
    cell[0] == 0 || !entity_exists(h)
}

const KILL_MAX: usize = 60;
// Lazily ensures a ped's health component (0x15) exists and returns it (or NULL
// without crashing if the ped's archetype doesn't support it). Calling this first
// prevents SET_ENTITY_HEALTH's 0x1a448f0 from dereferencing [NULL + 0x20].
const HEALTH_COMPONENT_MGR: u64 = 0x0ab5_6e30;
const ENSURE_HEALTH_COMPONENT: (u64, [u8; 8]) = (0x01A6_1C00, [0x56, 0x57, 0x48, 0x83, 0xec, 0x48, 0x48, 0x89]);

fn ensure_health_component(base: u64, ent: u64) -> bool {
    if read::<[u8; 8]>(base + ENSURE_HEALTH_COMPONENT.0) != Some(ENSURE_HEALTH_COMPONENT.1) {
        return false;
    }
    let Some(mgr) = read::<u64>(base + HEALTH_COMPONENT_MGR).filter(|&p| ptr_ok(p)) else {
        return false;
    };
    let f: unsafe extern "system" fn(u64, u64) -> u64 = unsafe { std::mem::transmute(base + ENSURE_HEALTH_COMPONENT.0) };
    let comp = unsafe { f(mgr, ent) };
    ptr_ok(comp) && read::<u64>(comp + 0x20).is_some_and(ptr_ok)
}

pub fn kill_near(g: &Game) -> String {
    affect_nearby(g, false, 50.0)
}

pub fn ignite_near(g: &Game) -> String {
    affect_nearby(g, true, crate::menu::ignite_metres() as f32)
}

fn affect_nearby(g: &Game, ignite: bool, radius: f32) -> String {
    let Ok(me) = crate::game::player_ped(g) else { return "no player".into() };
    let Some(p) = crate::game::world_position(me) else { return "no player".into() };
    let (g2, guards, orig) = (*g, crate::people::guards(), crate::swap::original_ped());
    let n = crate::scriptthread::call(move || {
        let me_h = native(PLAYER_PED_ID, &[]).map_or([0, 0], |r| [r[0], r[1]]);
        let my_car = if me_h[0] != 0 {
            native(GET_VEHICLE_PED_IS_USING, &[me_h[0], me_h[1], 0]).map_or([0, 0], |r| [r[0], r[1]])
        } else {
            [0, 0]
        };
        let peds = crate::people::peds_near(&g2, me, p, if ignite { radius.next_up() } else { radius });
        let mut n = 0;
        for e in peds {
            if !ignite && n >= KILL_MAX {
                break;
            }
            if !crate::spawn::is_live_ped(&g2, e) || !crate::people::valid_ped_ptr(e) {
                continue;
            }
            let h = crate::scriptthread::handle_of(g2.base, e);
            if h[0] == 0
                || h == me_h
                || orig == Some(h)
                || guards.contains(&h)
                || !entity_exists(h)
                || flag_native(IS_PED_DEAD_OR_DYING, h, &[1])
                || flag_native(IS_PED_A_PLAYER, h, &[])
                || story_cast(h)
                || pop_type(h) == POP_MISSION
                || in_vehicle_seats(h, my_car)
            {
                continue;
            }
            if ignite {
                if !flag_native(IS_PED_HUMAN, h, &[]) || flag_native(IS_ENTITY_A_MISSION_ENTITY, h, &[]) {
                    continue;
                }
                let Some(q) = crate::game::world_position(e) else { continue };
                let distance = (q[0] - p[0]).hypot(q[1] - p[1]).hypot(q[2] - p[2]);
                if distance <= radius && native(START_ENTITY_FIRE, &[h[0], h[1], f(1.0), 0, 0]).is_some() {
                    n += 1;
                }
                continue;
            }
            if !ensure_health_component(g2.base, e)
            {
                continue;
            }
            // Pass b3=0, b4=0 so SET_ENTITY_HEALTH writes health directly instead of
            // entering the damage-event pipeline with a null attacker.
            native(SET_ENTITY_HEALTH, &[h[0], h[1], 0, 0, 0, 0, 0]);
            n += 1;
        }
        n
    })
    .unwrap_or(0);
    if ignite {
        return format!("Ignite: {n} NPCs targeted within {radius:.0} m");
    }
    log!("world: killed {n} within {radius} m");
    format!("{n} people down within {radius:.0} m")
}

const NUKE_MIN: f32 = 150.0;
const NUKE_TYPE: u64 = 55;
const NUKE_SCALE: f32 = 10.0;

pub fn nuke(g: &Game) -> String {
    let Some([x, y]) = crate::spawn::waypoint(g) else { return "no waypoint set on the map".into() };
    let Some(p) = crate::game::player_ped(g).ok().and_then(crate::game::world_position) else { return "no player".into() };
    let d = (x - p[0]).hypot(y - p[1]);
    if d < NUKE_MIN {
        return format!("the waypoint is only {d:.0} m away (at least {NUKE_MIN:.0} m)");
    }
    let z = crate::spawn::ground_z(g, x, y, 1000.0).unwrap_or(p[2]);
    let spots: Vec<[f32; 3]> = std::iter::once([x, y, z]).chain((0..8).map(|k| (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos()).map(|(s, c)| [x + 15.0 * c, y + 15.0 * s, z])).collect();
    crate::scriptthread::call(move || {
        for at in spots {
            let v = crate::scriptthread::v3(at);
            native(ADD_EXPLOSION, &[v[0], v[1], NUKE_TYPE, f(NUKE_SCALE), 1, 0, f(1.0)]);
        }
    });
    log!("world: nuked {x:.0}, {y:.0} ({d:.0} m away)");
    format!("boom at the waypoint, {d:.0} m away")
}

const CLEAR_RADIUS: f32 = 60.0;
const CLEAR_CARS: usize = 40;
const CLEAR_PEDS: usize = 80;

pub fn clear_area(g: &Game) -> String {
    let Ok(me) = crate::game::player_ped(g) else { return "no player".into() };
    let Some(p) = crate::game::world_position(me) else { return "no player".into() };
    let mut keep_ptrs = crate::spawn::protected_vehicles(g);
    keep_ptrs.extend(crate::people::held_cars());
    let (g2, guards, orig) = (*g, crate::people::guards(), crate::swap::original_ped());
    let r = crate::scriptthread::call(move || {
        let me_h = native(PLAYER_PED_ID, &[]).map_or([0, 0], |r| [r[0], r[1]]);
        let my_car = if me_h[0] != 0 {
            native(GET_VEHICLE_PED_IS_USING, &[me_h[0], me_h[1], 0]).map_or([0, 0], |r| [r[0], r[1]])
        } else {
            [0, 0]
        };
        let last_car = native(GET_PLAYERS_LAST_VEHICLE, &[]).map_or([0, 0], |r| [r[0], r[1]]);

        let mut close_ptrs = keep_ptrs;
        close_ptrs.extend(crate::spawn::vehicles_near(&g2, [p[0], p[1]], 6.0));

        let is_kept_ped = |h: [u64; 2]| -> bool {
            h[0] == 0
                || h == me_h
                || orig == Some(h)
                || guards.contains(&h)
                || flag_native(IS_PED_A_PLAYER, h, &[])
                || story_cast(h)
                || pop_type(h) == POP_MISSION
                || in_vehicle_seats(h, my_car)
        };

        let mut car_handles: Vec<(u64, [u64; 2])> = Vec::new();
        for v in crate::spawn::vehicles_near(&g2, [p[0], p[1]], CLEAR_RADIUS) {
            if !crate::spawn::is_live_vehicle(&g2, v) {
                continue;
            }
            let h = crate::scriptthread::handle_of(g2.base, v);
            if entity_exists(h) && !car_handles.iter().any(|&(_, x)| x == h) {
                car_handles.push((v, h));
            }
        }

        let mut kept_cars: Vec<[u64; 2]> = Vec::new();
        if my_car[0] != 0 {
            kept_cars.push(my_car);
        }
        if last_car[0] != 0 && !kept_cars.contains(&last_car) {
            kept_cars.push(last_car);
        }
        for &(v_ptr, v_h) in &car_handles {
            if kept_cars.contains(&v_h) {
                continue;
            }
            let keep = close_ptrs.contains(&v_ptr)
                || pop_type(v_h) == POP_MISSION
                || (-1..3).any(|seat| {
                    let occ = seat_ped(v_h, seat);
                    occ[0] != 0 && entity_exists(occ) && is_kept_ped(occ)
                });
            if keep {
                kept_cars.push(v_h);
            }
        }

        let in_kept_car = |ped: [u64; 2]| -> bool {
            kept_cars.iter().any(|&v| in_vehicle_seats(ped, v))
        };

        let mut ped_handles: Vec<[u64; 2]> = Vec::new();
        for e in crate::people::peds_near(&g2, me, p, CLEAR_RADIUS) {
            if !crate::spawn::is_live_ped(&g2, e) || !crate::people::valid_ped_ptr(e) {
                continue;
            }
            let h = crate::scriptthread::handle_of(g2.base, e);
            if entity_exists(h) && !ped_handles.contains(&h) {
                ped_handles.push(h);
            }
        }

        let mut cleared_peds = 0usize;
        for h in ped_handles {
            if cleared_peds >= CLEAR_PEDS {
                break;
            }
            if !entity_exists(h) || is_kept_ped(h) || in_kept_car(h) {
                continue;
            }
            if delete_entity_native(h, me_h, true) {
                cleared_peds += 1;
            }
        }

        let mut cleared_cars = 0usize;
        for (_, v_h) in car_handles {
            if cleared_cars >= CLEAR_CARS {
                break;
            }
            if !entity_exists(v_h) || kept_cars.contains(&v_h) {
                continue;
            }
            // Remove non-kept occupants before deleting their vehicle so no ped is left dangling.
            for seat in -1..3 {
                let occ = seat_ped(v_h, seat);
                if occ[0] != 0 && entity_exists(occ) && !is_kept_ped(occ) && delete_entity_native(occ, me_h, true) {
                    cleared_peds += 1;
                }
            }
            if delete_entity_native(v_h, me_h, false) {
                cleared_cars += 1;
            }
        }

        (cleared_cars, cleared_peds)
    });
    match r {
        Some((c, n)) => {
            log!("world: cleared {c} cars, {n} people");
            format!("cleared {c} cars and {n} people (press again for more)")
        }
        None => "the game did not answer".into(),
    }
}

const IS_PED_HUMAN: u64 = 0x566D_8862_467F_F9E2;
const GIVE_WEAPON_COLLECTION: u64 = 0x338D_A2FB_7665_FB50;
const TASK_COMBAT_PED: u64 = 0xF845_3B7B_0E99_1B7B;
const SET_PED_KEEP_TASK: u64 = 0xF043_FD10_68E2_C789;
const CLEAR_PED_TASKS: u64 = 0xE950_0D32_1E10_C3ED;
const GET_PERSCHAR_INDEX_FROM_PED_INDEX: u64 = 0xC2AF_EF69_CD5E_1C47;
const GET_PERSCHAR_INFO_HASH: u64 = 0xE14D_40F7_F7B2_B95D;
const SET_PERSCHAR_CAN_BE_KILLED: u64 = 0x74F8_B4CE_E63F_4C87;

const RIOT_RADIUS: f32 = 40.0;
const RIOT_NEW: usize = 12;
static RIOTERS: Mutex<Vec<[u64; 2]>> = Mutex::new(Vec::new());
static KILLABLE: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static NEXT_CHAOS: AtomicU64 = AtomicU64::new(0);

pub fn chaos_tick(g: &Game) {
    use crate::toggles::{ANYONE_DIES, DEV_DIE, DEV_RIOT, RIOT, dev_off, is_on};
    let riot = is_on(RIOT) && !dev_off(DEV_RIOT);
    let die = is_on(ANYONE_DIES) && !dev_off(DEV_DIE);
    if !riot {
        let calm = std::mem::take(&mut *RIOTERS.lock().unwrap_or_else(|p| p.into_inner()));
        if !calm.is_empty() {
            crate::scriptthread::call(move || {
                for p in calm.iter().filter(|p| native(DOES_ENTITY_EXIST, &p[..]).is_some_and(|r| r[0] & 0xff != 0)) {
                    native(CLEAR_PED_TASKS, &[p[0], p[1], 1, 0]);
                    native(SET_PED_KEEP_TASK, &[p[0], p[1], 0]);
                }
            });
            log!("world: riot over");
        }
    }
    if !die {
        let back = std::mem::take(&mut *KILLABLE.lock().unwrap_or_else(|p| p.into_inner()));
        if !back.is_empty() {
            crate::scriptthread::call(move || back.iter().for_each(|&h| {
                native(SET_PERSCHAR_CAN_BE_KILLED, &[h, 0]);
            }));
            log!("world: story characters protected again");
        }
    }
    if !riot && !die {
        return;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    if now < NEXT_CHAOS.load(Ordering::Relaxed) {
        return;
    }
    NEXT_CHAOS.store(now + 2000, Ordering::Relaxed);
    let Ok(me) = crate::game::player_ped(g) else { return };
    let Some(p) = crate::game::world_position(me) else { return };
    let peds = crate::people::peds_near(g, me, p, 60.0);
    let near: Vec<bool> = peds.iter().map(|&e| crate::game::world_position(e).is_some_and(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < RIOT_RADIUS)).collect();
    let (g2, guards) = (*g, crate::people::guards());
    let (old, made) = (RIOTERS.lock().unwrap_or_else(|p| p.into_inner()).clone(), KILLABLE.lock().unwrap_or_else(|p| p.into_inner()).clone());
    let r = crate::scriptthread::call(move || {
        let me = native(PLAYER_PED_ID, &[]).map_or([0, 0], |r| [r[0], r[1]]);
        let (mut rioters, mut killable) = (Vec::new(), Vec::new());
        let mut crowd = Vec::new();
        for (e, close) in peds.into_iter().zip(near) {
            if !crate::spawn::is_live_ped(&g2, e) {
                continue;
            }
            let h = crate::scriptthread::handle_of(g2.base, e);
            let yes = |id: u64, rest: &[u64]| native(id, &[&h[..], rest].concat()).is_some_and(|r| r[0] & 0xff != 0);
            if h[0] == 0 || h == me || guards.contains(&h) || !yes(DOES_ENTITY_EXIST, &[]) || yes(IS_PED_DEAD_OR_DYING, &[1]) || !yes(IS_PED_HUMAN, &[]) || yes(IS_PED_A_PLAYER, &[]) {
                continue;
            }
            if die {
                let story = native(GET_PERSCHAR_INDEX_FROM_PED_INDEX, &h).filter(|i| i[0] != 0).and_then(|i| native(GET_PERSCHAR_INFO_HASH, &[i[0], i[1]])).map_or(0, |r| r[0] & 0xffff_ffff);
                if story != 0 && !made.contains(&story) && !killable.contains(&story) {
                    native(SET_PERSCHAR_CAN_BE_KILLED, &[story, 1]);
                    killable.push(story);
                }
            }
            if riot && close && !yes(IS_ENTITY_A_MISSION_ENTITY, &[]) {
                crowd.push(h);
            }
        }
        if crowd.len() >= 2 {
            let turn = crate::spawn::random() as usize;
            for (i, &h) in crowd.iter().enumerate().filter(|(_, h)| !old.contains(h)).take(RIOT_NEW) {
                let t = crowd[(i + 1 + turn % (crowd.len() - 1)) % crowd.len()];
                native(GIVE_WEAPON_COLLECTION, &[h[0], h[1], u64::from(crate::garage::joaat("lo_criminal")), u64::from(crate::garage::joaat("loadout"))]);
                native(TASK_COMBAT_PED, &[h[0], h[1], t[0], t[1], 0, 0, 0xffff_ffff, 0]);
                native(SET_PED_KEEP_TASK, &[h[0], h[1], 1]);
                rioters.push(h);
            }
        }
        (rioters, killable)
    });
    let Some((rioters, killable)) = r else { return };
    if !rioters.is_empty() || !killable.is_empty() {
        log!("world: {} more rioters, {} story characters killable", rioters.len(), killable.len());
    }
    let mut all = RIOTERS.lock().unwrap_or_else(|p| p.into_inner());
    all.extend(rioters);
    let extra = all.len().saturating_sub(200);
    all.drain(..extra);
    KILLABLE.lock().unwrap_or_else(|p| p.into_inner()).extend(killable);
}

static TOUCHED: Mutex<Vec<[u64; 2]>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(0);
const TRAFFIC_RADIUS: f32 = 150.0;

pub fn traffic_tick(g: &Game) {
    let on = crate::toggles::is_on(crate::toggles::AGGRO) && !crate::toggles::dev_off(crate::toggles::DEV_TRAFFIC);
    if !on {
        let calm = std::mem::take(&mut *TOUCHED.lock().unwrap_or_else(|p| p.into_inner()));
        if !calm.is_empty() {
            crate::scriptthread::call(move || {
                for d in calm {
                    if native(DOES_ENTITY_EXIST, &d).is_some_and(|r| r[0] & 0xff != 0) {
                        native(SET_DRIVER_AGGRESSIVENESS, &[d[0], d[1], f(0.0)]);
                        native(SET_DRIVER_ABILITY, &[d[0], d[1], f(0.5)]);
                        native(SET_DRIVE_TASK_CRUISE_SPEED, &[d[0], d[1], f(20.0)]);
                    }
                }
            });
        }
        return;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + 2000, Ordering::Relaxed);
    let Some(p) = crate::game::player_ped(g).ok().and_then(crate::game::world_position) else { return };
    let cars = crate::spawn::vehicles_near(g, [p[0], p[1]], TRAFFIC_RADIUS);
    let (g2, guards) = (*g, crate::people::guards());
    let new = crate::scriptthread::call(move || {
        let me = native(PLAYER_PED_ID, &[]).map_or([0, 0], |r| [r[0], r[1]]);
        let mut v = Vec::new();
        for car in cars {
            if !crate::spawn::is_live_vehicle(&g2, car) {
                continue;
            }
            let h = crate::scriptthread::handle_of(g2.base, car);
            let Some(d) = native(GET_DRIVER_OF_VEHICLE, &h).map(|r| [r[0], r[1]]).filter(|d| d[0] != 0 && *d != me && !guards.contains(d) && native(DOES_ENTITY_EXIST, &d[..]).is_some_and(|r| r[0] & 0xff != 0)) else { continue };
            native(SET_DRIVER_AGGRESSIVENESS, &[d[0], d[1], f(1.0)]);
            native(SET_DRIVER_ABILITY, &[d[0], d[1], f(1.0)]);
            native(SET_DRIVE_TASK_CRUISE_SPEED, &[d[0], d[1], f(40.0)]);
            v.push(d);
        }
        v
    })
    .unwrap_or_default();
    let mut t = TOUCHED.lock().unwrap_or_else(|p| p.into_inner());
    for d in new {
        if !t.contains(&d) {
            t.push(d);
        }
    }
    let extra = t.len().saturating_sub(300);
    t.drain(..extra);
}

// ---- Reveal Map (Kerosene / Kyuhl; fog hash from live 1.0.2.1) ----
// Clears pause-map fog permanently into the save. Only undo is RESET_MINIMAP_FOW
// which re-fogs the whole map (explored places included). Double-confirm required.

const SET_MINIMAP_FOW_REVEAL_COORDINATE: u64 = 0xA991_3491_8CCB_7BFD;
const SET_MINIMAP_FOW_SHOULD_UPDATE: u64 = 0x0815_AC2C_9CD5_5EF4;
const FOG_MAP: u32 = 0x3654_8962;
const FOW_STEP: f32 = 25.0;
const MAP_X0: f32 = -10500.0;
const MAP_X1: f32 = 3800.0;
const MAP_Y0: f32 = -8700.0;
const MAP_Y1: f32 = 9600.0;

static REVEAL_ARMED: Mutex<Option<std::time::Instant>> = Mutex::new(None);
static REVEALING: AtomicU64 = AtomicU64::new(0);
static REVEAL_THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

pub fn shutdown() {
    if let Some(t) = REVEAL_THREAD.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = t.join();
    }
}

pub fn reveal_map() -> String {
    if REVEALING.load(Ordering::Relaxed) != 0 {
        return "Already revealing the map: give it a few seconds".into();
    }
    {
        let mut armed = REVEAL_ARMED.lock().unwrap_or_else(|p| p.into_inner());
        if !armed.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(4)) {
            *armed = Some(std::time::Instant::now());
            return "Press Reveal Map again to clear the fog from the whole map. It can't be undone".into();
        }
        *armed = None;
    }
    REVEALING.store(1, Ordering::Relaxed);
    let prev = REVEAL_THREAD.lock().unwrap_or_else(|p| p.into_inner()).take();
    if let Some(t) = prev {
        let _ = t.join();
    }
    let handle = std::thread::spawn(|| {
        crate::guard("reveal map", || {
            let started = std::time::Instant::now();
            let mut sent = 0u32;
            let mut y = MAP_Y0;
            while y <= MAP_Y1 {
                let mut x = MAP_X0;
                while x <= MAP_X1 {
                    if crate::stopping() {
                        REVEALING.store(0, Ordering::Relaxed);
                        return;
                    }
                    let (sx, sy) = (x, y);
                    let _ = crate::scriptthread::call(move || {
                        let v = crate::scriptthread::v3([sx, sy, 0.0]);
                        native(SET_MINIMAP_FOW_REVEAL_COORDINATE, &[v[0], v[1], u64::from(FOG_MAP)]);
                    });
                    sent += 1;
                    if sent & 63 == 0 {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                        if crate::stopping() {
                            REVEALING.store(0, Ordering::Relaxed);
                            return;
                        }
                    }
                    x += FOW_STEP;
                }
                y += FOW_STEP;
            }
            let _ = crate::scriptthread::call(|| {
                native(SET_MINIMAP_FOW_SHOULD_UPDATE, &[1, u64::from(FOG_MAP)]);
            });
            log!(
                "world: reveal map: {sent} points over {:.0} x {:.0} m in {:.1} s",
                MAP_X1 - MAP_X0,
                MAP_Y1 - MAP_Y0,
                started.elapsed().as_secs_f32()
            );
        });
        REVEALING.store(0, Ordering::Relaxed);
    });
    *REVEAL_THREAD.lock().unwrap_or_else(|p| p.into_inner()) = Some(handle);
    "Revealing the map... open the pause map when it finishes".into()
}
