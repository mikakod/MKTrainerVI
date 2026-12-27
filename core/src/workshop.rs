//! The menu reads a snapshot. The worker thread syncs the active vehicle while a workshop page is open; explicit actions apply edits on the game threads.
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
    detached: bool,
    parts_pending: bool,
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
        // Local labels may extend the menu, but never add a slot or part.
        static LOCAL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let local = LOCAL.get_or_init(|| {
            crate::log::beside("workshop.tsv")
                .and_then(|path| crate::model_names::read_limited(&path, 4 << 20))
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .unwrap_or_default()
        });
        include_str!("../../resources/shipped/workshop.tsv")
            .lines().chain(local.lines())
            .filter_map(|line| {
                let mut fields = line.splitn(3, '\t');
                let key = u32::from_str_radix(fields.next()?, 16).ok()?;
                let id = u32::from_str_radix(fields.next()?, 16).ok()?;
                let label = fields.next()?.trim();
                (!label.is_empty() && label.len() <= 128 && !label.chars().any(char::is_control))
                    .then_some(((key, id), label))
            })
            .collect()
    });
    NAMES.get(&(slot, item)).copied().or_else(|| {
        if slot != 0x5fbd8e4d || item == 0 { return None; }
        // Regular numbered rim IDs can be labelled without a list of parts.
        static RIMS: LazyLock<std::collections::HashMap<u32, String>> = LazyLock::new(|| {
            let mut labels = std::collections::HashMap::new();
            for (key, family) in [("street", "Street"), ("muscle", "Muscle"), ("sports", "Sports"),
                ("lowrider", "Lowrider"), ("retro", "Retro"), ("industrial", "Industrial")] {
                for n in 1..=99 {
                    let token = format!("vehiclemod_rim_{key}_{n:03}");
                    labels.insert(crate::garage::joaat(&token), format!("{family} {n:03}"));
                }
            }
            labels
        });
        RIMS.get(&item).map(String::as_str)
    })
}

fn groups(list: &[(u32, u32)], installed: &[(u32, u32)]) -> Vec<Slot> {
    let mut groups = std::collections::BTreeMap::new();
    for &(item, key) in list {
        if item == 0 || item == spawn::ADVANCED_TRACKER || spawn::is_blocked_part_slot(key) {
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
    fn is_ready(&self) -> bool {
        self.vehicle != 0 && !self.detached
    }
    fn summary(&self, paint_studio: bool) -> String {
        if paint_studio {
            format!(
                "{} - {} {} · {} {}",
                self.name,
                tr("Colours"),
                self.colour.items.len(),
                tr("Finishes"),
                self.finish.items.len()
            )
        } else if self.parts_pending {
            format!("{} - {}", self.name, tr("Scanning parts..."))
        } else {
            format!("{} - {} {}", self.name, self.slots.len(), tr("part slots"))
        }
    }
    fn refresh_paint(&mut self, fresh: Self) {
        if self.is_ready() && self.identity() == fresh.identity() {
            self.colour = fresh.colour;
            self.finish = fresh.finish;
        }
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
        if !self.is_ready() {
            return Some(tr("in car"));
        }
        if matches!(i, 268..=271) && self.parts_pending {
            return Some(tr("Scanning parts..."));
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
        if !self.is_ready() {
            return (0, 0);
        }
        match i {
            268 if !self.parts_pending => (self.slot, self.slots.len()),
            269 if !self.parts_pending => self
                .slots
                .get(self.slot)
                .map_or((0, 0), |s| (s.parts.index, s.parts.items.len())),
            272 => (self.colour.index, self.colour.items.len()),
            274 => (self.finish.index, self.finish.items.len()),
            _ => (0, 0),
        }
    }
    fn value(&self, i: usize) -> String {
        if !self.is_ready() {
            return tr("in car").into();
        }
        match i {
            267 => self.name.clone(),
            268 | 269 if self.parts_pending => tr("Scanning parts...").into(),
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
pub fn loaded() -> bool {
    state().is_ready()
}
pub fn parts_pending() -> bool {
    let w = state();
    w.is_ready() && w.parts_pending
}
pub fn colour_value() -> String {
    let w = state();
    if !w.is_ready() {
        return tr("in car").into();
    }
    w.colour.value()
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
    if !w.is_ready() {
        return tr("Get in a vehicle first").into();
    }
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
fn current_identity(g: &Game) -> Option<(u64, u32, u64)> {
    let pos = crate::game::world_position(crate::game::player_ped(g).ok()?)?;
    let vehicle =
        crate::toggles::current_vehicle(g, spawn::vehicles_near(g, [pos[0], pos[1]], 25.))?;
    let generation = spawn::entity_generation(g, 2, vehicle)?;
    let model = spawn::vehicle_model_hash(vehicle).filter(|m| *m != 0)?;
    Some((vehicle, generation, model))
}
fn load_slots(g: &Game, vehicle: u64, model: u64) -> Vec<Slot> {
    let installed = spawn::installed(g, vehicle);
    if installed.is_empty() {
        return Vec::new();
    }
    let Some(list) = spawn::appearance(g).get(&model) else {
        return Vec::new();
    };
    let mut slots = groups(list, &installed);
    if let Some(slot) = slots.first_mut().filter(|s| s.key == spawn::LIVERY_SLOT) {
        let decals = spawn::liveries(g, model);
        for (id, name) in &mut slot.parts.items {
            if part_name(slot.key, *id).is_none()
                && let Some((_, decal)) = decals.iter().find(|x| x.0 == *id)
            {
                *name = if *decal { tr("Decal") } else { tr("Livery") }.into();
            }
        }
    }
    slots
}
fn load_identity(
    g: &Game,
    (vehicle, generation, model): (u64, u32, u64),
    include_parts: bool,
) -> Option<Workshop> {
    let name = crate::vehicles::name_by_hash(model).unwrap_or_else(|| tr("Current vehicle").into());
    let mut w = Workshop {
        vehicle,
        generation,
        model,
        name,
        parts_pending: !include_parts,
        ..Default::default()
    };
    if include_parts {
        w.slots = load_slots(g, vehicle, model);
    }
    let colours: std::collections::HashMap<_, _> = spawn::paint_colours(g)
        .into_iter()
        .map(|(_, hash, rgb)| (hash, rgb))
        .collect();
    w.colour = Choice::paint(spawn::workshop_palette(g, vehicle, generation, 0x38), |h| colours.get(&h).copied());
    w.finish = Choice::paint(spawn::workshop_palette(g, vehicle, generation, 0x20), |_| None);
    active(g, w.identity()).then_some(w)
}
fn load(g: &Game, include_parts: bool) -> Option<Workshop> {
    current_identity(g).and_then(|id| load_identity(g, id, include_parts))
}
fn store_loaded(mut w: Workshop, paint_studio: bool) -> String {
    let msg = w.summary(paint_studio);
    let mut current = state();
    w.retain_originals(&current);
    *current = w;
    msg
}
fn mark_detached() {
    let mut current = state();
    if current.vehicle != 0 {
        current.detached = true;
    }
}
pub fn sync(g: &Game, paint_studio: bool, entered: bool) -> Option<String> {
    let Some(id) = current_identity(g) else {
        mark_detached();
        return None;
    };
    let (same_ready, pending_parts) = {
        let w = state();
        (w.is_ready() && w.identity() == id, w.parts_pending)
    };
    if same_ready {
        // Other customization actions can respray this very same vehicle.
        // Refresh on entry only, preserving live browsing and part undo data.
        if paint_studio && entered {
            let Some(fresh) = load_identity(g, id, false) else {
                mark_detached();
                return None;
            };
            state().refresh_paint(fresh);
        }
        if pending_parts && spawn::appearance_ready() {
            let slots = load_slots(g, id.0, id.2);
            if !active(g, id) {
                mark_detached();
                return None;
            }
            let mut w = state();
            if w.is_ready() && w.identity() == id && w.parts_pending {
                w.slots = slots;
                w.slot = 0;
                w.parts_pending = false;
                return (!paint_studio).then(|| w.summary(false));
            }
        }
        return None;
    }
    let w = load_identity(g, id, spawn::appearance_ready())?;
    Some(store_loaded(w, paint_studio))
}
pub fn unavailable(i: usize) -> Option<&'static str> {
    state().unavailable(i)
}
pub fn run(g: &Game, i: usize, paint_studio: bool) -> String {
    match i {
        267 => {
            let Some(w) = load(g, spawn::appearance_ready()) else {
                mark_detached();
                return tr("Get in a vehicle first").into();
            };
            return store_loaded(w, paint_studio);
        }
        276 | 268 => return step(i, true),
        269 => return apply(g, 270, paint_studio),
        272 => return apply(g, 273, paint_studio),
        274 => return apply(g, 275, paint_studio),
        277 => return crate::car::forward_speed((speed() as u32 + 1) * 10),
        278 => return crate::car::forward_speed(0),
        _ => {}
    }
    apply(g, i, paint_studio)
}

// Snapshot just the requested edit. Keep the menu readable during game-thread calls.
fn apply(g: &Game, i: usize, paint_studio: bool) -> String {
    let (identity, selection) = {
        let w = state();
        if !w.is_ready() {
            drop(w);
            return sync(g, paint_studio, false).unwrap_or_else(|| tr("Get in a vehicle first").into());
        }
        if let Some(why) = w.unavailable(i) {
            return why.into();
        }
        let selection = match i {
            273 => Edit::Paint(0x38, w.colour.selected()),
            275 => Edit::Paint(0x20, w.finish.selected()),
            270 | 271 => {
                let Some(slot) = w.slots.get(w.slot) else {
                    return tr("Unavailable").into();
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
            _ => return tr("Unavailable").into(),
        };
        (w.identity(), selection)
    };
    let (v, generation, _) = identity;
    if !active(g, identity) {
        if let Some(w) = load(g, spawn::appearance_ready()) {
            store_loaded(w, paint_studio);
            return tr("Vehicle changed, refreshed").into();
        }
        mark_detached();
        return tr("Get in a vehicle first").into();
    }
    let (key, current, target) = match selection {
        Edit::Paint(stride, hash) => {
            return if hash
                .and_then(|h| spawn::respray_checked(g, v, generation, stride, Some(h), true))
                .is_some()
            {
                tr("Applied").into()
            } else {
                tr("Paint unavailable for this combination").into()
            };
        }
        Edit::Part(key, current, target) => (key, current, target),
    };
    let before = spawn::installed(g, v);
    if !matches_slot(&before, key, current) || !active(g, identity) {
        if let Some(w) = load(g, spawn::appearance_ready()) {
            store_loaded(w, paint_studio);
            return tr("Parts changed, refreshed").into();
        }
        mark_detached();
        return tr("Get in a vehicle first").into();
    }
    let ok = match (target, current) {
        (Some(h), _) => spawn::install_item_checked(g, v, generation, h),
        (None, Some(fitted)) => spawn::clear_slot_checked(g, v, generation, key, Some(fitted)) == 1,
        _ => false,
    };
    let after = spawn::installed(g, v);
    if !ok
        || !matches_slot(&after, key, target)
        || spawn::entity_generation(g, 2, v) != Some(generation)
    {
        if let Some(w) = load(g, spawn::appearance_ready()) {
            store_loaded(w, paint_studio);
        }
        return tr("Change unconfirmed, refreshed").into();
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
    tr("Applied").into()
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
    fn refreshing_paint_preserves_undo_and_rejects_recycled_vehicles() {
        let vehicle = |generation, paint| Workshop {
            vehicle: 1, generation, model: 4,
            colour: Choice { items: vec![(paint, String::new())], index: 0 },
            finish: Choice { items: vec![(paint + 1, String::new())], index: 0 },
            ..Workshop::default()
        };
        let mut current = vehicle(7, 10);
        current.slots.push(Slot { key: 8, original: Some(5), current: Some(9), parts: Choice::default() });
        current.refresh_paint(vehicle(7, 20));
        current.refresh_paint(vehicle(8, 30));
        assert_eq!((current.colour.selected(), current.finish.selected()), (Some(20), Some(21)));
        assert_eq!((current.slots[0].original, current.slots[0].current), (Some(5), Some(9)));
    }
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
    #[test]
    fn detached_hides_controls_while_keeping_restore_points_for_reentry() {
        let mut original = Workshop {
            vehicle: 7,
            generation: 1,
            model: 8,
            name: "Car".into(),
            slots: groups(&[(4, 1), (5, 1)], &[(4, 1)]),
            colour: Choice::paint(spawn::PaintPalette { hashes: vec![1, 2], fitted: Some(1) }, |_| Some([0x11, 0x22, 0x33])),
            ..Default::default()
        };
        original.detached = true;
        assert!(!original.is_ready());
        assert_eq!(original.unavailable(268), Some("in car"));
        assert_eq!(original.unavailable(272), Some("in car"));
        assert_eq!(original.range(268), (0, 0));
        assert_eq!(original.range(272), (0, 0));
        assert_eq!(original.value(267), "in car");

        let mut reentered = Workshop {
            vehicle: 7,
            generation: 1,
            model: 8,
            name: "Car".into(),
            slots: groups(&[(4, 1), (5, 1)], &[(5, 1)]),
            ..Default::default()
        };
        reentered.retain_originals(&original);
        assert!(reentered.is_ready());
        assert_eq!(reentered.slots[0].original, Some(4));
        assert_eq!(reentered.slots[0].current, Some(5));
        assert_eq!(reentered.unavailable(271), None);
    }
    #[test]
    fn parts_pending_dims_parts_only_and_keeps_paint_studio_active() {
        let w = Workshop {
            vehicle: 7,
            generation: 1,
            model: 8,
            name: "Car".into(),
            parts_pending: true,
            colour: Choice::paint(spawn::PaintPalette { hashes: vec![1, 2], fitted: Some(1) }, |_| Some([0xAA, 0xBB, 0xCC])),
            finish: Choice::paint(spawn::PaintPalette { hashes: vec![9, 10], fitted: Some(9) }, |_| None),
            ..Default::default()
        };
        for row in 268..=271 {
            assert_eq!(w.unavailable(row), Some("Scanning parts..."));
        }
        assert_eq!(w.range(268), (0, 0));
        assert_eq!(w.range(269), (0, 0));
        for row in 272..=275 {
            assert_eq!(w.unavailable(row), None);
        }
        assert_eq!(w.range(272), (0, 2));
        assert_eq!(w.range(274), (0, 2));
    }
    fn wheel_slots_gated_in_this_channel() -> bool {
        true
    }
    #[test]
    fn gated_wheel_slots_follow_channel_policy() {
        let expect_hidden = wheel_slots_gated_in_this_channel();
        for slot in spawn::GATED_WHEEL_SLOTS {
            assert_eq!(spawn::is_blocked_part_slot(slot), expect_hidden, "slot {slot:#x}");
            let s = groups(&[(0x1234, slot)], &[]);
            assert_eq!(s.is_empty(), expect_hidden, "workshop groups slot {slot:#x}");
        }
        assert!(spawn::is_blocked_part_slot(0x975a_c445));
    }
}
