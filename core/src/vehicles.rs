use crate::locate::Game;
use crate::log;
use crate::mem::read;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};

/// Groups the game's own vehicle-class byte. These are menu labels, not model names.
fn class_label(class: u8) -> &'static str {
    match class & 0x1f {
        0 => "Compact",
        1 => "Sedan",
        2 => "SUV",
        3 => "Coupe",
        4 => "Muscle",
        5 => "Classic",
        6 => "Sports",
        7 => "Super",
        8 => "Motorcycle",
        9 => "Off-road",
        10 | 28 => "Industrial",
        11 => "Utility",
        12 => "Van",
        13 => "Bicycle",
        14 => "Boat",
        15 => "Helicopter",
        16 => "Plane",
        17 => "Service",
        18 => "Emergency",
        19 => "Military",
        20 => "Commercial",
        21 => "Train",
        26 => "Weaponized",
        27 => "Armored",
        29 => "Pickup",
        _ => "Other",
    }
}

pub struct Discovered {
    pub name: String,
    pub hash: u64,
    pub size: f32,
    pub category: &'static str,
    pub class: u8,
    pub joaat: u32,
}

/// A police, sheriff or coast-guard look: the base model plus game presets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoliceVersion {
    pub name: String,
    pub hash: u64,
    pub presets: Vec<u32>,
    pub preview: Option<String>,
}

const POLICE_LIST: &str = include_str!("../../resources/shipped/police.vehicles.txt");

pub fn police_versions() -> &'static [PoliceVersion] {
    static LIST: OnceLock<Vec<PoliceVersion>> = OnceLock::new();
    LIST.get_or_init(|| parse_police(POLICE_LIST))
}

pub fn police_looks(name: &str) -> Option<&'static [u32]> {
    police_versions().iter().find(|v| v.name == name).map(|v| v.presets.as_slice())
}

pub fn is_police_name(name: &str) -> bool {
    police_looks(name).is_some()
}

fn parse_police(text: &str) -> Vec<PoliceVersion> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(hash), Some(name), Some(presets)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let Ok(hash) = u64::from_str_radix(hash.trim(), 16) else { continue };
        let name = name.trim();
        let presets: Vec<u32> = presets
            .split(',')
            .filter_map(|p| u32::from_str_radix(p.trim().trim_start_matches("0x"), 16).ok())
            .filter(|&p| p != 0)
            .collect();
        if name.is_empty() || presets.is_empty() {
            continue;
        }
        let preview = parts.next().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        out.push(PoliceVersion { name: name.to_string(), hash, presets, preview });
    }
    out
}

/// Keep spawn-menu groups together. Police sits with the other emergency rows.
#[cfg(test)]
fn group_rank(category: &str) -> u8 {
    match category {
        "Supercars" | "Super" | "Compact" => 0,
        "Sports" | "Coupe" | "Classic" => 1,
        "Muscle" => 2,
        "Aircraft" | "Helicopter" | "Plane" => 3,
        "Boats" | "Boat" => 4,
        "Motorcycles" | "Motorcycle" | "Bicycle" => 5,
        "Emergency" | "Military" | "Armored" | "Weaponized" => 6,
        "Police" => 7,
        "SUVs" | "SUV" | "Pickup" | "Off-road" => 8,
        "Sedans" | "Sedan" => 9,
        "Commercial" | "Industrial" | "Utility" | "Van" | "Service" | "Train" => 10,
        _ => 11,
    }
}

static LIVE_NAMES: Mutex<Option<HashMap<u64, String>>> = Mutex::new(None);
static LIVE_JOAAT: Mutex<Option<HashMap<u32, String>>> = Mutex::new(None);


fn remember(list: &[Discovered]) {
    let names: HashMap<u64, String> = list.iter().map(|d| (d.hash, d.name.clone())).collect();
    let joaats: HashMap<u32, String> = list.iter().filter(|d| d.joaat != 0).map(|d| (d.joaat, d.name.clone())).collect();
    *LIVE_NAMES.lock().unwrap_or_else(|p| p.into_inner()) = Some(names);
    *LIVE_JOAAT.lock().unwrap_or_else(|p| p.into_inner()) = Some(joaats);
}

fn ensure_cache() {
    static LOOKED: AtomicBool = AtomicBool::new(false);
    let ready = LIVE_NAMES.lock().unwrap_or_else(|p| p.into_inner()).is_some();
    if ready || LOOKED.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = load_cache();
}

pub fn name_by_hash(model_hash: u64) -> Option<String> {
    ensure_cache();
    LIVE_NAMES.lock().unwrap_or_else(|p| p.into_inner()).as_ref()?.get(&model_hash).cloned()
}

pub fn name_for_joaat(joaat_hash: u32) -> Option<String> {
    if joaat_hash == 0 {
        return None;
    }
    ensure_cache();
    LIVE_JOAAT.lock().unwrap_or_else(|p| p.into_inner()).as_ref()?.get(&joaat_hash).cloned()
}

pub fn hash_by_model(g: &Game, model: &str) -> Option<u64> {
    let want = model.trim();
    if want.is_empty() {
        return None;
    }
    let matches = |v: &str| v.eq_ignore_ascii_case(want);
    ensure_cache();
    if let Some(h) = LIVE_NAMES.lock().unwrap_or_else(|p| p.into_inner()).as_ref().and_then(|map| map.iter().find(|(_, v)| matches(v)).map(|(&h, _)| h)) {
        return Some(h);
    }
    discover(g).into_iter().find(|d| matches(&d.name)).map(|d| d.hash)
}

fn scan_header() -> &'static str {
    "# mktrainervi-scan v1"
}

const CATALOG_HEADER: &str = "# mktrainervi-vehicles-cache v1";

/// Menu groups for the named catalog. Search matches these words
/// (`super`, `plane`, `boat`, `bike`, and the group name itself).
fn catalog_group(rank: u8) -> &'static str {
    match rank {
        0 => "Supercars",
        1 => "Sports",
        2 => "Muscle",
        3 => "Aircraft",
        4 => "Boats",
        5 => "Motorcycles",
        6 => "Emergency",
        7 => "SUVs",
        8 => "Sedans",
        9 => "Commercial",
        _ => "Other",
    }
}

fn format_cache(list: &[Discovered]) -> String {
    use std::fmt::Write;
    let mut out = String::from(scan_header());
    out.push('\n');
    for d in list {
        let _ = writeln!(out, "{:016x}\t{:.2}\t{}\t{:08x}\t{}", d.hash, d.size, d.class, d.joaat, d.name);
    }
    out
}

#[cfg(feature = "local_vehicles")]
fn local_vehicle_names() -> &'static str {
    include_str!(concat!(env!("MK_VEHICLES")))
}

#[cfg(all(bundled_lists, feature = "shipped", not(feature = "local_vehicles")))]
fn local_vehicle_names() -> &'static str {
    include_str!("../../resources/shipped/vehicles.names.txt")
}

#[cfg(all(not(feature = "local_vehicles"), not(all(bundled_lists, feature = "shipped"))))]
fn local_vehicle_names() -> &'static str {
    ""
}

fn parse_names(text: &'static str) -> HashMap<u32, &'static str> {
    text.lines().filter_map(|l| {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            return None;
        }
        let mut fields = l.split('\t');
        let (model, display) = (fields.next()?, fields.next()?);
        let (model, display) = (model.trim(), display.trim());
        (!model.is_empty() && !display.is_empty()).then(|| (crate::garage::joaat(model), display))
    }).collect()
}

// The old named catalog groups most rows under "Other". Optional class hints
// live with the names, never with the artwork or saved vehicle identities.
pub(crate) fn preview_info(hash: u64) -> Option<(&'static str, &'static str)> {
    static INFO: OnceLock<HashMap<u64, (&str, &str)>> = OnceLock::new();
    INFO.get_or_init(|| {
        #[cfg(all(test, bundled_lists))]
        let names = include_str!("../../resources/shipped/vehicles.names.txt");
        #[cfg(not(all(test, bundled_lists)))]
        let names = local_vehicle_names();
        names.lines().filter(|l| !l.starts_with('#')).filter_map(|line| {
            let mut fields = line.split('\t');
            let token = fields.next()?.trim();
            let class = fields.nth(1)?.trim();
            Some((crate::model_names::model_id(token), (token, class)))
        }).collect()
    }).get(&hash).copied()
}

fn display_for(joaat_hash: u32) -> Option<&'static str> {
    if joaat_hash == 0 {
        return None;
    }
    static NAMES: OnceLock<HashMap<u32, &'static str>> = OnceLock::new();
    NAMES.get_or_init(|| parse_names(local_vehicle_names())).get(&joaat_hash).copied()
}

// Enrich automatic scan labels on every load. A user-supplied label wins.
fn scan_label(hash: u64, joaat: u32, class: &str, cached: &str) -> String {
    let fallback = if joaat == 0 { format!("{class} {hash:016x}") } else { format!("{class} {joaat:08x}") };
    if !cached.is_empty() && cached != fallback {
        return cached.to_owned();
    }
    if let Some(name) = display_for(joaat) {
        return name.to_owned();
    }
    let local = crate::model_names::lookup(hash);
    if local.is_empty() { fallback } else { local.to_owned() }
}

fn parse_catalog(text: &str) -> Vec<Discovered> {
    let mut out = Vec::new();
    for l in text.lines() {
        if l.starts_with('#') || l.trim().is_empty() {
            continue;
        }
        let mut p = l.splitn(5, '\t');
        let (Some(h), Some(s), Some(c), Some(name)) = (p.next(), p.next(), p.next(), p.nth(1)) else {
            continue;
        };
        let (Ok(hash), Ok(size), Ok(rank)) = (u64::from_str_radix(h.trim(), 16), s.trim().parse::<f32>(), c.trim().parse::<u8>()) else {
            continue;
        };
        let name = name.trim();
        if !size.is_finite() || name.is_empty() {
            continue;
        }
        let category = catalog_group(rank);
        out.push(Discovered { name: name.to_string(), hash, size, category, class: rank, joaat: 0 });
    }
    out.sort_by(|a, b| a.class.cmp(&b.class).then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase())));
    out
}

fn parse_cache(text: &str) -> Vec<Discovered> {
    let mut out = Vec::new();
    for l in text.lines() {
        if l.starts_with('#') || l.trim().is_empty() {
            continue;
        }
        let mut p = l.splitn(5, '\t');
        let (Some(h), Some(s), Some(c), Some(j), Some(name)) = (p.next(), p.next(), p.next(), p.next(), p.next()) else {
            continue;
        };
        let (Ok(hash), Ok(size), Ok(class), Ok(joaat)) = (
            u64::from_str_radix(h.trim(), 16),
            s.trim().parse::<f32>(),
            c.trim().parse::<u8>(),
            u32::from_str_radix(j.trim(), 16),
        ) else {
            continue;
        };
        let name = scan_label(hash, joaat, class_label(class), name.trim());
        if !size.is_finite() || name.is_empty() {
            continue;
        }
        let class = class & 0x1f;
        out.push(Discovered {
            name: name.to_string(),
            hash,
            size,
            category: class_label(class),
            class,
            joaat,
        });
    }
    out.sort_by(|a, b| a.class.cmp(&b.class).then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase())));
    out
}

#[cfg(vehicle_cache)]
fn bundled_cache() -> &'static str {
    include_str!(concat!(env!("MK_VEHICLE_CACHE")))
}

#[cfg(all(bundled_lists, feature = "shipped", not(vehicle_cache)))]
fn bundled_cache() -> &'static str {
    include_str!("../../resources/shipped/vehicles.cache.txt")
}

#[cfg(all(not(vehicle_cache), not(all(bundled_lists, feature = "shipped"))))]
fn bundled_cache() -> &'static str {
    ""
}

fn read_cache_text(text: &str) -> Option<(Vec<Discovered>, bool)> {
    let header = text.lines().next().map(str::trim).unwrap_or("");
    if header == scan_header() {
        let list = parse_cache(text);
        return (!list.is_empty()).then_some((list, false));
    }
    if header.starts_with(CATALOG_HEADER) {
        let list = parse_catalog(text);
        return (!list.is_empty()).then_some((list, true));
    }
    None
}

pub fn load_cache() -> Option<Vec<Discovered>> {
    let from_file = crate::log::beside("vehicles.cache.txt").and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| read_cache_text(&t));
    let from_dll = read_cache_text(bundled_cache());
    // A named catalog beats a hash-only scan, whether the catalog is the file or the optional DLL.
    let (list, catalog) = match (from_file, from_dll) {
        (Some((file, true)), _) => (file, true),
        (_, Some((bundled, true))) => (bundled, true),
        (Some((file, _)), _) => (file, false),
        (_, Some((bundled, false))) => (bundled, false),
        _ => return None,
    };
    remember(&list);
    if catalog {
        log!("vehicles: loaded {} from the named catalog", list.len());
    } else {
        log!("vehicles: loaded {} from the local scan cache", list.len());
    }
    Some(list)
}

fn save_cache(list: &[Discovered]) {
    if list.is_empty() {
        return;
    }
    let Some(path) = crate::log::beside("vehicles.cache.txt") else { return };
    if std::fs::read_to_string(&path).is_ok_and(|t| t.lines().next().is_some_and(|l| l.trim().starts_with(CATALOG_HEADER))) {
        return;
    }
    let data = format_cache(list);
    let tmp = path.with_file_name("vehicles.cache.tmp");
    if std::fs::write(&tmp, &data).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
        return;
    }
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::write(path, data);
}

/// Walk models the running game already has loaded. Nothing here is a shipped list.
pub fn discover(g: &Game) -> Vec<Discovered> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let app = crate::spawn::appearance(g);
    if crate::stopping() {
        return Vec::new();
    }
    let hashes: Vec<u64> = app.keys().copied().filter(|&mh| seen.insert(mh)).collect();
    for chunk in hashes.chunks(64) {
        if crate::stopping() {
            return Vec::new();
        }
        let g2 = *g;
        let part = chunk.to_vec();
        let Some(models) = crate::gamethread::call(move || {
            part.into_iter()
                .filter_map(|mh| crate::spawn::model_by_hash_here(&g2, mh).map(|m| (mh, m)))
                .collect::<Vec<_>>()
        }) else {
            // A timed-out batch would turn a partial result into a permanent cache.
            return Vec::new();
        };
        for (mh, model) in models {
            if crate::stopping() {
                return Vec::new();
            }
            if crate::spawn::special_model(g, model) {
                continue;
            }
            let Some(mi) = crate::spawn::model_info(g, model) else { continue };
            let Some(kind) = read::<u8>(mi + 0x84) else { continue };
            if kind & 8 == 0 {
                continue;
            }
            let size = match (read::<[f32; 3]>(mi + 0x30), read::<[f32; 3]>(mi + 0x40)) {
                (Some(lo), Some(hi)) if lo.iter().chain(&hi).all(|v| v.is_finite()) => {
                    (hi[0] - lo[0]).abs().max((hi[1] - lo[1]).abs()).clamp(1.5, 25.0)
                }
                _ => 4.5,
            };
            let class = read::<u8>(mi + 0x3da).unwrap_or(0x1f) & 0x1f;
            let joaat = read::<u32>(mi + 0x68).unwrap_or(0);
            let label = class_label(class);
            let name = scan_label(mh, joaat, label, "");
            out.push(Discovered { name, hash: mh, size, category: label, class, joaat });
        }
    }
    if crate::stopping() {
        return Vec::new();
    }
    out.sort_by(|a, b| a.class.cmp(&b.class).then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase())));
    remember(&out);
    save_cache(&out);
    log!("vehicles: scanned {} in the running game", out.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_byte_maps_to_a_label() {
        assert_eq!(class_label(16), "Plane");
        assert_eq!(class_label(14), "Boat");
        assert_eq!(class_label(8), "Motorcycle");
        assert_eq!(class_label(0x1f), "Other");
        assert_eq!(class_label(28), "Industrial");
    }

    #[test]
    fn cache_roundtrip_keeps_scan_rows() {
        let items = vec![
            Discovered { name: "Plane aabbccdd".into(), hash: 0x1122_3344_5566_7788, size: 14.25, category: "Plane", class: 16, joaat: 0xaabb_ccdd },
            Discovered { name: "Boat 01020304".into(), hash: 0x99aa_bbcc_ddee_ff00, size: 6.0, category: "Boat", class: 14, joaat: 0x0102_0304 },
        ];
        let text = format_cache(&items);
        assert_eq!(text.lines().next(), Some(scan_header()));
        assert!(!text.contains("vehicles.txt"));
        let parsed = parse_cache(&format!("{text}\r\nbad line\r\n"));
        assert_eq!(parsed.len(), 2);
        assert_eq!((parsed[0].name.as_str(), parsed[0].class, parsed[0].joaat), ("Boat 01020304", 14, 0x0102_0304));
        assert_eq!((parsed[1].name.as_str(), parsed[1].hash, parsed[1].category), ("Plane aabbccdd", 0x1122_3344_5566_7788, "Plane"));
    }

    #[test]
    fn scan_labels_keep_user_names_and_identify_unknown_models() {
        assert_eq!(scan_label(42, 0, "Boat", "My boat"), "My boat");
        assert_eq!(scan_label(42, 0, "Boat", ""), "Boat 000000000000002a");
        assert_eq!(scan_label(42, 123, "Boat", ""), "Boat 0000007b");
    }

    #[test]
    fn named_catalog_keeps_groups_and_names() {
        let text = "# mktrainervi-vehicles-cache v1 known=381 file=0\n0000000000000001\t5.12\t0\t3\tTest Coupe\n00000000000000ab\t8.00\t3\t1\tTest Jet\n";
        let (parsed, catalog) = read_cache_text(text).unwrap();
        assert!(catalog);
        assert_eq!(parsed.len(), 2);
        assert_eq!((parsed[0].name.as_str(), parsed[0].category), ("Test Coupe", "Supercars"));
        assert_eq!((parsed[1].name.as_str(), parsed[1].category), ("Test Jet", "Aircraft"));
    }

    #[test]
    fn name_row_keeps_model_and_label() {
        let map = parse_names("zz_test\tTest Plane\nzz_two\tTest Car\tSedan\n# skip\n\n");
        assert_eq!(map.get(&crate::garage::joaat("zz_two")).copied(), Some("Test Car"));
        assert_eq!(map.get(&crate::garage::joaat("zz_test")).copied(), Some("Test Plane"));
        assert!(parse_names("").is_empty());
    }

    #[test]
    fn police_catalog_lists_named_versions_and_looks() {
        let list = police_versions();
        assert!(list.len() >= 20);
        let patrol = list.iter().find(|v| v.hash == 0xe72c_8698_3fef_4c16).unwrap();
        assert_eq!(patrol.presets.len(), 6);
        assert_eq!(police_looks(&patrol.name), Some(patrol.presets.as_slice()));
        assert!(list.iter().all(|v| is_police_name(&v.name)));
        assert!(!is_police_name("Test Sedan"));
        assert!(list.iter().all(|v| !v.presets.is_empty() && v.hash != 0));
        assert_eq!(group_rank("Police"), 7);
        assert!(group_rank("Emergency") < group_rank("Police"));
    }
}
