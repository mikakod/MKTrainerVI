//! Read the item label map and the weapon preset records already present in
//! the item pool. Only the numeric keys of requested items leave this pass.
use super::{ItemLabels, MAKER, MODEL, PRODUCT, VARIANT, word};
use crate::locate::Game;
use crate::mem::{ptr_ok, read, read_bytes};
use std::collections::{HashMap, HashSet};

pub(super) type Parts = HashMap<(u32, u32), u32>;

fn pointer(row: &[u8], at: usize) -> Option<u64> {
    let p = u64::from_le_bytes(row.get(at..at + 8)?.try_into().ok()?);
    ptr_ok(p).then_some(p)
}

fn array(header: &[u8]) -> Option<(u64, usize)> {
    let n = u16::from_le_bytes(header.get(8..10)?.try_into().ok()?) as usize;
    (n != 0).then_some((pointer(header, 0)?, n))
}

fn read_array(db: u64, offset: u64, width: usize) -> Option<Vec<u8>> {
    let head = read::<[u8; 16]>(db + offset)?;
    let (ptr, count) = array(&head)?;
    let data = read_bytes(ptr, count * width)?;
    (read::<[u8; 16]>(db + offset)? == head).then_some(data)
}

// The localization map is separate from the item definitions. Each entry
// has a second array at +32 unrelated to the label types at +16.
fn item_labels(db: u64, wanted: &HashSet<u32>, bases: &HashSet<u32>) -> Option<ItemLabels> {
    let table = read_array(db, 0x110, 48)?;
    let mut keys = HashMap::new();
    let mut hits = HashSet::new();
    for row in table.chunks_exact(48) {
        let id = word(row);
        if !wanted.contains(&id) || word(&row[8..]) != id { continue; }
        if crate::stopping() { return None; }
        let Some((at, count)) = array(&row[16..]).filter(|(_, n)| *n <= 48) else { continue };
        let Some(types) = read_bytes(at, count * 24) else { continue };
        for label in types.chunks_exact(24) {
            let kind = word(label);
            if !matches!(kind, MODEL | PRODUCT | VARIANT | MAKER) { continue; }
            let Some((ptr, _)) = array(&label[8..]).filter(|(_, n)| *n <= 64) else { continue };
            let Some(key) = read::<u32>(ptr).filter(|&v| v != 0 && v != u32::MAX) else { continue };
            if bases.contains(&id) && kind != MAKER { hits.insert(id); }
            keys.insert((id, kind), key);
        }
    }
    (hits.len() >= 3).then_some(ItemLabels(keys))
}

fn weapon_parts(db: u64) -> Option<HashSet<u32>> {
    let data = read_array(db, 0x58, 104)?;
    let class = crate::garage::joaat("weapon_mod");
    let parts: HashSet<_> = data.chunks_exact(104)
        .filter(|r| word(&r[24..]) == class)
        .map(|r| word(&r[16..])).filter(|&id| id != 0).collect();
    (!parts.is_empty()).then_some(parts)
}

// The preset records live with the item components, outside the vehicle
// appearance allocations. Bound the pass using the current component offsets.
// Leave room for adjacent records without walking the rest of the pool.
fn preset_range(g: &Game) -> Option<(u64, u64)> {
    let reg = read::<u64>(g.base + 0x0a92_2f88).filter(|&p| ptr_ok(p))?;
    let pool = read::<u64>(g.base + 0x0ab8_3ec0).filter(|&p| ptr_ok(p))?;
    let n = read::<u32>(reg + 0x14).filter(|n| (1..=8192).contains(n))?;
    let ptr = read::<u64>(reg + 0x18).filter(|&p| ptr_ok(p))?;
    let bytes = read_bytes(ptr, n as usize * 4)?;
    let offsets = bytes.chunks_exact(4).map(word).filter(|&v| v != 0 && v != u32::MAX);
    let lo = u64::from(offsets.clone().min()?);
    let hi = u64::from(offsets.max()?);
    if hi - lo > 24 << 20 { return None; }
    let start = pool + (lo.saturating_sub(4 << 20) & !0xfff);
    let end = pool + hi + (4 << 20);
    (ptr_ok(start) && ptr_ok(end & !7)).then_some((start, end))
}

fn preset_part(at: u64, pair: u64, parts: &HashSet<u32>) -> Option<u32> {
    let record = read::<[u64; 4]>(at)?;
    if record[0] != pair || !(1..=64).contains(&(record[2] as u32)) || !ptr_ok(record[3]) {
        return None;
    }
    // The named part comes first. A preset can additionally carry an
    // accessory. Neither the part nor the text ID is a grant preset.
    let id = read::<u32>(record[3])?;
    (parts.contains(&id) && read::<[u64; 4]>(at)? == record).then_some(id)
}

fn match_presets(start: u64, end: u64, controls: &HashSet<u64>, parts: &HashSet<u32>) -> Parts {
    let mut found = Parts::new();
    let mut at = start;
    while at < end {
        if crate::stopping() { return Parts::new(); }
        let len = (end - at).min(256 << 10) as usize;
        if let Some(buf) = read_bytes(at, len) {
            for (i, chunk) in buf.chunks_exact(8).enumerate() {
                let pair = u64::from_le_bytes(chunk.try_into().unwrap());
                if !controls.contains(&pair) { continue; }
                let Some(id) = preset_part(at + i as u64 * 8, pair, parts) else { continue };
                let key = ((pair >> 32) as u32, pair as u32);
                found.entry(key).and_modify(|v| { if *v != id { *v = 0; } }).or_insert(id);
            }
        }
        at += len as u64;
    }
    found.retain(|_, v| *v != 0);
    found
}

pub(super) fn read_weapons(g: &Game) -> (ItemLabels, Parts) {
    let Some(db) = read::<u64>(g.base + g.build.offsets.item_db).filter(|&p| ptr_ok(p)) else {
        return Default::default();
    };
    let weapons = &crate::loadouts::WEAPONS;
    let bases: HashSet<_> = weapons.iter().map(|w| w.base).collect();
    let controls: HashSet<_> = weapons.iter().filter(|w| w.preset != 0)
        .map(|w| (u64::from(w.base) << 32) | u64::from(w.preset)).collect();
    let parts = match (preset_range(g), weapon_parts(db)) {
        (Some((lo, hi)), Some(ids)) => match_presets(lo, hi, &controls, &ids),
        _ => Parts::new(),
    };
    let mut wanted = bases.clone();
    wanted.extend(parts.values().copied());
    let labels = item_labels(db, &wanted, &bases).unwrap_or_default();
    (labels, parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_use_the_48_byte_item_map_and_ignore_the_second_array() {
        let text = [1111u32, 2222, 3333, 4444];
        let mut types = [[[0u64; 3]; 2]; 4];
        let mut rows = [[0u64; 6]; 4];
        for i in 0..4 {
            let id = (i + 1) as u64;
            types[i][0] = [u64::from(MAKER), text.as_ptr() as u64, 0x10001];
            types[i][1] = [u64::from(VARIANT), (&text[i]) as *const u32 as u64, 0x10001];
            rows[i] = [id, id, types[i].as_ptr() as u64, 0x20002, types[0].as_ptr() as u64, 0x20002];
        }
        let mut head = [0u64; 48];
        head[0x110 / 8] = rows.as_ptr() as u64;
        head[0x118 / 8] = 0x40004;
        let db = head.as_ptr() as u64;
        std::hint::black_box((&head, &rows, &types, &text));
        let wanted = HashSet::from([1, 2, 3, 4]);
        assert!(item_labels(db, &wanted, &HashSet::from([1, 2, 6])).is_none());
        let labels = item_labels(db, &wanted, &HashSet::from([1, 2, 3])).unwrap();
        assert_eq!(labels.0.len(), 8);
        assert_eq!(labels.0[&(4, VARIANT)], 4444);
        assert_eq!(labels.0[&(4, MAKER)], 1111);
        rows[3][1] = 8;
        std::hint::black_box(&rows);
        let labels = item_labels(db, &wanted, &HashSet::from([1, 2, 3])).unwrap();
        assert!(!labels.0.contains_key(&(4, VARIANT)));
    }

    #[test]
    fn preset_matching_checks_base_and_part_and_rejects_conflicts() {
        let pair = (55u64 << 32) | 101;
        let good = [401u32, 909];
        let other = [402u32];
        let unknown = [700u32];
        let mut records = [
            [pair, 0, (2 << 32) | 2, good.as_ptr() as u64],
            [pair, 0, 1, unknown.as_ptr() as u64],
            [pair ^ (1 << 32), 0, 1, other.as_ptr() as u64],
            [pair, 0, 65, other.as_ptr() as u64],
        ];
        let start = records.as_ptr() as u64;
        let end = start + std::mem::size_of_val(&records) as u64;
        let query = || match_presets(start, end, &HashSet::from([pair]), &HashSet::from([401, 402]));
        std::hint::black_box((&records, &good, &other, &unknown));
        assert_eq!(query(), Parts::from([((55, 101), 401)]));
        records[2][0] = pair;
        std::hint::black_box(&records);
        assert!(query().is_empty());
    }
}
