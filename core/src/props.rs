
use crate::game::{player_ped, world_position};
use crate::locate::Game;
use crate::log;
use crate::mem::{ptr_ok, read, read_bytes};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

struct State {
    props: Vec<(String, u64)>,
    at: usize,
    spawned: Vec<u64>,
}

static STATE: Mutex<State> = Mutex::new(State { props: Vec::new(), at: 0, spawned: Vec::new() });

pub fn data_file(name: &str) -> Option<PathBuf> {
    let beside = crate::log::beside(name)?;
    if beside.exists() {
        return Some(beside);
    }
    None
}

pub fn data_text(name: &str) -> Option<String> {
    data_file(name)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .or_else(|| embed_bytes(name).and_then(|v| String::from_utf8(v).ok()))
}

fn embed_bytes(name: &str) -> Option<Vec<u8>> {
    #[cfg(feature = "embed")]
    {
        macro_rules! files {
            ($($f:literal),*) => { match name { $($f => Some(include_bytes!(concat!(env!("MK_DATA"), "/", $f)).to_vec()),)* _ => None } };
        }
        if let Some(v) = files!("property-names.tsv", "liveries.tsv", "unique-variants.tsv", "vehicle-presets.tsv", "ped-models.tsv", "weapon-models.txt") {
            return Some(v);
        }
    }
    #[cfg(feature = "shipped")]
    {
        match name {
            #[cfg(bundled_lists)]
            "ped-models.tsv" => return Some(include_bytes!("../../resources/shipped/ped-models.tsv").to_vec()),
            "locations.txt" => return Some(include_bytes!("../../resources/shipped/locations.txt").to_vec()),
            "scenarios.txt" => return Some(include_bytes!("../../resources/shipped/scenarios.txt").to_vec()),
            "clothes.catalog.txt" => return Some(include_bytes!("../../resources/shipped/clothes.catalog.txt").to_vec()),
            #[cfg(bundled_lists)]
            "songs.cache.txt" => return Some(include_bytes!("../../resources/shipped/songs.cache.txt").to_vec()),
            #[cfg(bundled_lists)]
            "radio_songs.txt" => return Some(include_bytes!("../../resources/shipped/radio_songs.txt").to_vec()),
            #[cfg(bundled_lists)]
            "radio_stations.txt" => return Some(include_bytes!("../../resources/shipped/radio_stations.txt").to_vec()),
            _ => {}
        }
    }
    let _ = name;
    None
}

pub fn list() -> Vec<(String, u64)> {
    STATE.lock().unwrap_or_else(|p| p.into_inner()).props.clone()
}

pub fn remember(o: u64) {
    STATE.lock().unwrap_or_else(|p| p.into_inner()).spawned.push(o);
}

fn parse(text: &str) -> Vec<(String, u64)> {
    text.lines()
        .filter_map(|l| {
            let (name, hash) = l.split('#').next()?.split_once('=')?;
            let h = u64::from_str_radix(hash.trim().trim_start_matches("0x"), 16).ok()?;
            Some((name.trim().to_string(), h))
        })
        .collect()
}

pub fn load() {
    let Some(text) = data_text("props.txt") else { return log!("props: no props.txt; F11 copies the nearest prop") };
    let props = parse(&text);
    log!("props: {} props", props.len());
    let mut s = STATE.lock().unwrap_or_else(|p| p.into_inner());
    s.at = s.at.min(props.len().saturating_sub(1));
    s.props = props;
}

pub fn step(by: isize) {
    let mut s = STATE.lock().unwrap_or_else(|p| p.into_inner());
    if s.props.is_empty() {
        return;
    }
    let n = s.props.len() as isize;
    s.at = ((s.at as isize + by).rem_euclid(n)) as usize;
    log!("props: {}/{}: {}", s.at + 1, n, s.props[s.at].0);
}

pub fn spawn(g: &Game) {
    let Some((name, hash)) = ({ let s = STATE.lock().unwrap_or_else(|p| p.into_inner()); s.props.get(s.at).cloned() }) else {
        if let Some(o) = crate::spawn::spawn_ahead(g, 3.0) {
            STATE.lock().unwrap_or_else(|p| p.into_inner()).spawned.push(o);
        }
        return;
    };
    let Some(model) = world_model(g, hash) else { return log!("props: {name}: model {hash:#x} not in this build") };
    let (Ok(ped), Some(mi)) = (player_ped(g), crate::spawn::model_info(g, model)) else { return };
    let (Some(me), Some(rot)) = (world_position(ped), read::<[[f32; 4]; 3]>(ped + 0x40)) else { return };
    if !me.iter().all(|x| x.is_finite()) || !rot[1][0].is_finite() || !rot[1][1].is_finite() {
        return;
    }
    let r = read::<f32>(mi + 0x2c).unwrap_or(1.0).clamp(0.3, 10.0);
    let bottom = read::<f32>(mi + 0x38).unwrap_or(0.0);
    let ahead = 1.0 + r;
    let at = [me[0] + rot[1][0] * ahead, me[1] + rot[1][1] * ahead, me[2] - 1.0 - bottom];
    match crate::spawn::spawn_model(g, model, at, [-rot[1][0], -rot[1][1]]) {
        Some(o) => {
            log!("props: spawned {name} ({o:#x}) {ahead:.1} m ahead; textures may take a few seconds");
            STATE.lock().unwrap_or_else(|p| p.into_inner()).spawned.push(o);
        }
        None => log!("props: {name}: spawn failed"),
    }
}

pub fn remove_last() {
    if let Some(o) = STATE.lock().unwrap_or_else(|p| p.into_inner()).spawned.pop() {
        crate::spawn::release(o);
        log!("props: removed {o:#x}");
    }
}

// ---------------------------------------------------------------------------
// Live in-game Props & Buildings harvester + persistent cache
// ---------------------------------------------------------------------------

const PROPS_CACHE_HEADER: &str = "# mktrainervi-props-cache v1";
const BUILDINGS_CACHE_HEADER: &str = "# mktrainervi-buildings-cache v1";
const PROPS_CACHE_FILE: &str = "props.cache.txt";
const BUILDINGS_CACHE_FILE: &str = "buildings.cache.txt";
const BUILDING_POOLS: [u64; 2] = [0, 1];
const OBJECT_POOL: u64 = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct WorldModel {
    pub hash: u64,
    pub name: String,
    pub dims: [f32; 3],
    pub named: bool,
}

impl WorldModel {
    pub fn size(&self) -> f32 {
        self.dims[0].max(self.dims[1])
    }
}

struct HarvestStore {
    // Session-local hints only. Streaming can recycle a slot at any time.
    slots: HashMap<u64, u32>,
    props: HashMap<u64, WorldModel>,
    buildings: HashMap<u64, WorldModel>,
    loaded: bool,
}

static HARVEST: LazyLock<Mutex<HarvestStore>> = LazyLock::new(|| {
    Mutex::new(HarvestStore {
        slots: HashMap::new(),
        props: HashMap::new(),
        buildings: HashMap::new(),
        loaded: false,
    })
});

fn resolve_slot(hash: u64, hint: Option<u32>, lookup: impl FnOnce() -> Option<u32>,
    current: impl Fn(u32) -> Option<u64>) -> Option<u32> {
    if hash == 0 { return None; }
    let matches = |&slot: &u32| current(slot) == Some(hash);
    hint.filter(matches).or_else(|| lookup().filter(matches))
}

pub(crate) fn world_model(g: &Game, hash: u64) -> Option<u32> {
    let hint = HARVEST.lock().unwrap_or_else(|p| p.into_inner()).slots.get(&hash).copied();
    let model = resolve_slot(hash, hint, || crate::spawn::model_by_hash(g, hash), |slot| {
        read::<u64>(crate::spawn::model_info(g, slot)? + 0x60)
    });
    if model.is_none() {
        log!("props: model lookup failed for {hash:016x} (slot {hint:?})");
    }
    model
}

// Cached objects may be registered without a nearby instance in an entity pool.
pub(crate) fn index_cached_models(g: &Game) {
    let wanted: HashSet<_> = {
        let store = HARVEST.lock().unwrap_or_else(|p| p.into_inner());
        store.props.keys().chain(store.buildings.keys()).copied().collect()
    };
    if wanted.is_empty() { return; }
    let mut slots = HashMap::new();
    crate::spawn::for_each_model(g, |slot, mi| {
        if let Some(hash) = read::<u64>(mi + 0x60).filter(|h| wanted.contains(h)) {
            slots.insert(hash, slot);
        }
    });
    HARVEST.lock().unwrap_or_else(|p| p.into_inner()).slots.extend(slots);
}

fn parse_dims(s: &str) -> Option<[f32; 3]> {
    let mut it = s.split('x').filter_map(|x| x.trim().parse::<f32>().ok());
    let (w, d, h) = (it.next()?, it.next()?, it.next()?);
    if [w, d, h].iter().all(|v| v.is_finite() && *v >= 0.0) {
        Some([w, d, h])
    } else {
        None
    }
}

pub(crate) use crate::model_names::lookup as world_name;

fn fill_names(rows: &mut HashMap<u64, WorldModel>, lookup: impl Fn(u64) -> &'static str) -> usize {
    let mut changed = 0;
    for model in rows.values_mut().filter(|m| !m.named && m.name.is_empty()) {
        let name = lookup(model.hash);
        if !name.is_empty() {
            model.name = name.to_owned();
            model.named = true;
            changed += 1;
        }
    }
    changed
}

fn parse_cache(text: &str, expected_header: &str) -> Vec<WorldModel> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some(expected_header) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let Some(h_str) = parts.next() else { continue };
        let Some(d_str) = parts.next() else { continue };
        let name = parts.next().unwrap_or("").trim();
        let Ok(hash) = u64::from_str_radix(h_str.trim(), 16) else { continue };
        let Some(dims) = parse_dims(d_str) else { continue };
        if hash == 0 {
            continue;
        }
        let name = if name.is_empty() { world_name(hash) } else { name };
        out.push(WorldModel {
            hash,
            name: name.to_string(),
            dims,
            named: !name.is_empty(),
        });
    }
    out
}

fn format_cache(header: &str, items: &[WorldModel]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(items.len() * 36 + header.len() + 2);
    out.push_str(header);
    out.push('\n');
    for m in items {
        let _ = writeln!(
            out,
            "{:016x}\t{:.2}x{:.2}x{:.2}\t{}",
            m.hash,
            m.dims[0],
            m.dims[1],
            m.dims[2],
            if m.named { m.name.as_str() } else { "" }
        );
    }
    out
}

fn save_cache_file(file: &str, header: &str, items: &[WorldModel]) {
    if items.is_empty() {
        return;
    }
    let Some(path) = crate::log::beside(file) else { return };
    let data = format_cache(header, items);
    let tmp = path.with_file_name(format!("{file}.tmp"));
    if std::fs::write(&tmp, &data).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
        return;
    }
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::write(path, data);
}

fn fmt_dim(v: f32) -> String {
    if v >= 10.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

pub fn prop_bucket(size: f32) -> (u8, &'static str) {
    if size < 0.6 {
        (0, "Small (< 0.6 m)")
    } else if size < 1.8 {
        (1, "Medium (0.6-1.8 m)")
    } else if size < 5.0 {
        (2, "Large (1.8-5 m)")
    } else {
        (3, "Huge (5+ m)")
    }
}

pub fn building_bucket(size: f32) -> (u8, &'static str) {
    if size < 6.0 {
        (0, "Small (< 6 m)")
    } else if size < 18.0 {
        (1, "Medium (6-18 m)")
    } else if size < 45.0 {
        (2, "Large (18-45 m)")
    } else {
        (3, "Huge (45+ m)")
    }
}

pub fn display_label(m: &WorldModel) -> String {
    if m.named && !m.name.is_empty() {
        let raw = m.name.strip_prefix("prop_am_").or_else(|| m.name.strip_prefix("prop_")).unwrap_or(&m.name);
        if !raw.contains('_') {
            return raw.to_owned();
        }
        let mut label = String::with_capacity(raw.len());
        for word in raw.split('_').filter(|w| !w.is_empty()) {
            if !label.is_empty() {
                label.push(' ');
            }
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                label.push(first.to_ascii_uppercase());
                label.push_str(chars.as_str());
            }
        }
        return label;
    }
    format!(
        "{}x{}x{}m  [{:08x}]",
        fmt_dim(m.dims[0]),
        fmt_dim(m.dims[1]),
        fmt_dim(m.dims[2]),
        (m.hash >> 32) as u32
    )
}

fn sort_models(list: &mut [WorldModel], building: bool) {
    list.sort_by(|a, b| {
        let ra = if a.named { 0u8 } else if building { building_bucket(a.size()).0 + 1 } else { prop_bucket(a.size()).0 + 1 };
        let rb = if b.named { 0u8 } else if building { building_bucket(b.size()).0 + 1 } else { prop_bucket(b.size()).0 + 1 };
        ra.cmp(&rb).then_with(|| {
            if a.named && b.named {
                a.name.cmp(&b.name)
            } else {
                a.size().total_cmp(&b.size()).then_with(|| a.hash.cmp(&b.hash))
            }
        })
    });
}

fn merge_into(map: &mut HashMap<u64, WorldModel>, incoming: impl IntoIterator<Item = WorldModel>) -> usize {
    let mut added = 0usize;
    for m in incoming {
        match map.get_mut(&m.hash) {
            Some(existing) => {
                if !existing.named && m.named {
                    existing.name = m.name;
                    existing.named = true;
                    added += 1;
                }
            }
            None => {
                map.insert(m.hash, m);
                added += 1;
            }
        }
    }
    added
}

// Both initial menu loading and background discovery merge the disk cache
// first. Only a menu snapshot needs a copy of both sorted lists.
fn ensure_loaded(store: &mut HarvestStore, load: impl Fn(&str) -> Option<String>) {
    if store.loaded {
        return;
    }
    if let Some(text) = load(PROPS_CACHE_FILE) {
        merge_into(&mut store.props, parse_cache(&text, PROPS_CACHE_HEADER));
    }
    if let Some(text) = load(BUILDINGS_CACHE_FILE) {
        merge_into(&mut store.buildings, parse_cache(&text, BUILDINGS_CACHE_HEADER));
    }
    store.loaded = true;
    if !store.props.is_empty() || !store.buildings.is_empty() {
        log!(
            "props: loaded cache ({} props, {} buildings)",
            store.props.len(),
            store.buildings.len()
        );
    }
}

pub fn load_world_caches() -> (Vec<WorldModel>, Vec<WorldModel>) {
    let mut store = HARVEST.lock().unwrap_or_else(|p| p.into_inner());
    ensure_loaded(&mut store, data_text);
    let mut props: Vec<WorldModel> = store.props.values().cloned().collect();
    let mut buildings: Vec<WorldModel> = store.buildings.values().cloned().collect();
    drop(store);
    sort_models(&mut props, false);
    sort_models(&mut buildings, true);
    (props, buildings)
}

fn collect_pool_archetypes(g: &Game, pool_idx: u64, out: &mut HashSet<u64>) {
    let ptr = |a: u64| read::<u64>(a).filter(|&v| ptr_ok(v)).unwrap_or(0);
    let pool = ptr(g.base + g.build.offsets.entity_pools + pool_idx * 8);
    if pool == 0 {
        return;
    }
    let storage = ptr(pool);
    let elem = u64::from(read::<u32>(pool + 8).unwrap_or(0));
    let cap = read::<u32>(pool + 0x0c).unwrap_or(0).min(65536);
    let flags = ptr(pool + 0x28);
    let occ = read::<u32>(pool + 0x30).unwrap_or(0);
    if storage == 0 || flags == 0 || occ == 0 || cap == 0 || !(0x80..=0x4_0000).contains(&elem) {
        return;
    }
    let Some(fl_bytes) = read_bytes(flags, cap as usize * 4) else { return };
    let fl: Vec<u32> = fl_bytes
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    const BLOCK: usize = 64;
    for b0 in (0..fl.len()).step_by(BLOCK) {
        if crate::stopping() {
            return;
        }
        let n = BLOCK.min(fl.len() - b0);
        if !fl[b0..b0 + n].iter().any(|&f| f & occ == occ) {
            continue;
        }
        let Some(buf) = read_bytes(storage + b0 as u64 * elem, n * elem as usize) else {
            continue;
        };
        for i in 0..n {
            if fl[b0 + i] & occ != occ {
                continue;
            }
            let e = &buf[i * elem as usize..];
            if e.len() < 0x28 {
                continue;
            }
            let arch = u64::from_le_bytes(e[0x20..0x28].try_into().unwrap());
            if ptr_ok(arch) {
                out.insert(arch);
            }
        }
    }
}

fn inspect_archetypes(
    archs: &HashSet<u64>,
    slots: &mut HashMap<u64, u32>,
    weapon_vt: u64,
    known_peds: &HashSet<u64>,
    min_size: f32,
    max_size: f32,
    min_h: f32,
) -> Vec<WorldModel> {
    let mut out = Vec::new();
    for &arch in archs {
        if crate::stopping() {
            return Vec::new();
        }
        let Some(b) = read::<[u8; 0x90]>(arch) else { continue };
        let vt = u64::from_le_bytes(b[0x00..0x08].try_into().unwrap());
        if vt == weapon_vt {
            continue;
        }
        let flags18 = u32::from_le_bytes(b[0x18..0x1c].try_into().unwrap());
        if flags18 & 0x4000 != 0 {
            continue;
        }
        let kind = b[0x84];
        if kind & 8 != 0 || !(1..=3).contains(&(kind & 7)) {
            continue;
        }
        let asset = u32::from_le_bytes(b[0x58..0x5c].try_into().unwrap());
        if asset & 0x3f_ffff == 0x3f_ffff {
            continue;
        }
        let hash = u64::from_le_bytes(b[0x60..0x68].try_into().unwrap());
        if hash == 0 || known_peds.contains(&hash) {
            continue;
        }
        let f = |off: usize| f32::from_le_bytes(b[off..off + 4].try_into().unwrap());
        let lo = [f(0x30), f(0x34), f(0x38)];
        let hi = [f(0x40), f(0x44), f(0x48)];
        if !lo.iter().chain(&hi).all(|v| v.is_finite()) {
            continue;
        }
        let dims = [(hi[0] - lo[0]).abs(), (hi[1] - lo[1]).abs(), (hi[2] - lo[2]).abs()];
        let size = dims[0].max(dims[1]);
        if size <= min_size || size > max_size || dims[2] <= min_h || dims[2] > max_size {
            continue;
        }
        let slot = u32::from_le_bytes(b[0x5c..0x60].try_into().unwrap()) & 0x3f_ffff;
        if slot != 0x3f_ffff {
            slots.insert(hash, slot);
        }
        let name = world_name(hash);
        out.push(WorldModel {
            hash,
            name: name.to_owned(),
            dims,
            named: !name.is_empty(),
        });
    }
    out
}

/// Fast, zero-native background scan of live world entity pools (pool 4 = props, pools 0..=1 = buildings).
/// Merges newly seen models into the persistent cache and returns updated lists only when changed.
pub fn harvest_world(g: &Game) -> (Option<Vec<WorldModel>>, Option<Vec<WorldModel>>) {
    let t0 = Instant::now();
    // Never hold the discovery lock or delay opening the menu while loading the index.
    // A vehicle or NPC worker can initialize the shared index first.
    static FILLED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    let first_pass = crate::model_names::prepare() && FILLED.set(()).is_ok();
    let mut prop_archs = HashSet::new();
    let mut bldg_archs = HashSet::new();
    collect_pool_archetypes(g, OBJECT_POOL, &mut prop_archs);
    for pool in BUILDING_POOLS {
        collect_pool_archetypes(g, pool, &mut bldg_archs);
    }
    if crate::stopping() {
        return (None, None);
    }

    let weapon_vt = g.base + g.build.offsets.weapon_model_vt;
    let known_peds = crate::people::model_hashes();

    let mut slots = HashMap::new();
    let found_props = inspect_archetypes(&prop_archs, &mut slots, weapon_vt, &known_peds, 0.05, 120.0, 0.02);
    let found_bldgs = inspect_archetypes(&bldg_archs, &mut slots, weapon_vt, &known_peds, 0.5, 150.0, 0.5);
    if crate::stopping() {
        return (None, None);
    }

    let (added_p, added_b, mut out_p, mut out_b) = {
        let mut store = HARVEST.lock().unwrap_or_else(|p| p.into_inner());
        ensure_loaded(&mut store, data_text);
        store.slots.extend(slots);
        let mut ap = merge_into(&mut store.props, found_props);
        let mut ab = merge_into(&mut store.buildings, found_bldgs);
        if first_pass {
            ap += fill_names(&mut store.props, world_name);
            ab += fill_names(&mut store.buildings, world_name);
        }
        let op = (ap > 0).then(|| store.props.values().cloned().collect::<Vec<_>>());
        let ob = (ab > 0).then(|| store.buildings.values().cloned().collect::<Vec<_>>());
        (ap, ab, op, ob)
    };

    if let Some(p) = &mut out_p {
        sort_models(p, false);
        save_cache_file(PROPS_CACHE_FILE, PROPS_CACHE_HEADER, p);
    }
    if let Some(b) = &mut out_b {
        sort_models(b, true);
        save_cache_file(BUILDINGS_CACHE_FILE, BUILDINGS_CACHE_HEADER, b);
    }
    if added_p > 0 || added_b > 0 {
        let (tot_p, tot_b) = {
            let store = HARVEST.lock().unwrap_or_else(|p| p.into_inner());
            (store.props.len(), store.buildings.len())
        };
        log!(
            "props: harvested +{added_p} props, +{added_b} buildings in {} ms (total: {tot_p} props, {tot_b} buildings)",
            t0.elapsed().as_millis()
        );
    }
    (out_p, out_b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_spawn_checks_full_id_and_recovers_from_recycled_slots() {
        let hash = 0x1010e9db870a051c;
        let current = |slot| match slot { 1 => Some(hash + 1), 2 => Some(hash), _ => None };
        assert_eq!(resolve_slot(hash, Some(2), || panic!("already registered"), current), Some(2));
        assert_eq!(resolve_slot(hash, Some(1), || Some(2), current), Some(2));
        assert_eq!(resolve_slot(hash, None, || Some(1), current), None);
        assert_eq!(resolve_slot(hash, Some(3), || None, current), None);
    }

    #[test]
    fn repeated_discovery_keeps_disk_and_live_models_without_reloading() {
        let mut store = HarvestStore {
            props: HashMap::new(), buildings: HashMap::new(), slots: HashMap::new(), loaded: false,
        };
        ensure_loaded(&mut store, |file| match file {
            PROPS_CACHE_FILE => Some(format!("{PROPS_CACHE_HEADER}\n10\t1x1x2\tchair\n")),
            BUILDINGS_CACHE_FILE => Some(format!("{BUILDINGS_CACHE_HEADER}\n20\t4x4x8\tbuilding\n")),
            _ => panic!("unexpected cache file"),
        });
        let live = WorldModel { hash: 0x30, name: "table".into(), dims: [1.; 3], named: true };
        assert_eq!(merge_into(&mut store.props, [live.clone()]), 1);
        ensure_loaded(&mut store, |_| panic!("already loaded"));
        assert_eq!(merge_into(&mut store.props, [live]), 0);
        assert_eq!(store.props[&0x10].name, "chair");
        assert_eq!(store.buildings[&0x20].name, "building");
        assert_eq!(store.props[&0x30].name, "table");
    }

    #[test]
    fn cache_roundtrip_and_merge() {
        let items = vec![
            WorldModel { hash: 0x1122_3344_5566_7788, name: String::new(), dims: [0.4, 0.3, 0.5], named: false },
            WorldModel { hash: 0x99aa_bbcc_ddee_ff00, name: "prop_chair_01".into(), dims: [0.7, 0.7, 0.9], named: true },
        ];
        let text = format_cache(PROPS_CACHE_HEADER, &items);
        assert_eq!(text.lines().next(), Some(PROPS_CACHE_HEADER));
        let parsed = parse_cache(&format!("{text}\nbad line\n"), PROPS_CACHE_HEADER);
        assert_eq!(parsed.len(), 2);
        assert!(!parsed[0].named);
        assert_eq!(parsed[0].hash, 0x1122_3344_5566_7788);
        assert!(parsed[1].named);
        assert_eq!(parsed[1].name, "prop_chair_01");

        // Merging a named upgrade over an unnamed entry preserves the name.
        let mut map = HashMap::new();
        assert_eq!(merge_into(&mut map, parsed), 2);
        assert_eq!(
            merge_into(
                &mut map,
                [WorldModel { hash: 0x1122_3344_5566_7788, name: "prop_bottle_01".into(), dims: [0.4, 0.3, 0.5], named: true }]
            ),
            1
        );
        assert_eq!(map[&0x1122_3344_5566_7788].name, "prop_bottle_01");
        assert!(map[&0x1122_3344_5566_7788].named);
    }

    #[test]
    fn buckets_and_display_labels() {
        assert_eq!(prop_bucket(0.3).0, 0);
        assert_eq!(prop_bucket(1.2).0, 1);
        assert_eq!(prop_bucket(3.0).0, 2);
        assert_eq!(prop_bucket(8.0).0, 3);
        assert_eq!(building_bucket(4.0).0, 0);
        assert_eq!(building_bucket(12.0).0, 1);
        assert_eq!(building_bucket(30.0).0, 2);
        assert_eq!(building_bucket(60.0).0, 3);

        let unnamed = WorldModel { hash: 0xabcd_1234_0000_0001, name: String::new(), dims: [1.2, 0.8, 0.9], named: false };
        assert_eq!(display_label(&unnamed), "1.2x0.8x0.9m  [abcd1234]");
        let named = WorldModel { hash: 0x1, name: "prop_barrel_01".into(), dims: [0.6, 0.6, 1.0], named: true };
        assert_eq!(display_label(&named), "Barrel 01");
    }

    #[test]
    fn local_names_upgrade_only_blank_cache_rows() {
        let text = format!("{PROPS_CACHE_HEADER}\n10\t1x1x2\t\n11\t1x1x2\tMy Clock\n12\t1x1x2\t\n");
        let mut rows = HashMap::new();
        merge_into(&mut rows, parse_cache(&text, PROPS_CACHE_HEADER));
        let lookup = |id| if id == 0x10 || id == 0x11 { "prop_test_clock" } else { "" };
        assert_eq!(fill_names(&mut rows, lookup), 1);
        assert_eq!(fill_names(&mut rows, lookup), 0);
        assert_eq!(display_label(&rows[&0x10]), "Test Clock");
        assert_eq!(display_label(&rows[&0x11]), "My Clock");
        assert!(!rows[&0x12].named);
        assert!(display_label(&rows[&0x12]).contains("1.0x1.0x2.0m"));
    }
}
