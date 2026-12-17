//! The menu reads a snapshot. Only explicit actions cross to the game threads.
use crate::{lang::tr, locate::Game, spawn};
use std::sync::{LazyLock, Mutex, MutexGuard};

#[derive(Default)]
struct Choice {
    items: Vec<(u32, String)>,
    index: usize,
}
impl Choice {
    fn paint(palette: spawn::PaintPalette, rgb: impl Fn(u32) -> Option<[u8; 3]>) -> Self {
        let index = palette.hashes.iter().position(|&h| Some(h) == palette.fitted).unwrap_or(0);
        let items = palette.hashes.into_iter().map(|h| {
            let name = rgb(h).map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}")).unwrap_or_default();
            (h, name)
        }).collect();
        Self { items, index }
    }

    fn selected(&self) -> Option<u32> {
        self.items.get(self.index).map(|p| p.0)
    }
    fn value(&self) -> String {
        self.items.get(self.index).map_or_else(
            || tr("Unavailable").into(),
            |(_, name)| {
                let count = format!("{}/{}", self.index + 1, self.items.len());
                if name.starts_with('#') {
                    name.clone()
                } else if name.is_empty() {
                    count
                } else {
                    format!("{name}  {count}")
                }
            },
        )
    }
}
struct Slot {
    key: u32,
    original: Option<u32>,
    current: Option<u32>,
    parts: Choice,
}
#[derive(Default)]
struct Workshop {
    vehicle: u64,
    generation: u32,
    model: u64,
    name: String,
    slots: Vec<Slot>,
    slot: usize,
    colour: Choice,
    finish: Choice,
}
static STATE: LazyLock<Mutex<Workshop>> = LazyLock::new(Default::default);
fn state() -> MutexGuard<'static, Workshop> {
    STATE.lock().unwrap_or_else(|p| p.into_inner())
}
static SPEED: Mutex<usize> = Mutex::new(5);

// Item zero is reserved for the slot's own label. Item names are scoped to
// their recorded slot so unrelated items never inherit a label by ID alone.
fn part_name(slot: u32, item: u32) -> Option<&'static str> {
    type Names = std::collections::HashMap<(u32, u32), &'static str>;
    static NAMES: LazyLock<Names> = LazyLock::new(|| {
        include_str!("../../resources/shipped/workshop.tsv")
            .lines()
            .filter_map(|line| {
                let mut fields = line.splitn(3, '\t');
                let key = u32::from_str_radix(fields.next()?, 16).ok()?;
                let id = u32::from_str_radix(fields.next()?, 16).ok()?;
                Some(((key, id), fields.next()?))
            })
            .collect()
    });
    NAMES.get(&(slot, item)).copied()
}

fn groups(list: &[(u32, u32)], installed: &[(u32, u32)]) -> Vec<Slot> {
    let mut groups = std::collections::BTreeMap::new();
    for &(item, key) in list {
        if item == 0 || item == spawn::ADVANCED_TRACKER || spawn::NO_RANDOM_SLOTS.contains(&key) {
            continue;
        }
        groups
            .entry(key)
            .or_insert_with(std::collections::BTreeSet::new)
            .insert(item);
    }
    let mut slots: Vec<_> = groups
        .into_iter()
        .filter_map(|(key, items)| {
            let mut found = installed.iter().filter(|x| x.1 == key).map(|x| x.0);
            let original = found.next();
            if found.next().is_some() || original.is_some_and(|x| !items.contains(&x)) {
                return None;
            }
            let mut parts = Choice::default();
            for item in items {
                if Some(item) == original {
                    parts.index = parts.items.len()
                }
                let label = part_name(key, item).or_else(|| part_name(key, 0)).unwrap_or("");
                parts.items.push((item, label.to_owned()));
            }
            Some(Slot {
                key,
                original,
                current: original,
                parts,
            })
        })
        .collect();
    slots.sort_by_key(|s| s.key != spawn::LIVERY_SLOT);
    slots
}
fn active(g: &Game, (vehicle, generation, model): (u64, u32, u64)) -> bool {
    vehicle != 0
        && spawn::entity_generation(g, 2, vehicle) == Some(generation)
        && spawn::vehicle_model_hash(vehicle) == Some(model)
        && crate::toggles::current_vehicle(g, vec![vehicle]) == Some(vehicle)
}
impl Workshop {
    fn identity(&self) -> (u64, u32, u64) {
        (self.vehicle, self.generation, self.model)
    }
    fn retain_originals(&mut self, old: &Self) {
        if self.identity() != old.identity() {
            return;
        }
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if let Some(previous) = old.slots.iter().find(|s| s.key == slot.key) {
                slot.original = previous.original;
                if old.slots.get(old.slot).is_some_and(|s| s.key == slot.key) {
                    self.slot = index
                }
            }
        }
    }
    fn unavailable(&self, i: usize) -> Option<&'static str> {
        if self.vehicle == 0 {
            return Some(tr("Load first"));
        }
        let slot = self.slots.get(self.slot);
        match i {
            268..=271 if slot.is_none() => Some(tr("No parts")),
            270 if slot.is_some_and(|s| s.parts.selected() == s.current) => Some(tr("Fitted")),
            271 if slot.is_some_and(|s| s.original == s.current) => Some(tr("Unchanged")),
            272 | 273 if self.colour.items.is_empty() => Some(tr("Unavailable")),
            274 | 275 if self.finish.items.is_empty() => Some(tr("Unavailable")),
            _ => None,
        }
    }

    fn range(&self, i: usize) -> (usize, usize) {
        match i {
            268 => (self.slot, self.slots.len()),
            269 => self
                .slots
                .get(self.slot)
                .map_or((0, 0), |s| (s.parts.index, s.parts.items.len())),
            272 => (self.colour.index, self.colour.items.len()),
            274 => (self.finish.index, self.finish.items.len()),
            _ => (0, 0),
        }
    }
    fn value(&self, i: usize) -> String {
        if self.vehicle == 0 {
            return tr("Load first").into();
        }
        match i {
            267 => self.name.clone(),
            268 => self.slots.get(self.slot).map_or_else(
                || tr("Unavailable").into(),
                |s| {
                    let what = if s.key == spawn::LIVERY_SLOT {
                        tr("Liveries")
                    } else {
                        part_name(s.key, 0).unwrap_or_else(|| tr("Slot"))
                    };
                    format!("{what} {}/{}", self.slot + 1, self.slots.len())
                },
            ),
            269 => self.slots.get(self.slot).map_or_else(
                || tr("Unavailable").into(),
                |s| {
                    let mut v = s.parts.value();
                    if s.parts.selected() == s.current {
                        v.push_str(" *")
                    }
                    v
                },
            ),
            272 => self.colour.value(),
            _ => self.finish.value(),
        }
    }
}
fn speed() -> usize {
    *SPEED.lock().unwrap_or_else(|p| p.into_inner())
}
pub fn label(i: usize, name: &str) -> String {
    let value = if i == 276 {
        format!("{} km/h", (speed() + 1) * 10)
    } else {
        state().value(i)
    };
    format!("{name}: {value}")
}
pub fn colour_value() -> String {
    state().colour.value()
}
pub fn slider(i: usize) -> Option<(Option<usize>, usize)> {
    let (at, n) = if i == 276 {
        (speed(), 30)
    } else {
        state().range(i)
    };
    (n > 1).then_some((Some(at), n))
}
fn next(at: usize, n: usize, right: bool) -> usize {
    if right {
        (at + 1) % n
    } else {
        (at + n - 1) % n
    }
}
pub fn step(i: usize, right: bool) -> String {
    if i == 276 {
        let mut k = SPEED.lock().unwrap_or_else(|p| p.into_inner());
        *k = next(*k, 30, right);
        return format!("{} km/h", (*k + 1) * 10);
    }
    let mut w = state();
    let (at, n) = w.range(i);
    if n > 0 {
        let k = next(at, n, right);
        match i {
            268 => w.slot = k,
            269 => {
                let slot = w.slot;
                w.slots[slot].parts.index = k
            }
            272 => w.colour.index = k,
            _ => w.finish.index = k,
        }
    }
    w.value(i)
}
fn load(g: &Game) -> Option<Workshop> {
    let pos = crate::game::world_position(crate::game::player_ped(g).ok()?)?;
    let vehicle =
        crate::toggles::current_vehicle(g, spawn::vehicles_near(g, [pos[0], pos[1]], 25.))?;
    let generation = spawn::entity_generation(g, 2, vehicle)?;
    let model = spawn::vehicle_model_hash(vehicle).filter(|m| *m != 0)?;
    let name = crate::vehicles::name_by_hash(model).unwrap_or_else(|| tr("Current vehicle").into());
    let mut w = Workshop {
        vehicle,
        generation,
        model,
        name,
        ..Default::default()
    };
    let installed = spawn::installed(g, vehicle);
    if !installed.is_empty()
        && let Some(list) = spawn::appearance(g).get(&model)
    {
        w.slots = groups(list, &installed);
        if let Some(slot) = w.slots.first_mut().filter(|s| s.key == spawn::LIVERY_SLOT) {
            let decals = spawn::liveries(g, model);
            for (id, name) in &mut slot.parts.items {
                if part_name(slot.key, *id).is_none()
                    && let Some((_, decal)) = decals.iter().find(|x| x.0 == *id)
                {
                    *name = if *decal { tr("Decal") } else { tr("Livery") }.into();
                }
            }
        }
    }
    let colours: std::collections::HashMap<_, _> = spawn::paint_colours(g)
        .into_iter()
        .map(|(_, hash, rgb)| (hash, rgb))
        .collect();
    w.colour = Choice::paint(spawn::workshop_palette(g, vehicle, generation, 0x38), |h| colours.get(&h).copied());
    w.finish = Choice::paint(spawn::workshop_palette(g, vehicle, generation, 0x20), |_| None);
    active(g, w.identity()).then_some(w)
}
pub fn unavailable(i: usize) -> Option<&'static str> {
    state().unavailable(i)
}
pub fn run(g: &Game, i: usize, paint_studio: bool) -> String {
    match i {
        267 => {
            let Some(mut w) = load(g) else {
                return tr("Get in a vehicle first").into();
            };
            let msg = if paint_studio {
                format!("{} - {} {} · {} {}", w.name, tr("Colours"), w.colour.items.len(), tr("Finishes"), w.finish.items.len())
            } else {
                format!("{} - {} {}", w.name, w.slots.len(), tr("part slots"))
            };
            let mut current = state();
            w.retain_originals(&current);
            *current = w;
            return msg;
        }
        276 | 268 | 269 | 272 | 274 => return step(i, true),
        277 => return crate::car::forward_speed((speed() as u32 + 1) * 10),
        278 => return crate::car::forward_speed(0),
        _ => {}
    }
    apply(g, i).into()
}

// Snapshot just the requested edit. Keep the menu readable during game-thread calls.
fn apply(g: &Game, i: usize) -> &'static str {
    let (identity, selection) = {
        let w = state();
        if let Some(why) = w.unavailable(i) {
            return why;
        }
        let selection = match i {
            273 => Edit::Paint(0x38, w.colour.selected()),
            275 => Edit::Paint(0x20, w.finish.selected()),
            270 | 271 => {
                let Some(slot) = w.slots.get(w.slot) else {
                    return tr("Unavailable");
                };
                Edit::Part(
                    slot.key,
                    slot.current,
                    if i == 271 {
                        slot.original
                    } else {
                        slot.parts.selected()
                    },
                )
            }
            _ => return tr("Unavailable"),
        };
        (w.identity(), selection)
    };
    let (v, generation, _) = identity;
    if !active(g, identity) {
        return tr("Load the current vehicle first");
    }
    let (key, current, target) = match selection {
        Edit::Paint(stride, hash) => {
            return if hash
                .and_then(|h| spawn::respray_checked(g, v, generation, stride, Some(h), true))
                .is_some()
            {
                tr("Applied")
            } else {
                tr("Paint unavailable for this combination")
            };
        }
        Edit::Part(key, current, target) => (key, current, target),
    };
    if !matches_slot(&spawn::installed(g, v), key, current) || !active(g, identity) {
        return tr("Parts changed, reload the vehicle");
    }
    let ok = match (target, current) {
        (Some(h), _) => spawn::install_item_checked(g, v, generation, h),
        (None, Some(fitted)) => spawn::clear_slot_checked(g, v, generation, key, Some(fitted)) == 1,
        _ => false,
    };
    if !ok
        || !matches_slot(&spawn::installed(g, v), key, target)
        || spawn::entity_generation(g, 2, v) != Some(generation)
    {
        return tr("Change unconfirmed, reload the vehicle");
    }
    let mut w = state();
    if w.identity() == identity
        && let Some(s) = w.slots.iter_mut().find(|s| s.key == key)
    {
        s.current = target;
        if i == 271
            && let Some(k) = s.parts.items.iter().position(|x| Some(x.0) == target)
        {
            s.parts.index = k
        }
    }
    tr("Applied")
}
enum Edit {
    Paint(u64, Option<u32>),
    Part(u32, Option<u32>, Option<u32>),
}
fn matches_slot(items: &[(u32, u32)], key: u32, wanted: Option<u32>) -> bool {
    !items.is_empty() && items.iter().filter(|x| x.1 == key).map(|x| x.0).eq(wanted)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paint_starts_on_fitted_hash_and_keeps_unknown_colours_browsable() {
        let palette = spawn::PaintPalette { hashes: vec![1, 2, 3], fitted: Some(3) };
        let mut choice = Choice::paint(palette, |h| (h != 2).then_some([0, 170, 255]));
        assert_eq!(choice.selected(), Some(3));
        assert_eq!(choice.value(), "#00AAFF");
        choice.index = 1;
        assert_eq!(choice.value(), "2/3");
        choice.index = 0;
        assert_eq!(choice.value(), "#00AAFF");
    }
    #[test]
    fn paint_falls_back_to_first_shared_choice_or_none() {
        for fitted in [None, Some(99)] {
            let palette = spawn::PaintPalette { hashes: vec![8, 4], fitted };
            let choice = Choice::paint(palette, |_| None);
            assert_eq!(choice.selected(), Some(8));
            assert_eq!(choice.value(), "1/2");
        }
        assert_eq!(Choice::paint(Default::default(), |_| None).selected(), None);
    }
    #[test]
    fn workshop_catalog_has_unique_keys_and_named_slots() {
        let mut keys = std::collections::HashSet::new();
        for line in include_str!("../../resources/shipped/workshop.tsv").lines() {
            let mut fields = line.split('\t');
            let slot = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
            let item = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
            let label = fields.next().unwrap();
            assert!(!label.trim().is_empty() && fields.next().is_none(), "{line}");
            assert!(keys.insert((slot, item)), "duplicate workshop key: {line}");
            assert!(part_name(slot, 0).is_some(), "unnamed slot: {line}");
            assert_eq!(part_name(slot, item), Some(label));
        }
    }
    #[test]
    fn part_names_require_the_correct_slot() {
        let rim = crate::garage::joaat("vehiclemod_rim_street_029");
        let bumper = crate::garage::joaat("bumper_f");
        assert_eq!(part_name(0x5fbd8e4d, rim), Some("Street 029"));
        assert_eq!(part_name(bumper, rim), None);
        assert_eq!(part_name(bumper, 0), Some("Front Bumper"));
        assert_eq!(part_name(1, 0), None);
    }
    #[test]
    fn protected_and_ambiguous_slots_are_hidden() {
        let list = [
            (5, 1),
            (4, 1),
            (4, 1),
            (9, spawn::LIVERY_SLOT),
            (7, 0),
            (11, spawn::TRACKER_SLOT),
            (3, 2),
            (4, 3),
            (spawn::ADVANCED_TRACKER, 4),
        ];
        let s = groups(&list, &[(5, 1), (3, 2), (8, 2), (8, 3)]);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].key, spawn::LIVERY_SLOT);
        assert_eq!(s[1].parts.items.len(), 2);
        assert_eq!(s[1].parts.selected(), Some(5));
        assert_eq!(s[1].original, Some(5));
    }
    #[test]
    fn reload_keeps_restore_point_only_for_same_vehicle() {
        let car = |generation, part| Workshop {
            vehicle: 7,
            generation,
            model: 8,
            slots: groups(&[(4, 1), (5, 1)], &[(part, 1)]),
            ..Default::default()
        };
        let original = car(1, 4);
        let mut refreshed = car(1, 5);
        refreshed.retain_originals(&original);
        assert_eq!(refreshed.slots[0].original, Some(4));
        assert_eq!(refreshed.slots[0].current, Some(5));
        assert_eq!(refreshed.unavailable(271), None);
        assert!(refreshed.unavailable(270).is_some());
        let mut reused = car(2, 5);
        reused.retain_originals(&original);
        assert_eq!(reused.slots[0].original, Some(5));
        assert!(reused.unavailable(271).is_some());
    }
    #[test]
    fn missing_or_ambiguous_snapshot_cannot_confirm_a_change() {
        assert!(!matches_slot(&[], 1, None));
        assert!(!matches_slot(&[(3, 1), (4, 1)], 1, Some(3)));
        assert!(matches_slot(&[(3, 2)], 1, None));
        assert!(matches_slot(&[(3, 2), (4, 1)], 1, Some(4)));
    }
    #[test]
    fn browse_wraps_both_ways() {
        assert_eq!(next(0, 3, false), 2);
        assert_eq!(next(2, 3, true), 0);
        assert_eq!(next(0, 1, false), 0);
    }
}
