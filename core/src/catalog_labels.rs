//! Public catalog discovery. IDs remain the identity of each menu action.
//! Read display text from resident data. Creating game text objects in bulk
//! can stop the game during loading, even when spread across frames.
use crate::locate::Game;
use crate::mem::{ptr_ok, read, read_bytes};
use crate::scriptthread::{self, native};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

mod items;
mod resident;
pub(crate) use resident::TableScan;

// openrage's script table and vehicle registry descriptions. Kerosene's item
// research identifies the label types. See THIRD_PARTY_NOTICES.md.
const LANGUAGE: u64 = 0x397c_a033_246e_825a;
const VEHICLE_AT: u64 = 0x5339_989d_c27b_1523;
const IS_VEHICLE: u64 = 0xd218_24f5_cab0_9d98;
const MODEL_FOR_ITEM: u64 = 0x7452_32a5_eaf4_cdbf;
const PRODUCT: u32 = 0x1e32_a1bb;
const MODEL: u32 = 0x00dc_a6e6;
const VARIANT: u32 = 0x7318_6832;
const MAKER: u32 = 0x5ae7_cc58;
const CACHE: &str = "catalog-names.cache.txt";
const HEADER: &str = "# mktrainervi-names v1";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Key {
    Vehicle(u64),
    Weapon(u32, u32),
}

#[derive(Default, Debug, PartialEq)]
struct Names {
    language: Option<u32>,
    rows: BTreeMap<Key, (u8, String)>,
}

static NAMES: LazyLock<Mutex<Names>> = LazyLock::new(Default::default);

pub(crate) fn valid_text(s: &str) -> bool {
    !s.is_empty() && s.len() <= 240 && s.trim() == s
        && !s.chars().any(|c| c.is_control() || matches!(c, '\u{fffd}' | '~' | '{' | '}'))
        && s.chars().any(char::is_alphanumeric)
        && !s.starts_with(['@', '#', '$', '%'])
        && !matches!(s.to_ascii_lowercase().as_str(), "null" | "none" | "invalid" | "undefined" | "unknown" | "not found")
        && !s.to_ascii_lowercase().starts_with("0x")
        && !(matches!(s.len(), 8 | 16) && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

impl Names {
    fn offer(&mut self, key: Key, quality: u8, name: String) {
        if !(1..=3).contains(&quality) || !valid_text(&name)
            || self.rows.get(&key).is_some_and(|(q, _)| *q > quality) { return; }
        self.rows.insert(key, (quality, name));
    }

    fn parse(text: &str, language: Option<u32>) -> Self {
        let mut names = Self { language, ..Default::default() };
        let mut lines = text.lines();
        let Some(lang) = lines.next().and_then(|h| h.strip_prefix(HEADER))
            .and_then(|s| s.trim().parse::<u32>().ok()) else { return names };
        if language.is_some_and(|id| id != lang) { return names; }
        names.language = Some(lang);
        for line in lines.take(4096) {
            let mut fields = line.split('\t');
            let (Some(kind), Some(id), Some(q), Some(value), None) =
                (fields.next(), fields.next(), fields.next(), fields.next(), fields.next()) else { continue };
            let (Ok(id), Ok(quality)) = (u64::from_str_radix(id, 16), q.parse()) else { continue };
            let key = match kind {
                "v" if id != 0 => Key::Vehicle(id),
                "w" if id >> 32 != 0 => Key::Weapon((id >> 32) as u32, id as u32),
                _ => continue,
            };
            names.offer(key, quality, value.to_owned());
        }
        names
    }

    fn encode(&self) -> Option<String> {
        use std::fmt::Write;
        let mut text = format!("{HEADER} {}\n", self.language?);
        for (&key, (quality, value)) in &self.rows {
            let (kind, id) = match key {
                Key::Vehicle(id) => ('v', id),
                Key::Weapon(base, preset) => ('w', (u64::from(base) << 32) | u64::from(preset)),
            };
            let _ = writeln!(text, "{kind}\t{id:016x}\t{quality}\t{value}");
        }
        Some(text)
    }
}

// On Windows rename replaces the target in one operation. Leave the old
// version in place on sharing errors, short writes, shutdown or disk failure.
pub(crate) fn save(path: &Path, text: &str) {
    if crate::stopping() { return; }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let Ok(mut file) = std::fs::File::create_new(&tmp) else { return };
    let ready = file.write_all(text.as_bytes()).and_then(|_| file.flush()).is_ok();
    drop(file);
    if !ready || crate::stopping() || std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(tmp);
    }
}

pub(crate) fn load() {
    let language = scriptthread::call(|| native(LANGUAGE, &[]).map(|r| r[0] as u32)).flatten();
    let text = crate::log::beside(CACHE)
        .and_then(|path| crate::model_names::read_limited(&path, 2 << 20))
        .and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
    *NAMES.lock().unwrap_or_else(|p| p.into_inner()) = Names::parse(&text, language);
}

pub(crate) fn vehicle(hash: u64) -> Option<String> {
    NAMES.lock().unwrap_or_else(|p| p.into_inner()).rows.get(&Key::Vehicle(hash)).map(|(_, s)| s.clone())
}

pub(crate) fn weapon(w: &crate::loadouts::Weapon) -> String {
    if !cfg!(bundled_lists) && let Some((_, name)) =
        NAMES.lock().unwrap_or_else(|p| p.into_inner()).rows.get(&Key::Weapon(w.base, w.preset))
    {
        return name.clone();
    }
    w.name.to_owned()
}

#[derive(Clone, Default, Debug)]
pub(crate) struct Model {
    label: u32,
    make: u32,
    products: Vec<(u32, u32)>,
}
pub(crate) type Models = HashMap<u64, Model>;

// The same offset-array format as spawn::paint_colours. Only inspect the
// model and vehicle-product registries. No assumption about a fixed car count.
fn registry(g: &Game, rva: u64) -> Option<Vec<u64>> {
    let reg = read::<u64>(g.base + rva).filter(|&p| ptr_ok(p))?;
    let pool = read::<u64>(g.base + 0x0ab8_3ec0).filter(|&p| ptr_ok(p))?;
    let n = read::<u32>(reg + 0x14).filter(|n| (1..=4096).contains(n))?;
    let offsets = read::<u64>(reg + 0x18).filter(|&p| ptr_ok(p))?;
    let buf = read_bytes(offsets, n as usize * 4)?;
    Some(buf.chunks_exact(4).filter_map(|b| {
        let offset = u32::from_le_bytes(b.try_into().ok()?);
        let row = pool + u64::from(offset);
        (offset != 0 && ptr_ok(row) && read::<u8>(row + 0x19) == Some(1)).then_some(row)
    }).collect())
}

pub(crate) fn models(g: &Game) -> Option<Models> {
    if !scriptthread::has_native(IS_VEHICLE) { return None; }
    let mut models = Models::new();
    for row in registry(g, 0x0a92_2f30).unwrap_or_default() {
        if crate::stopping() { return None; }
        let Some(id) = read::<u64>(row + 0x20).filter(|&id| id != 0) else { continue };
        let info = read::<u64>(row + 0x10).filter(|&p| ptr_ok(p));
        let model = models.entry(id).or_default();
        model.label = info.and_then(|p| read(p + 0xb0)).unwrap_or(0);
        model.make = info.and_then(|p| read(p + 0xb4)).unwrap_or(0);
    }
    let mut products = Vec::new();
    for row in registry(g, 0x0a92_2f20).unwrap_or_default() {
        if crate::stopping() { return None; }
        let Some(key) = read::<u32>(row + 0x20).filter(|&i| i != 0) else { continue };
        let info = read::<u64>(row + 0x10).filter(|&p| ptr_ok(p));
        let name = info.and_then(|p| read::<u32>(p + 0x0c)).unwrap_or(0);
        products.push((key, name));
    }
    if scriptthread::has_native(MODEL_FOR_ITEM) {
        for chunk in products.chunks(32) {
            if crate::stopping() { return None; }
            let part = chunk.to_owned();
            let found = scriptthread::call(move || part.into_iter().filter_map(|(key, name)| {
                let id = native(MODEL_FOR_ITEM, &[u64::from(key)])?[0];
                (id != 0).then_some((id, key, name))
            }).collect::<Vec<_>>())?;
            for (id, key, name) in found {
                models.entry(id).or_default().products.push((key, name));
            }
        }
    }
    // This iterator returns zero past the last occupied archetype. Bound the
    // walk even if the native disappears or starts returning repeated keys.
    if scriptthread::has_native(VEHICLE_AT) {
        let mut seen = HashSet::new();
        for start in (0..4096u64).step_by(32) {
            if crate::stopping() { return None; }
            let (keys, end) = scriptthread::call(move || {
                let mut keys = Vec::new();
                for i in start..start + 32 {
                    let id = native(VEHICLE_AT, &[i]).map_or(0, |r| r[0]);
                    if id == 0 { return (keys, true); }
                    keys.push(id);
                }
                (keys, false)
            })?;
            let before = seen.len();
            for key in keys {
                seen.insert(key);
                models.entry(key).or_default();
            }
            if end || seen.len() == before { break; }
        }
    }
    // Validate every source, including loaded records with class metadata.
    // A missing callback or a partial pass must not overwrite a good cache.
    if models.is_empty() || models.len() > 4096 { return None; }
    let ids: Vec<_> = models.keys().copied().collect();
    let mut verified = Models::new();
    for batch in ids.chunks(32) {
        if crate::stopping() { return None; }
        let batch = batch.to_owned();
        let vehicles = scriptthread::call(move || {
            batch.into_iter().filter(|&id| {
                native(IS_VEHICLE, &[id]).is_some_and(|v| v[0] & 0xff != 0)
            }).collect::<Vec<_>>()
        })?;
        for id in vehicles {
            verified.insert(id, models.remove(&id)?);
            if verified.len() > crate::vehicles::MAX_SCAN { return None; }
        }
    }
    (!verified.is_empty()).then_some(verified)
}

// Sorted, item-keyed arrays of label types, each containing text keys. Keep
// only requested keys. Shape checks must succeed for several known weapons
// before any entry is trusted. All addresses are local to this read pass.
#[derive(Default)]
struct ItemLabels(HashMap<(u32, u32), u32>);

fn with_make(title: String, make: Option<String>) -> (u8, String) {
    let Some(make) = make.filter(|s| valid_text(s)) else { return (1, title) };
    if title.to_lowercase().starts_with(&make.to_lowercase()) {
        (2, title)
    } else {
        (2, format!("{make} {title}"))
    }
}

struct Labels {
    items: ItemLabels,
    text: HashMap<u32, String>,
}

impl Labels {
    fn item(&self, item: u32, kind: u32) -> Option<String> {
        self.text.get(self.items.0.get(&(item, kind))?).cloned()
    }

    fn vehicle(&self, joaat: u32, info: &Model) -> Option<(u8, String)> {
        let title = self.text.get(&joaat).or_else(|| self.text.get(&info.label)).cloned()
            .or_else(|| info.products.iter().find_map(|&(_, label)| self.text.get(&label).cloned()))?;
        Some(with_make(title, self.text.get(&info.make).cloned()))
    }

    fn weapon(&self, base: u32, preset: u32, part: Option<u32>) -> Option<(u8, String)> {
        if preset != 0 {
            return Some((3, self.item(part?, VARIANT)?));
        }
        // The game's short weapon title already includes its preferred make
        // or abbreviation. Prefixing the manufacturer's full name repeats it.
        let title = self.item(base, VARIANT)
            .or_else(|| self.item(base, PRODUCT))
            .or_else(|| self.item(base, MODEL))?;
        Some((2, title))
    }

    fn weapons(&self, parts: &items::Parts) -> Vec<(Key, u8, String)> {
        let mut rows = Vec::new();
        let mut models: HashMap<String, HashSet<String>> = HashMap::new();
        for w in crate::loadouts::WEAPONS.iter() {
            let part = parts.get(&(w.base, w.preset)).copied();
            let Some((q, title)) = self.weapon(w.base, w.preset, part) else { continue };
            if w.preset == 0 && let Some(model) = self.item(w.base, MODEL) {
                models.entry(title.clone()).or_default().insert(model);
            }
            rows.push((Key::Weapon(w.base, w.preset), q, title));
        }
        // Distinguish shared titles (e.g. clubs) when the game names the
        // individual models. The menu already numbers identical duplicates.
        for (key, _, title) in &mut rows {
            if let Key::Weapon(id, 0) = *key
                && models.get(title).is_some_and(|m| m.len() > 1)
                && let Some(model) = self.item(id, MODEL)
                && !model.eq_ignore_ascii_case(title)
            {
                *title = format!("{title} ({model})");
            }
        }
        rows
    }
}

fn publish(updates: Vec<(Key, u8, String)>) -> bool {
    if crate::stopping() || updates.is_empty() { return false; }
    let mut names = NAMES.lock().unwrap_or_else(|p| p.into_inner());
    let previous = names.encode();
    for (key, quality, value) in updates {
        names.offer(key, quality, value);
    }
    let data = names.encode();
    drop(names);
    if data == previous && data.is_some() { return false; }
    if let (Some(path), Some(data)) = (crate::log::beside(CACHE), data) {
        save(&path, &data);
    }
    true
}

// Resolve both menus in one worker pass. Never ask the game to create a
// localized object for a catalog entry, including as a fallback on a miss.
pub(crate) fn refresh(g: &Game, list: &[crate::vehicles::Discovered], models: &Models) -> bool {
    if !resident::available() || crate::stopping() { return false; }
    let (items, parts) = items::read_weapons(g);
    let mut wanted: HashSet<_> = items.0.values().copied().collect();
    for row in list {
        if let Some(info) = models.get(&row.hash) {
            wanted.extend([row.joaat, info.label, info.make]);
            wanted.extend(info.products.iter().map(|&(_, label)| label));
        }
    }
    wanted.remove(&0);
    wanted.remove(&u32::MAX);
    let labels = Labels { items, text: resident::lookup(&wanted) };
    if crate::stopping() { return false; }
    let mut updates = labels.weapons(&parts);
    for row in list {
        if let Some(model) = models.get(&row.hash)
            && let Some((q, title)) = labels.vehicle(row.joaat, model)
                .or_else(|| resident::trailer(row.hash, row.joaat).map(|name| (1, name)))
        {
            updates.push((Key::Vehicle(row.hash), q, title));
        }
    }
    publish(updates)
}

fn word(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_titles_use_requested_models_and_weapon_parts_only() {
        let labels = Labels {
            items: ItemLabels(HashMap::from([
                ((102, MODEL), 202), ((103, VARIANT), 203), ((102, MAKER), 204),
                ((102, VARIANT), 206), ((99, VARIANT), 201),
            ])),
            text: HashMap::from([
                (201, "Orbit".into()), (202, "Standard".into()), (203, "Night".into()),
                (204, "Test Manufacturing".into()), (205, "City".into()), (206, "Test 45".into()),
            ]),
        };
        let info = Model { make: 204, products: vec![(101, 201)], ..Default::default() };
        assert_eq!(labels.vehicle(0, &info), Some((2, "Test Manufacturing Orbit".into())));
        assert_eq!(labels.vehicle(205, &info), Some((2, "Test Manufacturing City".into())));
        assert_eq!(labels.vehicle(0, &Model::default()), None);
        assert_eq!(labels.weapon(102, 0, None), Some((2, "Test 45".into())));
        assert_eq!(labels.weapon(102, 99, Some(103)), Some((3, "Night".into())));
        assert_eq!(labels.weapon(102, 99, None), None);
    }

    #[test]
    fn label_cache_is_localized_and_preset_specific() {
        let mut names = Names { language: Some(2), ..Names::default() };
        let base = Key::Weapon(55, 0);
        let special = Key::Weapon(55, 990);
        names.offer(base, 2, "Test Model".into());
        names.offer(special, 3, "Édition spéciale".into());
        names.offer(Key::Vehicle(55), 2, "試作車".into());
        names.offer(special, 1, "Short".into());
        names.offer(base, 3, "NULL".into());
        let text = names.encode().unwrap();
        assert_eq!(Names::parse(&text, Some(2)), names);
        assert_eq!(Names::parse(&text, None), names);
        assert!(Names::parse(&text, Some(3)).rows.is_empty());
        assert_eq!(names.rows[&base].1, "Test Model");
        assert_eq!(names.rows[&special].1, "Édition spéciale");
        assert!(!names.rows.contains_key(&Key::Weapon(55, 991)));
    }

    #[test]
    fn names_reject_placeholders_but_allow_short_models_and_local_scripts() {
        for s in ["", "  ", "null", "0x87654321", "@ZMn", "~s~", "???", "1234abcd", "abc\tdef", "a\nb"] {
            assert!(!valid_text(s), "{s:?}");
        }
        for s in ["RX", "1922", ".38", "テスト", "Бета", "Série 2"] {
            assert!(valid_text(s), "{s:?}");
        }
        assert_eq!(with_make("Orbit".into(), Some("Test".into())).1, "Test Orbit");
        assert_eq!(with_make("Test Orbit".into(), Some("TEST".into())).1, "Test Orbit");
    }

}
