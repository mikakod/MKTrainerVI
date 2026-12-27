use crate::lang::tr;

use crate::locate::Game;
use crate::scriptthread::{PLAYER_PED_ID, native};
use crate::spawn::{EntitySlot, VehicleId};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const SET_VEHICLE_ENGINE_ON: u64 = 0x3465_D187_49B3_05EB;
const IS_VEHICLE_ENGINE_ON: u64 = 0xD336_13CF_E552_CF8A;
const SET_VEHICLE_LIGHTS: u64 = 0x6AD3_5182_9D60_F5F1;
const SET_VEHICLE_INDICATOR_LIGHTS: u64 = 0x1561_A233_A564_614A;
const SET_VEHICLE_DOOR_OPEN: u64 = 0x5B98_DBED_AAF3_1C6D;
const SET_VEHICLE_DOORS_SHUT: u64 = 0xA4EE_0DA5_5B00_329B;
const GET_VEHICLE_DOOR_ANGLE_RATIO: u64 = 0x098A_5D55_219F_EBD4;
const SET_VEHICLE_DOORS_LOCKED: u64 = 0xF8A2_AA26_6908_7595;
// Unnamed immobilizer flags. FALSE clears the bits that block Clone Key / hotwire.
const CLEAR_IMMOBILIZER_A: u64 = 0xE0EF_4FFB_6A7C_23C7;
const CLEAR_IMMOBILIZER_B: u64 = 0xEF71_85CF_3B34_C7C6;
const UNLOCKED: u64 = 1;
const NO_KEY_AGAIN: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(4)];
const NO_KEY_JOBS_MAX: usize = 64;

pub const LIGHTS: [(&str, u64); 3] = [("game", 0), ("on", 2), ("off", 1)];
pub static LIGHT: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct HazardVehicle {
    car: VehicleId,
    handle: [u64; 2],
}

static HAZARDS: Mutex<Option<HazardVehicle>> = Mutex::new(None);

pub fn hazards_on() -> bool {
    HAZARDS.lock().unwrap_or_else(|p| p.into_inner()).is_some()
}

fn with_car<R: Send + 'static>(f: impl FnOnce([u64; 2]) -> R + Send + 'static) -> Option<R> {
    crate::scriptthread::call_if_pending(move || {
        let p = native(PLAYER_PED_ID, &[])?;
        let v = native(GET_VEHICLE_PED_IS_USING, &[p[0], p[1], 0]).filter(|r| r[0] != 0)?;
        Some(f([v[0], v[1]]))
    })
    .flatten()
}

const NO_CAR: &str = "get in a car first";

pub(crate) fn forward_speed(kmh: u32) -> String {
    let speed = (kmh as f32 / 3.6).to_bits() as u64;
    match with_car(move |v| native(crate::toggles::SET_VEHICLE_FORWARD_SPEED, &[v[0], v[1], speed, 0]).is_some()) {
        Some(true) => format!("{kmh} km/h"),
        Some(false) => tr("Speed change unavailable").into(),
        None => tr("Get in a vehicle first").into(),
    }
}

pub fn engine() -> String {
    with_car(|v| {
        let on = native(IS_VEHICLE_ENGINE_ON, &v).is_some_and(|r| r[0] & 0xff != 0);
        native(SET_VEHICLE_ENGINE_ON, &[v[0], v[1], u64::from(!on), 1, u64::from(on)]);
        if on { "engine off" } else { "engine on" }
    })
    .unwrap_or(NO_CAR)
    .into()
}

pub fn lights_label() -> String {
    format!("{}: {}", tr("Lights"), match LIGHTS[LIGHT.load(Ordering::Relaxed) % LIGHTS.len()].0 { "game" => tr("game"), v => v })
}

pub fn lights() -> String {
    let k = (LIGHT.load(Ordering::Relaxed) + 1) % LIGHTS.len();
    match with_car(move |v| native(SET_VEHICLE_LIGHTS, &[v[0], v[1], LIGHTS[k].1])) {
        Some(_) => {
            LIGHT.store(k, Ordering::Relaxed);
            lights_label()
        }
        None => NO_CAR.into(),
    }
}

pub fn doors() -> String {
    with_car(|v| {
        let open = (0..6).any(|d| native(GET_VEHICLE_DOOR_ANGLE_RATIO, &[v[0], v[1], d]).is_some_and(|r| f32::from_bits(r[0] as u32) > 0.1));
        if open {
            native(SET_VEHICLE_DOORS_SHUT, &[v[0], v[1], 0]);
            "doors shut"
        } else {
            for d in 0..6 {
                native(SET_VEHICLE_DOOR_OPEN, &[v[0], v[1], d, 0, 0]);
            }
            "doors open"
        }
    })
    .unwrap_or(NO_CAR)
    .into()
}

fn indicators(v: [u64; 2], on: bool) -> bool {
    [0, 1].into_iter().all(|side| {
        native(SET_VEHICLE_INDICATOR_LIGHTS, &[v[0], v[1], side, u64::from(on)]).is_some()
    })
}

pub fn hazards(g: &Game) -> String {
    if hazards_on() {
        return hazards_off(g);
    }
    let Some(p) = crate::game::player_ped(g).ok().and_then(crate::game::world_position) else {
        return tr("Get in a vehicle first").into();
    };
    let nearby = crate::spawn::vehicles_near(g, [p[0], p[1]], 25.0);
    let g = *g;
    let result = crate::scriptthread::call_if_pending(move || {
        let Some(ptr) = crate::toggles::current_vehicle(&g, nearby) else { return Some(false) };
        let car = VehicleId::capture(&g, ptr)?;
        let handle = crate::scriptthread::handle_of(g.base, ptr);
        let mut owner = HAZARDS.lock().unwrap_or_else(|p| p.into_inner());
        if owner.is_some() || !crate::world::entity_exists(handle) || !indicators(handle, true) {
            return None;
        }
        *owner = Some(HazardVehicle { car, handle });
        Some(true)
    });
    match result.flatten() {
        Some(true) => format!("{} {}", tr("Hazard Lights"), tr("on")),
        Some(false) => tr("Get in a vehicle first").into(),
        None => tr("Hazard lights unavailable").into(),
    }
}

// A vanished vehicle needs no cleanup. If its identity cannot be verified,
// leave the effect listed for retry and never substitute the player's new car.
fn release_hazards(
    owner: &mut Option<HazardVehicle>,
    exists: Option<bool>,
    slot: Option<EntitySlot>,
    handle_of: impl FnOnce(u64) -> [u64; 2],
    turn_off: impl FnOnce([u64; 2]) -> bool,
) -> bool {
    let Some(target) = *owner else { return true };
    match (exists, slot) {
        (Some(false), _) | (Some(true), Some(EntitySlot::Vacant)) => {}
        (Some(true), Some(EntitySlot::Occupied(generation))) => {
            // A recycled handle can still exist on another car. Only resolve
            // the original pointer when its slot generation still matches.
            if generation == target.car.generation
                && (handle_of(target.car.ptr) != target.handle || !turn_off(target.handle))
            {
                return false;
            }
        }
        _ => return false,
    }
    *owner = None;
    true
}

pub fn hazards_off(g: &Game) -> String {
    let g = *g;
    let off = || format!("{} {}", tr("Hazard Lights"), tr("off"));
    let Some(target) = *HAZARDS.lock().unwrap_or_else(|p| p.into_inner()) else { return off() };
    let result = crate::scriptthread::call(move || {
        let mut owner = HAZARDS.lock().unwrap_or_else(|p| p.into_inner());
        if *owner != Some(target) { return owner.is_none(); }
        let exists = native(crate::world::DOES_ENTITY_EXIST, &target.handle).map(|r| r[0] & 0xff != 0);
        release_hazards(
            &mut owner, exists, target.car.slot(&g),
            |ptr| crate::scriptthread::handle_of(g.base, ptr),
            |v| indicators(v, false),
        )
    });
    if result == Some(true) {
        off()
    } else {
        tr("Hazard lights unavailable").into()
    }
}

fn no_key_ready() -> bool {
    crate::scriptthread::has_native(SET_VEHICLE_DOORS_LOCKED)
        && crate::scriptthread::has_native(CLEAR_IMMOBILIZER_A)
        && crate::scriptthread::has_native(CLEAR_IMMOBILIZER_B)
}

fn apply_no_key(handle: [u64; 2]) -> bool {
    handle[0] != 0
        && no_key_ready()
        && native(SET_VEHICLE_DOORS_LOCKED, &[handle[0], handle[1], UNLOCKED]).is_some()
        && native(CLEAR_IMMOBILIZER_A, &[handle[0], handle[1], 0]).is_some()
        && native(CLEAR_IMMOBILIZER_B, &[handle[0], handle[1], 0]).is_some()
}

fn apply_no_key_to(g: &Game, car: VehicleId) -> bool {
    let g = *g;
    crate::scriptthread::call(move || {
        if !car.live(&g) {
            return false;
        }
        apply_no_key(crate::scriptthread::handle_of(g.base, car.ptr))
    })
    .unwrap_or(false)
}

#[derive(Clone, Copy)]
struct NoKeyJob {
    car: VehicleId,
    born: Instant,
    next: usize,
}

static NO_KEY_JOBS: Mutex<Vec<NoKeyJob>> = Mutex::new(Vec::new());

fn watch_no_key(car: VehicleId) {
    let mut jobs = NO_KEY_JOBS.lock().unwrap_or_else(|p| p.into_inner());
    jobs.retain(|job| job.car != car);
    if jobs.len() >= NO_KEY_JOBS_MAX {
        jobs.remove(0);
    }
    jobs.push(NoKeyJob { car, born: Instant::now(), next: 0 });
}

pub fn allow_spawned_start(g: &Game, car: VehicleId) {
    let _ = apply_no_key_to(g, car);
    watch_no_key(car);
}

pub fn tick_no_key(g: &Game) {
    let due: Vec<VehicleId> = {
        let mut jobs = NO_KEY_JOBS.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        let mut due = Vec::new();
        jobs.retain_mut(|job| {
            if !job.car.live(g) {
                return false;
            }
            if now >= job.born + NO_KEY_AGAIN[job.next] {
                due.push(job.car);
                job.next += 1;
            }
            job.next < NO_KEY_AGAIN.len()
        });
        due
    };
    for car in due {
        let _ = apply_no_key_to(g, car);
    }
}

pub fn clear_no_key_jobs() {
    NO_KEY_JOBS.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

pub fn no_key_needed(g: &Game) -> String {
    let Some(ptr) = crate::spawn::nearest_vehicle(g, 3.0) else {
        return "get in or next to a car first".into();
    };
    let Some(car) = VehicleId::capture(g, ptr) else {
        return "get in or next to a car first".into();
    };
    if !no_key_ready() {
        return "no key bypass unavailable".into();
    }
    if apply_no_key_to(g, car) {
        "car starts without a key".into()
    } else {
        "could not start the car without a key".into()
    }
}

const SET_VEHICLE_ON_GROUND_PROPERLY: u64 = 0xFE1F_80AD_8D9C_CCDA;

pub fn bring_mine(g: &crate::locate::Game) -> String {
    let Ok(ped) = crate::game::player_ped(g) else { return "no player".into() };
    let (Some(p), Some(rot)) = (crate::game::world_position(ped), crate::mem::read::<[f32; 2]>(ped + 0x50)) else { return "no player".into() };
    if !p.iter().all(|x| x.is_finite()) || !rot.iter().all(|x| x.is_finite()) {
        return "no player".into();
    }
    let l = rot[0].hypot(rot[1]).max(1e-3);
    let fwd = [rot[0] / l, rot[1] / l];
    let v = match crate::garage::my_car(g, ped) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if crate::game::world_position(v).is_some_and(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 8.0) {
        return "your car is right here".into();
    }
    if !crate::spawn::teleport(g, v, [p[0] + fwd[0] * 5.0, p[1] + fwd[1] * 5.0, p[2] + 0.5]) {
        return "could not move your car".into();
    }
    let g2 = *g;
    crate::scriptthread::call(move || {
        if crate::spawn::is_live_vehicle(&g2, v) {
            let h = crate::scriptthread::handle_of(g2.base, v);
            if h[0] != 0 {
                native(SET_VEHICLE_ON_GROUND_PROPERLY, &[h[0], h[1], 0, 0, 0]);
            }
        }
    });
    "your car is here".into()
}

const TASK_VEHICLE_DRIVE_TO_DESTINATION: u64 = 0xEBCA_BA7C_80DB_E5F2;
const CLEAR_PED_TASKS: u64 = 0xE950_0D32_1E10_C3ED;
const AUTOPILOT_SPEED: f32 = 30.0;
const AUTOPILOT_STYLE: u64 = 0x0010_4017;
pub static AUTOPILOT: AtomicBool = AtomicBool::new(false);

pub fn autopilot(g: &crate::locate::Game) -> String {
    if AUTOPILOT.swap(false, Ordering::Relaxed) {
        crate::scriptthread::call(|| native(PLAYER_PED_ID, &[]).map(|p| native(CLEAR_PED_TASKS, &[p[0], p[1], 1, 0])));
        return "autopilot off".into();
    }
    let Some([x, y]) = crate::spawn::waypoint(g) else { return "no waypoint set on the map".into() };
    let z = crate::spawn::ground_z(g, x, y, 1000.0).unwrap_or(0.0);
    let at = crate::scriptthread::v3([x, y, z]);
    let f = |x: f32| u64::from(x.to_bits());
    let ok = crate::scriptthread::call_if_pending(move || {
        let p = native(PLAYER_PED_ID, &[])?;
        let v = native(GET_VEHICLE_PED_IS_USING, &[p[0], p[1], 0]).filter(|r| r[0] != 0)?;
        native(TASK_VEHICLE_DRIVE_TO_DESTINATION, &[p[0], p[1], v[0], v[1], at[0], at[1], f(AUTOPILOT_SPEED), AUTOPILOT_STYLE, 1, f(4.0), f(5.0), 0, 0])
    })
    .flatten();
    match ok {
        Some(_) => {
            AUTOPILOT.store(true, Ordering::Relaxed);
            format!("driving you to the waypoint {x:.0}, {y:.0}")
        }
        None => NO_CAR.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hazards_clean_up_only_the_original_vehicle_and_keep_failed_writes_retryable() {
        let car = VehicleId { ptr: 123, generation: 1 };
        let target = HazardVehicle { car, handle: [42, 17] };
        let mut owner = Some(target);
        let live = Some(EntitySlot::Occupied(car.generation));
        for (exists, slot) in [(None, live), (Some(true), None)] {
            assert!(!release_hazards(&mut owner, exists, slot, |_| panic!("unverified pointer"), |_| panic!("unverified vehicle")));
            assert_eq!(owner, Some(target));
        }
        for handle in [[88, 17], [0, 0]] {
            assert!(!release_hazards(&mut owner, Some(true), live, |_| handle, |_| panic!("wrong handle")));
            assert_eq!(owner, Some(target));
        }
        let handle_of = |ptr| { assert_eq!(ptr, car.ptr); target.handle };
        assert!(!release_hazards(&mut owner, Some(true), live, handle_of, |_| false));
        assert_eq!(owner, Some(target));
        assert!(release_hazards(&mut owner, Some(true), live, handle_of, |h| h == target.handle));
        assert_eq!(owner, None);
        assert!(release_hazards(&mut owner, Some(true), live, handle_of, |_| panic!("duplicate cleanup")));
    }

    #[test]
    fn no_key_watch_replaces_the_same_car_and_caps_the_queue() {
        clear_no_key_jobs();
        let first = VehicleId { ptr: 1, generation: 1 };
        watch_no_key(first);
        watch_no_key(first);
        assert_eq!(NO_KEY_JOBS.lock().unwrap().len(), 1);
        for i in 2..=NO_KEY_JOBS_MAX as u64 + 1 {
            watch_no_key(VehicleId { ptr: i, generation: 1 });
        }
        let jobs = NO_KEY_JOBS.lock().unwrap();
        assert_eq!(jobs.len(), NO_KEY_JOBS_MAX);
        assert_eq!(jobs[0].car.ptr, 2);
        drop(jobs);
        clear_no_key_jobs();
    }

    #[test]
    fn hazards_forget_despawned_or_recycled_vehicles_without_writing() {
        let car = VehicleId { ptr: 123, generation: 1 };
        let target = HazardVehicle { car, handle: [42, 17] };
        for (exists, slot) in [
            (Some(false), None),
            (Some(true), Some(EntitySlot::Vacant)),
            (Some(true), Some(EntitySlot::Occupied(2))),
        ] {
            let mut owner = Some(target);
            assert!(release_hazards(&mut owner, exists, slot, |_| panic!("stale pointer"), |_| panic!("recycled vehicle")));
            assert_eq!(owner, None);
        }
    }
}
