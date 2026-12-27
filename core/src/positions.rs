use crate::lang::tr;
use crate::locate::Game;
use crate::scriptthread::{self, native};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const COUNT: usize = 10;
const GET_ENTITY_HEADING: u64 = 0x91D0_AAF8_3DCF_226A;
const SET_ENTITY_HEADING: u64 = 0xBA3B_9AE4_30D4_63F9;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const REQUEST_COLLISION_AT_COORD: u64 = 0x9D5F_CC36_F5C8_DF0E;
const REQUEST_ADDITIONAL_COLLISION_AT_COORD: u64 = 0xAF2E_76B0_7C57_28E9;
const HAS_COLLISION_LOADED_AROUND_POSITION: u64 = 0xEC63_BA54_9404_23B9;

#[derive(Clone, PartialEq)]
struct Slot {
    p: [f32; 3],
    heading: f32,
    car: bool,
    pub name: String,
}

static SLOTS: Mutex<[Option<Slot>; COUNT]> = Mutex::new([const { None }; COUNT]);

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
    SLOTS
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
        .collect()
}

pub fn from_settings(get: &dyn Fn(&str) -> Option<String>) {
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
        *super::SLOTS.lock().unwrap() = [const { None }; super::COUNT];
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

pub fn relative(forward: Option<[f32; 2]>) -> Option<bool> {
    teleport(forward.map_or(Destination::Up, Destination::Forward), true)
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

/// Stream collision at the destination without taking over camera focus or
/// a mission's scene load. Only two consecutive real hits authorize a move.
pub fn to_ground(g: &Game, x: f32, y: f32, hint: f32) -> Result<bool, &'static str> {
    let failed = tr("teleport failed");
    let cancelled = tr("Cancelled");
    let missing = tr("No ground collision found");
    if !valid_position([x, y, hint]) {
        return Err(failed);
    }
    let target = scriptthread::call(|| Target::current(&native)).flatten().ok_or(failed)?;
    let expires = Instant::now() + Duration::from_secs(6);
    let from_z = hint.max(200.0) + 800.0;
    // The heightmap is only a hint for streaming, never a landing height.
    let z = crate::spawn::engine_ground_z(g, x, y, from_z, true)
        .filter(|&z| valid_position([x, y, z]))
        .unwrap_or(hint);
    let terrain = scriptthread::v3([x, y, z]);
    let mut previous = None;
    loop {
        if Instant::now() >= expires {
            return Err(missing);
        }
        let near = scriptthread::v3([x, y, previous.unwrap_or(hint)]);
        let sample = scriptthread::call_if_pending(move || {
            if crate::stopping() || Instant::now() >= expires || Target::current(&native) != Some(target) {
                return Err(cancelled);
            }
            // The ground native can fault over unstreamed terrain.
            Ok(if request_collision(&native, terrain, near) {
                crate::spawn::script_ground_z(x, y, from_z)
            } else {
                None
            })
        }).ok_or(cancelled)??;
        let sample = sample.or_else(|| crate::spawn::engine_ground_z(g, x, y, from_z, false));
        if let Some(z) = stable_ground(&mut previous, sample) {
            let destination = Destination::Ground { target, at: [x, y, z + 1.2], expires };
            return teleport(destination, true).ok_or(failed);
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
