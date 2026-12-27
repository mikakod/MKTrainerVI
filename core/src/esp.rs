
use crate::lang::tr;
use crate::locate::Game;
use crate::log;
use crate::mem::{ptr_ok, read, read_bytes};
use crate::scriptthread::{IS_VEHICLE_DRIVEABLE, PLAYER_PED_ID, handle_of, native};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(crate) mod chams;

pub static MODE: AtomicUsize = AtomicUsize::new(0);
pub(crate) const MODES: [(&str, u8); 6] = [("Off", 0), ("People", 1), ("Vehicles", 2), ("People & vehicles", 3), ("Loot", 4), ("Everything", 7)];
const PEOPLE: u8 = 1;
const VEHICLES: u8 = 2;
const LOOT: u8 = 4;

pub(crate) fn hide_from_capture(on: bool) {
    let h = HWND_.load(Ordering::Relaxed) as HWND;
    if !h.is_null() {
        unsafe { SetWindowDisplayAffinity(h, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) };
    }
}

fn mask() -> u8 {
    MODES[MODE.load(Ordering::Relaxed) % MODES.len()].1
}

// Chams needs the existing ped scan, independently of the box/label filter.
fn scan_mask(display: u8, silhouettes: bool) -> u8 {
    display | if silhouettes { PEOPLE } else { 0 }
}

pub static RANGE: AtomicUsize = AtomicUsize::new(1);
const RANGES: [f32; 4] = [50.0, 100.0, 200.0, 400.0];

pub static BOX_STYLE: AtomicUsize = AtomicUsize::new(0);
pub(crate) const BOX_STYLES: [&str; 4] = ["Corners", "Glow corners", "Full box", "Minimal"];

pub static LOOT_STYLE: AtomicUsize = AtomicUsize::new(0);
pub(crate) const LOOT_STYLES: [&str; 4] = ["Gold emission", "Category glow", "Beacon", "Minimal"];

pub static THEME: AtomicUsize = AtomicUsize::new(0);
pub(crate) const THEMES: [&str; 3] = ["Tactical", "Soft pastel", "High contrast"];

pub static SHAPE: AtomicUsize = AtomicUsize::new(0);
pub(crate) const SHAPES: [&str; 3] = ["Tall", "Slim", "Natural"];

pub static LABELS: AtomicUsize = AtomicUsize::new(0);
pub(crate) const LABEL_MODES: [&str; 3] = ["Full", "Compact", "Off"];

const IS_PED_DEAD_OR_DYING: u64 = 0x7736_AFC7_CCE8_2124;
const IS_PED_A_COP: u64 = 0xCC53_2654_BF7A_E433;
const IS_PED_IN_COMBAT: u64 = 0x9959_D871_B7A6_0E03;
const GET_RELATIONSHIP_BETWEEN_PEDS: u64 = 0xF150_8EDE_145A_52C5;
const IS_LAW_ENFORCEMENT_VEHICLE: u64 = 0x1A22_2320_871F_DED3;
const IS_PED_IN_VEHICLE: u64 = 0xD864_4624_5C11_B5F8;
const IS_PED_HUMAN: u64 = 0x566D_8862_467F_F9E2;
const IS_PED_ARMED: u64 = 0xF5C1_568E_3496_F097;
const GET_SCREEN_COORD_FROM_WORLD_COORD: u64 = 0x3374_F139_34AF_2850;

const POLICE: u8 = 1;
const HOSTILE: u8 = 2;
const DEAD: u8 = 4;
const MINE: u8 = 8;
const ANIMAL: u8 = 16;
const ALLY: u8 = 32;
const ARMED: u8 = 64;

const NEAR_PLANE: f32 = 0.1;

#[derive(Clone, Copy)]
struct Classification {
    tag: u8,
    partner: Option<chams::Partner>,
}

type Tags = HashMap<(u64, u32), Classification>;
static TAGS: Mutex<Option<Arc<Tags>>> = Mutex::new(None);
static HWND_: AtomicUsize = AtomicUsize::new(0);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

pub fn label() -> String {
    format!("{}: {}", tr("ESP"), tr(MODES[MODE.load(Ordering::Relaxed) % MODES.len()].0))
}

pub fn range_label() -> String {
    format!("{}: {} m", tr("ESP Range"), RANGES[RANGE.load(Ordering::Relaxed) % 4])
}

pub fn cycle() -> String {
    MODE.store((MODE.load(Ordering::Relaxed) + 1) % MODES.len(), Ordering::Relaxed);
    label()
}

pub fn prev() -> String {
    MODE.store((MODE.load(Ordering::Relaxed) + MODES.len() - 1) % MODES.len(), Ordering::Relaxed);
    label()
}

pub fn prev_range() -> String {
    RANGE.store((RANGE.load(Ordering::Relaxed) + 3) % 4, Ordering::Relaxed);
    range_label()
}

pub fn cycle_range() -> String {
    RANGE.store((RANGE.load(Ordering::Relaxed) + 1) % 4, Ordering::Relaxed);
    range_label()
}

fn step_opt(atom: &AtomicUsize, len: usize, fwd: bool) -> usize {
    let cur = atom.load(Ordering::Relaxed) % len;
    let next = if fwd { (cur + 1) % len } else { (cur + len - 1) % len };
    atom.store(next, Ordering::Relaxed);
    next
}

pub fn box_label() -> String {
    format!("{}: {}", tr("ESP Box Style"), tr(BOX_STYLES[BOX_STYLE.load(Ordering::Relaxed) % BOX_STYLES.len()]))
}
pub fn step_box(fwd: bool) -> String {
    step_opt(&BOX_STYLE, BOX_STYLES.len(), fwd);
    box_label()
}

pub fn loot_style_label() -> String {
    format!("{}: {}", tr("Loot Style"), tr(LOOT_STYLES[LOOT_STYLE.load(Ordering::Relaxed) % LOOT_STYLES.len()]))
}
pub fn step_loot_style(fwd: bool) -> String {
    step_opt(&LOOT_STYLE, LOOT_STYLES.len(), fwd);
    loot_style_label()
}

pub fn theme_label() -> String {
    format!("{}: {}", tr("ESP Colours"), tr(THEMES[THEME.load(Ordering::Relaxed) % THEMES.len()]))
}
pub fn step_theme(fwd: bool) -> String {
    step_opt(&THEME, THEMES.len(), fwd);
    theme_label()
}

pub fn shape_label() -> String {
    format!("{}: {}", tr("Box Proportions"), tr(SHAPES[SHAPE.load(Ordering::Relaxed) % SHAPES.len()]))
}
pub fn step_shape(fwd: bool) -> String {
    step_opt(&SHAPE, SHAPES.len(), fwd);
    shape_label()
}

pub fn labels_label() -> String {
    format!("{}: {}", tr("ESP Labels"), tr(LABEL_MODES[LABELS.load(Ordering::Relaxed) % LABEL_MODES.len()]))
}
pub fn step_labels(fwd: bool) -> String {
    step_opt(&LABELS, LABEL_MODES.len(), fwd);
    labels_label()
}

pub(crate) fn is_overlay(h: HWND) -> bool {
    h as usize == HWND_.load(Ordering::Relaxed)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn f3(b: &[u8], at: usize) -> [f32; 3] {
    let f = |i: usize| f32::from_le_bytes(b[at + 4 * i..at + 4 * i + 4].try_into().unwrap());
    [f(0), f(1), f(2)]
}

fn unpack(b: &[u8], at: usize) -> [f32; 3] {
    let [x, y, z] = f3(b, at);
    let c = |i: usize| f32::from(i16::from_le_bytes([b[at + 12 + 2 * i], b[at + 13 + 2 * i]])) * 32.0;
    [x + c(0), y + c(1), z]
}

struct Cam {
    right: [f32; 3],
    fwd: [f32; 3],
    up: [f32; 3],
    pos: [f32; 3],
    t: f32,
    aspect: f32,
}

fn camera(g: &Game) -> Option<Cam> {
    let b: [u8; 0x54] = read(g.base + g.build.offsets.camera)?;
    let fov = f32::from_le_bytes(b[0x50..0x54].try_into().unwrap());
    let [w, h]: [i32; 2] = read(g.base + g.build.offsets.render_size)?;
    let aspect = if w > 0 && h > 0 { w as f32 / h as f32 } else { 16.0 / 9.0 };
    (1.0..170.0).contains(&fov).then(|| Cam { right: f3(&b, 0), fwd: f3(&b, 0x10), up: f3(&b, 0x20), pos: unpack(&b, 0x30), t: (fov.to_radians() / 2.0).tan(), aspect })
}

pub(crate) fn camera_listener() -> Option<([f32; 3], [f32; 3], [f32; 3])> {
    let base = crate::scriptthread::game_base();
    if base == 0 {
        return None;
    }
    let b: [u8; 0x54] = read(base + crate::build::BUILDS[0].offsets.camera)?;
    let fov = f32::from_le_bytes(b[0x50..0x54].try_into().unwrap());
    if !(1.0..170.0).contains(&fov) {
        return None;
    }
    let right = f3(&b, 0);
    let fwd = f3(&b, 0x10);
    let pos = unpack(&b, 0x30);
    let ok = |v: [f32; 3]| {
        v.iter().all(|x| x.is_finite()) && (0.5..=1.5).contains(&(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
    };
    (ok(right) && ok(fwd) && pos.iter().all(|x| x.is_finite())).then_some((pos, fwd, right))
}

pub(crate) fn camera_axes() -> Option<([f32; 3], [f32; 3])> {
    camera_listener().map(|(_, fwd, right)| (fwd, right))
}

fn project(c: &Cam, p: [f32; 3]) -> Option<(f32, f32)> {
    let d = sub(p, c.pos);
    let depth = dot(d, c.fwd);
    (depth > NEAR_PLANE).then(|| (0.5 + 0.5 * dot(d, c.right) / (depth * c.t * c.aspect), 0.5 - 0.5 * dot(d, c.up) / (depth * c.t)))
}

fn project_cam_space(c: &Cam, rx: f32, ry: f32, depth: f32, w: f32, h: f32) -> Option<(f32, f32)> {
    let sx = (0.5 + 0.5 * rx / (depth * c.t * c.aspect)) * w;
    let sy = (0.5 - 0.5 * ry / (depth * c.t)) * h;
    (sx.is_finite() && sy.is_finite()).then_some((sx, sy))
}

struct Ent {
    ptr: u64,
    generation: u32,
    vehicle: bool,
    arch: u64,
    rows: [[f32; 3]; 3],
    pos: [f32; 3],
}

fn scan_origin(g: &Game, player_pos: [f32; 3]) -> [f32; 3] {
    if crate::toggles::is_on(crate::toggles::FREECAM) && let Some(c) = camera(g) {
        return c.pos;
    }
    player_pos
}

fn walk(g: &Game, n: u64, skip: u64, from: [f32; 3], range: f32, out: &mut Vec<Ent>, filter: Option<(&Tags, usize)>) {
    let ptr = |a: u64| read::<u64>(a).filter(|&v| ptr_ok(v)).unwrap_or(0);
    let pool = ptr(g.base + g.build.offsets.entity_pools + n * 8);
    if pool == 0 {
        return;
    }
    let (storage, elem, cap, flags, occ) = (ptr(pool), u64::from(read::<u32>(pool + 8).unwrap_or(0)), read::<u32>(pool + 0xc).unwrap_or(0).min(4096), ptr(pool + 0x28), read::<u32>(pool + 0x30).unwrap_or(0));
    if storage == 0 || flags == 0 || occ == 0 || !(0x80..=0x4_0000).contains(&elem) {
        return;
    }
    let Some(fl) = read_bytes(flags, cap as usize * 4) else { return };
    let range2 = range * range;
    for (i, f) in fl.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).enumerate() {
        let ptr = storage + i as u64 * elem;
        if f & occ != occ || ptr == skip {
            continue;
        }
        let generation = f & 0x07fe_0000;
        // In a Chams-only ped pass the renderer already requires a matching
        // classification. Reject other slots before copying the live transform.
        if let Some((tags, mode)) = filter
            && !tags.get(&(ptr, generation)).is_some_and(|&c| chams::matches_target(mode, c))
        {
            continue;
        }
        let Some(b) = read::<[u8; 0x80]>(ptr) else { continue };
        let pos = unpack(&b, 0x70);
        let d = sub(pos, from);
        if b[0x30] != n as u8 || dot(d, d) > range2 {
            continue;
        }
        let arch = u64::from_le_bytes(b[0x20..0x28].try_into().unwrap());
        out.push(Ent { ptr, generation, vehicle: n == 2, arch, rows: [f3(&b, 0x40), f3(&b, 0x50), f3(&b, 0x60)], pos });
    }
}

fn entities(g: &Game, mode: u8, out: &mut Vec<Ent>, filter: Option<(&Tags, usize)>) -> Option<[f32; 3]> {
    out.clear();
    let me = crate::game::player_ped(g).ok()?;
    let player_pos = crate::game::world_position(me)?;
    let origin = scan_origin(g, player_pos);
    let range = RANGES[RANGE.load(Ordering::Relaxed) % 4];
    if mode & PEOPLE != 0 && filter.is_none_or(|(tags, _)| !tags.is_empty()) {
        walk(g, 3, me, origin, range, out, filter);
    }
    if mode & VEHICLES != 0 {
        walk(g, 2, me, origin, range, out, None);
    }
    Some(origin)
}

pub fn tick(g: &Game) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if crate::director::clean_on() {
        *TAGS.lock().unwrap_or_else(|p| p.into_inner()) = None;
        LOOT_SEEN.lock().unwrap_or_else(|p| p.into_inner()).clear();
        return;
    }
    let mode = scan_mask(mask(), chams::showing() && crate::game_focused());
    if mode & LOOT == 0 {
        LOOT_SEEN.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }
    if mode == 0 {
        *TAGS.lock().unwrap_or_else(|p| p.into_inner()) = None;
        return;
    }
    {
        let mut l = LAST.lock().unwrap_or_else(|p| p.into_inner());
        if l.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
            return;
        }
        *l = Some(Instant::now());
    }
    if mode & LOOT != 0 {
        loot_scan(g);
    }
    if mode & (PEOPLE | VEHICLES) == 0 {
        *TAGS.lock().unwrap_or_else(|p| p.into_inner()) = None;
        return;
    }
    let g = *g;
    let guards = crate::people::guards();
    let r = crate::scriptthread::call(move || {
        let mut ents = Vec::new();
        let silhouettes = chams::showing() && crate::game_focused();
        let display = mask();
        let mode = scan_mask(display, silhouettes);
        if mode & (PEOPLE | VEHICLES) == 0 || crate::director::clean_on() {
            return None;
        }
        entities(&g, mode, &mut ents, None)?;
        let me = native(PLAYER_PED_ID, &[])?;
        let yes = |id: u64, a: &[u64]| native(id, a).is_some_and(|r| r[0] & 0xff != 0);
        // The switch partner can be unset even with the other lead on screen.
        let partners = silhouettes.then(|| chams::PartnerScan::new(g.base, [me[0], me[1]], &ents, &guards));
        let boxes = display & PEOPLE != 0;
        let targets = if silhouettes { chams::target_mode() } else { chams::ALL_NPCS };
        let partner_only = silhouettes && !boxes && targets == chams::PARTNER_ONLY;
        let need_combat = boxes || chams::needs_combat(targets);
        let need_police = boxes || targets == chams::ENEMIES_POLICE;
        let tags: HashMap<_, _> = ents
            .iter()
            .filter_map(|e| {
                if partner_only && !e.vehicle && partners.as_ref().is_some_and(|s| !s.candidate(e)) {
                    return None;
                }
                let h = handle_of(g.base, e.ptr);
                if h[0] == 0 {
                    return None;
                }
                let partner = partners.as_ref().and_then(|scan| scan.identify(e, h, &guards));
                // No need for combat, weapon or police queries on the crowd
                // unless the separate ESP people display needs its labels.
                if partner_only && !e.vehicle && partner.is_none() {
                    return None;
                }
                let tag = if e.vehicle {
                    let mine = yes(IS_PED_IN_VEHICLE, &[me[0], me[1], h[0], h[1], 0, 0, 0]);
                    if mine {
                        MINE
                    } else {
                        let wrecked = !yes(IS_VEHICLE_DRIVEABLE, &[h[0], h[1], 0, 0]);
                        (if wrecked { DEAD } else { 0 }) | if yes(IS_LAW_ENFORCEMENT_VEHICLE, &h) { POLICE } else { 0 }
                    }
                } else if yes(IS_PED_DEAD_OR_DYING, &[h[0], h[1], 1]) {
                    DEAD | if !yes(IS_PED_HUMAN, &h) { ANIMAL } else { 0 }
                } else {
                    let ally = guards.contains(&h);
                    let animal = !yes(IS_PED_HUMAN, &h);
                    let cop = need_police && !animal && yes(IS_PED_A_COP, &h);
                    let hostile = need_combat && !ally && (yes(IS_PED_IN_COMBAT, &[h[0], h[1], me[0], me[1]]) || native(GET_RELATIONSHIP_BETWEEN_PEDS, &[h[0], h[1], me[0], me[1]]).is_some_and(|r| r[0] as u32 == 5));
                    let armed = boxes && !ally && !animal && !cop && !hostile && yes(IS_PED_ARMED, &[h[0], h[1], 7]);
                    (if ally { ALLY } else { 0 })
                        | (if animal { ANIMAL } else { 0 })
                        | (if cop { POLICE } else { 0 })
                        | (if hostile { HOSTILE } else { 0 })
                        | (if armed { ARMED } else { 0 })
                };
                Some(((e.ptr, e.generation), Classification { tag, partner }))
            })
            .collect();
        Some(tags)
    })
    .flatten();
    if let Some(tags) = r {
        *TAGS.lock().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(tags));
    }
}

fn vehicle_name(hash: u64) -> Option<String> {
    crate::vehicles::name_by_hash(hash)
}

fn is_animal(hash: u64) -> bool {
    crate::people::is_animal(hash)
}

fn palette(vehicle: bool, tag: u8) -> u32 {
    let theme = THEME.load(Ordering::Relaxed) % THEMES.len();
    match (theme, vehicle, tag) {
        (1, _, t) if t & DEAD != 0 => 0x5b6472,
        (2, _, t) if t & DEAD != 0 => 0x788292,
        (_, _, t) if t & DEAD != 0 => 0x646c79,

        (1, _, t) if t & ALLY != 0 => 0xa3e635,
        (2, _, t) if t & ALLY != 0 => 0x00e676,
        (_, _, t) if t & ALLY != 0 => 0x22c55e,

        (1, _, t) if t & POLICE != 0 => 0x60a5fa,
        (2, _, t) if t & POLICE != 0 => 0x2563eb,
        (_, _, t) if t & POLICE != 0 => 0x3b82f6,

        (1, _, t) if t & HOSTILE != 0 => 0xfb7185,
        (2, _, t) if t & HOSTILE != 0 => 0xff2040,
        (_, _, t) if t & HOSTILE != 0 => 0xff4757,

        (1, _, t) if t & ANIMAL != 0 => 0x7dd3fc,
        (2, _, t) if t & ANIMAL != 0 => 0x38e8ff,
        (_, _, t) if t & ANIMAL != 0 => 0x66d9ff,

        (1, false, t) if t & ARMED != 0 => 0xfdba74,
        (2, false, t) if t & ARMED != 0 => 0xff7a00,
        (_, false, t) if t & ARMED != 0 => 0xfb923c,

        (1, true, _) => 0x3ce8b5,
        (2, true, _) => 0xffc400,
        (_, true, _) => 0xf5b041,

        (1, false, _) => 0x9ca3af,
        (2, false, _) => 0xd1d5db,
        (_, false, _) => 0xb0b8c5,
    }
}

fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |sh: u32| {
        let ca = ((a >> sh) & 0xff) as f32;
        let cb = ((b >> sh) & 0xff) as f32;
        (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Lift darker accent colours toward white so pill text stays readable over the dark backdrop.
fn lift_text_colour(col: u32) -> u32 {
    let r = ((col >> 16) & 0xff) as f32;
    let g = ((col >> 8) & 0xff) as f32;
    let b = (col & 0xff) as f32;
    let luma = 0.299 * r + 0.587 * g + 0.114 * b;
    let t = if luma < 175.0 { ((175.0 - luma) / 175.0 * 0.55).clamp(0.18, 0.55) } else { 0.12 };
    mix_rgb(col, 0xffffff, t)
}

fn distance_fade(dist: f32, range: f32, priority: bool, dead: bool) -> f32 {
    let frac = (dist / range.max(1.0)).clamp(0.0, 1.0);
    let floor = if priority { 0.70 } else { 0.48 };
    let base = if frac <= 0.35 { 1.0 } else { 1.0 - ((frac - 0.35) / 0.65) * (1.0 - floor) };
    (if dead { base * 0.68 } else { base }).clamp(0.30, 1.0)
}

fn entity_priority(vehicle: bool, tag: u8, selected: bool) -> u8 {
    if selected {
        6
    } else if tag & DEAD != 0 {
        0
    } else if tag & HOSTILE != 0 {
        5
    } else if tag & POLICE != 0 {
        4
    } else if tag & ALLY != 0 {
        4
    } else if !vehicle && tag & ARMED != 0 {
        3
    } else if vehicle {
        2
    } else {
        1
    }
}

fn format_entity_label(dist: f32, vehicle: bool, tag: u8, selected: bool, veh_name: Option<&str>, label_mode: usize) -> String {
    if label_mode == 0 {
        let mut parts: Vec<String> = Vec::with_capacity(4);
        if vehicle {
            if let Some(n) = veh_name.filter(|s| !s.is_empty()) {
                parts.push(n.to_string());
            }
            if tag & DEAD != 0 {
                parts.push("Wrecked".into());
            } else if tag & POLICE != 0 {
                parts.push("Police".into());
            }
            parts.push(format!("{dist:.0} m"));
        } else {
            if selected {
                parts.push("Selected".into());
            }
            if tag & DEAD != 0 {
                parts.push("Dead".into());
            } else {
                if tag & ALLY != 0 {
                    parts.push("Ally".into());
                }
                if tag & POLICE != 0 {
                    parts.push("Police".into());
                }
                if tag & HOSTILE != 0 {
                    parts.push("Hostile".into());
                }
                if tag & ANIMAL != 0 {
                    parts.push("Animal".into());
                }
                if tag & ARMED != 0 && tag & (POLICE | ALLY | ANIMAL | HOSTILE) == 0 {
                    parts.push("Armed".into());
                }
            }
            parts.push(format!("{dist:.0} m"));
        }
        parts.join(" · ")
    } else {
        let mut l = format!("{dist:.0}m");
        if selected {
            l += " *";
        }
        if vehicle {
            if tag & DEAD != 0 {
                l += " x";
            } else if tag & POLICE != 0 {
                l += " PD";
            }
        } else if tag & DEAD != 0 {
            l += " x";
        } else {
            if tag & ALLY != 0 {
                l += " A";
            }
            if tag & POLICE != 0 {
                l += " PD";
            }
            if tag & HOSTILE != 0 {
                l += " !";
            }
            if tag & ANIMAL != 0 {
                l += " pet";
            }
            if tag & ARMED != 0 && tag & (POLICE | ALLY | ANIMAL | HOSTILE) == 0 {
                l += " +";
            }
        }
        l
    }
}

fn arch_bounds(arch: u64) -> Option<([f32; 3], [f32; 3])> {
    let b = ptr_ok(arch).then(|| read::<[u8; 0x1c]>(arch + 0x30)).flatten()?;
    let (lo, hi) = (f3(&b, 0), f3(&b, 0x10));
    (0..3).all(|i| lo[i].is_finite() && hi[i].is_finite() && lo[i] < hi[i] && hi[i] - lo[i] < 60.0).then_some((lo, hi))
}

fn project_cuboid(c: &Cam, pos: [f32; 3], rows: [[f32; 3]; 3], lo: [f32; 3], hi: [f32; 3], w: f32, h: f32, ped_shape: Option<usize>) -> Option<RECT> {
    let mut cam_pts = [[0.0f32; 3]; 8];
    let mut front_count = 0usize;
    for (k, cp) in cam_pts.iter_mut().enumerate() {
        let o = [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }];
        let p: [f32; 3] = std::array::from_fn(|i| pos[i] + rows[0][i] * o[0] + rows[1][i] * o[1] + rows[2][i] * o[2]);
        let d = sub(p, c.pos);
        let depth = dot(d, c.fwd);
        *cp = [dot(d, c.right), dot(d, c.up), depth];
        if depth > NEAR_PLANE {
            front_count += 1;
        }
    }
    if front_count == 0 {
        return None;
    }

    let (mut l, mut t, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut any = false;
    let mut include = |sx: f32, sy: f32| {
        l = l.min(sx);
        t = t.min(sy);
        r = r.max(sx);
        b = b.max(sy);
        any = true;
    };

    for cp in &cam_pts {
        if cp[2] > NEAR_PLANE {
            let (sx, sy) = project_cam_space(c, cp[0], cp[1], cp[2], w, h)?;
            include(sx, sy);
        }
    }
    if front_count < 8 {
        for axis in 0..3 {
            let bit = 1 << axis;
            for a in 0..8 {
                if a & bit != 0 {
                    continue;
                }
                let b_idx = a | bit;
                let (pa, pb) = (cam_pts[a], cam_pts[b_idx]);
                if (pa[2] > NEAR_PLANE) != (pb[2] > NEAR_PLANE) {
                    let denom = pb[2] - pa[2];
                    if denom.abs() < 1e-6 {
                        continue;
                    }
                    let frac = (NEAR_PLANE - pa[2]) / denom;
                    let ix = pa[0] + (pb[0] - pa[0]) * frac;
                    let iy = pa[1] + (pb[1] - pa[1]) * frac;
                    let (sx, sy) = project_cam_space(c, ix, iy, NEAR_PLANE, w, h)?;
                    include(sx, sy);
                }
            }
        }
    }
    if !any {
        return None;
    }

    if let Some(shape) = ped_shape && front_count == 8 {
        let max_ratio = match shape {
            0 => Some(0.54f32),
            1 => Some(0.45f32),
            _ => None,
        };
        if let Some(ratio) = max_ratio {
            let (bw, bh) = (r - l, b - t);
            if bh > 8.0 && bw > bh * ratio {
                let half = bh * ratio * 0.5;
                let cx = (l + r) * 0.5;
                l = cx - half;
                r = cx + half;
            }
        }
    }

    let (vl, vt, vr, vb) = (l.max(0.0), t.max(0.0), r.min(w), b.min(h));
    if vr <= vl + 1.0 || vb <= vt + 1.0 {
        return None;
    }
    if vr - vl >= w * 0.92 && vb - vt >= h * 0.92 {
        return None;
    }
    let cl = l.clamp(-w, w * 2.0);
    let ct = t.clamp(-h, h * 2.0);
    let cr = r.clamp(-w, w * 2.0);
    let cb = b.clamp(-h, h * 2.0);
    Some(RECT { left: cl as i32, top: ct as i32, right: cr as i32 + 1, bottom: cb as i32 + 1 })
}

fn screen_box(c: &Cam, e: &Ent, w: f32, h: f32, animal: bool) -> Option<RECT> {
    let (mut lo, mut hi) = arch_bounds(e.arch).unwrap_or(([-0.4, -0.4, -1.0], [0.4, 0.4, 1.0]));
    let shape = SHAPE.load(Ordering::Relaxed) % SHAPES.len();
    let ped_shape = if !e.vehicle && !animal {
        match shape {
            0 => {
                (lo[0], hi[0], lo[1], hi[1]) = (-0.23, 0.23, -0.20, 0.20);
                lo[2] -= 0.08;
                hi[2] += 0.16;
            }
            1 => {
                (lo[0], hi[0], lo[1], hi[1]) = (-0.19, 0.19, -0.17, 0.17);
                lo[2] -= 0.10;
                hi[2] += 0.18;
            }
            _ => (lo[0], hi[0], lo[1], hi[1]) = (-0.30, 0.30, -0.25, 0.25),
        }
        Some(shape)
    } else {
        None
    };
    project_cuboid(c, e.pos, e.rows, lo, hi, w, h, ped_shape)
}

pub fn check(g: &Game) -> String {
    let g = *g;
    let aspect = crate::shot::game_window()
        .map(|gw| {
            let mut r: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetClientRect(gw, &mut r) };
            r.right as f32 / r.bottom.max(1) as f32
        })
        .unwrap_or(16.0 / 9.0);
    crate::scriptthread::call(move || {
        let cam = camera(&g).ok_or("no camera")?;
        let mut ents = Vec::new();
        let me = crate::game::player_ped(&g).map_err(|_| "no player")?;
        let at = crate::game::world_position(me).ok_or("no player")?;
        walk(&g, 3, 0, at, 60.0, &mut ents, None);
        walk(&g, 2, 0, at, 60.0, &mut ents, None);
        let mut out = vec![format!("window aspect {aspect:.3}, render aspect {:.3}", cam.aspect)];
        for e in ents.iter().take(10) {
            let (mut x, mut y) = (-2.0f32, -2.0f32);
            let v = crate::scriptthread::v3(e.pos);
            let ok = native(GET_SCREEN_COORD_FROM_WORLD_COORD, &[v[0], v[1], &mut x as *mut f32 as u64, &mut y as *mut f32 as u64]).map(|r| r[0] & 0xff);
            let ours = project(&cam, e.pos);
            out.push(format!("{:#x} {} game {ok:?} ({x:.4}, {y:.4}) ours {:.4?}", e.ptr, if e.vehicle { "veh" } else { "ped" }, ours));
        }
        Ok::<_, &str>(out.join("\n"))
    })
    .map_or_else(|| "no script thread".into(), |r| r.unwrap_or_else(str::to_string))
}

fn premul_blend_pixel(dst: u32, inv: u32, src_premul: u32) -> u32 {
    if dst == 0 {
        return src_premul;
    }
    // Scale red/blue and alpha/green in pairs. Each 16-bit lane holds
    // one product and its rounding bias for exact division by 255.
    const MASK: u32 = 0x00ff_00ff;
    let scale = |pair: u32| {
        let p = (pair & MASK) * inv + 0x0080_0080;
        ((p + ((p >> 8) & MASK)) >> 8) & MASK
    };
    src_premul + scale(dst) + (scale(dst >> 8) << 8)
}

fn rects_overlap(a: &RECT, b: &RECT, pad: i32) -> bool {
    a.left < b.right + pad && a.right + pad > b.left && a.top < b.bottom + pad && a.bottom + pad > b.top
}

fn clamp_rect_in_viewport(r: RECT, w: i32, h: i32, margin: i32) -> RECT {
    let rw = r.right - r.left;
    let rh = r.bottom - r.top;
    let max_l = (w - rw - margin).max(margin);
    let max_t = (h - rh - margin).max(margin);
    let left = r.left.clamp(margin, max_l);
    let top = r.top.clamp(margin, max_t);
    RECT { left, top, right: left + rw, bottom: top + rh }
}

fn place_label_rect(preferred: RECT, alt_top: Option<RECT>, bounds: (i32, i32), important: bool, force: bool, placed: &[RECT]) -> Option<RECT> {
    let (w, h) = bounds;
    let margin = 4;
    let pad = 2;
    let pref = clamp_rect_in_viewport(preferred, w, h, margin);
    if !placed.iter().any(|p| rects_overlap(&pref, p, pad)) {
        return Some(pref);
    }
    if important || force {
        if let Some(alt) = alt_top {
            let alt = clamp_rect_in_viewport(alt, w, h, margin);
            if !placed.iter().any(|p| rects_overlap(&alt, p, pad)) {
                return Some(alt);
            }
        }
        let rh = pref.bottom - pref.top;
        let rw = pref.right - pref.left;
        let mut cand = pref;
        for _ in 0..2 {
            let Some(blocker_bottom) = placed.iter().filter(|p| rects_overlap(&cand, p, pad)).map(|p| p.bottom).max() else {
                return Some(cand);
            };
            let next_top = blocker_bottom + pad + 1;
            if next_top + rh > h - margin || next_top - pref.top > rh * 2 + 12 {
                break;
            }
            cand = RECT { left: pref.left, top: next_top, right: pref.left + rw, bottom: next_top + rh };
            if !placed.iter().any(|p| rects_overlap(&cand, p, pad)) {
                return Some(cand);
            }
        }
    }
    force.then_some(pref)
}

struct PendingText {
    tx: i32,
    ty: i32,
    utf16: Vec<u16>,
    col: u32,
    fixup: RECT,
}

struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    font: HFONT,
    old_font: HGDIOBJ,
    px: *mut u32,
    w: i32,
    h: i32,
    drawn: Vec<RECT>,
    pending_text: Vec<PendingText>,
}

impl Surface {
    unsafe fn new(w: i32, h: i32) -> Option<Surface> {
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            ReleaseDC(std::ptr::null_mut(), screen);
            if dc.is_null() {
                return None;
            }
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            let face: Vec<u16> = "Segoe UI".encode_utf16().chain([0]).collect();
            let font = CreateFontW(-(h * 17 / 1080).max(12), 0, 0, 0, 600, 0, 0, 0, 0, 0, 0, ANTIALIASED_QUALITY as u32, 0, face.as_ptr());
            let old_font = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            Some(Surface { dc, bmp, old, font, old_font, px: bits.cast(), w, h, drawn: Vec::new(), pending_text: Vec::new() })
        }
    }

    fn record(&mut self, r: RECT) {
        let (l, t, rr, b) = (r.left.clamp(0, self.w), r.top.clamp(0, self.h), r.right.clamp(0, self.w), r.bottom.clamp(0, self.h));
        if rr > l && b > t {
            self.drawn.push(RECT { left: l, top: t, right: rr, bottom: b });
        }
    }

    fn pixel_row(&mut self, y: i32) -> &mut [u32] {
        assert!((0..self.h).contains(&y));
        // The top-down 32-bit DIB has exactly w pixels in each of its h rows.
        unsafe { std::slice::from_raw_parts_mut(self.px.add(y as usize * self.w as usize), self.w as usize) }
    }

    fn fill(&mut self, r: &RECT, c: u32) {
        let (l, t, rr, b) = (r.left.clamp(0, self.w), r.top.clamp(0, self.h), r.right.clamp(0, self.w), r.bottom.clamp(0, self.h));
        if rr <= l || b <= t {
            return;
        }
        for y in t..b {
            self.pixel_row(y)[l as usize..rr as usize].fill(c);
        }
    }

    fn blend_premul(&mut self, x: i32, y: i32, col: u32, alpha: f32) {
        if x < 0 || x >= self.w || y < 0 || y >= self.h {
            return;
        }
        let sa = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
        if sa == 0 {
            return;
        }
        let p = unsafe { &mut *self.px.add((y * self.w + x) as usize) };
        if sa >= 255 {
            *p = col | 0xff00_0000;
            return;
        }
        let inv = 255 - sa;
        let sr = (((col >> 16) & 0xff) * sa + 127) / 255;
        let sg = (((col >> 8) & 0xff) * sa + 127) / 255;
        let sb = ((col & 0xff) * sa + 127) / 255;
        let src_premul = (sa << 24) | (sr << 16) | (sg << 8) | sb;
        *p = premul_blend_pixel(*p, inv, src_premul);
    }

    fn fill_alpha_raw(&mut self, r: &RECT, col: u32, alpha: f32) {
        let (l, t, rr, b) = (r.left.clamp(0, self.w), r.top.clamp(0, self.h), r.right.clamp(0, self.w), r.bottom.clamp(0, self.h));
        if rr <= l || b <= t {
            return;
        }
        let sa = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
        if sa == 0 {
            return;
        }
        if sa >= 255 {
            let solid = col | 0xff00_0000;
            for y in t..b {
                let row = unsafe { std::slice::from_raw_parts_mut(self.px.add((y * self.w) as usize), self.w as usize) };
                row[l as usize..rr as usize].fill(solid);
            }
            return;
        }
        let inv = 255 - sa;
        let sr = (((col >> 16) & 0xff) * sa + 127) / 255;
        let sg = (((col >> 8) & 0xff) * sa + 127) / 255;
        let sb = ((col & 0xff) * sa + 127) / 255;
        let src_premul = (sa << 24) | (sr << 16) | (sg << 8) | sb;
        for y in t..b {
            let row = unsafe { std::slice::from_raw_parts_mut(self.px.add((y * self.w) as usize), self.w as usize) };
            for p in &mut row[l as usize..rr as usize] {
                *p = premul_blend_pixel(*p, inv, src_premul);
            }
        }
    }

    fn glow_disc(&mut self, cx: i32, cy: i32, radius: i32, col: u32, core_col: u32, intensity: f32) {
        if radius <= 1 || intensity <= 0.01 {
            return;
        }
        let (l, t, rr, b) = ((cx - radius).max(0), (cy - radius).max(0), (cx + radius + 1).min(self.w), (cy + radius + 1).min(self.h));
        if rr <= l || b <= t {
            return;
        }
        let rf = radius as f32;
        let rf2 = rf * rf;
        let inv_rf = 1.0 / rf;
        for y in t..b {
            let dy = (y - cy) as f32;
            let dy2 = dy * dy;
            for x in l..rr {
                let dx = (x - cx) as f32;
                let dist2 = dx * dx + dy2;
                if dist2 >= rf2 {
                    continue;
                }
                let u = 1.0 - dist2.sqrt() * inv_rf;
                let falloff = u * u * (0.45 + 0.55 * u);
                let c = if u > 0.55 { mix_rgb(col, core_col, (u - 0.55) / 0.45) } else { col };
                self.blend_premul(x, y, c, falloff * intensity);
            }
        }
        self.record(RECT { left: l, top: t, right: rr, bottom: b });
    }

    fn diamond(&mut self, cx: i32, cy: i32, rad: i32, col: u32, outline: u32, alpha: f32) {
        let pad = rad + 2;
        let (l, t, rr, b) = ((cx - pad).max(0), (cy - pad).max(0), (cx + pad + 1).min(self.w), (cy + pad + 1).min(self.h));
        if rr <= l || b <= t || alpha <= 0.01 {
            return;
        }
        let rf = rad as f32;
        for y in t..b {
            let dy = (y - cy).abs() as f32;
            for x in l..rr {
                let md = (x - cx).abs() as f32 + dy;
                let outer = (rf + 1.3 - md).clamp(0.0, 1.0);
                if outer <= 0.0 {
                    continue;
                }
                let inner = (rf - md).clamp(0.0, 1.0);
                self.blend_premul(x, y, outline, outer * 0.90 * alpha);
                if inner > 0.0 {
                    self.blend_premul(x, y, col, inner * alpha);
                }
            }
        }
        self.record(RECT { left: l, top: t, right: rr, bottom: b });
    }

    fn beacon(&mut self, cx: i32, cy: i32, height: i32, k: i32, col: u32, fade: f32) {
        let h = height.max(12 * k);
        let top = (cy - h).max(0);
        let bot = cy.min(self.h);
        if bot <= top {
            return;
        }
        let half_outer = (2 * k + 1).max(2);
        let half_inner = k.max(1);
        let core = mix_rgb(col, 0xffffff, 0.45);
        let inv_h = 1.0 / h as f32;
        for y in top..bot {
            let u = 1.0 - (cy - y) as f32 * inv_h;
            let falloff = u * u;
            let outer_a = falloff * 0.34 * fade;
            let inner_a = falloff * 0.85 * fade;
            self.fill_alpha_raw(&RECT { left: cx - half_outer, top: y, right: cx + half_outer + 1, bottom: y + 1 }, col, outer_a);
            self.fill_alpha_raw(&RECT { left: cx - half_inner, top: y, right: cx + half_inner, bottom: y + 1 }, core, inner_a);
        }
        self.record(RECT { left: cx - half_outer, top, right: cx + half_outer + 1, bottom: bot });
    }

    fn stroke_seg(&mut self, r: &RECT, col: u32, alpha: f32) {
        self.fill_alpha_raw(r, col, alpha);
        self.record(*r);
    }

    fn corners(&mut self, r: &RECT, k: i32, col: u32, glow: bool, fade: f32) {
        let w = (r.right - r.left).max(1);
        let h = (r.bottom - r.top).max(1);
        let tk = if w.min(h) < 18 * k { 1 } else { k };
        let cw = (w * 26 / 100).max(4 * tk).min((w / 2).max(1));
        let ch = (h * 22 / 100).max(5 * tk).min((h / 2).max(1));
        self.fill_alpha_raw(r, col, 0.05 * fade);
        let segs = [
            RECT { left: r.left, top: r.top, right: r.left + cw, bottom: r.top + tk },
            RECT { left: r.left, top: r.top, right: r.left + tk, bottom: r.top + ch },
            RECT { left: r.right - cw, top: r.top, right: r.right, bottom: r.top + tk },
            RECT { left: r.right - tk, top: r.top, right: r.right, bottom: r.top + ch },
            RECT { left: r.left, top: r.bottom - tk, right: r.left + cw, bottom: r.bottom },
            RECT { left: r.left, top: r.bottom - ch, right: r.left + tk, bottom: r.bottom },
            RECT { left: r.right - cw, top: r.bottom - tk, right: r.right, bottom: r.bottom },
            RECT { left: r.right - tk, top: r.bottom - ch, right: r.right, bottom: r.bottom },
        ];
        if glow {
            let pad_out = 2 * tk + 1;
            let pad_in = tk;
            for seg in &segs {
                let outer = RECT { left: seg.left - pad_out, top: seg.top - pad_out, right: seg.right + pad_out, bottom: seg.bottom + pad_out };
                self.fill_alpha_raw(&outer, col, 0.14 * fade);
            }
            for seg in &segs {
                let inner = RECT { left: seg.left - pad_in, top: seg.top - pad_in, right: seg.right + pad_in, bottom: seg.bottom + pad_in };
                self.fill_alpha_raw(&inner, col, 0.28 * fade);
            }
        }
        for seg in &segs {
            let out = RECT { left: seg.left - 1, top: seg.top - 1, right: seg.right + 1, bottom: seg.bottom + 1 };
            self.fill_alpha_raw(&out, 0x0c1016, 0.85 * fade);
        }
        for seg in &segs {
            self.fill_alpha_raw(seg, col, fade);
        }
        let pad = if glow { 2 * tk + 1 } else { 1 };
        self.record(RECT { left: r.left - pad, top: r.top - pad, right: r.right + pad, bottom: r.bottom + pad });
    }

    fn framed_box(&mut self, r: &RECT, k: i32, col: u32, fade: f32) {
        let w = (r.right - r.left).max(1);
        let h = (r.bottom - r.top).max(1);
        let tk = if w.min(h) < 18 * k { 1 } else { k };
        self.fill_alpha_raw(r, col, 0.08 * fade);
        let out = RECT { left: r.left - 1, top: r.top - 1, right: r.right + 1, bottom: r.bottom + 1 };
        let segs = [
            RECT { left: out.left, top: out.top, right: out.right, bottom: out.top + tk + 2 },
            RECT { left: out.left, top: out.bottom - tk - 2, right: out.right, bottom: out.bottom },
            RECT { left: out.left, top: out.top, right: out.left + tk + 2, bottom: out.bottom },
            RECT { left: out.right - tk - 2, top: out.top, right: out.right, bottom: out.bottom },
        ];
        for s in &segs {
            self.fill_alpha_raw(s, 0x0c1016, 0.80 * fade);
        }
        for e in [
            RECT { left: r.left, top: r.top, right: r.right, bottom: r.top + tk },
            RECT { left: r.left, top: r.bottom - tk, right: r.right, bottom: r.bottom },
            RECT { left: r.left, top: r.top, right: r.left + tk, bottom: r.bottom },
            RECT { left: r.right - tk, top: r.top, right: r.right, bottom: r.bottom },
        ] {
            self.fill_alpha_raw(&e, col, fade);
        }
        self.record(out);
    }

    fn measure_pill(&self, s: &str) -> (Vec<u16>, i32, i32, i32, i32, i32) {
        let utf16: Vec<u16> = s.encode_utf16().collect();
        let mut sz = SIZE { cx: 0, cy: 0 };
        unsafe { GetTextExtentPoint32W(self.dc, utf16.as_ptr(), utf16.len() as i32, &mut sz) };
        let pad_x = (sz.cy / 3).max(4);
        let pad_y = (sz.cy / 8).max(1);
        let accent = (sz.cy / 8).max(2);
        let pw = sz.cx + pad_x * 2 + accent + 1;
        let ph = sz.cy + pad_y * 2;
        (utf16, pw, ph, pad_x, pad_y, accent)
    }

    fn queue_pill(&mut self, r: RECT, utf16: Vec<u16>, pad_x: i32, pad_y: i32, accent: i32, accent_col: u32, text_col: u32, fade: f32) -> RECT {
        let bg_a = (0.86 * fade).clamp(0.45, 0.88);
        self.fill_alpha_raw(&r, 0x0e1117, bg_a);
        // Subtle 1px dark frame for crispness against bright skies.
        let border_a = (0.55 * fade).clamp(0.25, 0.60);
        self.fill_alpha_raw(&RECT { left: r.left, top: r.top, right: r.right, bottom: r.top + 1 }, 0x1e2633, border_a);
        self.fill_alpha_raw(&RECT { left: r.left, top: r.bottom - 1, right: r.right, bottom: r.bottom }, 0x07090d, border_a);
        self.fill_alpha_raw(&RECT { left: r.left, top: r.top, right: r.left + accent, bottom: r.bottom }, accent_col, (0.95 * fade).clamp(0.55, 0.98));
        let fixup = RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(self.w), bottom: r.bottom.min(self.h) };
        self.pending_text.push(PendingText { tx: r.left + accent + pad_x, ty: r.top + pad_y, utf16, col: text_col, fixup });
        self.record(r);
        r
    }

    fn text(&mut self, x: i32, y: i32, s: &str, c: u32) -> RECT {
        let (utf16, pw, ph, pad_x, pad_y, accent) = self.measure_pill(s);
        let r = clamp_rect_in_viewport(RECT { left: x - pw / 2, top: y, right: x - pw / 2 + pw, bottom: y + ph }, self.w, self.h, 4);
        self.queue_pill(r, utf16, pad_x, pad_y, accent, c, lift_text_colour(c), 1.0)
    }

    fn flush_text(&mut self) {
        if self.pending_text.is_empty() {
            return;
        }
        unsafe {
            for item in &self.pending_text {
                let c = item.col;
                SetTextColor(self.dc, (c >> 16) | (c & 0xff00) | ((c & 0xff) << 16));
                TextOutW(self.dc, item.tx, item.ty, item.utf16.as_ptr(), item.utf16.len() as i32);
            }
            GdiFlush();
        }
        for item in &self.pending_text {
            let f = item.fixup;
            for y in f.top..f.bottom {
                let row = unsafe { std::slice::from_raw_parts_mut(self.px.add((y * self.w) as usize), self.w as usize) };
                for p in &mut row[f.left as usize..f.right as usize] {
                    if *p >> 24 == 0 {
                        *p |= 0xff00_0000;
                    }
                }
            }
        }
        self.pending_text.clear();
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old_font);
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteObject(self.font);
            DeleteDC(self.dc);
        }
    }
}

fn union(rs: impl IntoIterator<Item = RECT>) -> Option<RECT> {
    rs.into_iter().reduce(|a, b| RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) })
}

struct DrawLoot {
    x: i32,
    y: i32,
    top_y: Option<i32>,
    dist: f32,
    colour: u32,
    label: String,
}

struct DrawEnt {
    rect: RECT,
    dist: f32,
    priority: u8,
    dead: bool,
    selected: bool,
    colour: u32,
    label: Option<String>,
}

struct LabelItem {
    priority: u8,
    dist: f32,
    important: bool,
    force: bool,
    anchor_x: i32,
    pref_y: i32,
    alt_top_y: Option<i32>,
    accent_col: u32,
    text_col: u32,
    fade: f32,
    text: String,
}

unsafe fn render(g: &Game, h: HWND, s: &mut Surface, origin: POINT, full: bool, ents: &mut Vec<Ent>, chams: &mut chams::Overlay) {
    let mut old = std::mem::take(&mut s.drawn);
    for r in &old {
        s.fill(r, 0);
    }
    // Keep the previous bounds so disappearing markers are also presented.
    let previous = if full { None } else { union(old.iter().copied()) };
    old.clear();
    s.drawn = old;
    let (w, hh) = (s.w as f32, s.h as f32);
    let k = (s.h / 540).max(1);
    let clean = crate::director::clean_on();
    let display = mask();
    let silhouettes = chams::showing();
    // Share one immutable classification snapshot across the walk and draw.
    // The script thread can publish a new scan while this frame is built.
    let tags = TAGS.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let mode = scan_mask(display, silhouettes);
    let filter = if silhouettes && display & PEOPLE == 0 {
        // All NPCs can keep almost every slot. Avoid an extra map lookup
        // per person in that case and use the normal draw-time check.
        let targets = chams::target_mode();
        tags.as_deref().filter(|_| targets != chams::ALL_NPCS).map(|tags| (tags, targets))
    } else {
        None
    };
    // Read the view immediately before projection, after the pool walk.
    // Free camera resolves its own scan origin in scan_origin.
    if !clean && mode != 0 && let Some(at) = entities(g, mode, ents, filter) && let Some(cam) = camera(g) {
        let range = RANGES[RANGE.load(Ordering::Relaxed) % 4];
        let loot_style = LOOT_STYLE.load(Ordering::Relaxed) % LOOT_STYLES.len();
        let box_style = BOX_STYLE.load(Ordering::Relaxed) % BOX_STYLES.len();
        let label_mode = LABELS.load(Ordering::Relaxed) % LABEL_MODES.len();
        let selected_ped = if display & PEOPLE != 0 { crate::inspector::selected() } else { None };

        let mut draw_loot: Vec<DrawLoot> = if display & LOOT == 0 {
            Vec::new()
        } else {
            let guard = LOOT_SEEN.lock().unwrap_or_else(|p| p.into_inner());
            guard
                .iter()
                .filter_map(|l| {
                    let (x, y) = project(&cam, l.pos)?;
                    let (sx, sy) = (x * w, y * hh);
                    if !sx.is_finite() || !sy.is_finite() || sx < -64.0 || sx > w + 64.0 || sy < -64.0 || sy > hh + 64.0 {
                        return None;
                    }
                    let d = sub(l.pos, at);
                    let dist = dot(d, d).sqrt();
                    let top_y = (loot_style == 2)
                        .then(|| project(&cam, [l.pos[0], l.pos[1], l.pos[2] + 1.6]).map(|(_, ty)| (ty * hh) as i32))
                        .flatten();
                    Some(DrawLoot { x: sx as i32, y: sy as i32, top_y, dist, colour: l.colour, label: l.label.clone() })
                })
                .collect()
        };
        // Painter's order: furthest first, closest on top.
        draw_loot.sort_by(|a, b| b.dist.total_cmp(&a.dist));

        if silhouettes {
            chams.begin();
        }
        let mut draw_ents: Vec<DrawEnt> = {
            ents.iter()
                .filter_map(|e| {
                    let classified = tags.as_ref().and_then(|t| t.get(&(e.ptr, e.generation))).copied();
                    let mut tag = classified.map_or(0, |c| c.tag);
                    if tag & MINE != 0 {
                        return None;
                    }
                    if silhouettes && !e.vehicle {
                        chams.consider(&cam, e, classified);
                        if display & PEOPLE == 0 {
                            return None;
                        }
                    }
                    let arch_hash = ptr_ok(e.arch).then(|| read::<u64>(e.arch + 0x60)).flatten();
                    let animal = !e.vehicle && (tag & ANIMAL != 0 || arch_hash.is_some_and(is_animal));
                    if animal {
                        tag |= ANIMAL;
                    }
                    let rect = screen_box(&cam, e, w, hh, animal)?;
                    let d = sub(e.pos, at);
                    let dist = dot(d, d).sqrt();
                    let selected = !e.vehicle && selected_ped == Some(e.ptr);
                    let priority = entity_priority(e.vehicle, tag, selected);
                    let colour = if selected && tag == 0 { 0x38f2c2 } else { palette(e.vehicle, tag) };
                    let label = (label_mode != 2).then(|| {
                        let vname = (label_mode == 0 && e.vehicle).then(|| arch_hash.and_then(vehicle_name)).flatten();
                        format_entity_label(dist, e.vehicle, tag, selected, vname.as_deref(), label_mode)
                    });
                    Some(DrawEnt { rect, dist, priority, dead: tag & DEAD != 0, selected, colour, label })
                })
                .collect()
        };
        // Painter's order: dead & far first, close & high-priority threats on top.
        draw_ents.sort_by(|a, b| a.dead.cmp(&b.dead).reverse().then_with(|| b.dist.total_cmp(&a.dist)).then_with(|| a.priority.cmp(&b.priority)));

        let mut labels: Vec<LabelItem> = Vec::with_capacity(draw_loot.len() + draw_ents.len());

        if silhouettes {
            chams.paint(g, s, &cam, range);
        }
        // Pass 1: draw loot markers and entity boxes back-to-front.
        for l in &draw_loot {
            let fade = distance_fade(l.dist, range, true, false);
            let rad = ((260.0 / l.dist.clamp(4.0, 90.0)).clamp(10.0, 32.0) * k as f32) as i32;
            let accent_col = match loot_style {
                0 => {
                    s.glow_disc(l.x, l.y, rad, 0xffb800, 0xfff0a0, 0.85 * fade);
                    s.diamond(l.x, l.y, 4 * k, 0xffd84d, 0x1a1204, fade);
                    0xffe27a
                }
                1 => {
                    s.glow_disc(l.x, l.y, rad, l.colour, 0xffffff, 0.72 * fade);
                    s.diamond(l.x, l.y, 4 * k, l.colour, 0x0c1016, fade);
                    l.colour
                }
                2 => {
                    let beam_h = l.top_y.map(|ty| (l.y - ty).clamp(16 * k, 88 * k)).unwrap_or((36 * k).min(rad * 2 + 12 * k));
                    s.beacon(l.x, l.y, beam_h, k, l.colour, fade);
                    s.glow_disc(l.x, l.y, (rad / 2).max(6 * k), l.colour, 0xffffff, 0.42 * fade);
                    s.diamond(l.x, l.y, 4 * k, l.colour, 0x0c1016, fade);
                    l.colour
                }
                _ => {
                    let r = RECT { left: l.x - 2 * k, top: l.y - 2 * k, right: l.x + 2 * k, bottom: l.y + 2 * k };
                    s.stroke_seg(&r, l.colour, 0.95 * fade);
                    l.colour
                }
            };
            if label_mode != 2 {
                let text = if label_mode == 0 {
                    format!("{} · {:.0} m", l.label, l.dist)
                } else {
                    l.label.clone()
                };
                labels.push(LabelItem {
                    priority: 4,
                    dist: l.dist,
                    important: true,
                    force: false,
                    anchor_x: l.x,
                    pref_y: l.y + 6 * k,
                    alt_top_y: Some(l.y - 22 * k),
                    accent_col,
                    text_col: lift_text_colour(accent_col),
                    fade,
                    text,
                });
            }
        }

        for e in &draw_ents {
            let fade = distance_fade(e.dist, range, e.priority >= 3, e.dead);
            let r = &e.rect;
            match box_style {
                0 => s.corners(r, k, e.colour, false, fade),
                1 => s.corners(r, k, e.colour, true, fade),
                2 => s.framed_box(r, k, e.colour, fade),
                _ => {
                    let cx = (r.left.max(0) + r.right.min(s.w)) / 2;
                    s.diamond(cx, r.top.max(4), 3 * k, e.colour, 0x0c1016, fade);
                }
            }
            if e.selected {
                let cx = (r.left.max(0) + r.right.min(s.w)) / 2;
                let ty = (r.top - 7 * k).max(6 * k);
                s.diamond(cx, ty, 4 * k, 0x38f2c2, 0x0c1016, 1.0);
            }
            if let Some(text) = &e.label {
                let cx = (r.left.max(0) + r.right.min(s.w)) / 2;
                labels.push(LabelItem {
                    priority: e.priority,
                    dist: e.dist,
                    important: e.priority >= 3 || e.dist < 25.0,
                    force: e.selected,
                    anchor_x: cx,
                    pref_y: r.bottom.min(s.h) + 2 * k,
                    alt_top_y: Some(r.top.max(0) - 2 * k),
                    accent_col: e.colour,
                    text_col: lift_text_colour(e.colour),
                    fade,
                    text: text.clone(),
                });
            }
        }

        // Pass 2: place labels in priority + nearest order with overlap avoidance.
        labels.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.dist.total_cmp(&b.dist)));
        let mut placed: Vec<RECT> = Vec::with_capacity(labels.len());
        for lbl in labels {
            let (utf16, pw, ph, pad_x, pad_y, accent) = s.measure_pill(&lbl.text);
            let left = lbl.anchor_x - pw / 2;
            let pref = RECT { left, top: lbl.pref_y, right: left + pw, bottom: lbl.pref_y + ph };
            let alt_top = lbl.alt_top_y.map(|ty| RECT { left, top: ty - ph, right: left + pw, bottom: ty });
            if let Some(pos) = place_label_rect(pref, alt_top, (s.w, s.h), lbl.important, lbl.force, &placed) {
                s.queue_pill(pos, utf16, pad_x, pad_y, accent, lbl.accent_col, lbl.text_col, lbl.fade);
                placed.push(pos);
            }
        }
    }
    if crate::scene::visible() && !clean && let Some(cam) = camera(g) {
        let (point, distance, index) = crate::scene::markers(g);
        let (cx, cy) = (s.w / 2, s.h / 2);
        let r = 6 * k;
        s.corners(&RECT { left: cx - r, top: cy - r, right: cx + r, bottom: cy + r }, k, 0x66f5d2, false, 1.0);
        s.diamond(cx, cy, 2 * k, 0xefffff, 0x0c1016, 1.0);
        let caption = if crate::scene::carrying() {
            format!("{distance:.0} m   {}", crate::lang::tr("Open menu to place / Esc to cancel"))
        } else {
            format!("{distance:.0} m")
        };
        s.text(cx, cy + 10 * k, &caption, 0x66f5d2);
        if let Some((x, y)) = point.and_then(|p| project(&cam, p))
            && (0.0..=1.0).contains(&x)
            && (0.0..=1.0).contains(&y)
        {
            let (x, y) = ((x * w) as i32, (y * hh) as i32);
            s.diamond(x, y, 4 * k, 0xffcb70, 0x0c1016, 1.0);
            s.text(x, y - 21 * k, &format!("#{index}"), 0xffcb70);
        }
    }
    s.flush_text();
    let dirty = if full { Some(RECT { left: 0, top: 0, right: s.w, bottom: s.h }) } else { union(previous.into_iter().chain(s.drawn.iter().copied())) };
    let Some(mut dirty) = dirty else { return };
    dirty = RECT { left: dirty.left.max(0), top: dirty.top.max(0), right: dirty.right.min(s.w), bottom: dirty.bottom.min(s.h) };
    if dirty.right <= dirty.left || dirty.bottom <= dirty.top {
        return;
    }
    unsafe {
        let size = SIZE { cx: s.w, cy: s.h };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: std::ptr::null_mut(),
            pptDst: &origin,
            psize: &size,
            hdcSrc: s.dc,
            pptSrc: &src,
            crKey: 0,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &dirty,
        };
        UpdateLayeredWindowIndirect(h, &info);
    }
}

fn run(g: Game) {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let class: Vec<u16> = "mktrainervi_esp".encode_utf16().chain([0]).collect();
        let wc = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        let h = CreateWindowExW(ex, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 64, 64, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        if h.is_null() {
            UnregisterClassW(class.as_ptr(), inst);
            return log!("esp: overlay window not created");
        }
        HWND_.store(h as usize, Ordering::Relaxed);
        hide_from_capture(crate::menu::streamer_on());
        let mut surface: Option<Surface> = None;
        let mut ents = Vec::new();
        let mut chams = chams::Overlay::default();
        let (mut shown, mut gw, mut looked) = (false, None, None::<Instant>);
        loop {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            let silhouettes = chams::showing();
            let on = !crate::director::clean_on() && (mask() != 0 || silhouettes || crate::scene::visible()) && crate::game_focused();
            if !on || !silhouettes {
                chams.clear();
            }
            if !on {
                if shown {
                    ShowWindow(h, SW_HIDE);
                    shown = false;
                }
                surface = None;
                if !crate::nap(Duration::from_millis(200)) {
                    break;
                }
                continue;
            }
            if looked.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
                gw = crate::shot::game_window();
                looked = Some(Instant::now());
                SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
            }
            let Some(gw) = gw else {
                if !crate::nap(Duration::from_millis(200)) {
                    break;
                }
                continue;
            };
            let frame_t = Instant::now();
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(gw, &mut r);
            if IsIconic(gw) != 0 || r.right <= 0 || r.bottom <= 0 {
                if shown {
                    ShowWindow(h, SW_HIDE);
                    shown = false;
                }
                surface = None;
                if !crate::nap(Duration::from_millis(200)) {
                    break;
                }
                continue;
            }
            let mut o = POINT { x: 0, y: 0 };
            ClientToScreen(gw, &mut o);
            let fresh = surface.as_ref().is_none_or(|s| s.w != r.right || s.h != r.bottom);
            if fresh {
                surface = Surface::new(r.right, r.bottom);
            }
            if let Some(s) = surface.as_mut() {
                render(&g, h, s, o, fresh, &mut ents, &mut chams);
                if !shown {
                    ShowWindow(h, SW_SHOWNOACTIVATE);
                    shown = true;
                }
            }
            // Reproject more often when there is headroom. Back off to the
            // normal ESP cadence on expensive frames, e.g. a dense crowd.
            let cost = frame_t.elapsed();
            let normal = Duration::from_millis(14);
            let period = if silhouettes && chams.tracking() {
                (cost * 3).clamp(Duration::from_micros(8_333), normal)
            } else {
                normal
            };
            let wait = period.saturating_sub(cost).max(Duration::from_millis(2));
            if !crate::nap(wait) {
                break;
            }
        }
        drop(surface);
        HWND_.store(0, Ordering::Relaxed);
        DestroyWindow(h);
        UnregisterClassW(class.as_ptr(), inst);
    }
}

pub fn install(g: &Game) {
    let g = *g;
    *THREAD.lock().unwrap_or_else(|p| p.into_inner()) = Some(std::thread::spawn(move || crate::guard("esp thread", || run(g))));
}

pub fn remove() {
    if let Some(t) = THREAD.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = t.join();
    }
}

pub fn command(g: &Game, a: &[&str]) -> String {
    match a.first().copied() {
        Some("check") => check(g),
        Some(n) => {
            MODE.store(n.parse::<usize>().unwrap_or(0) % MODES.len(), Ordering::Relaxed);
            label()
        }
        None => {
            let t = TAGS.lock().unwrap_or_else(|p| p.into_inner());
            let n = |bit: u8| t.as_ref().map_or(0, |t| t.values().filter(|v| v.tag & bit != 0).count());
            let loot: Vec<String> = LOOT_SEEN.lock().unwrap_or_else(|p| p.into_inner()).iter().map(|l| l.label.clone()).collect();
            format!(
                "{} / {}: {} classified, police {}, hostile {}, ally {}, armed {}, dead {}, mine {}; loot {}: {}",
                label(),
                range_label(),
                t.as_deref().map_or(0, HashMap::len),
                n(POLICE),
                n(HOSTILE),
                n(ALLY),
                n(ARMED),
                n(DEAD),
                n(MINE),
                loot.len(),
                loot.join(", ")
            )
        }
    }
}

const OBJECT_POOL: u64 = 4;
const LOOT_CAP: usize = 40;
const IS_ENTITY_ATTACHED: u64 = 0x40A6_3F48_1195_29C5;
const IS_ENTITY_VISIBLE: u64 = 0x805B_FB35_0036_9134;

struct Loot {
    pos: [f32; 3],
    label: String,
    colour: u32,
}

static LOOT_SEEN: Mutex<Vec<Loot>> = Mutex::new(Vec::new());

fn arch_max_dim(arch: u64) -> Option<f32> {
    let (lo, hi) = arch_bounds(arch)?;
    Some((hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]))
}

fn loot_kind(weapon: bool, hash: u64, arch: u64) -> Option<(String, u32)> {
    static WEAPONS: OnceLock<HashMap<u64, String>> = OnceLock::new();
    static PROPS: OnceLock<HashMap<u64, (&'static str, u32)>> = OnceLock::new();
    let names = |file: &str| -> Vec<(u64, String, f32)> {
        crate::props::data_text(file)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let mut w = l.split_whitespace();
                let h = u64::from_str_radix(w.next()?, 16).ok()?;
                let n = w.next()?.to_string();
                let size = w.next().map_or(0.0, |s| s.split('x').filter_map(|x| x.parse::<f32>().ok()).fold(0.0, f32::max));
                Some((h, n, size))
            })
            .collect()
    };
    if weapon {
        let from_file = WEAPONS.get_or_init(|| names("weapon-models.txt").into_iter().map(|(h, n, _)| (h, n)).collect()).get(&hash).map(String::as_str);
        if let Some(name) = from_file {
            return weapon_label(Some(name)).map(|l| (l, 0xff7406));
        }
        let local = crate::props::world_name(hash);
        let label = if local.is_empty() {
            crate::loot_ids::weapon(hash).to_owned()
        } else {
            weapon_label(Some(local)).unwrap_or_else(|| crate::loot_ids::weapon(hash).to_owned())
        };
        return Some((label, 0xff7406));
    }
    let table = PROPS.get_or_init(|| {
        names("names.txt")
            .into_iter()
            .filter(|(_, _, size)| *size < 1.0)
            .filter_map(|(h, n, _)| prop_label(&n).map(|l| (h, l)))
            .collect()
    });
    if let Some(&(l, c)) = table.get(&hash) {
        return Some((l.to_string(), c));
    }
    let wn = crate::props::world_name(hash);
    let label = if wn.is_empty() { crate::loot_ids::category(hash) } else { prop_label(wn) };
    if let Some((l, c)) = label
        && arch_max_dim(arch).is_some_and(|d| d > 0.0 && d < 1.0)
    {
        return Some((l.to_string(), c));
    }
    None
}

fn weapon_label(name: Option<&str>) -> Option<String> {
    let Some(n) = name else { return Some("weapon".into()) };
    let t: Vec<&str> = n.trim_start_matches("w_").split('_').collect();
    let class = match t.first().copied()? {
        "ar" => "rifle",
        "pi" => "pistol",
        "rv" => "revolver",
        "sg" => "shotgun",
        "smg" => "SMG",
        "sr" => "sniper",
        "mg" => "MG",
        "lr" => "launcher",
        "tr" => "rifle",
        "preset" => {
            return match t.get(1).copied() {
                Some("handgun" | "pistol") => Some("pistol".into()),
                Some("shotgun") => Some("shotgun".into()),
                Some("rifle" | "ar") => Some("rifle".into()),
                Some("smg") => Some("SMG".into()),
                Some("sniper") => Some("sniper".into()),
                _ => Some("weapon".into()),
            };
        }
        "ex" => return Some(t.get(1).copied().unwrap_or("throwable").to_string()),
        "me" => return Some(t.get(1).copied().unwrap_or("melee").to_string()),
        "ammo" => return Some("ammo".into()),
        _ => return None,
    };
    (t.len() == 3).then(|| format!("{class} ({})", t[1]))
}

fn prop_label(n: &str) -> Option<(&'static str, u32)> {
    const SKIP_PREFIX: [&str; 11] = ["veg_", "prefab_", "lo_", "ss_", "id_", "sn_", "nb_", "ma_", "mint_", "ex_", "int_"];
    const SKIP_PART: [&str; 24] = [
        "seaweed", "slod", "scrap_pickup", "wreck_pickup", "w_pickup_", "pickup_bed", "bootmesh",
        "druglab", "cashdepot", "drugtrip", "trolley", "trophy", "counter", "empty", "chair",
        "bucket", "bin_", "scale", "spoon", "spatula", "pestle", "blender", "bowl", "pan_",
    ];
    if SKIP_PREFIX.iter().any(|p| n.starts_with(p)) || SKIP_PART.iter().any(|p| n.contains(p)) {
        return None;
    }
    let has = |ws: &[&str]| ws.iter().any(|w| n.contains(w));
    if has(&["cash", "money", "dollar", "banknote"]) {
        Some(("cash", 0x40ff60))
    } else if has(&["coke", "weed", "meth", "drug", "molly", "heroin", "crack", "pills"]) {
        Some(("drugs", 0xff20d9))
    } else if n.contains("pickup") {
        Some(("pickup", 0x40eeff))
    } else {
        None
    }
}

fn loot_scan(g: &Game) {
    let ptr = |a: u64| read::<u64>(a).filter(|&v| ptr_ok(v)).unwrap_or(0);
    let Some(player_pos) = crate::game::player_ped(g).ok().and_then(crate::game::world_position) else { return };
    let at = scan_origin(g, player_pos);
    let range = RANGES[RANGE.load(Ordering::Relaxed) % 4];
    let pool = ptr(g.base + g.build.offsets.entity_pools + OBJECT_POOL * 8);
    if pool == 0 {
        return;
    }
    let (storage, elem, cap, flags, occ) = (ptr(pool), u64::from(read::<u32>(pool + 8).unwrap_or(0)), read::<u32>(pool + 0xc).unwrap_or(0).min(40_000), ptr(pool + 0x28), read::<u32>(pool + 0x30).unwrap_or(0));
    if storage == 0 || flags == 0 || occ == 0 || !(0x80..=0x1000).contains(&elem) {
        return;
    }
    let Some(fl) = read_bytes(flags, cap as usize * 4) else { return };
    let fl: Vec<u32> = fl.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let weapon_vt = g.base + g.build.offsets.weapon_model_vt;
    let range2 = range * range;
    let mut found: Vec<(f32, usize, u32, u64, [f32; 3], String, u32)> = Vec::new();
    const BLOCK: usize = 64;
    for b0 in (0..fl.len()).step_by(BLOCK) {
        let n = BLOCK.min(fl.len() - b0);
        if !fl[b0..b0 + n].iter().any(|&f| f & occ == occ) {
            continue;
        }
        let Some(buf) = read_bytes(storage + b0 as u64 * elem, n * elem as usize) else { continue };
        for i in 0..n {
            if fl[b0 + i] & occ != occ {
                continue;
            }
            let e = &buf[i * elem as usize..][..0x80];
            let pos = unpack(e, 0x70);
            let d = sub(pos, at);
            let d2 = dot(d, d);
            if !(d2 <= range2) {
                continue;
            }
            let arch = u64::from_le_bytes(e[0x20..0x28].try_into().unwrap());
            if !ptr_ok(arch) {
                continue;
            }
            let (Some(vt), Some(hash)) = (read::<u64>(arch), read::<u64>(arch + 0x60)) else { continue };
            if let Some((label, colour)) = loot_kind(vt == weapon_vt, hash, arch) {
                found.push((d2, b0 + i, fl[b0 + i], storage + (b0 + i) as u64 * elem, pos, label, colour));
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.truncate(LOOT_CAP);
    let keep: Vec<bool> = if crate::toggles::dev_off(crate::toggles::DEV_LOOT) || found.is_empty() {
        vec![true; found.len()]
    } else {
        let g = *g;
        let check: Vec<(u64, u32, u64)> = found.iter().map(|f| (flags + f.1 as u64 * 4, f.2, f.3)).collect();
        crate::scriptthread::call(move || {
            let yes = |id: u64, h: [u64; 2]| native(id, &h).is_some_and(|r| r[0] & 0xff != 0);
            check
                .iter()
                .map(|&(fa, f, e)| {
                    if read::<u32>(fa) != Some(f) {
                        return false;
                    }
                    let h = handle_of(g.base, e);
                    h[0] != 0 && !yes(IS_ENTITY_ATTACHED, h) && yes(IS_ENTITY_VISIBLE, h)
                })
                .collect()
        })
        .unwrap_or_default()
    };
    let loot = found.into_iter().zip(keep).filter(|(_, k)| *k).map(|((_, _, _, _, pos, label, colour), _)| Loot { pos, label, colour }).collect();
    *LOOT_SEEN.lock().unwrap_or_else(|p| p.into_inner()) = loot;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chams_only_walk_filters_slots_but_keeps_positions_live() {
        // Simulate three occupied slots and a cached tag from an earlier
        // occupant of slot two. The normal ESP walk must still see all three.
        let mut people = [[0_u64; 16]; 3];
        for ped in &mut people {
            ped[0x30 / 8] = 3;
        }
        let addr = |i: usize| people.as_ptr() as u64 + 128 * i as u64;
        let flags = [1_u32, 1, 0x20001];
        let mut pool = [0_u64; 7];
        pool[0] = addr(0);
        pool[1] = 128 | (3 << 32);
        pool[5] = flags.as_ptr() as u64;
        pool[6] = 1;
        let slot = Box::new(pool.as_ptr() as u64);
        let build = &crate::build::BUILDS[0];
        let base = (&*slot as *const u64 as u64) - build.offsets.entity_pools - 3 * 8;
        let g = Game { base, build };
        let tagged = |tag, partner| Classification { tag, partner };
        let tags = Tags::from([
            ((addr(0), 0), tagged(0, Some(chams::Partner::Lucia))),
            ((addr(1), 0), tagged(0, None)),
            ((addr(2), 0), tagged(HOSTILE, None)),
        ]);
        let scan = |mode: Option<usize>| {
            std::hint::black_box((&flags, &pool, &slot));
            let mut out = Vec::new();
            walk(&g, 3, 0, [0.; 3], 50., &mut out, mode.map(|m| (&tags, m)));
            out
        };
        assert_eq!(scan(None).len(), 3);
        assert_eq!(scan(Some(0)).len(), 2);
        let targets = scan(Some(chams::DEFAULT_TARGET));
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].ptr, addr(0));
        people[0][0x70 / 8] = u64::from(2.5_f32.to_bits());
        std::hint::black_box(&people);
        assert_eq!(scan(Some(chams::PARTNER_ONLY))[0].pos, [2.5, 0., 0.]);
    }

    fn test_cam() -> Cam {
        Cam {
            right: [1.0, 0.0, 0.0],
            fwd: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            pos: [0.0, 0.0, 0.0],
            t: (60.0f32.to_radians() / 2.0).tan(),
            aspect: 16.0 / 9.0,
        }
    }

    #[test]
    fn previous_bounds_cover_moved_and_disappearing_markers() {
        let rect = |x| RECT { left: x, top: -x, right: x + 5, bottom: 10 - x };
        let old = [rect(2), rect(20)];
        let new = [rect(-10), rect(50)];
        let bounds = |r: RECT| (r.left, r.top, r.right, r.bottom);
        for i in 0..=2 {
            for j in 0..=2 {
                let prev = union(old[..i].iter().copied());
                let combined = union(prev.into_iter().chain(new[..j].iter().copied()));
                let expected = union(old[..i].iter().chain(&new[..j]).copied());
                assert_eq!(combined.map(bounds), expected.map(bounds));
            }
        }
    }

    #[test]
    fn local_loot_fallbacks_match_reference_when_supplied() {
        let Some(reference) = std::env::var_os("MK_TEST_REFERENCE") else { return };
        let mut matches = 0;
        for row in std::fs::read_to_string(reference).unwrap().lines() {
            let (id, name) = row.split_once('\t').unwrap();
            let id = u64::from_str_radix(id, 16).unwrap();
            let hit = prop_label(name);
            assert_eq!(crate::loot_ids::category(id), hit);
            matches += usize::from(hit.is_some());
            if name.starts_with("w_preset_") {
                assert_eq!(weapon_label(Some(name)).as_deref(), Some(crate::loot_ids::weapon(id)));
            }
        }
        assert_eq!(matches, 270);
    }

    #[test]
    fn loot_labels() {
        assert_eq!(weapon_label(Some("w_pi_duke_01")).as_deref(), Some("pistol (duke)"));
        assert_eq!(weapon_label(Some("w_ar_kozlov_01_mag_01")), None);
        assert_eq!(weapon_label(Some("w_ammo_9mm_01")).as_deref(), Some("ammo"));
        assert_eq!(weapon_label(Some("w_me_knife_01")).as_deref(), Some("knife"));
        assert_eq!(weapon_label(Some("w_kit_binoculars_01")), None);
        assert_eq!(weapon_label(Some("w_preset_handgun_small_01")).as_deref(), Some("pistol"));
        assert_eq!(weapon_label(Some("w_preset_shotgun_short_01")).as_deref(), Some("shotgun"));
        assert_eq!(weapon_label(None).as_deref(), Some("weapon"));
        assert_eq!(prop_label("prop_am_com_cash_pile_pocket_01d").map(|x| x.0), Some("cash"));
        assert_eq!(prop_label("prop_am_com_drugs_coke_bagged_07a").map(|x| x.0), Some("drugs"));
        assert_eq!(prop_label("prop_am_com_pills_bottle_04a").map(|x| x.0), Some("drugs"));
        assert_eq!(prop_label("prop_chair_01"), None);
        assert_eq!(prop_label("veg_weed_hanging_01"), None);
        assert_eq!(prop_label("prefab_am_seaweed_cluster_medium_01"), None);
        assert_eq!(prop_label("prop_am_scrap_pickup_bed_01a"), None);
        assert_eq!(prop_label("prop_am_wreck_pickup_duneloader_01a"), None);
        assert_eq!(prop_label("prop_am_cash_counter_01a"), None);
        assert_eq!(prop_label("prop_am_drug_bag_empty_01a"), None);
    }

    #[test]
    fn cuboid_projection_clips_near_plane_instead_of_dropping_close_vehicles() {
        let cam = test_cam();
        let id = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        // A 4 m long car parked 1.5 m ahead and offset to the right: rear corners are behind camera (y = -0.5),
        // front corners are in front (y = +3.5). Previously this vanished completely.
        let r = project_cuboid(&cam, [2.2, 1.5, 0.0], id, [-0.9, -2.0, -0.7], [0.9, 2.0, 0.8], 1920.0, 1080.0, None);
        let r = r.expect("partially behind near plane should still project");
        assert!(r.right > r.left && r.bottom > r.top);
        assert!(r.left < 1920 && r.right > 0);
        // Completely behind camera must still return None.
        let behind = project_cuboid(&cam, [0.0, -5.0, 0.0], id, [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], 1920.0, 1080.0, None);
        assert!(behind.is_none());
    }

    #[test]
    fn label_placement_avoids_overlap_and_respects_priority() {
        let placed = [RECT { left: 100, top: 200, right: 200, bottom: 220 }];
        // Low-priority overlapping label is skipped cleanly.
        let low = place_label_rect(RECT { left: 110, top: 205, right: 210, bottom: 225 }, None, (1920, 1080), false, false, &placed);
        assert!(low.is_none());
        // Important label moves to its alternate top slot when bottom collides.
        let high = place_label_rect(
            RECT { left: 110, top: 205, right: 210, bottom: 225 },
            Some(RECT { left: 110, top: 120, right: 210, bottom: 140 }),
            (1920, 1080),
            true,
            false,
            &placed,
        )
        .expect("important label should relocate");
        assert_eq!(high.top, 120);
        // Important label without alt_top nudges below the blocking label.
        let nudged = place_label_rect(RECT { left: 110, top: 205, right: 210, bottom: 225 }, None, (1920, 1080), true, false, &placed)
            .expect("important label should nudge down");
        assert!(nudged.top >= 222);
        // Clamps neatly inside viewport edges.
        let clamped = place_label_rect(RECT { left: -40, top: 1070, right: 60, bottom: 1090 }, None, (1920, 1080), false, false, &[])
            .expect("non-overlapping label should clamp inside viewport");
        assert_eq!(clamped.left, 4);
        assert_eq!(clamped.bottom, 1076);
    }

    #[test]
    fn packed_blend_matches_rounding_for_every_opacity_and_channel() {
        for inv in 0..=255 {
            let src = (255 - inv) * 0x0101_0101u32;
            for value in 0..=255 {
                let dst = 0xff00_0000 | value << 16 | (255 - value) << 8 | value / 2;
                let mut expected = src;
                for shift in [0, 8, 16, 24] {
                    expected += ((((dst >> shift) & 255) * inv + 127) / 255) << shift;
                }
                assert_eq!(premul_blend_pixel(dst, inv, src), expected);
            }
        }
    }

    #[test]
    fn premultiplied_blend_preserves_invariants() {
        for &alpha in &[0.05f32, 0.25, 0.5, 0.85, 0.99] {
            let sa = (alpha * 255.0).round() as u32;
            let inv = 255 - sa;
            let col = 0x3b82f6u32;
            let sr = (((col >> 16) & 0xff) * sa + 127) / 255;
            let sg = (((col >> 8) & 0xff) * sa + 127) / 255;
            let sb = ((col & 0xff) * sa + 127) / 255;
            let src_premul = (sa << 24) | (sr << 16) | (sg << 8) | sb;
            let over_empty = premul_blend_pixel(0, inv, src_premul);
            assert_eq!(over_empty, src_premul);
            let over_existing = premul_blend_pixel(over_empty, inv, src_premul);
            let oa = (over_existing >> 24) & 0xff;
            assert!(oa >= sa && oa <= 255);
            assert!(((over_existing >> 16) & 0xff) <= oa);
            assert!(((over_existing >> 8) & 0xff) <= oa);
            assert!((over_existing & 0xff) <= oa);
        }
    }

    #[test]
    fn distance_fade_and_text_lift_keep_readability() {
        assert_eq!(distance_fade(10.0, 100.0, false, false), 1.0);
        assert!(distance_fade(100.0, 100.0, true, false) > distance_fade(100.0, 100.0, false, false));
        assert!(distance_fade(50.0, 100.0, false, true) < distance_fade(50.0, 100.0, false, false));
        // Dark blue police colour lifts significantly for readable text.
        let lifted = lift_text_colour(0x2563eb);
        assert!(((lifted >> 16) & 0xff) > 0x25);
        assert!(((lifted >> 8) & 0xff) > 0x63);
    }

    #[test]
    fn entity_labels_format_cleanly() {
        assert_eq!(format_entity_label(42.3, true, 0, false, Some("Test Coupe"), 0), "Test Coupe · 42 m");
        assert_eq!(format_entity_label(18.0, true, POLICE, false, Some("Patrol Car"), 0), "Patrol Car · Police · 18 m");
        assert_eq!(format_entity_label(25.0, true, DEAD, false, Some("Test Coupe"), 0), "Test Coupe · Wrecked · 25 m");
        assert_eq!(format_entity_label(12.0, false, POLICE | HOSTILE, false, None, 0), "Police · Hostile · 12 m");
        assert_eq!(format_entity_label(9.0, false, ALLY, false, None, 0), "Ally · 9 m");
        assert_eq!(format_entity_label(15.0, false, ARMED, false, None, 0), "Armed · 15 m");
        assert_eq!(format_entity_label(7.0, false, 0, true, None, 0), "Selected · 7 m");
        assert_eq!(format_entity_label(12.0, false, POLICE | HOSTILE, false, None, 1), "12m PD !");
        assert_eq!(format_entity_label(9.0, false, ALLY, false, None, 1), "9m A");
    }
}
