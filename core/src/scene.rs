//! Scene-owned objects are identified by pool generation, model and script handle.
//! Disk files contain only catalog hashes and transforms. No pointers survive a session.
use crate::{esp, lang::tr, locate::Game, mem::read, scriptthread as st, spawn};
use std::collections::HashMap;
use std::sync::{
    LazyLock, Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use std::time::Instant;
type V = [f32; 3];
type Result<T> = std::result::Result<T, &'static str>;
const MAX: usize = 64;
const LIMIT: usize = 32;
const MOVE: [f32; 7] = [0.01, 0.05, 0.1, 0.25, 0.5, 1., 5.];
const ROT: [f32; 7] = [1., 5., 10., 15., 30., 45., 90.];
const DIST: [f32; 9] = [1., 2., 3., 5., 8., 12., 20., 35., 60.];
const MISSING: &str = "Object no longer available";
const FAILED: &str = "Could not place object";
const NO_CAMERA: &str = "Camera unavailable";
const NO_OBJECT: &str = "Add or select an object first";
const BAD_FILE: &str = "Invalid scene file";
const EMPTY: &str = "Empty scene slot";
const FILE_ERROR: &str = "Could not access scene file";
const NO_CHANGE: &str = "No changes";
const CANCELLED: &str = "Scene operation cancelled";
const NOT_FOUND: &str = "Model missing from current catalog";
const FULL: &str = "Scene limit reached";
const BUSY: &str = "Scene editor busy";
const GROUND: &str = "No ground collision found";
const RANGE: &str = "Invalid object transform";
const NO_HISTORY: &str = "No more edits";
const INVALID: &str = "Object operation failed";
const NO_HIT: &str = "Aim at a scene object";
pub const ERRORS: [&str; 18] = [
    MISSING,
    FAILED,
    NO_CAMERA,
    NO_OBJECT,
    BAD_FILE,
    EMPTY,
    FILE_ERROR,
    NO_CHANGE,
    CANCELLED,
    NOT_FOUND,
    FULL,
    BUSY,
    GROUND,
    RANGE,
    NO_HISTORY,
    INVALID,
    NO_HIT,
    "Scene Editor",
];
fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn mul(a: V, k: f32) -> V {
    a.map(|x| x * k)
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn axes(rot: V) -> [V; 3] {
    let [x, y, z] = rot.map(f32::to_radians);
    let ((sx, cx), (sy, cy), (sz, cz)) = (x.sin_cos(), y.sin_cos(), z.sin_cos());
    [
        [cz * cy, sz * cy, -sy],
        [cz * sy * sx - sz * cx, sz * sy * sx + cz * cx, cy * sx],
        [cz * sy * cx + sz * sx, sz * sy * cx - cz * sx, cy * cx],
    ]
}
fn angle(a: f32) -> f32 {
    (a + 180.).rem_euclid(360.) - 180.
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    pos: V,
    rot: V,
    frozen: bool,
}
impl Pose {
    fn drifted(self, actual: Pose) -> bool {
        if !self.frozen {
            return false;
        }
        let d = sub(self.pos, actual.pos);
        // Compare basis directions so equivalent Euler angles never cause a correction.
        dot(d, d) > 0.01 * 0.01
            || axes(self.rot)
                .into_iter()
                .zip(axes(actual.rot))
                .any(|(a, b)| {
                    let d = sub(a, b);
                    dot(d, d) > 0.01 * 0.01
                })
    }

    fn valid(self) -> bool {
        self.pos.iter().all(|x| x.is_finite() && x.abs() < 100_000.)
            && self.rot.iter().all(|a| (-180.0..=180.).contains(a))
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bounds {
    mid: V,
    half: V,
}
impl Bounds {
    fn get(g: &Game, model: u32) -> Option<Self> {
        let mi = spawn::model_info(g, model)?;
        let (lo, hi) = (read::<V>(mi + 0x30)?, read::<V>(mi + 0x40)?);
        let b = Self {
            mid: mul(add(lo, hi), 0.5),
            half: mul(sub(hi, lo), 0.5),
        };
        (b.mid.iter().all(|x| x.abs() < 5000.) && b.half.iter().all(|x| (0.0..=5000.).contains(x)))
            .then_some(b)
    }
    fn origin(self, p: Pose) -> V {
        let a = axes(p.rot);
        (0..3).fold(p.pos, |q, i| sub(q, mul(a[i], self.mid[i])))
    }
    fn height(self, rot: V) -> f32 {
        dot(axes(rot).map(|a| a[2].abs()), self.half)
    }
    // Slab intersection in the object's local frame. Select the nearest positive hit.
    fn hit(self, p: Pose, eye: V, ray: V) -> Option<f32> {
        let (mut near, mut far) = (0f32, 500f32);
        for (i, a) in axes(p.rot).into_iter().enumerate() {
            let o = dot(sub(eye, p.pos), a);
            let d = dot(ray, a);
            let h = self.half[i].max(0.06);
            if d.abs() < 1e-5 {
                if o.abs() > h {
                    return None;
                }
                continue;
            }
            let (l, r) = ((-h - o) / d, (h - o) / d);
            near = near.max(l.min(r));
            far = far.min(l.max(r));
            if near > far {
                return None;
            }
        }
        Some(if near == 0. { far } else { near })
    }
}
#[derive(Clone, Debug, PartialEq)]
struct Item {
    id: u64,
    hash: u64,
    name: String,
    pose: Pose,
    bounds: Bounds,
}
#[derive(Clone, Copy)]
struct Owned {
    ptr: u64,
    generation: u32,
    model: u32,
    handle: [u64; 2],
}
// Convert the live orthonormal basis back to the same Euler convention used by axes().
fn measured_pose(origin: V, rows: [V; 3], mid: V) -> Option<Pose> {
    for i in 0..3 {
        if !(0.98..=1.02).contains(&dot(rows[i], rows[i]))
            || dot(rows[i], rows[(i + 1) % 3]).abs() > 0.02
        {
            return None;
        }
    }
    let [x, y, z] = rows;
    let horizontal = x[0].hypot(x[1]);
    let pitch = if horizontal > 1e-5 {
        y[2].atan2(z[2])
    } else {
        0.
    };
    let roll = (-x[2]).atan2(horizontal);
    let yaw = if horizontal > 1e-5 {
        x[1].atan2(x[0])
    } else {
        (-y[0]).atan2(y[1])
    };
    let pos = (0..3).fold(origin, |v, i| add(v, mul(rows[i], mid[i])));
    let pose = Pose {
        pos,
        rot: [pitch, roll, yaw].map(|a| angle(a.to_degrees())),
        frozen: false,
    };
    pose.valid().then_some(pose)
}

impl Owned {
    fn measure(self, g: &Game, bounds: Bounds) -> Option<Pose> {
        if !self.live(g) {
            return None;
        }
        let origin = crate::game::world_position(self.ptr)?;
        let rows = read::<[[f32; 4]; 3]>(self.ptr + 0x40)?.map(|v| [v[0], v[1], v[2]]);
        if !self.live(g) {
            return None;
        }
        measured_pose(origin, rows, bounds.mid)
    }

    fn live(self, g: &Game) -> bool {
        spawn::entity_generation(g, 4, self.ptr) == Some(self.generation)
            && spawn::model_index(self.ptr) == Some(self.model)
    }
    fn verify(self, g: &Game) -> bool {
        self.live(g)
            && st::handle_of(g.base, self.ptr) == self.handle
            && crate::world::entity_exists(self.handle)
    }
    fn place(self, g: &Game, item: &Item) -> Result<()> {
        let p = item.pose;
        let origin = item.bounds.origin(p);
        if !p.valid() || !origin.iter().all(|x| x.is_finite()) {
            return Err(RANGE);
        }
        let g = *g;
        crate::gamethread::call(move || {
            if !self.live(&g) {
                return Err(MISSING);
            }
            #[repr(C, align(16))]
            struct Matrix([[f32; 4]; 4]);
            let [x, y, z] = axes(p.rot).map(|v| [v[0], v[1], v[2], 0.]);
            let m = Matrix([x, y, z, spawn::pack(origin)]);
            // Same world placement path as spawn_model_now, with a full orthonormal basis.
            unsafe {
                let place: unsafe extern "system" fn(u64, *const u8, u32, u32, u32) =
                    std::mem::transmute(g.base + spawn::PLACE);
                place(self.ptr, m.0.as_ptr().cast(), 1, 1, 1);
            }
            Ok(())
        })
        .ok_or(INVALID)?
    }
    // Placement can wake physics. Lock the final transform, including after a drag.
    fn finish_place(self, g: &Game, item: &Item) -> Result<()> {
        self.place(g, item)?;
        if item.pose.frozen {
            self.freeze(g, true)?;
        }
        Ok(())
    }

    fn freeze(self, g: &Game, on: bool) -> Result<()> {
        let g = *g;
        st::call(move || {
            if !self.verify(&g) {
                return Err(MISSING);
            }
            let [a, b] = self.handle;
            if on {
                // Best effort on builds missing either velocity setter.
                const SET_ENTITY_ANGULAR_VELOCITY: u64 = 0x6C02_4422_F1CA_C1EA;
                let [xy, z] = st::v3([0.; 3]);
                for id in [
                    crate::toggles::SET_ENTITY_VELOCITY,
                    SET_ENTITY_ANGULAR_VELOCITY,
                ] {
                    let _ = st::native(id, &[a, b, xy, z]);
                }
            }
            st::native(crate::toggles::FREEZE_ENTITY_POSITION, &[a, b, on as u64])
                .ok_or(INVALID)?;
            Ok(())
        })
        .ok_or(INVALID)?
    }
}
fn remove_batch(g: &Game, objects: Vec<Owned>) -> Vec<bool> {
    if objects.is_empty() {
        return vec![];
    }
    let g = *g;
    st::call(move || {
        objects
            .into_iter()
            .map(|o| {
                if !o.live(&g) {
                    return true;
                }
                if !o.verify(&g) {
                    return false;
                }
                let mut h = o.handle;
                let ok =
                    st::native(crate::world::DELETE_ENTITY, &[h.as_mut_ptr() as u64]).is_some();
                ok && (h[0] == 0 || !crate::world::entity_exists(o.handle))
            })
            .collect()
    })
    .unwrap_or_default()
}
fn create(g: &Game, item: &Item) -> Result<Owned> {
    let model = spawn::model_by_hash(g, item.hash).ok_or(NOT_FOUND)?;
    if !item.pose.valid() {
        return Err(RANGE);
    }
    let (ptr, generation) = spawn::spawn_checked(
        g,
        model,
        item.bounds.origin(item.pose),
        [0., -1.],
        true,
        |g, p| Some((p, spawn::entity_generation(g, 4, p)?)),
    )
    .ok_or(FAILED)?;
    let game = *g;
    let o = st::call(move || {
        if spawn::entity_generation(&game, 4, ptr) != Some(generation)
            || spawn::model_index(ptr) != Some(model)
        {
            return None;
        }
        let h = st::handle_of(game.base, ptr);
        if h[0] == 0 || !crate::world::entity_exists(h) {
            return None;
        }
        st::native(
            crate::world::SET_ENTITY_AS_MISSION_ENTITY,
            &[h[0], h[1], 1, 1],
        );
        Some(Owned {
            ptr,
            generation,
            model,
            handle: h,
        })
    })
    .flatten()
    .ok_or(FAILED)?;
    Ok(o)
}

#[derive(Clone, Default, PartialEq, Debug)]
struct Layout {
    items: Vec<Item>,
    sel: usize,
}
impl Layout {
    fn current(&self) -> Result<&Item> {
        self.items.get(self.sel).ok_or(NO_OBJECT)
    }
    fn pick(&mut self, eye: V, ray: V) -> Result<()> {
        self.sel = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, x)| Some((i, x.bounds.hit(x.pose, eye, ray)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .ok_or(NO_HIT)?
            .0;
        Ok(())
    }
}
// An edit changes membership or a single transform. Physics on all other
// objects must be left alone, even if the user selected a different item later.
struct Edit {
    layout: Layout,
    changed: Option<u64>,
}
impl Edit {
    fn target(&self, current: &Layout) -> Layout {
        let mut next = self.layout.clone();
        for x in &mut next.items {
            if Some(x.id) != self.changed
                && let Some(live) = current.items.iter().find(|r| r.id == x.id)
            {
                x.pose = live.pose;
            }
        }
        next
    }
}
fn push<T>(stack: &mut Vec<T>, v: T) {
    if stack.len() >= LIMIT {
        stack.remove(0);
    }
    stack.push(v)
}
#[derive(Default)]
struct Editor {
    layout: Layout,
    live: HashMap<u64, Owned>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    next: u64,
    step: usize,
    angle: usize,
    dist: usize,
    local: bool,
    slot: usize,
    slots: [Option<(String, usize)>; 10],
    confirm: Option<(usize, usize, Instant)>,
}
fn camera() -> Result<(V, V, V)> {
    esp::camera_listener().ok_or(NO_CAMERA)
}
fn advance(i: usize, n: usize, forward: bool) -> usize {
    if forward {
        (i + 1) % n
    } else {
        (i + n - 1) % n
    }
}
fn snap(g: &Game, x: &mut Item) -> Result<()> {
    let [a, b, z] = x.pose.pos;
    let h = x.bounds.height(x.pose.rot);
    x.pose.pos[2] = spawn::ground_z_exact(g, a, b, z + h + 2.).ok_or(GROUND)? + h;
    Ok(())
}

fn path(slot: usize) -> Result<std::path::PathBuf> {
    if slot >= 10 {
        return Err(FILE_ERROR);
    }
    crate::log::beside(&format!("scene-{:02}.mkscene", slot + 1)).ok_or(FILE_ERROR)
}
fn encode(name: &str, items: impl IntoIterator<Item = (u64, Pose)>) -> String {
    use std::fmt::Write;
    let mut s = format!("MKSCENE 1\n{}\n", name.replace(['\r', '\n'], " "));
    for (hash, p) in items {
        let [a, b, c] = p.pos;
        let [d, e, f] = p.rot;
        let _ = writeln!(s, "{hash:016x} {a} {b} {c} {d} {e} {f} {}", p.frozen as u8);
    }
    s
}
fn decode(s: &str) -> Result<(String, Vec<(u64, Pose)>)> {
    if s.len() > 32768 {
        return Err(BAD_FILE);
    }
    let mut lines = s.lines();
    if lines.next() != Some("MKSCENE 1") {
        return Err(BAD_FILE);
    }
    let name = lines.next().ok_or(BAD_FILE)?.trim();
    if name.chars().count() > 32 || name.chars().any(char::is_control) {
        return Err(BAD_FILE);
    }
    let mut rows = Vec::new();
    for l in lines {
        if rows.len() >= MAX {
            return Err(BAD_FILE);
        }
        let mut w = l.split_whitespace();
        let hash = u64::from_str_radix(w.next().ok_or(BAD_FILE)?, 16).map_err(|_| BAD_FILE)?;
        let mut number = || w.next().and_then(|v| v.parse::<f32>().ok()).ok_or(BAD_FILE);
        let pos = [number()?, number()?, number()?];
        let rot = [number()?, number()?, number()?];
        let frozen = match w.next() {
            Some("0") => false,
            Some("1") => true,
            _ => return Err(BAD_FILE),
        };
        let pose = Pose { pos, rot, frozen };
        if w.next().is_some() || hash == 0 || !pose.valid() {
            return Err(BAD_FILE);
        }
        rows.push((hash, pose));
    }
    if rows.is_empty() {
        return Err(BAD_FILE);
    }
    Ok((name.into(), rows))
}
fn read_slot(slot: usize) -> Result<(String, Vec<(u64, Pose)>)> {
    let path = path(slot)?;
    let md = path.metadata().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            EMPTY
        } else {
            FILE_ERROR
        }
    })?;
    if md.len() > 32768 {
        return Err(BAD_FILE);
    }
    decode(&std::fs::read_to_string(path).map_err(|_| FILE_ERROR)?)
}
fn store(slot: usize, name: &str, layout: &Layout) -> Result<()> {
    if layout.items.is_empty() {
        return Err(NO_OBJECT);
    }
    let s = encode(name, layout.items.iter().map(|x| (x.hash, x.pose)));
    decode(&s)?;
    crate::settings::replace_text(&path(slot)?, &s).map_err(|_| FILE_ERROR)
}
impl Editor {
    fn new() -> Self {
        let mut e = Self {
            step: 3,
            angle: 3,
            dist: 3,
            ..Self::default()
        };
        e.refresh(0);
        e
    }
    fn refresh(&mut self, i: usize) {
        self.slots[i] = match read_slot(i) {
            Ok((s, v)) => Some((s, v.len())),
            Err(EMPTY) => None,
            Err(_) => Some((tr(BAD_FILE).into(), 0)),
        };
    }
    fn aim(&self) -> Result<V> {
        let (p, f, _) = camera()?;
        Ok(add(p, mul(f, DIST[self.dist])))
    }
    fn item(&mut self, g: &Game, hash: u64, name: String, pose: Pose) -> Result<Item> {
        if !pose.valid() {
            return Err(RANGE);
        }
        let model = spawn::model_by_hash(g, hash).ok_or(NOT_FOUND)?;
        let bounds = Bounds::get(g, model).ok_or(FAILED)?;
        self.next += 1;
        Ok(Item {
            id: self.next,
            hash,
            name,
            pose,
            bounds,
        })
    }
    fn load(&mut self, g: &Game, relative: bool) -> Result<Layout> {
        let (_, v) = read_slot(self.slot)?;
        let mut l = self.layout.clone();
        if v.len() + l.items.len() > MAX {
            return Err(FULL);
        }
        let delta = if relative {
            sub(self.aim()?, v[0].1.pos)
        } else {
            [0.; 3]
        };
        l.sel = l.items.len();
        // Resolve the complete file against the current object catalogs before spawning anything.
        for (hash, mut pose) in v {
            if CANCEL.load(Relaxed) || crate::stopping() {
                return Err(CANCELLED);
            }
            let name = crate::menu::scene_model(hash).ok_or(NOT_FOUND)?;
            pose.pos = add(pose.pos, delta);
            l.items.push(self.item(g, hash, name, pose)?);
        }
        Ok(l)
    }
    fn erase(&mut self, g: &Game, ids: &[u64]) {
        let (keys, objects): (Vec<_>, Vec<_>) = ids
            .iter()
            .filter_map(|id| self.live.get(id).map(|o| (*id, *o)))
            .unzip();
        for (id, removed) in keys.into_iter().zip(remove_batch(g, objects)) {
            if removed {
                self.live.remove(&id);
            }
        }
    }
    // Only the scene worker edits objects. Bound recovery to one prop per idle
    // check so a group of disturbed objects cannot queue a burst of placements.
    fn check_frozen(&self, g: &Game, cursor: &mut usize) {
        let items = &self.layout.items;
        for _ in 0..items.len() {
            let i = *cursor % items.len();
            *cursor = i + 1;
            let x = &items[i];
            if !x.pose.frozen {
                continue;
            }
            let Some(&o) = self.live.get(&x.id) else {
                continue;
            };
            if o.measure(g, x.bounds).is_some_and(|p| x.pose.drifted(p)) {
                if o.freeze(g, true).is_ok() {
                    let _ = o.finish_place(g, x);
                }
                break;
            }
        }
    }

    fn apply(&mut self, g: &Game, next: Layout) -> Result<()> {
        if next.items.len() > MAX {
            return Err(FULL);
        }
        if next.items == self.layout.items {
            return Err(NO_CHANGE);
        }
        let mut created = Vec::new();
        for x in &next.items {
            if let Some(&o) = self.live.get(&x.id) {
                let old = self
                    .layout
                    .items
                    .iter()
                    .find(|r| r.id == x.id)
                    .ok_or(MISSING)?;
                if old.pose != x.pose {
                    if old.pose.frozen != x.pose.frozen {
                        o.freeze(g, x.pose.frozen)?;
                    }
                    if old.pose.pos != x.pose.pos || old.pose.rot != x.pose.rot {
                        o.finish_place(g, x)?;
                    }
                }
                continue;
            }
            let result = if CANCEL.load(Relaxed) || crate::stopping() {
                Err(CANCELLED)
            } else {
                create(g, x)
            };
            let result = result.and_then(|o| {
                // Track ownership before setup so rollback can retain failed deletions.
                self.live.insert(x.id, o);
                created.push(x.id);
                if CANCEL.load(Relaxed) || crate::stopping() {
                    return Err(CANCELLED);
                }
                o.freeze(g, x.pose.frozen)?;
                o.finish_place(g, x)?;
                if CANCEL.load(Relaxed) || crate::stopping() {
                    Err(CANCELLED)
                } else {
                    Ok(())
                }
            });
            if let Err(e) = result {
                self.erase(g, &created);
                // Keep any failed cleanup visible and retryable instead of losing ownership.
                for x in next
                    .items
                    .iter()
                    .filter(|x| created.contains(&x.id) && self.live.contains_key(&x.id))
                {
                    self.layout.items.push(x.clone());
                }
                return Err(e);
            }
        }
        let removed: Vec<_> = self
            .live
            .keys()
            .copied()
            .filter(|id| !next.items.iter().any(|x| x.id == *id))
            .collect();
        self.erase(g, &removed);
        if removed.iter().any(|i| self.live.contains_key(i)) {
            self.layout.items.retain(|x| self.live.contains_key(&x.id));
            self.layout.sel = self
                .layout
                .sel
                .min(self.layout.items.len().saturating_sub(1));
            return Err(INVALID);
        }
        self.layout = next;
        Ok(())
    }
    fn commit(&mut self, g: &Game, next: Layout, action: usize) -> Result<String> {
        let changed = match action {
            242 => self.undo.last().ok_or(NO_HISTORY)?.changed,
            243 => self.redo.last().ok_or(NO_HISTORY)?.changed,
            244 | 245 | 249..=256 | 265 => Some(self.layout.current()?.id),
            _ => None,
        };
        let prev = Edit {
            layout: self.layout.clone(),
            changed,
        };
        self.apply(g, next)?;
        match action {
            242 => {
                self.undo.pop();
                push(&mut self.redo, prev);
            }
            243 => {
                self.redo.pop();
                push(&mut self.undo, prev);
            }
            _ => {
                self.redo.clear();
                push(&mut self.undo, prev);
            }
        }
        Ok(self.summary())
    }
    fn summary(&self) -> String {
        match self.layout.current() {
            Ok(x) => format!(
                "{}/{}  {}",
                self.layout.sel + 1,
                self.layout.items.len(),
                x.name
            ),
            _ => tr("Scene empty").into(),
        }
    }
    // One drag is one edit. Do not change the player's camera, input mode or HUD.
    fn carry(&mut self, g: &Game) -> Result<String> {
        let before = self.layout.current()?.clone();
        if !before.pose.frozen {
            return Ok(tr("Freeze the object before carrying it").into());
        }
        let o = *self.live.get(&before.id).ok_or(MISSING)?;
        if !o.live(g) || !crate::menu::is_open() || !crate::game_focused() {
            return Err(MISSING);
        }
        camera()?;
        let mut moving = before.clone();
        let _carry = Carrying::start();
        crate::menu::force_close();
        let result = loop {
            if crate::stopping()
                || CANCEL.load(Relaxed)
                || !crate::game_focused()
                || crate::pressed(0x1b)
            {
                break Err(CANCELLED);
            }
            if crate::menu::is_open() {
                break Ok(());
            }
            let Ok(target) = self.aim() else {
                break Err(NO_CAMERA);
            };
            let d = sub(moving.pose.pos, target);
            if dot(d, d) > 0.000001 {
                moving.pose.pos = target;
                if let Err(e) = o.place(g, &moving) {
                    break Err(e);
                }
                lock(&VIEW).point = Some(target);
            }
            if !crate::nap(std::time::Duration::from_millis(12)) {
                break Err(CANCELLED);
            }
        };
        if let Err(e) = result {
            if !crate::stopping() {
                o.finish_place(g, &before)?;
            }
            return Err(e);
        }
        o.finish_place(g, &moving)?;
        if moving.pose != before.pose {
            push(
                &mut self.undo,
                Edit {
                    layout: self.layout.clone(),
                    changed: Some(before.id),
                },
            );
            self.redo.clear();
            self.layout.items[self.layout.sel] = moving;
        }
        Ok(self.summary())
    }

    fn run(&mut self, g: &Game, cmd: Command) -> Result<String> {
        // Physics can change the centre and rotation between edits. Read only dynamic
        // pieces, never scan world pools or bake a stale placement into a saved file.
        for item in &mut self.layout.items {
            if matches!(cmd, Command::Action(259, _))
                && !self.live.get(&item.id).is_some_and(|o| o.live(g))
            {
                return Err(MISSING);
            }
            if item.pose.frozen {
                continue;
            }
            if let Some(pose) = self
                .live
                .get(&item.id)
                .and_then(|o| o.measure(g, item.bounds))
            {
                item.pose = pose;
            } else if matches!(cmd, Command::Action(259, _)) {
                return Err(MISSING);
            }
        }
        let (i, fwd) = match cmd {
            Command::Add(hash, name) => {
                self.confirm = None;
                let mut l = self.layout.clone();
                if l.items.len() >= MAX {
                    return Err(FULL);
                }
                let (_, ray, _) = camera()?;
                let pose = Pose {
                    pos: self.aim()?,
                    rot: [0., 0., angle((-ray[0]).atan2(ray[1]).to_degrees())],
                    frozen: true,
                };
                l.sel = l.items.len();
                l.items.push(self.item(g, hash, name, pose)?);
                return self.commit(g, l, 236);
            }
            Command::Name(slot, name) => {
                self.confirm = None;
                if slot != self.slot {
                    return Err(INVALID);
                }
                let (_, rows) = read_slot(slot)?;
                let s = encode(name.trim(), rows);
                decode(&s)?;
                crate::settings::replace_text(&path(slot)?, &s).map_err(|_| FILE_ERROR)?;
                self.refresh(slot);
                return Ok(tr("Scene renamed").into());
            }
            Command::CopyCode => {
                self.confirm = None;
                let (name, rows) = read_slot(self.slot)?;
                let shared = crate::share::SharedScene {
                    name,
                    objects: rows
                        .into_iter()
                        .map(|(model, p)| crate::share::SharedSceneObject {
                            model,
                            pos: p.pos,
                            rot: p.rot,
                            frozen: p.frozen,
                        })
                        .collect(),
                };
                let code = crate::share::encode_scene(&shared).map_err(|e| e.message_key())?;
                crate::share::copy_to_clipboard(&code).map_err(|e| e.message_key())?;
                return Ok(tr("Share code copied to clipboard").into());
            }
            Command::ImportCode => {
                const IMPORT_CONFIRM: usize = 9991;
                let raw = crate::share::read_from_clipboard().map_err(|e| e.message_key())?;
                let sc = crate::share::decode_scene(&raw).map_err(|e| e.message_key())?;
                let armed = self
                    .confirm
                    .take()
                    .is_some_and(|(a, k, t)| a == IMPORT_CONFIRM && k == self.slot && t.elapsed().as_secs() < 3);
                if !armed && path(self.slot)?.try_exists().map_err(|_| FILE_ERROR)? {
                    self.confirm = Some((IMPORT_CONFIRM, self.slot, Instant::now()));
                    return Ok(tr("Press again to overwrite the saved scene").into());
                }
                let rows = sc
                    .objects
                    .into_iter()
                    .map(|o| (o.model, Pose { pos: o.pos, rot: o.rot, frozen: o.frozen }));
                let s = encode(&sc.name, rows);
                decode(&s)?;
                crate::settings::replace_text(&path(self.slot)?, &s).map_err(|_| FILE_ERROR)?;
                self.refresh(self.slot);
                return Ok(tr("Scene code imported").into());
            }
            Command::Action(i, f) => (i, f),
        };
        if i == 266 {
            self.confirm = None;
            return self.carry(g);
        }
        let armed = self
            .confirm
            .take()
            .is_some_and(|(a, k, t)| a == i && k == self.slot && t.elapsed().as_secs() < 3);
        if !armed
            && (i == 262
                || i == 264
                || i == 259 && path(self.slot)?.try_exists().map_err(|_| FILE_ERROR)?)
        {
            self.confirm = Some((i, self.slot, Instant::now()));
            return Ok(match i {
                262 => tr("Press again to clear editor objects"),
                264 => tr("Press again to delete the saved scene"),
                _ => tr("Press again to overwrite the saved scene"),
            }
            .into());
        }
        let mut l = self.layout.clone();
        let count = l.items.len();
        let dir = if fwd { 1. } else { -1. };
        match i {
            238 => {
                if count == 0 {
                    return Err(NO_OBJECT);
                }
                self.layout.sel = advance(l.sel, count, fwd);
                return Ok(self.summary());
            }
            239 => {
                let (eye, ray, _) = camera()?;
                self.layout.pick(eye, ray)?;
                return Ok(self.summary());
            }
            240 => {
                let mut x = l.current()?.clone();
                self.next += 1;
                x.id = self.next;
                let offset = (x.bounds.half[0] * 2. + MOVE[self.step]).max(0.1);
                x.pose.pos = add(x.pose.pos, mul(axes(x.pose.rot)[0], offset));
                l.sel = count;
                l.items.push(x);
            }
            241 => {
                l.current()?;
                l.items.remove(l.sel);
                l.sel = l.sel.min(l.items.len().saturating_sub(1));
            }
            242 => l = self.undo.last().ok_or(NO_HISTORY)?.target(&self.layout),
            243 => l = self.redo.last().ok_or(NO_HISTORY)?.target(&self.layout),
            246 => {
                self.dist = advance(self.dist, DIST.len(), fwd);
                return Ok(format!("{} m", DIST[self.dist]));
            }
            247 => {
                self.step = advance(self.step, MOVE.len(), fwd);
                return Ok(format!("{} m", MOVE[self.step]));
            }
            248 => {
                self.angle = advance(self.angle, ROT.len(), fwd);
                return Ok(format!("{}\u{b0}", ROT[self.angle]));
            }
            257 => {
                self.local = !self.local;
                return Ok(self.frame().into());
            }
            258 => {
                self.slot = advance(self.slot, 10, fwd);
                self.refresh(self.slot);
                return Ok(self.slot_label());
            }
            259 => {
                let name = self.slots[self.slot]
                    .as_ref()
                    .filter(|v| v.1 != 0)
                    .map_or("", |v| v.0.as_str());
                store(self.slot, name, &l)?;
                self.refresh(self.slot);
                return Ok(tr("Scene saved").into());
            }
            260 | 261 => {
                l = self.load(g, i == 261)?;
            }
            262 => l = Layout::default(),
            264 => {
                std::fs::remove_file(path(self.slot)?).map_err(|_| FILE_ERROR)?;
                self.refresh(self.slot);
                return Ok(tr("Saved scene deleted").into());
            }
            _ => {
                let x = l.items.get_mut(l.sel).ok_or(NO_OBJECT)?;
                match i {
                    244 => x.pose.pos = self.aim()?,
                    245 => x.pose.frozen = !x.pose.frozen,
                    249..=251 => {
                        let a = axes(if self.local { x.pose.rot } else { [0.; 3] });
                        x.pose.pos = add(x.pose.pos, mul(a[i - 249], dir * MOVE[self.step]));
                    }
                    252..=254 => {
                        let a = &mut x.pose.rot[i - 252];
                        *a = angle(*a + dir * ROT[self.angle]);
                    }
                    255 => snap(g, x)?,
                    256 => x.pose.rot = [0.; 3],
                    265 => {
                        let (_, ray, _) = camera()?;
                        x.pose.rot[2] = angle((-ray[0]).atan2(ray[1]).to_degrees());
                    }
                    _ => return Err(INVALID),
                }
            }
        }
        self.commit(g, l, i)
    }
    fn frame(&self) -> &'static str {
        if self.local { tr("Local") } else { tr("World") }
    }
    fn slot_label(&self) -> String {
        let k = self.slot + 1;
        match &self.slots[self.slot] {
            None => format!("{k} / 10  {}", tr("empty")),
            Some((name, n)) => format!("{k} / 10  {name} ({n})"),
        }
    }
}

#[derive(Default)]
struct View {
    labels: HashMap<usize, String>,
    sel: usize,
    n: usize,
    slot: usize,
    point: Option<V>,
    dynamic: Option<(Owned, Bounds)>,
    dist: f32,
    has_slot: bool,
    steps: [usize; 3],
}
impl Editor {
    fn publish(&self) {
        let selected = self.layout.current().ok();
        let mut labels = HashMap::from([
            (238, self.summary()),
            (242, self.undo.len().to_string()),
            (243, self.redo.len().to_string()),
            (246, format!("{} m", DIST[self.dist])),
            (247, format!("{} m", MOVE[self.step])),
            (248, format!("{}\u{b0}", ROT[self.angle])),
            (257, self.frame().into()),
            (258, self.slot_label()),
        ]);
        if let Some(x) = selected {
            labels.insert(245, if x.pose.frozen { tr("on") } else { tr("off") }.into());
            for i in 0..3 {
                labels.insert(249 + i, format!("{:.2} m", x.pose.pos[i]));
                labels.insert(252 + i, format!("{:.1}\u{b0}", x.pose.rot[i]));
            }
        }
        *lock(&VIEW) = View {
            steps: [self.dist, self.step, self.angle],
            labels,
            sel: self.layout.sel,
            n: self.layout.items.len(),
            point: selected.map(|x| x.pose.pos),
            dynamic: selected
                .filter(|x| !x.pose.frozen)
                .and_then(|x| Some((*self.live.get(&x.id)?, x.bounds))),
            slot: self.slot,
            dist: DIST[self.dist],
            has_slot: self.slots[self.slot].as_ref().is_some_and(|s| s.1 != 0),
        };
    }
}
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}
static VIEW: LazyLock<Mutex<View>> = LazyLock::new(Default::default);
static EDITOR: LazyLock<Mutex<Editor>> = LazyLock::new(|| Mutex::new(Editor::new()));
static CARRY: AtomicBool = AtomicBool::new(false);
struct Carrying;
impl Carrying {
    fn start() -> Self {
        CARRY.store(true, Relaxed);
        Self
    }
}
impl Drop for Carrying {
    fn drop(&mut self) {
        CARRY.store(false, Relaxed);
    }
}
pub fn carrying() -> bool {
    CARRY.load(Relaxed)
}
pub fn visible() -> bool {
    VISIBLE.load(Relaxed) || carrying()
}

struct Worker {
    send: std::sync::mpsc::SyncSender<Command>,
    thread: std::thread::JoinHandle<()>,
}
static WORK: Mutex<Option<Worker>> = Mutex::new(None);
fn start_worker(g: Game) -> std::io::Result<Worker> {
    let (send, recv) = std::sync::mpsc::sync_channel(1);
    let thread = std::thread::Builder::new()
        .name("scene-editor".into())
        .spawn(move || {
            let mut cursor = 0;
            loop {
                use std::sync::mpsc::RecvTimeoutError;
                let monitor = lock(&EDITOR).layout.items.iter().any(|x| x.pose.frozen);
                let cmd = if monitor {
                    match recv.recv_timeout(std::time::Duration::from_millis(150)) {
                        Ok(cmd) => cmd,
                        Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {
                            if crate::stopping() {
                                break;
                            }
                            if crate::game_focused() && !BUSY_NOW.load(Relaxed) {
                                lock(&EDITOR).check_frozen(&g, &mut cursor);
                            }
                            continue;
                        }
                    }
                } else if let Ok(cmd) = recv.recv() {
                    cmd
                } else {
                    break;
                };
                if crate::stopping() {
                    break;
                }
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut e = lock(&EDITOR);
                    let result = e.run(&g, cmd);
                    e.publish();
                    result.unwrap_or_else(|s| tr(s).into())
                }))
                .unwrap_or_else(|_| tr(INVALID).into());
                *lock(&DONE) = Some(result);
                READY.store(true, std::sync::atomic::Ordering::Release);
                BUSY_NOW.store(false, std::sync::atomic::Ordering::Release);
            }
        })?;
    Ok(Worker { send, thread })
}
static READY: AtomicBool = AtomicBool::new(false);
pub fn pending() -> bool {
    READY.load(std::sync::atomic::Ordering::Acquire)
}
static DONE: Mutex<Option<String>> = Mutex::new(None);
static BUSY_NOW: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
pub static VISIBLE: AtomicBool = AtomicBool::new(false);
pub fn markers(g: &Game) -> (Option<V>, f32, usize) {
    let (point, dynamic, dist, sel) = {
        let v = lock(&VIEW);
        (v.point, v.dynamic, v.dist, v.sel)
    };
    let point = match dynamic {
        Some((o, b)) => o.measure(g, b).map(|p| p.pos),
        None => point,
    };
    (point, dist, sel + 1)
}
pub fn label(i: usize, name: &str) -> String {
    if matches!(i, 236 | 237) {
        return format!("{name}  \u{25b8}");
    }
    let v = lock(&VIEW);
    if let Some(value) = v.labels.get(&i) {
        format!("{name}: {value}")
    } else {
        name.into()
    }
}
pub fn slider(i: usize) -> Option<(Option<usize>, usize)> {
    let v = lock(&VIEW);
    match i {
        238 => Some(((v.n > 0).then_some(v.sel), v.n.max(1))),
        258 => Some((Some(v.slot), 10)),
        246..=248 => Some((
            Some(v.steps[i - 246]),
            if i == 246 { DIST.len() } else { MOVE.len() },
        )),
        249..=254 | 257 => Some((None, 1)),
        _ => None,
    }
}
pub fn rename_slot() -> Option<usize> {
    let v = lock(&VIEW);
    v.has_slot.then_some(v.slot)
}
pub enum Command {
    Action(usize, bool),
    Add(u64, String),
    Name(usize, String),
    CopyCode,
    ImportCode,
}
pub fn submit(g: &Game, cmd: Command) -> String {
    if matches!(cmd, Command::Action(263, _)) {
        if !BUSY_NOW.load(Relaxed) {
            return tr("No scene operation in progress").into();
        }
        CANCEL.store(true, Relaxed);
        return tr("Cancel requested").into();
    }
    if BUSY_NOW.swap(true, Relaxed) {
        return tr(BUSY).into();
    }
    CANCEL.store(false, Relaxed);
    READY.store(false, Relaxed);
    *lock(&DONE) = None;
    let mut worker = lock(&WORK);
    if worker.is_none() {
        *worker = start_worker(*g).ok();
    }
    if worker
        .as_ref()
        .is_some_and(|w| w.send.try_send(cmd).is_ok())
    {
        tr("Editing scene...").into()
    } else {
        BUSY_NOW.store(false, Relaxed);
        tr(INVALID).into()
    }
}
pub fn done() -> Option<String> {
    READY.store(false, Relaxed);
    lock(&DONE).take()
}
pub fn show(on: bool) {
    if on && !VISIBLE.swap(true, Relaxed) && !BUSY_NOW.load(Relaxed) {
        if let Ok(e) = EDITOR.try_lock() {
            e.publish();
        }
    } else if !on {
        VISIBLE.store(false, Relaxed)
    }
}
pub fn shutdown(g: &Game) {
    VISIBLE.store(false, Relaxed);
    CANCEL.store(true, Relaxed);
    if let Some(h) = lock(&WORK).take() {
        drop(h.send);
        let _ = h.thread.join();
    }
    if let Some(e) = LazyLock::get(&EDITOR) {
        let mut e = lock(e);
        let ids = e.live.keys().copied().collect::<Vec<_>>();
        e.erase(g, &ids);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn freeze_detects_tipping_and_falling_but_ignores_noise_and_dynamic_props() {
        let target = Pose {
            pos: [0.; 3],
            rot: [0., 0., -180.],
            frozen: true,
        };
        let mut actual = Pose {
            frozen: false,
            ..target
        };
        actual.rot[2] = 179.99;
        actual.pos[2] = -0.001;
        assert!(!target.drifted(actual));
        actual.rot[0] = 1.;
        assert!(target.drifted(actual));
        actual.rot[0] = 0.;
        actual.pos[2] = -0.02;
        assert!(target.drifted(actual));
        assert!(
            !Pose {
                frozen: false,
                ..target
            }
            .drifted(actual)
        );
    }

    pub(crate) fn preview() {
        let mut editor = Editor {
            step: 3,
            angle: 3,
            dist: 3,
            ..Editor::default()
        };
        let mut chair = sample(1, -138.25);
        chair.pose.pos[0] = 1253.75;
        chair.pose.rot[2] = 45.;
        editor.layout.items.push(chair);
        editor.slots[0] = Some(("Boardwalk".into(), 1));
        editor.publish();
    }
    fn sample(id: u64, y: f32) -> Item {
        Item {
            id,
            hash: 0xabc,
            name: "Chair".into(),
            bounds: Bounds {
                mid: [1., -2., 3.],
                half: [1., 2., 3.],
            },
            pose: Pose {
                pos: [0., y, 5.],
                rot: [0.; 3],
                frozen: true,
            },
        }
    }
    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.0001, "{a} != {b}")
    }
    #[test]
    fn rotations_preserve_centre_and_ground_contact() {
        let item = sample(1, 8.);
        for rot in [[0.; 3], [90., 0., 0.], [38., -76., 122.], [-180., 90., 60.]] {
            let a = axes(rot);
            for i in 0..3 {
                near(dot(a[i], a[i]), 1.);
                near(dot(a[i], a[(i + 1) % 3]), 0.);
            }
            let pose = Pose { rot, ..item.pose };
            let centre = (0..3).fold(item.bounds.origin(pose), |p, i| {
                add(p, mul(a[i], item.bounds.mid[i]))
            });
            for i in 0..3 {
                near(centre[i], pose.pos[i])
            }
        }
        near(item.bounds.height([90., 0., 0.]), 2.);
        near(item.bounds.height([0., 90., 0.]), 1.);
        near(angle(185.), -175.);
    }
    #[test]
    fn aim_uses_oriented_bounds_and_nearest_positive_hit() {
        let mut l = Layout {
            items: vec![sample(1, 18.), sample(2, 7.), sample(3, -9.)],
            sel: 0,
        };
        l.pick([0., 0., 5.], [0., 1., 0.]).unwrap();
        assert_eq!(l.sel, 1);
        assert_eq!(l.pick([1.5, 0., 5.], [0., 1., 0.]), Err(NO_HIT));
        l.items[0].pose.rot[2] = 90.;
        l.pick([1.5, 0., 5.], [0., 1., 0.]).unwrap();
        assert_eq!(l.sel, 0);
    }
    #[test]
    fn portable_scene_roundtrip() {
        let mut b = sample(2, 23.);
        b.pose.rot = [2.5, -17., 180.];
        b.pose.frozen = false;
        let rows = vec![(0xabc, sample(1, 15.).pose), (0xdef, b.pose)];
        let data = encode("Pier 2", rows.clone());
        assert_eq!(decode(&data).unwrap(), ("Pier 2".into(), rows.clone()));
        let offset = sub([2., -3., 8.], rows[0].1.pos);
        assert_eq!(add(rows[1].1.pos, offset), [2., 5., 8.]);
    }
    #[test]
    fn rejects_partial_invalid_or_oversized_scenes() {
        for row in [
            "",
            "0 0 0 0 0 0 0 1",
            "1 NaN 0 0 0 0 0 1",
            "1 0 0 0 0 0 361 1",
            "1 1 1",
            "1 0 0 0 0 0 0 2",
            "1 0 0 0 0 0 0 1 extra",
        ] {
            assert!(decode(&format!("MKSCENE 1\nname\n{row}")).is_err());
        }
        let s = encode("test", (0..MAX).map(|_| (1, sample(1, 0.).pose)));
        assert_eq!(decode(&s).unwrap().1.len(), MAX);
        assert!(decode(&(s + "1 0 0 0 0 0 0 1\n")).is_err());
        assert!(decode("MKSCENE 2\nx\n1 0 0 0 0 0 0 1").is_err());
        assert!(path(10).is_err());
    }
    #[test]
    fn physics_readback_preserves_orientation_and_offset() {
        let x = sample(1, 8.);
        for rot in [
            [12., -37., 140.],
            [23., 90., 40.],
            [10., -90., -20.],
            [0., 0., 0.],
        ] {
            let p = Pose { rot, ..x.pose };
            let a = axes(rot);
            let restored = measured_pose(x.bounds.origin(p), a, x.bounds.mid).unwrap();
            let b = axes(restored.rot);
            for j in 0..3 {
                near(p.pos[j], restored.pos[j]);
                near(dot(a[j], b[j]), 1.);
            }
        }
        assert!(measured_pose([0.; 3], [[0.; 3]; 3], [0.; 3]).is_none());
    }
    #[test]
    fn history_preserves_unrelated_physics_and_selection_changes() {
        let old = Layout {
            items: vec![sample(1, 0.), sample(2, 1.)],
            sel: 0,
        };
        let mut now = Layout {
            items: vec![sample(1, 8.), sample(2, 9.)],
            sel: 1,
        };
        now.items[1].pose.frozen = false;
        let undo = Edit {
            layout: old.clone(),
            changed: Some(1),
        }
        .target(&now);
        assert_eq!(undo.items[0].pose, old.items[0].pose);
        assert_eq!(undo.items[1].pose, now.items[1].pose);
        let mut moved = undo.clone();
        moved.items[1].pose.pos[1] = 50.;
        let redo = Edit {
            layout: now.clone(),
            changed: Some(1),
        }
        .target(&moved);
        assert_eq!(redo.items[0].pose, now.items[0].pose);
        assert_eq!(redo.items[1].pose, moved.items[1].pose);
        let mut after_add = now.clone();
        after_add.items.push(sample(3, 42.));
        assert_eq!(
            Edit {
                layout: old,
                changed: None
            }
            .target(&after_add)
            .items,
            now.items
        );
    }
    #[test]
    fn undo_stack_is_bounded() {
        let mut stack = vec![];
        for i in 0..LIMIT + 2 {
            push(
                &mut stack,
                Layout {
                    sel: 0,
                    items: vec![sample(i as u64, 0.)],
                },
            )
        }
        assert_eq!(stack.len(), LIMIT);
        assert_eq!(stack.first().unwrap().items[0].id, 2);
        assert_eq!(advance(0, 10, false), 9);
        assert_eq!(advance(9, 10, true), 0);
    }
}
