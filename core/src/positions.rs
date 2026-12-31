use crate::fingerprint::Fingerprint;
use crate::lang::tr;
use crate::locate::Game;
use crate::scriptthread::{self, native};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const COUNT: usize = 10;
pub const DEFERRED_NOTICE: &str = "Teleport queued until unpaused";
const UNPAUSE_SETTLE: Duration = Duration::from_millis(350);
const USER_PAUSE_SET: u64 = 0x0222_6A70;
const USER_PAUSE_CODE: Fingerprint<8> =
    Fingerprint::new("f57713899c094507a531d8d44d8e9d2c5b35754adaeb64c5edbd840e40d99501");
const USER_PAUSE_FLAG: u64 = 0x0744_6279;
const GET_ENTITY_HEADING: u64 = 0x91D0_AAF8_3DCF_226A;
const SET_ENTITY_HEADING: u64 = 0xBA3B_9AE4_30D4_63F9;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const REQUEST_COLLISION_AT_COORD: u64 = 0x9D5F_CC36_F5C8_DF0E;
const REQUEST_ADDITIONAL_COLLISION_AT_COORD: u64 = 0xAF2E_76B0_7C57_28E9;
const HAS_COLLISION_LOADED_AROUND_POSITION: u64 = 0xEC63_BA54_9404_23B9;
// Read-only STREAMING status checks from openrage's merged script table.
const IS_FOCUS_SET: u64 = 0x81BF_65AC_657C_D72E;
const IS_LOAD_SCENE_ACTIVE: u64 = 0x3888_A0D5_30BA_20AF;
const FOCUS_DELAY: Duration = Duration::from_millis(450);
const GROUND_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone, PartialEq)]
struct Slot {
    p: [f32; 3],
    heading: f32,
    car: bool,
    pub name: String,
}

static SLOTS: Mutex<[Option<Slot>; COUNT]> = Mutex::new([const { None }; COUNT]);
static PAUSE_SAFE_TELEPORT: AtomicBool = AtomicBool::new(true);
static HAS_DEFERRED: AtomicBool = AtomicBool::new(false);
static DEFERRED: Mutex<DeferredQueue<PendingTeleport>> = Mutex::new(DeferredQueue::new());

struct DeferredQueue<T> {
    pending: Option<T>,
    unpaused_since: Option<Instant>,
}

impl<T> DeferredQueue<T> {
    const fn new() -> Self {
        Self {
            pending: None,
            unpaused_since: None,
        }
    }

    fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    fn enqueue(&mut self, item: T) -> bool {
        let replaced = self.pending.replace(item).is_some();
        self.unpaused_since = None;
        replaced
    }

    fn cancel(&mut self) -> bool {
        self.unpaused_since = None;
        self.pending.take().is_some()
    }

    fn poll_ready(&mut self, now: Instant, paused: bool, settle: Duration) -> Option<T> {
        if self.pending.is_none() {
            self.unpaused_since = None;
            return None;
        }
        if paused {
            self.unpaused_since = None;
            return None;
        }
        let since = *self.unpaused_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= settle {
            self.unpaused_since = None;
            self.pending.take()
        } else {
            None
        }
    }
}

#[derive(Clone)]
enum PendingTeleport {
    Ground { game: Game, x: f32, y: f32, hint: f32 },
    Waypoint { game: Game },
    Objective { game: Game },
    Saved { at: [f32; 3], heading: f32, record: bool, slot: Option<usize> },
    Undo { index: usize, slot: Slot },
    Forward([f32; 2]),
    Up,
}

pub fn pause_safe_teleport() -> bool {
    PAUSE_SAFE_TELEPORT.load(Ordering::Relaxed)
}

pub fn set_pause_safe_teleport(on: bool) {
    PAUSE_SAFE_TELEPORT.store(on, Ordering::Relaxed);
    if !on {
        cancel_deferred();
    }
}

pub fn toggle_pause_safe_teleport() -> String {
    let on = !pause_safe_teleport();
    set_pause_safe_teleport(on);
    format!(
        "{} {}",
        tr("Pause-Safe Teleport"),
        tr(if on { "on" } else { "off" })
    )
}

fn is_user_paused() -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    let base = scriptthread::game_base();
    if base == 0 {
        return false;
    }
    let ok = *SUPPORTED.get_or_init(|| USER_PAUSE_CODE.read(base + USER_PAUSE_SET).is_some());
    ok && crate::mem::read::<u8>(base + USER_PAUSE_FLAG).is_some_and(|v| v != 0)
}

fn map_or_stalled(map: Option<bool>, tick_age: impl FnOnce() -> Option<Duration>) -> bool {
    map.unwrap_or_else(|| tick_age().is_some_and(|age| age > Duration::from_millis(600)))
}

pub fn is_gameplay_paused() -> bool {
    if is_user_paused() {
        return true;
    }
    use crate::custom_radio::station_hook;
    let map = station_hook::pause_check_supported().then(station_hook::is_game_paused);
    map_or_stalled(map, scriptthread::last_tick_age)
}

fn should_defer() -> bool {
    pause_safe_teleport() && is_gameplay_paused()
}

pub fn has_deferred() -> bool {
    HAS_DEFERRED.load(Ordering::Acquire)
}

fn queue_deferred(item: PendingTeleport) {
    let replaced = {
        let mut q = DEFERRED.lock().unwrap_or_else(|p| p.into_inner());
        let replaced = q.enqueue(item);
        HAS_DEFERRED.store(true, Ordering::Release);
        replaced
    };
    if replaced {
        crate::log!("positions: replaced queued pause-safe teleport");
    } else {
        crate::log!("positions: queued teleport until unpaused");
    }
}

pub fn cancel_deferred() -> bool {
    let had = {
        let mut q = DEFERRED.lock().unwrap_or_else(|p| p.into_inner());
        let had = q.cancel();
        HAS_DEFERRED.store(false, Ordering::Release);
        had
    };
    if had {
        crate::log!("positions: cancelled queued teleport");
    }
    had
}

fn tick_deferred_with<T>(
    queue: &mut DeferredQueue<T>,
    now: Instant,
    enabled: bool,
    stopping: bool,
    paused: bool,
    settle: Duration,
    execute: impl FnOnce(T) -> Option<String>,
) -> Option<String> {
    if stopping || !enabled {
        queue.cancel();
        return None;
    }
    let item = queue.poll_ready(now, paused, settle)?;
    execute(item)
}

pub fn tick_deferred() -> Option<String> {
    if !HAS_DEFERRED.load(Ordering::Acquire) {
        return None;
    }
    if crate::stopping() || !pause_safe_teleport() {
        cancel_deferred();
        return None;
    }
    let paused = is_gameplay_paused();
    let ready = {
        let mut q = DEFERRED.lock().unwrap_or_else(|p| p.into_inner());
        let item = q.poll_ready(Instant::now(), paused, UNPAUSE_SETTLE);
        HAS_DEFERRED.store(q.is_pending(), Ordering::Release);
        item
    }?;
    execute_deferred(ready)
}

fn execute_deferred(item: PendingTeleport) -> Option<String> {
    let outcome = match item {
        PendingTeleport::Ground { game, x, y, hint } => {
            match to_ground_now(&game, x, y, hint) {
                Ok(car) => Some(landed_notice(car)),
                Err(msg) if msg == tr(DEFERRED_NOTICE) || has_deferred() => None,
                Err(msg) => Some(msg.into()),
            }
        }
        PendingTeleport::Waypoint { game } => match crate::spawn::waypoint(&game) {
            None => Some(tr("no waypoint set on the map").into()),
            Some([x, y]) => match to_ground_now(&game, x, y, 40.0) {
                Ok(car) => Some(landed_notice(car)),
                Err(msg) if msg == tr(DEFERRED_NOTICE) || has_deferred() => None,
                Err(msg) => Some(msg.into()),
            },
        },
        PendingTeleport::Objective { game } => {
            match crate::spawn::route_end(&crate::spawn::MISSION_GPS_SLOTS) {
                None => Some(tr("no mission route on the GPS").into()),
                Some([x, y, z]) => match to_ground_now(&game, x, y, z) {
                    Ok(car) => Some(landed_notice(car)),
                    Err(msg) if msg == tr(DEFERRED_NOTICE) || has_deferred() => None,
                    Err(msg) => Some(msg.into()),
                },
            }
        }
        PendingTeleport::Saved { at, heading, record, slot } => {
            match teleport(Destination::Saved(at, heading), record) {
                Some(car) => Some(match slot {
                    Some(k) => format!(
                        "at slot {}{}",
                        k + 1,
                        if car { ", with your car" } else { "" }
                    ),
                    None => landed_notice(car),
                }),
                None => Some(tr("teleport failed").into()),
            }
        }
        PendingTeleport::Undo { index, slot } => {
            if teleport(Destination::Saved(slot.p, slot.heading), false).is_none() {
                Some(tr("teleport failed").into())
            } else {
                let mut h = HISTORY.lock().unwrap_or_else(|p| p.into_inner());
                consume(&mut h, index, &slot);
                Some(tr("Returned to previous position").into())
            }
        }
        PendingTeleport::Forward(delta) => match teleport(Destination::Forward(delta), true) {
            Some(car) => Some(landed_notice(car)),
            None => Some(tr("teleport failed").into()),
        },
        PendingTeleport::Up => match teleport(Destination::Up, true) {
            Some(car) => Some(landed_notice(car)),
            None => Some(tr("teleport failed").into()),
        },
    };
    if let Some(ref msg) = outcome {
        crate::log!("positions: deferred teleport completed: {msg}");
    }
    outcome
}

fn landed_notice(car: bool) -> String {
    if car {
        tr("Teleported with your vehicle").into()
    } else {
        tr("Teleported").into()
    }
}

fn clean_name(name: &str) -> String {
    name.replace(['\r', '\n'], " ").trim().to_string()
}

pub fn has_slot(slot: usize) -> bool {
    slot < COUNT && SLOTS.lock().unwrap_or_else(|p| p.into_inner())[slot].is_some()
}

pub fn rename(slot: usize, name: &str) -> String {
    let mut slots = SLOTS.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(Some(s)) = slots.get_mut(slot) {
        s.name = clean_name(name);
        format!("Slot {} renamed", slot + 1)
    } else {
        "empty slot".into()
    }
}

pub fn to_settings() -> String {
    let mut out: String = SLOTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .enumerate()
        .filter_map(|(k, s)| {
            s.as_ref().map(|s| {
                let mut out = format!(
                    "slot{}={},{},{},{},{}\n",
                    k + 1,
                    s.p[0],
                    s.p[1],
                    s.p[2],
                    s.heading,
                    u8::from(s.car)
                );
                if !s.name.is_empty() {
                    out.push_str(&format!("slot{}_name={}\n", k + 1, s.name));
                }
                out
            })
        })
        .collect();
    out.push_str(&format!(
        "pause_safe_teleport={}\n",
        u8::from(pause_safe_teleport())
    ));
    out
}

pub fn from_settings(get: &dyn Fn(&str) -> Option<String>) {
    set_pause_safe_teleport(get("pause_safe_teleport").is_none_or(|v| v != "0"));
    let mut slots = SLOTS.lock().unwrap_or_else(|p| p.into_inner());
    for (k, s) in slots.iter_mut().enumerate() {
        *s = get(&format!("slot{}", k + 1))
            .and_then(|v| parse(&v))
            .map(|mut slot| {
                if let Some(name) = get(&format!("slot{}_name", k + 1)) {
                    slot.name = clean_name(&name);
                }
                slot
            });
    }
    if slots.iter().all(Option::is_none)
        && let Some(t) =
            crate::log::beside("positions.txt").and_then(|p| std::fs::read_to_string(p).ok())
    {
        slots[0] = t.lines().last().and_then(|l| parse(&l.replace(' ', ",")));
    }
}

fn parse(v: &str) -> Option<Slot> {
    let n: Vec<f32> = v
        .split(',')
        .map(|x| x.trim().parse())
        .collect::<Result<_, _>>()
        .ok()?;
    (n.len() >= 3 && n.iter().all(|x| x.is_finite())).then(|| Slot {
        p: [n[0], n[1], n[2]],
        heading: n.get(3).copied().unwrap_or(0.0),
        car: n.get(4).is_some_and(|&c| c != 0.0),
        name: String::new(),
    })
}

pub fn label(slot: usize) -> String {
    match SLOTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(slot)
        .and_then(|s| s.as_ref())
    {
        Some(s) if !s.name.is_empty() => format!("{}  ({:.0}, {:.0})", s.name, s.p[0], s.p[1]),
        Some(s) => format!(
            "{} {}: {:.0}, {:.0}{}",
            tr("Slot"),
            slot + 1,
            s.p[0],
            s.p[1],
            if s.car {
                format!(" {}", tr("(car)"))
            } else {
                String::new()
            }
        ),
        None => format!("{} {}: {}", tr("Slot"), slot + 1, tr("empty")),
    }
}

pub fn activate(k: usize, over: bool) -> String {
    if k >= COUNT {
        return "invalid slot".into();
    }
    let saved = SLOTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(k)
        .cloned()
        .flatten();
    match saved {
        Some(s) if !over => {
            if !valid_position(s.p) {
                return tr("teleport failed").into();
            }
            if should_defer() {
                queue_deferred(PendingTeleport::Saved {
                    at: s.p,
                    heading: s.heading,
                    record: true,
                    slot: Some(k),
                });
                return tr(DEFERRED_NOTICE).into();
            }
            cancel_deferred();
            let Some(car) = teleport(Destination::Saved(s.p, s.heading), true) else {
                return tr("teleport failed").into();
            };
            format!(
                "at slot {}{}",
                k + 1,
                if car { ", with your car" } else { "" }
            )
        }
        _ => {
            let Some(slot) = scriptthread::call(|| Target::current(&native)?.capture(&native)).flatten() else {
                return "no position".into();
            };
            let p = slot.p;
            SLOTS.lock().unwrap_or_else(|p| p.into_inner())[k] = Some(slot);
            format!(
                "saved slot {}: {:.0}, {:.0}, {:.0}",
                k + 1,
                p[0],
                p[1],
                p[2]
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const DRIVER: Target = Target { player: [1, 42], vehicle: Some([2, 71]) };

    fn simulate(current: Target, destination: Destination) -> (Option<Slot>, Vec<(u64, Vec<u64>)>) {
        let writes = RefCell::new(Vec::new());
        let n = |id, args: &[u64]| {
            let [a, b] = match id {
                scriptthread::PLAYER_PED_ID => current.player,
                crate::world::DOES_ENTITY_EXIST => [1, 0],
                GET_VEHICLE_PED_IS_USING => current.vehicle.unwrap_or([0, 0]),
                scriptthread::IS_PED_SITTING_IN_ANY_VEHICLE => [u64::from(current.vehicle.is_some()), 0],
                scriptthread::GET_ENTITY_COORDS => {
                    assert_eq!(args[..2], current.entity());
                    scriptthread::v3([10.0, 20.0, 30.0])
                }
                GET_ENTITY_HEADING => [90f32.to_bits() as u64, 0],
                scriptthread::SET_ENTITY_COORDS | scriptthread::SET_VEHICLE_ON_GROUND_PROPERLY | SET_ENTITY_HEADING => {
                    writes.borrow_mut().push((id, args.to_vec()));
                    [0, 0]
                }
                _ => panic!("unexpected call {id:#x}"),
            };
            Some([a, b, 0, 0])
        };
        (move_now(&n, destination), writes.into_inner())
    }

    #[test]
    fn landing_moves_only_the_occupied_vehicle_once() {
        let at = [1234.0, -4321.0, 14.2];
        let expires = Instant::now() + Duration::from_secs(6);
        let (origin, writes) = simulate(DRIVER, Destination::Ground { target: DRIVER, at, expires });
        let origin = origin.unwrap();
        assert!(origin.car);
        assert_eq!((origin.p, origin.heading), ([10.0, 20.0, 30.0], 90.0));
        assert_eq!(writes.len(), 2);
        assert_eq!(writes[0].0, scriptthread::SET_ENTITY_COORDS);
        assert_eq!(writes[0].1[..2], DRIVER.entity());
        assert_eq!(writes[0].1[2..4], scriptthread::v3(at));
        assert_eq!(writes[1], (scriptthread::SET_VEHICLE_ON_GROUND_PROPERLY, vec![2, 71, 0, 0, 0]));
    }

    #[test]
    fn a_stale_landing_never_moves_the_player_or_another_car() {
        let later = Instant::now() + Duration::from_secs(6);
        for (current, expires) in [
            (Target { vehicle: None, ..DRIVER }, later),
            (Target { vehicle: Some([2, 72]), ..DRIVER }, later),
            (Target { player: [1, 43], ..DRIVER }, later),
            (DRIVER, Instant::now()),
        ] {
            let (origin, writes) = simulate(current, Destination::Ground { target: DRIVER, at: [5.0; 3], expires });
            assert!(origin.is_none() && writes.is_empty());
        }
    }

    #[test]
    fn unresolved_vehicle_or_inconsistent_seat_never_falls_back_to_player() {
        for (vehicle, seated) in [(None, 0), (Some(0), 1), (Some(2), 0)] {
            let n = |id, _: &[u64]| match id {
                scriptthread::PLAYER_PED_ID | crate::world::DOES_ENTITY_EXIST => Some([1, 0, 0, 0]),
                GET_VEHICLE_PED_IS_USING => vehicle.map(|v| [v, 0, 0, 0]),
                scriptthread::IS_PED_SITTING_IN_ANY_VEHICLE => Some([seated, 0, 0, 0]),
                _ => panic!("unexpected call {id:#x}"),
            };
            assert!(move_now(&n, Destination::Up).is_none());
        }
    }

    #[test]
    fn on_foot_and_airborne_moves_do_not_snap_to_ground() {
        let foot = Target { vehicle: None, ..DRIVER };
        let (origin, writes) = simulate(foot, Destination::Forward([3.0, 4.0]));
        assert!(!origin.unwrap().car);
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].1[..2], foot.player);
        assert_eq!(writes[0].1[2..4], scriptthread::v3([13.0, 24.0, 30.0]));
        let (_, writes) = simulate(DRIVER, Destination::Up);
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].1[2..4], scriptthread::v3([10.0, 20.0, 50.0]));
    }

    #[test]
    fn preload_uses_both_height_hints_without_moving_anyone() {
        let terrain = scriptthread::v3([55.0, 123.0, 62.0]);
        let hint = scriptthread::v3([55.0, 123.0, 21.0]);
        let calls = RefCell::new(Vec::new());
        let n = |id, args: &[u64]| {
            calls.borrow_mut().push((id, args.to_vec()));
            Some([u64::from(args == hint), 0, 0, 0])
        };
        assert!(request_collision(&n, terrain, hint));
        assert_eq!(calls.into_inner(), [
            (REQUEST_COLLISION_AT_COORD, terrain.to_vec()),
            (REQUEST_ADDITIONAL_COLLISION_AT_COORD, hint.to_vec()),
            (HAS_COLLISION_LOADED_AROUND_POSITION, terrain.to_vec()),
            (HAS_COLLISION_LOADED_AROUND_POSITION, hint.to_vec()),
        ]);
        assert!(!request_collision(&|_, _| None, terrain, hint));
    }

    #[test]
    fn landing_requires_consecutive_stable_ground_hits() {
        let mut previous = None;
        for sample in [None, Some(20.0), None, Some(20.0), Some(12.0), Some(12.25)] {
            assert_eq!(stable_ground(&mut previous, sample), None);
        }
        assert_eq!(stable_ground(&mut previous, Some(12.3)), Some(12.3));
    }

    #[test]
    fn distant_cell_loads_before_probing_or_moving() {
        let origin = [10.0, 20.0, 30.0];
        let at = scriptthread::v3([1250.0, 50.0, 40.0]);
        assert!(!needs_remote_focus(origin, 35.0, 45.0, GROUND_TIMEOUT, false));
        assert!(!needs_remote_focus(origin, 1250.0, 50.0, Duration::ZERO, false));
        assert!(!needs_remote_focus(origin, 1250.0, 50.0, FOCUS_DELAY, true));
        assert!(needs_remote_focus(origin, 1250.0, 50.0, FOCUS_DELAY, false));
        let owner = AtomicU64::new(0);
        let ready = std::cell::Cell::new(false);
        let mut previous = None;
        let calls = RefCell::new(Vec::new());
        let n = |id, args: &[u64]| {
            calls.borrow_mut().push(id);
            match id {
                crate::toggles::SET_FOCUS_POS_AND_VEL => assert_eq!(args, [at[0], at[1], 0, 0]),
                IS_FOCUS_SET | IS_LOAD_SCENE_ACTIVE | REQUEST_COLLISION_AT_COORD
                    | REQUEST_ADDITIONAL_COLLISION_AT_COORD | HAS_COLLISION_LOADED_AROUND_POSITION
                    | crate::toggles::CLEAR_FOCUS => {}
                _ => panic!("unexpected write before stable collision"),
            }
            Some([u64::from(id == HAS_COLLISION_LOADED_AROUND_POSITION && ready.get()), 0, 0, 0])
        };
        assert!(start_ground_focus(&n, &owner, 7, at, false));
        let cold = loaded_ground(&n, at, at, 72.0, 1000.0, |_| panic!("unloaded ground probe"));
        assert_eq!(stable_ground(&mut previous, cold), None);
        ready.set(true);
        for expected in [None, Some(14.5)] {
            let hit = loaded_ground(&n, at, at, 72.0, 1000.0, |height| {
                assert_eq!(height, 72.0);
                Some(14.5)
            });
            assert_eq!(stable_ground(&mut previous, hit), expected);
        }
        release_ground_focus(&n, &owner, 7, || false);
        release_ground_focus(&n, &owner, 7, || false);
        assert_eq!(calls.borrow().iter().filter(|&&id| id == crate::toggles::CLEAR_FOCUS).count(), 1);
        assert_eq!(owner.load(Ordering::Acquire), 0);
    }

    #[test]
    fn remote_focus_respects_other_owners_and_unavailable_checks() {
        let owner = AtomicU64::new(0);
        let at = [11, 12];
        for (blocked, scene, focus) in [
            (true, Some(0), Some(0)), (false, Some(1), Some(0)), (false, Some(0), Some(1)),
            (false, None, Some(0)), (false, Some(0), None),
        ] {
            let n = |id, _: &[u64]| match id {
                IS_LOAD_SCENE_ACTIVE => scene.map(|v| [v, 0, 0, 0]),
                IS_FOCUS_SET => focus.map(|v| [v, 0, 0, 0]),
                _ => panic!("must not take or clear an occupied focus"),
            };
            assert!(!start_ground_focus(&n, &owner, 1, at, blocked));
            release_ground_focus(&n, &owner, 1, || false);
        }
        let n = |_, _: &[u64]| panic!("late cleanup must leave newer focus untouched");
        owner.store(2, Ordering::Release);
        release_ground_focus(&n, &owner, 1, || false);
        assert_eq!(owner.load(Ordering::Acquire), 2);
        assert!(!start_ground_focus(&n, &owner, 3, at, false));
        owner.store(0, Ordering::Release);
        release_ground_focus(&n, &owner, 2, || false);
    }

    #[test]
    fn delayed_cleanup_yields_to_a_new_scene_or_camera() {
        let owner = AtomicU64::new(0);
        let busy = std::cell::Cell::new(true);
        let n = |id, _: &[u64]| match id {
            IS_LOAD_SCENE_ACTIVE => Some([u64::from(busy.get()), 0, 0, 0]),
            IS_FOCUS_SET | crate::toggles::SET_FOCUS_POS_AND_VEL => Some([0; 4]),
            _ => panic!("must not clear a newer scene or camera"),
        };
        assert!(!start_ground_focus(&n, &owner, 5, [1, 2], false));
        busy.set(false);
        assert!(start_ground_focus(&n, &owner, 6, [1, 2], false));
        busy.set(true);
        release_ground_focus(&n, &owner, 6, || false);
        assert_eq!(owner.load(Ordering::Acquire), 0);
        busy.set(false);
        assert!(start_ground_focus(&n, &owner, 7, [1, 2], false));
        release_ground_focus(&n, &owner, 7, || true);
        assert_eq!(owner.load(Ordering::Acquire), 0);
    }

    #[test]
    fn distant_probe_tries_high_after_low_without_using_the_hint_as_ground() {
        let n = |_, _: &[u64]| Some([1, 0, 0, 0]);
        let mut heights = Vec::new();
        let sample = loaded_ground(&n, [1, 2], [1, 3], 72.0, 1000.0, |z| {
            heights.push(z);
            (z > 900.0).then_some(105.0)
        });
        assert_eq!(heights, [72.0, 1000.0]);
        assert_eq!(sample, Some(105.0));
        assert_eq!(loaded_ground(&n, [1, 2], [1, 3], 72.0, 1000.0, |_| None), None);
    }

    #[test]
    fn parse_old_and_new() {
        let s = super::parse("1.5,-2,3").unwrap();
        assert_eq!((s.p, s.heading, s.car), ([1.5, -2.0, 3.0], 0.0, false));
        let s = super::parse("1,2,3,90,1").unwrap();
        assert!(s.car && s.heading == 90.0);
        assert!(
            super::parse("1,2").is_none()
                && super::parse("a,b,c").is_none()
                && super::parse("NaN,1,2").is_none()
        );
    }

    #[test]
    fn named_slots_roundtrip() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        *super::SLOTS.lock().unwrap() = [const { None }; super::COUNT];
        super::set_pause_safe_teleport(true);
        assert!(!super::has_slot(0));
        assert_eq!(super::rename(0, "Test"), "empty slot");
        {
            let mut slots = super::SLOTS.lock().unwrap();
            slots[0] = Some(super::Slot {
                p: [10.0, 20.0, 30.0],
                heading: 45.0,
                car: false,
                name: String::new(),
            });
        }
        assert!(super::has_slot(0));
        assert_eq!(super::rename(0, "  Safe\nhouse\r "), "Slot 1 renamed");
        assert_eq!(super::label(0), "Safe house  (10, 20)");
        let saved = super::to_settings();
        assert!(saved.contains("slot1=10,20,30,45,0\n"));
        assert!(saved.contains("slot1_name=Safe house\n"));
        assert!(saved.contains("pause_safe_teleport=1\n"));
        {
            *super::SLOTS.lock().unwrap() = [const { None }; super::COUNT];
        }
        super::from_settings(&|k| {
            saved
                .lines()
                .find_map(|l| l.strip_prefix(k)?.strip_prefix('='))
                .map(str::to_string)
        });
        assert_eq!(super::label(0), "Safe house  (10, 20)");
        assert!(super::pause_safe_teleport());
        *super::SLOTS.lock().unwrap() = [const { None }; super::COUNT];
    }

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn deferred_queue_waits_while_paused_and_fires_after_settle() {
        let mut q = DeferredQueue::new();
        let settle = Duration::from_millis(350);
        let t0 = Instant::now();
        assert!(!q.is_pending());
        assert!(!q.enqueue("waypoint"));
        assert!(q.is_pending());
        assert_eq!(q.poll_ready(t0, true, settle), None);
        assert_eq!(q.poll_ready(t0 + Duration::from_secs(5), true, settle), None);

        let t1 = t0 + Duration::from_secs(6);
        assert_eq!(q.poll_ready(t1, false, settle), None);
        assert_eq!(q.poll_ready(t1 + Duration::from_millis(349), false, settle), None);
        assert_eq!(q.poll_ready(t1 + Duration::from_millis(350), false, settle), Some("waypoint"));
        assert!(!q.is_pending());
        assert_eq!(q.poll_ready(t1 + Duration::from_secs(1), false, settle), None);
    }

    #[test]
    fn deferred_queue_replaces_older_destination_and_resets_settle() {
        let mut q = DeferredQueue::new();
        let settle = Duration::from_millis(350);
        let t0 = Instant::now();
        assert!(!q.enqueue("slot1"));
        assert_eq!(q.poll_ready(t0, false, settle), None);
        // Newer teleport replaces older one and resets the settle timer.
        assert!(q.enqueue("slot2"));
        assert_eq!(q.poll_ready(t0 + Duration::from_millis(300), false, settle), None);
        assert_eq!(q.poll_ready(t0 + Duration::from_millis(500), false, settle), None);
        assert_eq!(q.poll_ready(t0 + Duration::from_millis(650), false, settle), Some("slot2"));
        assert!(!q.is_pending());
    }

    #[test]
    fn teleport_fallback_resumes_on_script_ticks_without_a_radio_source() {
        assert!(map_or_stalled(Some(true), || panic!("map state is authoritative")));
        assert!(!map_or_stalled(Some(false), || panic!("map state is authoritative")));
        assert!(!map_or_stalled(None, || None));
        let mut q = DeferredQueue::new();
        let now = Instant::now();
        q.enqueue("waypoint");
        let paused = |ms| map_or_stalled(None, || Some(Duration::from_millis(ms)));
        assert!(paused(601));
        assert_eq!(q.poll_ready(now, paused(601), UNPAUSE_SETTLE), None);
        let resumed = now + Duration::from_secs(2);
        assert_eq!(q.poll_ready(resumed, paused(10), UNPAUSE_SETTLE), None);
        assert_eq!(q.poll_ready(resumed + UNPAUSE_SETTLE, paused(15), UNPAUSE_SETTLE), Some("waypoint"));
    }

    #[test]
    fn deferred_queue_repause_resets_settle_delay() {
        let mut q = DeferredQueue::new();
        let settle = Duration::from_millis(350);
        let t0 = Instant::now();
        q.enqueue("location");
        assert_eq!(q.poll_ready(t0, false, settle), None);
        assert_eq!(q.poll_ready(t0 + Duration::from_millis(200), true, settle), None);
        let t1 = t0 + Duration::from_millis(500);
        assert_eq!(q.poll_ready(t1, false, settle), None);
        assert_eq!(q.poll_ready(t1 + Duration::from_millis(200), false, settle), None);
        assert_eq!(q.poll_ready(t1 + Duration::from_millis(350), false, settle), Some("location"));
    }

    #[test]
    fn deferred_queue_cancel_and_unload_prevent_execution() {
        let mut q = DeferredQueue::new();
        let settle = Duration::from_millis(350);
        let t0 = Instant::now();
        q.enqueue("undo");
        assert!(q.cancel());
        assert!(!q.cancel());
        assert!(!q.is_pending());
        assert_eq!(q.poll_ready(t0, false, settle), None);
        assert_eq!(q.poll_ready(t0 + Duration::from_secs(1), false, settle), None);

        q.enqueue("stopping_tp");
        let executed = RefCell::new(false);
        assert_eq!(
            tick_deferred_with(&mut q, t0, true, true, false, Duration::ZERO, |_| {
                *executed.borrow_mut() = true;
                Some("ran".into())
            }),
            None
        );
        assert!(!*executed.borrow());
        assert!(!q.is_pending());

        q.enqueue("disabled_tp");
        assert_eq!(
            tick_deferred_with(&mut q, t0, false, false, false, Duration::ZERO, |_| {
                *executed.borrow_mut() = true;
                Some("ran".into())
            }),
            None
        );
        assert!(!*executed.borrow());
        assert!(!q.is_pending());

        q.enqueue("live_tp");
        let res = tick_deferred_with(&mut q, t0, true, false, false, Duration::ZERO, |label| {
            *executed.borrow_mut() = true;
            Some(format!("executed:{label}"))
        });
        assert_eq!(res.as_deref(), Some("executed:live_tp"));
        assert!(*executed.borrow());
        assert!(!q.is_pending());
    }

    #[test]
    fn pause_safe_setting_roundtrip_and_disable_cancels_pending() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        super::set_pause_safe_teleport(true);
        assert!(super::pause_safe_teleport());

        super::queue_deferred(PendingTeleport::Up);
        assert!(super::has_deferred());
        // Turning the toggle off cancels any pending deferred teleport.
        super::set_pause_safe_teleport(false);
        assert!(!super::pause_safe_teleport());
        assert!(!super::has_deferred());

        let saved_off = super::to_settings();
        assert!(saved_off.contains("pause_safe_teleport=0\n"));

        // Missing key in older settings defaults back to ON.
        super::from_settings(&|_| None);
        assert!(super::pause_safe_teleport());

        super::from_settings(&|k| {
            saved_off
                .lines()
                .find_map(|l| l.strip_prefix(k)?.strip_prefix('='))
                .map(str::to_string)
        });
        assert!(!super::pause_safe_teleport());

        // Restore default ON and verify cancel_deferred().
        super::set_pause_safe_teleport(true);
        super::queue_deferred(PendingTeleport::Forward([10.0, 0.0]));
        assert!(super::has_deferred());
        assert!(super::cancel_deferred());
        assert!(!super::has_deferred());
        assert!(!super::cancel_deferred());
    }
}

static HISTORY: Mutex<Vec<Slot>> = Mutex::new(Vec::new());

type Native<'a> = &'a dyn Fn(u64, &[u64]) -> Option<[u64; 4]>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    player: [u64; 2],
    vehicle: Option<[u64; 2]>,
}

impl Target {
    // Keep both handle cells. A missing lookup or a player mid-entry must
    // never silently become an on-foot teleport.
    fn current(n: Native<'_>) -> Option<Self> {
        let [a, b, ..] = n(scriptthread::PLAYER_PED_ID, &[])?;
        let player = [a, b];
        if a == 0 || n(crate::world::DOES_ENTITY_EXIST, &player)?[0] & 0xff == 0 {
            return None;
        }
        let [v, w, ..] = n(GET_VEHICLE_PED_IS_USING, &[a, b, 0])?;
        let seated = n(scriptthread::IS_PED_SITTING_IN_ANY_VEHICLE, &player)?[0] & 0xff != 0;
        if seated != (v != 0) || (seated && n(crate::world::DOES_ENTITY_EXIST, &[v, w])?[0] & 0xff == 0) {
            return None;
        }
        Some(Self { player, vehicle: seated.then_some([v, w]) })
    }

    fn entity(self) -> [u64; 2] {
        self.vehicle.unwrap_or(self.player)
    }

    fn capture(self, n: Native<'_>) -> Option<Slot> {
        let h = self.entity();
        let p = scriptthread::to_v3(&n(scriptthread::GET_ENTITY_COORDS, &[h[0], h[1], 0])?);
        if !valid_position(p) {
            return None;
        }
        let heading = n(GET_ENTITY_HEADING, &h)
            .map(|r| f32::from_bits(r[0] as u32))
            .filter(|h| h.is_finite())
            .unwrap_or(0.0);
        Some(Slot { p, heading, car: self.vehicle.is_some(), name: String::new() })
    }
}

fn valid_position(p: [f32; 3]) -> bool {
    p.iter().all(|x| x.is_finite() && x.abs() < 1_000_000.0)
}

enum Destination {
    Ground { target: Target, at: [f32; 3], expires: Instant },
    Forward([f32; 2]),
    Up,
    Saved([f32; 3], f32),
}

// Resolve the current handles, capture the departure and place the same
// entity in one script tick. Never retry a failed move through a raw pointer.
fn move_now(n: Native<'_>, destination: Destination) -> Option<Slot> {
    let target = Target::current(n)?;
    let origin = target.capture(n)?;
    let [x, y, z] = origin.p;
    let (to, heading, ground) = match destination {
        Destination::Ground { target: expected, at, expires } => {
            if target != expected || Instant::now() >= expires {
                return None;
            }
            (at, None, true)
        }
        Destination::Forward([dx, dy]) => ([x + dx, y + dy, z], None, true),
        Destination::Up => ([x, y, z + 20.0], None, false),
        Destination::Saved(at, heading) => (at, Some(heading), true),
    };
    if !valid_position(to) {
        return None;
    }
    let [a, b] = target.entity();
    let [xy, z] = scriptthread::v3(to);
    n(scriptthread::SET_ENTITY_COORDS, &[a, b, xy, z, 0, 1, 1, 0, u64::from((-1.0f32).to_bits())])?;
    if let Some(h) = heading {
        n(SET_ENTITY_HEADING, &[a, b, u64::from(h.to_bits())]);
    }
    if ground && origin.car {
        n(scriptthread::SET_VEHICLE_ON_GROUND_PROPERLY, &[a, b, 0, 0, 0]);
    }
    Some(origin)
}

fn remember(history: &mut Vec<Slot>, slot: Slot) {
    history.insert(0, slot);
    history.truncate(COUNT);
}

fn teleport(destination: Destination, record: bool) -> Option<bool> {
    let origin = scriptthread::call_if_pending(move || {
        if crate::stopping() { return None; }
        move_now(&native, destination)
    }).flatten()?;
    let car = origin.car;
    if record {
        remember(&mut HISTORY.lock().unwrap_or_else(|p| p.into_inner()), origin);
    }
    Some(car)
}

pub fn relative_checked(forward: Option<[f32; 2]>) -> Result<bool, &'static str> {
    if let Some([dx, dy]) = forward
        && (!dx.is_finite() || !dy.is_finite())
    {
        return Err(tr("teleport failed"));
    }
    if should_defer() {
        queue_deferred(forward.map_or(PendingTeleport::Up, PendingTeleport::Forward));
        return Err(tr(DEFERRED_NOTICE));
    }
    cancel_deferred();
    teleport(forward.map_or(Destination::Up, Destination::Forward), true)
        .ok_or_else(|| tr("teleport failed"))
}

pub fn relative(forward: Option<[f32; 2]>) -> Option<bool> {
    relative_checked(forward).ok()
}

pub fn to_waypoint(g: &Game) -> Result<bool, &'static str> {
    if should_defer() {
        queue_deferred(PendingTeleport::Waypoint { game: *g });
        return Err(tr(DEFERRED_NOTICE));
    }
    cancel_deferred();
    let Some([x, y]) = crate::spawn::waypoint(g) else {
        return Err(tr("no waypoint set on the map"));
    };
    to_ground_now(g, x, y, 40.0)
}

pub fn to_objective(g: &Game) -> Result<bool, &'static str> {
    if should_defer() {
        queue_deferred(PendingTeleport::Objective { game: *g });
        return Err(tr(DEFERRED_NOTICE));
    }
    cancel_deferred();
    let Some([x, y, z]) = crate::spawn::route_end(&crate::spawn::MISSION_GPS_SLOTS) else {
        return Err(tr("no mission route on the GPS"));
    };
    to_ground_now(g, x, y, z)
}

fn stable_ground(previous: &mut Option<f32>, sample: Option<f32>) -> Option<f32> {
    let last = std::mem::replace(previous, sample);
    sample.filter(|z| last.is_some_and(|old| (old - z).abs() < 0.25))
}

fn request_collision(n: Native<'_>, terrain: [u64; 2], hint: [u64; 2]) -> bool {
    n(REQUEST_COLLISION_AT_COORD, &terrain);
    n(REQUEST_ADDITIONAL_COLLISION_AT_COORD, &hint);
    let loaded = |at: &[u64]| n(HAS_COLLISION_LOADED_AROUND_POSITION, at).is_some_and(|r| r[0] & 0xff != 0);
    loaded(&terrain) || (terrain != hint && loaded(&hint))
}

// The player stays at the origin while a remote cell loads. A streaming
// focus changes asset priority only. Never start, stop or replace a scene.
static NEXT_GROUND_FOCUS: AtomicU64 = AtomicU64::new(1);
static GROUND_FOCUS: AtomicU64 = AtomicU64::new(0);

fn streaming_idle(n: Native<'_>, id: u64) -> bool {
    n(id, &[]).is_some_and(|r| r[0] & 0xff == 0)
}

fn focus_protected() -> bool {
    crate::toggles::is_on(crate::toggles::FREECAM)
        || crate::director::ghost_on()
        || crate::worldtime::in_mission_or_cutscene_on_script_thread()
}

// All focus writes and handoffs run serially on the script thread.
fn start_ground_focus(n: Native<'_>, owner: &AtomicU64, id: u64, terrain: [u64; 2], protected: bool) -> bool {
    if protected || id == 0 || owner.load(Ordering::Acquire) != 0
        || !streaming_idle(n, IS_LOAD_SCENE_ACTIVE) || !streaming_idle(n, IS_FOCUS_SET)
    {
        return false;
    }
    if n(crate::toggles::SET_FOCUS_POS_AND_VEL, &[terrain[0], terrain[1], 0, 0]).is_none() {
        return false;
    }
    owner.store(id, Ordering::Release);
    true
}

fn ground_focus_interrupted(id: u64) -> bool {
    GROUND_FOCUS.load(Ordering::Acquire) != id || focus_protected() || !streaming_idle(&native, IS_LOAD_SCENE_ACTIVE)
}

fn release_ground_focus(n: Native<'_>, owner: &AtomicU64, id: u64, protected: impl FnOnce() -> bool) {
    // Drop our token even when the game took over during a pause. A delayed
    // cleanup must never clear a later scene's streaming request.
    if id != 0 && owner.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire).is_ok()
        && !protected() && streaming_idle(n, IS_LOAD_SCENE_ACTIVE)
    {
        n(crate::toggles::CLEAR_FOCUS, &[]);
    }
}

pub(crate) fn camera_took_focus() {
    GROUND_FOCUS.store(0, Ordering::Release);
}

pub(crate) fn release_ground_focus_on_shutdown() {
    release_ground_focus(&native, &GROUND_FOCUS, GROUND_FOCUS.load(Ordering::Acquire), focus_protected);
}

struct GroundFocus(u64);

impl Drop for GroundFocus {
    fn drop(&mut self) {
        let id = self.0;
        if id != 0 {
            // Cleanup must survive a pause, even if a pending request times out.
            // The token prevents a delayed clear from affecting another owner.
            let _ = scriptthread::submit(move || release_ground_focus(&native, &GROUND_FOCUS, id, focus_protected));
        }
    }
}

fn needs_remote_focus(origin: [f32; 3], x: f32, y: f32, elapsed: Duration, had_hit: bool) -> bool {
    !had_hit && elapsed >= FOCUS_DELAY && (origin[0] - x).hypot(origin[1] - y) > 100.0
}

fn loaded_ground(n: Native<'_>, terrain: [u64; 2], near: [u64; 2], low: f32, high: f32,
    mut probe: impl FnMut(f32) -> Option<f32>) -> Option<f32> {
    // Calling the script probe over an unstreamed cell can fault.
    if !request_collision(n, terrain, near) {
        return None;
    }
    probe(low).or_else(|| probe(high))
}

fn defer_ground(g: &Game, x: f32, y: f32, hint: f32) -> &'static str {
    let mut q = DEFERRED.lock().unwrap_or_else(|p| p.into_inner());
    if !q.is_pending() {
        q.enqueue(PendingTeleport::Ground { game: *g, x, y, hint });
        HAS_DEFERRED.store(true, Ordering::Release);
    }
    tr(DEFERRED_NOTICE)
}

/// Only two consecutive real collision hits authorize a move.
pub fn to_ground(g: &Game, x: f32, y: f32, hint: f32) -> Result<bool, &'static str> {
    if !valid_position([x, y, hint]) {
        return Err(tr("teleport failed"));
    }
    if should_defer() {
        queue_deferred(PendingTeleport::Ground { game: *g, x, y, hint });
        return Err(tr(DEFERRED_NOTICE));
    }
    cancel_deferred();
    to_ground_now(g, x, y, hint)
}

fn to_ground_now(g: &Game, x: f32, y: f32, hint: f32) -> Result<bool, &'static str> {
    let failed = tr("teleport failed");
    let cancelled = tr("Cancelled");
    let missing = tr("No ground collision found");
    if !valid_position([x, y, hint]) {
        return Err(failed);
    }
    let (target, origin) = scriptthread::call(|| {
        let target = Target::current(&native)?;
        Some((target, target.capture(&native)?.p))
    }).flatten().ok_or(failed)?;
    let from_z = hint.max(200.0) + 800.0;
    // The heightmap is only a hint for streaming, never a landing height.
    let z = crate::spawn::engine_ground_z(g, x, y, from_z, true)
        .filter(|&z| valid_position([x, y, z]))
        .unwrap_or(hint);
    let terrain = scriptthread::v3([x, y, z]);
    let start = Instant::now();
    let expires = start + GROUND_TIMEOUT;
    let mut focus = GroundFocus(0);
    let mut last_focus_attempt = start;
    let mut focused = false;
    let mut hits = 0usize;
    let mut attempts = 0usize;
    let mut previous = None;
    let game = *g;
    loop {
        if should_defer() {
            return Err(defer_ground(g, x, y, hint));
        }
        if Instant::now() >= expires {
            crate::log!("positions: ground lookup failed after {attempts} checks, {hits} hits, remote focus={focused}");
            return Err(missing);
        }
        let near = scriptthread::v3([x, y, previous.unwrap_or(hint)]);
        let probe_z = previous.unwrap_or(z) + 32.0;
        let try_focus = !focused && needs_remote_focus(origin, x, y, last_focus_attempt.elapsed(), previous.is_some());
        if try_focus {
            focus.0 = NEXT_GROUND_FOCUS.fetch_add(1, Ordering::Relaxed);
            last_focus_attempt = Instant::now();
        }
        let id = focus.0;
        let (sample, owns_focus) = scriptthread::call_if_pending(move || {
            if crate::stopping() || Instant::now() >= expires || Target::current(&native) != Some(target) {
                return Err(cancelled);
            }
            if should_defer() {
                return Err(defer_ground(&game, x, y, hint));
            }
            if focused && ground_focus_interrupted(id) {
                return Err(cancelled);
            }
            let active = focused || (try_focus && scriptthread::has_native(crate::toggles::CLEAR_FOCUS)
                && start_ground_focus(&native, &GROUND_FOCUS, id, terrain, focus_protected()));
            let sample = loaded_ground(&native, terrain, near, probe_z, from_z,
                |height| crate::spawn::script_ground_z(x, y, height));
            Ok((sample, active))
        }).ok_or(cancelled)??;
        focused = owns_focus;
        attempts += 1;
        let sample = sample.or_else(|| crate::spawn::exact_landing_z(g, x, y, probe_z, from_z))
            .filter(|&hit| valid_position([x, y, hit]));
        hits += usize::from(sample.is_some());
        if let Some(z) = stable_ground(&mut previous, sample) {
            let destination = Destination::Ground { target, at: [x, y, z + 1.2], expires };
            let departure = scriptthread::call_if_pending(move || {
                if crate::stopping() || (focused && ground_focus_interrupted(id)) {
                    return Err(cancelled);
                }
                if should_defer() {
                    return Err(defer_ground(&game, x, y, hint));
                }
                let result = move_now(&native, destination).ok_or(failed)?;
                release_ground_focus(&native, &GROUND_FOCUS, id, focus_protected);
                Ok(result)
            }).ok_or(cancelled)??;
            let car = departure.car;
            remember(&mut HISTORY.lock().unwrap_or_else(|p| p.into_inner()), departure);
            crate::log!("positions: landed after {attempts} ground checks, remote focus={focused}");
            return Ok(car);
        }
        if !crate::nap(Duration::from_millis(75)) {
            return Err(cancelled);
        }
    }
}

pub fn history_len() -> usize {
    HISTORY.lock().unwrap_or_else(|p| p.into_inner()).len()
}
pub fn history_label(k: usize) -> String {
    let h = HISTORY.lock().unwrap_or_else(|p| p.into_inner());
    h.get(k).map_or_else(
        || tr("No teleport history").into(),
        |s| {
            format!(
                "{}  ({:.0}, {:.0}, {:.0}) {}",
                k + 1,
                s.p[0],
                s.p[1],
                s.p[2],
                if s.car { tr("(car)") } else { "" }
            )
        },
    )
}

pub fn undo(k: usize) -> String {
    let Some(s) = HISTORY
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(k)
        .cloned()
    else {
        return tr("No teleport history").into();
    };
    if !valid_position(s.p) {
        return tr("teleport failed").into();
    }
    if should_defer() {
        queue_deferred(PendingTeleport::Undo { index: k, slot: s });
        return tr(DEFERRED_NOTICE).into();
    }
    cancel_deferred();
    if teleport(Destination::Saved(s.p, s.heading), false).is_none() {
        return tr("teleport failed").into();
    }
    let mut h = HISTORY.lock().unwrap_or_else(|p| p.into_inner());
    consume(&mut h, k, &s);
    tr("Returned to previous position").into()
}

fn consume(h: &mut Vec<Slot>, k: usize, target: &Slot) {
    if h.get(k) == Some(target) {
        h.drain(..=k);
    }
}

#[test]
fn history_is_bounded_and_newest_first() {
    let mut h = Vec::new();
    for i in 0..15 {
        remember(&mut h, parse(&format!("{i},1,2,90,1")).unwrap());
    }
    assert_eq!(h.len(), 10);
    assert_eq!((h[0].p[0], h[9].p[0]), (14., 5.));
    let target = h[3].clone();
    consume(&mut h, 0, &target);
    assert_eq!(h.len(), 10);
    consume(&mut h, 3, &target);
    assert_eq!(h.len(), 6);
    assert_eq!(h[0].p[0], 10.);
}
