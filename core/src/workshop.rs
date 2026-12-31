//! The menu reads a snapshot. The worker thread syncs the active vehicle while a workshop page is open; explicit actions apply edits on the game threads.
use crate::{lang::tr, locate::Game, spawn};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

static LIVE_PREVIEW: AtomicBool = AtomicBool::new(true);
static REVERT_WARNING: AtomicBool = AtomicBool::new(false);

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
    fn select_hash(&mut self, hash: Option<u32>) {
        if let Some(target) = hash
            && let Some(pos) = self.items.iter().position(|x| x.0 == target)
        {
            self.index = pos;
        }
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
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct PaintTrack {
    original: Option<u32>,
    confirmed: Option<u32>,
    previewed: Option<u32>,
}
impl PaintTrack {
    fn from_fitted(fitted: Option<u32>) -> Self {
        Self {
            original: fitted,
            confirmed: fitted,
            previewed: None,
        }
    }
    fn active(&self) -> Option<u32> {
        self.previewed.or(self.confirmed)
    }
    fn has_pending(&self) -> bool {
        self.previewed.is_some()
    }
    fn differs_from_original(&self) -> bool {
        // A preview of the original must also be committed, or Back undoes the restore.
        self.original.is_some() && (self.has_pending() || self.confirmed != self.original)
    }
    fn apply_preview(&mut self, hash: u32) {
        self.previewed = (Some(hash) != self.confirmed).then_some(hash);
    }
    fn commit(&mut self, hash: u32) {
        self.confirmed = Some(hash);
        self.previewed = None;
    }
}
struct Slot {
    key: u32,
    original: Option<u32>,
    current: Option<u32>,
    previewed: Option<Option<u32>>,
    parts: Choice,
}
impl Slot {
    fn installed_now(&self) -> Option<u32> {
        self.previewed.unwrap_or(self.current)
    }
    fn has_pending(&self) -> bool {
        self.previewed.is_some()
    }
    fn apply_preview(&mut self, target: Option<u32>) {
        self.previewed = (target != self.current).then_some(target);
    }
    fn commit(&mut self, target: Option<u32>) {
        self.current = target;
        self.previewed = None;
    }
}
#[derive(Default)]
struct Workshop {
    game: Option<Game>,
    vehicle: u64,
    generation: u32,
    model: u64,
    name: String,
    slots: Vec<Slot>,
    slot: usize,
    colour: Choice,
    colour_track: PaintTrack,
    finish: Choice,
    finish_track: PaintTrack,
    detached: bool,
    parts_pending: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum RevertScope {
    All,
    PartsOnly,
}
struct RevertPlan {
    game: Option<Game>,
    identity: (u64, u32, u64),
    // Keep both the preview and the target to avoid overwriting a later edit.
    colour: Option<(u32, u32)>,
    finish: Option<(u32, u32)>,
    parts: Vec<(u32, Option<u32>, Option<u32>)>,
}
impl RevertPlan {
    fn attempt(
        &mut self,
        mut paint: impl FnMut(u64, u32, u32) -> bool,
        mut part: impl FnMut(u32, Option<u32>, Option<u32>) -> bool,
    ) -> bool {
        for (stride, change) in [(0x38, &mut self.colour), (0x20, &mut self.finish)] {
            if let Some((preview, target)) = *change
                && paint(stride, preview, target)
            {
                *change = None;
            }
        }
        self.parts.retain(|&(key, preview, target)| !part(key, preview, target));
        self.colour.is_none() && self.finish.is_none() && self.parts.is_empty()
    }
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
                previewed: None,
                parts,
            })
        })
        .collect();
    slots.sort_by_key(|s| s.key != spawn::LIVERY_SLOT);
    slots
}
fn still_exists(g: &Game, (vehicle, generation, model): (u64, u32, u64)) -> bool {
    vehicle != 0
        && spawn::entity_generation(g, 2, vehicle) == Some(generation)
        && spawn::vehicle_model_hash(vehicle) == Some(model)
}
fn active(g: &Game, identity: (u64, u32, u64)) -> bool {
    still_exists(g, identity) && crate::toggles::current_vehicle(g, vec![identity.0]) == Some(identity.0)
}
fn live_identity(g: &Game, identity: (u64, u32, u64), require_seated: bool) -> bool {
    if require_seated {
        active(g, identity)
    } else {
        still_exists(g, identity)
    }
}
impl Workshop {
    fn identity(&self) -> (u64, u32, u64) {
        (self.vehicle, self.generation, self.model)
    }
    fn is_ready(&self) -> bool {
        self.vehicle != 0 && !self.detached
    }
    fn has_pending_preview(&self) -> bool {
        self.colour_track.has_pending()
            || self.finish_track.has_pending()
            || self.slots.iter().any(Slot::has_pending)
    }
    fn has_original_paint(&self) -> bool {
        self.is_ready() && (self.colour_track.original.is_some() || self.finish_track.original.is_some())
    }
    fn paint_differs_from_original(&self) -> bool {
        self.colour_track.differs_from_original() || self.finish_track.differs_from_original()
    }
    fn restore_original_paint_unavailable(&self) -> Option<&'static str> {
        if !self.is_ready() {
            return Some(tr("in car"));
        }
        if self.colour_track.original.is_none() && self.finish_track.original.is_none() {
            return Some(tr("Unavailable"));
        }
        if !self.paint_differs_from_original() {
            return Some(tr("Unchanged"));
        }
        None
    }
    fn take_revert_plan(&mut self, scope: RevertScope) -> Option<RevertPlan> {
        let mut colour = None;
        let mut finish = None;
        if scope == RevertScope::All {
            colour = self.colour_track.previewed.take().zip(self.colour_track.confirmed);
            if colour.is_some() {
                self.colour.select_hash(self.colour_track.confirmed);
            }
            finish = self.finish_track.previewed.take().zip(self.finish_track.confirmed);
            if finish.is_some() {
                self.finish.select_hash(self.finish_track.confirmed);
            }
        }
        let mut parts = Vec::new();
        for slot in &mut self.slots {
            if let Some(installed_now) = slot.previewed.take() {
                parts.push((slot.key, installed_now, slot.current));
                slot.parts.select_hash(slot.current);
            }
        }
        if colour.is_none() && finish.is_none() && parts.is_empty() {
            return None;
        }
        Some(RevertPlan {
            game: self.game,
            identity: self.identity(),
            colour,
            finish,
            parts,
        })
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
            self.game = fresh.game.or(self.game);
            self.colour = fresh.colour;
            self.colour_track.confirmed = fresh.colour_track.confirmed;
            self.colour_track.previewed = None;
            self.finish = fresh.finish;
            self.finish_track.confirmed = fresh.finish_track.confirmed;
            self.finish_track.previewed = None;
        }
    }
    fn retain_originals(&mut self, old: &Self) {
        if self.identity() != old.identity() {
            return;
        }
        if !old.colour.items.is_empty() {
            self.colour_track.original = old.colour_track.original;
        }
        if !old.finish.items.is_empty() {
            self.finish_track.original = old.finish_track.original;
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
            270 if slot.is_some_and(|s| s.parts.selected() == s.current && !s.has_pending()) => {
                Some(tr("Fitted"))
            }
            271 if slot.is_some_and(|s| s.original == s.current && !s.has_pending()) => {
                Some(tr("Unchanged"))
            }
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
pub fn live_preview() -> bool {
    LIVE_PREVIEW.load(Ordering::Relaxed)
}
pub fn set_live_preview(on: bool) {
    LIVE_PREVIEW.store(on, Ordering::Relaxed);
    if !on {
        revert_preview_if_pending();
    }
}
pub fn live_preview_label() -> String {
    format!(
        "{}: {}",
        tr("Live Preview"),
        if live_preview() { tr("on") } else { tr("off") }
    )
}
pub fn toggle_live_preview() -> String {
    set_live_preview(!live_preview());
    live_preview_label()
}
pub fn has_pending_preview() -> bool {
    state().has_pending_preview()
}
pub fn has_original_paint() -> bool {
    state().has_original_paint()
}
pub fn restore_original_paint_unavailable() -> Option<&'static str> {
    state().restore_original_paint_unavailable()
}
pub fn revert_preview_if_pending() -> bool {
    revert_scope(RevertScope::All, None)
}
pub fn take_warning() -> Option<&'static str> {
    REVERT_WARNING.swap(false, Ordering::Relaxed)
        .then(|| tr("Could not confirm preview rollback. Check the vehicle."))
}
fn revert_scope(scope: RevertScope, fallback_game: Option<Game>) -> bool {
    let Some(mut plan) = state().take_revert_plan(scope) else {
        return false;
    };
    if plan.game.is_none() {
        plan.game = fallback_game;
    }
    let identity = plan.identity;
    let ok = execute_revert_plan(plan);
    if !ok {
        // Never present a stale confirmed value as the vehicle's current appearance.
        let mut w = state();
        if w.identity() == identity {
            w.detached = true;
        }
        REVERT_WARNING.store(true, Ordering::Relaxed);
        crate::log!("workshop: could not confirm preview rollback");
    }
    ok
}
fn execute_revert_plan(mut plan: RevertPlan) -> bool {
    let Some(g) = plan.game else { return false };
    let identity @ (v, generation, _) = plan.identity;
    // Use the restoration queue so a pause cannot cancel cleanup. Each check and
    // its write run on the same game tick. Only failed entries get a second try.
    for _ in 0..2 {
        let result = crate::gamethread::call(move || {
            if !still_exists(&g, identity) {
                return (false, plan);
            }
            let done = plan.attempt(
                |stride, preview, target| {
                    let fitted = spawn::workshop_palette(&g, v, generation, stride).fitted;
                    fitted == Some(target) || (fitted == Some(preview)
                        && spawn::respray_checked(&g, v, generation, stride, Some(target), true) == Some(target))
                },
                |key, preview, target| {
                    exec_part_edit(&g, identity, key, preview, target, false) == PartOutcome::Applied
                },
            );
            (done, plan)
        });
        match result {
            Some((true, _)) => return true,
            Some((false, pending)) => plan = pending,
            // A timed-out restoration stays queued. Do not dispatch a duplicate.
            None => return false,
        }
    }
    false
}
pub fn restore_original_paint() -> String {
    let (game, identity, orig_colour, need_colour, orig_finish, need_finish) = {
        let w = state();
        if let Some(why) = w.restore_original_paint_unavailable() {
            return if !w.is_ready() {
                tr("Get in a vehicle first").into()
            } else {
                why.into()
            };
        }
        (
            w.game,
            w.identity(),
            w.colour_track.original,
            w.colour_track.differs_from_original(),
            w.finish_track.original,
            w.finish_track.differs_from_original(),
        )
    };
    let Some(g) = game else {
        return tr("Get in a vehicle first").into();
    };
    if !active(&g, identity) {
        revert_scope(RevertScope::All, Some(g));
        if let Some(w) = load(&g, spawn::appearance_ready()) {
            store_loaded(w, true);
            return tr("Vehicle changed, refreshed").into();
        }
        mark_detached();
        return tr("Get in a vehicle first").into();
    }
    let (v, generation, _) = identity;
    let mut attempted = 0usize;
    let mut succeeded = 0usize;
    let mut restored_colour = None;
    let mut restored_finish = None;
    if need_colour && let Some(hash) = orig_colour {
        attempted += 1;
        if spawn::respray_checked(&g, v, generation, 0x38, Some(hash), true).is_some() {
            succeeded += 1;
            restored_colour = Some(hash);
        }
    }
    if need_finish && let Some(hash) = orig_finish {
        attempted += 1;
        if spawn::respray_checked(&g, v, generation, 0x20, Some(hash), true).is_some() {
            succeeded += 1;
            restored_finish = Some(hash);
        }
    }
    {
        let mut w = state();
        if w.identity() == identity {
            if let Some(hash) = restored_colour {
                w.colour_track.commit(hash);
                w.colour.select_hash(Some(hash));
            }
            if let Some(hash) = restored_finish {
                w.finish_track.commit(hash);
                w.finish.select_hash(Some(hash));
            }
        }
    }
    if attempted == 0 {
        tr("Unchanged").into()
    } else if succeeded == attempted {
        tr("Original paint restored").into()
    } else if succeeded == 0 {
        tr("Paint unavailable for this combination").into()
    } else {
        tr("Paint partially restored").into()
    }
}
fn preview_status(value: String, pending: bool) -> String {
    if pending {
        format!("{value} · {}", tr("Preview — Enter to apply"))
    } else {
        value
    }
}
enum StepPreview {
    Part {
        game: Game,
        identity: (u64, u32, u64),
        key: u32,
        confirmed: Option<u32>,
        installed_now: Option<u32>,
        target: Option<u32>,
    },
    Paint {
        game: Game,
        identity: (u64, u32, u64),
        stride: u64,
        confirmed: u32,
        target: u32,
    },
}
pub fn step(i: usize, right: bool) -> String {
    if i == 276 {
        let mut k = SPEED.lock().unwrap_or_else(|p| p.into_inner());
        *k = next(*k, 30, right);
        return format!("{} km/h", (*k + 1) * 10);
    }
    if i == 268 {
        let should_revert = {
            let w = state();
            w.is_ready() && w.range(268).1 > 1 && w.slots.iter().any(Slot::has_pending)
        };
        if should_revert {
            revert_scope(RevertScope::PartsOnly, None);
        }
        let mut w = state();
        if !w.is_ready() {
            return tr("Get in a vehicle first").into();
        }
        let (at, n) = w.range(268);
        if n > 0 {
            w.slot = next(at, n, right);
        }
        return w.value(268);
    }
    let (display, preview) = {
        let mut w = state();
        if !w.is_ready() {
            return tr("Get in a vehicle first").into();
        }
        let (at, n) = w.range(i);
        if n > 0 {
            let k = next(at, n, right);
            match i {
                269 => {
                    let slot = w.slot;
                    w.slots[slot].parts.index = k;
                }
                272 => w.colour.index = k,
                _ => w.finish.index = k,
            }
        }
        let display = w.value(i);
        if !live_preview() || n == 0 {
            return display;
        }
        let Some(game) = w.game else {
            return display;
        };
        let identity = w.identity();
        let preview = match i {
            269 => w.slots.get(w.slot).and_then(|s| {
                if spawn::is_blocked_part_slot(s.key) {
                    return None;
                }
                let target = s.parts.selected();
                let installed_now = s.installed_now();
                (target != installed_now).then_some(StepPreview::Part {
                    game,
                    identity,
                    key: s.key,
                    confirmed: s.current,
                    installed_now,
                    target,
                })
            }),
            272 => {
                // Only live-preview when a uniform pre-preview colour exists to revert to.
                let confirmed = w.colour_track.confirmed;
                let active_now = w.colour_track.active();
                let target = w.colour.selected();
                match (confirmed, target) {
                    (Some(confirmed), Some(target)) if Some(target) != active_now => {
                        Some(StepPreview::Paint {
                            game,
                            identity,
                            stride: 0x38,
                            confirmed,
                            target,
                        })
                    }
                    _ => None,
                }
            }
            _ => {
                let confirmed = w.finish_track.confirmed;
                let active_now = w.finish_track.active();
                let target = w.finish.selected();
                match (confirmed, target) {
                    (Some(confirmed), Some(target)) if Some(target) != active_now => {
                        Some(StepPreview::Paint {
                            game,
                            identity,
                            stride: 0x20,
                            confirmed,
                            target,
                        })
                    }
                    _ => None,
                }
            }
        };
        if preview.is_none() {
            let pending = match i {
                269 => w.slots.get(w.slot).is_some_and(Slot::has_pending),
                272 => w.colour_track.has_pending(),
                _ => w.finish_track.has_pending(),
            };
            return preview_status(display, pending);
        }
        (display, preview)
    };
    match preview {
        Some(StepPreview::Part {
            game,
            identity,
            key,
            confirmed,
            installed_now,
            target,
        }) => match exec_part_edit(&game, identity, key, installed_now, target, true) {
            PartOutcome::Applied => {
                let mut w = state();
                if w.identity() == identity
                    && let Some(s) = w.slots.iter_mut().find(|s| s.key == key)
                {
                    s.apply_preview(target);
                }
                preview_status(display, target != confirmed)
            }
            PartOutcome::Inactive => {
                revert_scope(RevertScope::All, Some(game));
                if let Some(w) = load(&game, spawn::appearance_ready()) {
                    store_loaded(w, false);
                    return tr("Vehicle changed, refreshed").into();
                }
                mark_detached();
                tr("Get in a vehicle first").into()
            }
            PartOutcome::SnapshotMismatch => {
                if let Some(w) = load(&game, spawn::appearance_ready()) {
                    store_loaded(w, false);
                    return tr("Parts changed, refreshed").into();
                }
                mark_detached();
                tr("Get in a vehicle first").into()
            }
            PartOutcome::Unconfirmed => {
                if let Some(w) = load(&game, spawn::appearance_ready()) {
                    store_loaded(w, false);
                }
                tr("Change unconfirmed, refreshed").into()
            }
        },
        Some(StepPreview::Paint {
            game,
            identity,
            stride,
            confirmed,
            target,
        }) => {
            if !active(&game, identity) {
                revert_scope(RevertScope::All, Some(game));
                if let Some(w) = load(&game, spawn::appearance_ready()) {
                    store_loaded(w, true);
                    return tr("Vehicle changed, refreshed").into();
                }
                mark_detached();
                return tr("Get in a vehicle first").into();
            }
            let (v, generation, _) = identity;
            if spawn::respray_checked(&game, v, generation, stride, Some(target), true).is_some() {
                let mut w = state();
                if w.identity() == identity {
                    if stride == 0x38 {
                        w.colour_track.apply_preview(target);
                    } else {
                        w.finish_track.apply_preview(target);
                    }
                }
                preview_status(display, target != confirmed)
            } else {
                format!("{display} · {}", tr("Paint unavailable for this combination"))
            }
        }
        None => display,
    }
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
        game: Some(*g),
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
    let colour_palette = spawn::workshop_palette(g, vehicle, generation, 0x38);
    let colour_fitted = colour_palette
        .fitted
        .filter(|h| colour_palette.hashes.contains(h));
    w.colour = Choice::paint(colour_palette, |h| colours.get(&h).copied());
    w.colour_track = PaintTrack::from_fitted(colour_fitted);

    let finish_palette = spawn::workshop_palette(g, vehicle, generation, 0x20);
    let finish_fitted = finish_palette
        .fitted
        .filter(|h| finish_palette.hashes.contains(h));
    w.finish = Choice::paint(finish_palette, |_| None);
    w.finish_track = PaintTrack::from_fitted(finish_fitted);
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
        revert_scope(RevertScope::All, Some(*g));
        mark_detached();
        return None;
    };
    let (same_ready, pending_parts) = {
        let mut w = state();
        if w.is_ready() && w.identity() == id {
            w.game = Some(*g);
            (true, w.parts_pending)
        } else {
            (false, w.parts_pending)
        }
    };
    if same_ready {
        if entered {
            revert_scope(RevertScope::All, Some(*g));
        }
        // Other customization actions can respray this very same vehicle.
        // Refresh on entry only, preserving live browsing and restore points.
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
    revert_scope(RevertScope::All, Some(*g));
    let w = load_identity(g, id, spawn::appearance_ready())?;
    Some(store_loaded(w, paint_studio))
}
pub fn unavailable(i: usize) -> Option<&'static str> {
    state().unavailable(i)
}
pub fn run(g: &Game, i: usize, paint_studio: bool) -> String {
    match i {
        267 => {
            revert_scope(RevertScope::All, Some(*g));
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PartOutcome {
    Applied,
    Inactive,
    SnapshotMismatch,
    Unconfirmed,
}

fn exec_part_edit(
    g: &Game,
    identity: (u64, u32, u64),
    key: u32,
    installed_now: Option<u32>,
    target: Option<u32>,
    require_seated: bool,
) -> PartOutcome {
    if spawn::is_blocked_part_slot(key) {
        return PartOutcome::Unconfirmed;
    }
    if !live_identity(g, identity, require_seated) {
        return PartOutcome::Inactive;
    }
    let (v, generation, _) = identity;
    let before = spawn::installed(g, v);
    if !require_seated && matches_slot(&before, key, target) {
        return PartOutcome::Applied;
    }
    if !matches_slot(&before, key, installed_now) || !live_identity(g, identity, require_seated) {
        return PartOutcome::SnapshotMismatch;
    }
    if target == installed_now {
        return PartOutcome::Applied;
    }
    let ok = match (target, installed_now) {
        (Some(h), _) => spawn::install_item_checked(g, v, generation, h),
        (None, Some(fitted)) => spawn::clear_slot_checked(g, v, generation, key, Some(fitted)) == 1,
        _ => false,
    };
    let after = spawn::installed(g, v);
    if !ok
        || !matches_slot(&after, key, target)
        || spawn::entity_generation(g, 2, v) != Some(generation)
    {
        return PartOutcome::Unconfirmed;
    }
    PartOutcome::Applied
}

// Snapshot just the requested edit. Keep the menu readable during game-thread calls.
fn apply(g: &Game, i: usize, paint_studio: bool) -> String {
    let (identity, selection) = {
        let mut w = state();
        if !w.is_ready() {
            drop(w);
            return sync(g, paint_studio, false).unwrap_or_else(|| tr("Get in a vehicle first").into());
        }
        w.game = Some(*g);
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
                    slot.installed_now(),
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
        revert_scope(RevertScope::All, Some(*g));
        if let Some(w) = load(g, spawn::appearance_ready()) {
            store_loaded(w, paint_studio);
            return tr("Vehicle changed, refreshed").into();
        }
        mark_detached();
        return tr("Get in a vehicle first").into();
    }
    let (key, installed_now, target) = match selection {
        Edit::Paint(stride, hash) => {
            return if let Some(applied) = hash
                .and_then(|h| spawn::respray_checked(g, v, generation, stride, Some(h), true))
            {
                let mut w = state();
                if w.identity() == identity {
                    if stride == 0x38 {
                        w.colour_track.commit(applied);
                    } else {
                        w.finish_track.commit(applied);
                    }
                }
                tr("Applied").into()
            } else {
                tr("Paint unavailable for this combination").into()
            };
        }
        Edit::Part(key, installed_now, target) => (key, installed_now, target),
    };
    match exec_part_edit(g, identity, key, installed_now, target, true) {
        PartOutcome::Applied => {
            let mut w = state();
            if w.identity() == identity
                && let Some(s) = w.slots.iter_mut().find(|s| s.key == key)
            {
                s.commit(target);
                if i == 271 {
                    s.parts.select_hash(target);
                }
            }
            tr("Applied").into()
        }
        PartOutcome::Inactive => {
            revert_scope(RevertScope::All, Some(*g));
            if let Some(w) = load(g, spawn::appearance_ready()) {
                store_loaded(w, paint_studio);
                return tr("Vehicle changed, refreshed").into();
            }
            mark_detached();
            tr("Get in a vehicle first").into()
        }
        PartOutcome::SnapshotMismatch => {
            if let Some(w) = load(g, spawn::appearance_ready()) {
                store_loaded(w, paint_studio);
                return tr("Parts changed, refreshed").into();
            }
            mark_detached();
            tr("Get in a vehicle first").into()
        }
        PartOutcome::Unconfirmed => {
            if let Some(w) = load(g, spawn::appearance_ready()) {
                store_loaded(w, paint_studio);
            }
            tr("Change unconfirmed, refreshed").into()
        }
    }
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
            colour_track: PaintTrack::from_fitted(Some(paint)),
            finish: Choice { items: vec![(paint + 1, String::new())], index: 0 },
            finish_track: PaintTrack::from_fitted(Some(paint + 1)),
            ..Workshop::default()
        };
        let mut current = vehicle(7, 10);
        current.slots.push(Slot { key: 8, original: Some(5), current: Some(9), previewed: None, parts: Choice::default() });
        current.refresh_paint(vehicle(7, 20));
        current.refresh_paint(vehicle(8, 30));
        assert_eq!((current.colour.selected(), current.finish.selected()), (Some(20), Some(21)));
        assert_eq!((current.colour_track.original, current.colour_track.confirmed), (Some(10), Some(20)));
        assert_eq!((current.finish_track.original, current.finish_track.confirmed), (Some(11), Some(21)));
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

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn sample_workshop() -> Workshop {
        let mut w = Workshop {
            vehicle: 100,
            generation: 5,
            model: 0xABCD,
            name: "Car".into(),
            slots: groups(&[(10, 1), (20, 1), (30, 2), (40, 2)], &[(10, 1)]),
            colour: Choice::paint(
                spawn::PaintPalette { hashes: vec![0xAA, 0xBB, 0xCC], fitted: Some(0xAA) },
                |h| Some([(h & 0xff) as u8, 0x22, 0x33]),
            ),
            colour_track: PaintTrack::from_fitted(Some(0xAA)),
            finish: Choice::paint(
                spawn::PaintPalette { hashes: vec![0x11, 0x22], fitted: Some(0x11) },
                |_| None,
            ),
            finish_track: PaintTrack::from_fitted(Some(0x11)),
            ..Default::default()
        };
        w.slots.sort_by_key(|s| s.key);
        w
    }

    #[test]
    fn live_preview_paint_tracks_pending_commit_and_revert() {
        let mut w = sample_workshop();
        assert!(!w.has_pending_preview());
        assert_eq!(w.restore_original_paint_unavailable(), Some("Unchanged"));

        // Previewing a new colour marks pending and makes Restore Original Paint available.
        w.colour.index = 1;
        w.colour_track.apply_preview(0xBB);
        assert!(w.has_pending_preview());
        assert!(w.colour_track.has_pending());
        assert_eq!(w.colour_track.active(), Some(0xBB));
        assert_eq!(w.colour_track.confirmed, Some(0xAA));
        assert_eq!(w.restore_original_paint_unavailable(), None);

        // Scrolling back to the confirmed colour clears pending automatically.
        w.colour.index = 0;
        w.colour_track.apply_preview(0xAA);
        assert!(!w.colour_track.has_pending());
        assert_eq!(w.restore_original_paint_unavailable(), Some("Unchanged"));

        // Preview both colour and finish, confirm colour only, then take revert plan.
        w.colour.index = 2;
        w.colour_track.apply_preview(0xCC);
        w.finish.index = 1;
        w.finish_track.apply_preview(0x22);
        w.colour_track.commit(0xCC);
        assert!(!w.colour_track.has_pending());
        assert!(w.finish_track.has_pending());
        assert_eq!(w.colour_track.original, Some(0xAA));

        let plan = w.take_revert_plan(RevertScope::All).expect("finish preview pending");
        assert_eq!(plan.colour, None);
        assert_eq!(plan.finish, Some((0x22, 0x11)));
        assert!(plan.parts.is_empty());
        assert!(!w.has_pending_preview());
        assert_eq!(w.colour.selected(), Some(0xCC));
        assert_eq!(w.finish.selected(), Some(0x11));
        assert_eq!(w.restore_original_paint_unavailable(), None);
    }

    #[test]
    fn restore_includes_a_preview_of_the_original_over_a_confirmed_edit() {
        let mut w = sample_workshop();
        w.colour_track.commit(0xBB);
        w.colour_track.apply_preview(0xAA);
        assert_eq!(w.restore_original_paint_unavailable(), None);
        w.finish_track.commit(0x22);
        for track in [&mut w.colour_track, &mut w.finish_track] {
            assert!(track.differs_from_original());
            track.commit(track.original.unwrap());
        }
        assert!(w.take_revert_plan(RevertScope::All).is_none());
        assert_eq!(w.restore_original_paint_unavailable(), Some("Unchanged"));
    }

    #[test]
    fn preview_rollback_retries_only_the_changes_that_failed() {
        let mut w = sample_workshop();
        w.colour_track.apply_preview(0xBB);
        w.finish_track.apply_preview(0x22);
        w.slots[0].apply_preview(Some(20));
        let mut plan = w.take_revert_plan(RevertScope::All).unwrap();
        assert!(!plan.attempt(|stride, _, _| stride == 0x20, |_, _, _| false));
        assert_eq!(plan.colour, Some((0xBB, 0xAA)));
        assert_eq!(plan.finish, None);
        assert_eq!(plan.parts, vec![(1, Some(20), Some(10))]);
        assert!(plan.attempt(
            |stride, preview, target| (stride, preview, target) == (0x38, 0xBB, 0xAA),
            |key, preview, target| (key, preview, target) == (1, Some(20), Some(10)),
        ));
        assert!(plan.colour.is_none() && plan.finish.is_none() && plan.parts.is_empty());
    }

    #[test]
    fn live_preview_parts_handle_fitted_and_initially_empty_slots() {
        let mut w = sample_workshop();
        // Slot 0 (key=1) starts with part 10 fitted; Slot 1 (key=2) starts empty (None).
        assert_eq!(w.slots[0].original, Some(10));
        assert_eq!(w.slots[1].original, None);

        w.slots[0].parts.index = 1; // part 20
        w.slots[0].apply_preview(Some(20));
        w.slots[1].parts.index = 1; // part 40
        w.slots[1].apply_preview(Some(40));

        assert!(w.has_pending_preview());
        assert_eq!(w.slots[0].installed_now(), Some(20));
        assert_eq!(w.slots[0].current, Some(10));
        assert_eq!(w.unavailable(270), None);
        assert_eq!(w.unavailable(271), None);
        assert_eq!(w.slots[1].installed_now(), Some(40));
        assert_eq!(w.slots[1].current, None);

        // PartsOnly revert clears part previews while leaving paint previews intact.
        w.colour.index = 1;
        w.colour_track.apply_preview(0xBB);
        let parts_plan = w.take_revert_plan(RevertScope::PartsOnly).expect("parts pending");
        assert_eq!(parts_plan.colour, None);
        assert_eq!(parts_plan.parts, vec![(1, Some(20), Some(10)), (2, Some(40), None)]);
        assert!(!w.slots[0].has_pending());
        assert!(!w.slots[1].has_pending());
        assert_eq!(w.slots[0].parts.selected(), Some(10));
        assert!(w.colour_track.has_pending());

        // Committing a preview updates current and clears pending so later revert is a no-op.
        w.slots[0].parts.index = 1;
        w.slots[0].apply_preview(Some(20));
        w.slots[0].commit(Some(20));
        assert!(!w.slots[0].has_pending());
        assert_eq!(w.slots[0].current, Some(20));
        assert_eq!(w.unavailable(270), Some("Fitted"));
        assert_eq!(w.unavailable(271), None);
    }

    #[test]
    fn retain_originals_preserves_paint_only_for_matching_vehicle_identity() {
        let mut first = sample_workshop();
        first.colour_track.commit(0xCC);
        first.finish_track.commit(0x22);

        let mut reloaded = sample_workshop();
        reloaded.colour_track = PaintTrack::from_fitted(Some(0xCC));
        reloaded.finish_track = PaintTrack::from_fitted(Some(0x22));
        reloaded.retain_originals(&first);
        assert_eq!(reloaded.colour_track.original, Some(0xAA));
        assert_eq!(reloaded.colour_track.confirmed, Some(0xCC));
        assert_eq!(reloaded.finish_track.original, Some(0x11));
        assert_eq!(reloaded.finish_track.confirmed, Some(0x22));
        assert!(reloaded.has_original_paint());
        assert_eq!(reloaded.restore_original_paint_unavailable(), None);

        // Recycled generation resets original paint capture.
        let mut recycled = sample_workshop();
        recycled.generation = first.generation + 1;
        recycled.colour_track = PaintTrack::from_fitted(Some(0xCC));
        recycled.finish_track = PaintTrack::from_fitted(Some(0x22));
        recycled.retain_originals(&first);
        assert_eq!(recycled.colour_track.original, Some(0xCC));
        assert_eq!(recycled.finish_track.original, Some(0x22));
        assert_eq!(recycled.restore_original_paint_unavailable(), Some("Unchanged"));
    }

    #[test]
    fn multitone_vehicle_without_uniform_original_is_not_restorable() {
        let mut w = sample_workshop();
        w.colour_track = PaintTrack::from_fitted(None);
        w.finish_track = PaintTrack::from_fitted(None);
        assert!(!w.has_original_paint());
        assert_eq!(w.restore_original_paint_unavailable(), Some("Unavailable"));
        // External refresh must not fabricate an original paint if none existed at load.
        let mut fresh = sample_workshop();
        fresh.colour_track = PaintTrack::from_fitted(Some(0xBB));
        fresh.finish_track = PaintTrack::from_fitted(Some(0x22));
        w.refresh_paint(fresh);
        assert_eq!(w.colour_track.original, None);
        assert_eq!(w.colour_track.confirmed, Some(0xBB));
        assert!(!w.has_original_paint());
    }

    #[test]
    fn live_preview_defaults_on_and_reports_unconfirmed_cleanup() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        LIVE_PREVIEW.store(true, Ordering::Relaxed);
        assert!(live_preview());
        assert_eq!(live_preview_label(), "Live Preview: on");

        let mut w = sample_workshop();
        w.colour.index = 1;
        w.colour_track.apply_preview(0xBB);
        *state() = w;
        assert!(has_pending_preview());
        assert!(has_original_paint());
        assert_eq!(restore_original_paint_unavailable(), None);

        assert_eq!(toggle_live_preview(), "Live Preview: off");
        assert!(!live_preview());
        assert!(!has_pending_preview());
        assert_eq!(state().colour.selected(), Some(0xAA));
        // The synthetic workshop has no game handle, so cleanup is unconfirmed.
        assert!(!loaded());
        assert!(take_warning().is_some());
        assert!(take_warning().is_none());

        // Restore clean defaults for subsequent tests.
        set_live_preview(true);
        *state() = Workshop::default();
        assert!(!has_original_paint());
        assert_eq!(restore_original_paint_unavailable(), Some("in car"));
        assert!(!revert_preview_if_pending());
    }

    #[test]
    fn step_updates_selection_and_reverts_part_preview_when_switching_slots() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        LIVE_PREVIEW.store(true, Ordering::Relaxed);

        let mut w = sample_workshop();
        w.slots[0].parts.index = 1;
        w.slots[0].apply_preview(Some(20));
        *state() = w;
        assert!(has_pending_preview());

        // A failed rollback blocks the slot change until the vehicle refreshes.
        let _ = step(268, true);
        assert!(!has_pending_preview());
        assert!(take_warning().is_some());
        assert!(!loaded());
        assert_eq!(state().slot, 0);
        assert_eq!(state().slots[0].parts.selected(), Some(10));
        *state() = sample_workshop();
        let _ = step(268, true);
        assert_eq!(state().slot, 1);

        // Stepping colour/finish without a live Game handle still advances cursor safely.
        assert_eq!(step(272, true), "#BB2233");
        assert_eq!(state().colour.selected(), Some(0xBB));
        assert_eq!(step(274, true), "2/2");
        assert_eq!(state().finish.selected(), Some(0x22));

        *state() = Workshop::default();
    }
}
