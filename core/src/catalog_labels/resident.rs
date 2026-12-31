//! Read only requested labels in already loaded tables. The ordinary
//! appearance pass supplies candidate region lists. Never open an archive,
//! call the game's text allocator or keep a borrowed game string.
use super::{valid_text, word};
use crate::mem::{ptr_ok, read, read_bytes};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

// Kerosene's text table format notes, linked in the local review.
const VALUES: u32 = 0xa847_8889;
const SLOTS: u32 = 0x0101;
const COUNTS: u32 = 0x9933_1089;
const PAGE: u32 = 0x10;
const MAX_VALUES: usize = 131_072;
const MAX_SLOTS_BYTES: usize = 4 << 20;
const MAX_TABLES: usize = 2048;
static TABLES: OnceLock<Vec<u64>> = OnceLock::new();
type Trailers = HashMap<(u64, u32), String>;
static TRAILERS: OnceLock<Trailers> = OnceLock::new();

#[derive(Default)]
pub(crate) struct TableScan {
    tables: Vec<u64>,
    trailers: Trailers,
}

// A seven-byte "trailer" always contains one of these aligned four-byte
// words, even when the identifier straddles two chunks in the existing pass.
#[inline]
fn trailer_word(v: u32) -> bool {
    const WORDS: [u32; 4] = [
        u32::from_le_bytes(*b"trai"), u32::from_le_bytes(*b"rail"),
        u32::from_le_bytes(*b"aile"), u32::from_le_bytes(*b"iler"),
    ];
    WORDS.contains(&v)
}

fn trailer_title(token: &str) -> Option<String> {
    let qualifier = token.strip_prefix("trailer").or_else(|| token.strip_suffix("trailer"))?;
    let qualifier = qualifier.trim_matches('_');
    if qualifier.is_empty() || !qualifier.bytes().all(|c| c.is_ascii_lowercase() || c == b'_') {
        return None;
    }
    let mut name = String::new();
    for word in qualifier.split('_').filter(|w| !w.is_empty()) {
        name.push((word.as_bytes()[0] as char).to_ascii_uppercase());
        name.push_str(&word[1..]);
        name.push(' ');
    }
    name.push_str("Trailer");
    Some(name)
}

// Retain only a small description keyed by *both* model identifiers.
// The menu uses it only after all regular text lookups have missed.
pub(super) fn trailer(hash: u64, joaat: u32) -> Option<String> {
    TRAILERS.get()?.get(&(hash, joaat)).cloned()
}

impl TableScan {
    #[inline]
    pub(crate) fn observe(&mut self, at: u64, pair: u64) {
        if pair as u32 == VALUES && self.tables.len() < MAX_TABLES
            && (16..=MAX_VALUES * 16).contains(&((pair >> 32) as usize))
        {
            self.tables.push(at);
        }
        if trailer_word(pair as u32) || trailer_word((pair >> 32) as u32) {
            self.observe_trailer(at);
        }
    }

    #[cold]
    fn observe_trailer(&mut self, at: u64) {
        if self.trailers.len() >= 256 { return; }
        let Some(buf) = read::<[u8; 72]>(at.saturating_sub(32)) else { return };
        for bytes in buf.split(|&v| v == 0).skip(1) {
            if !(8..=32).contains(&bytes.len()) { continue; }
            let Ok(token) = std::str::from_utf8(bytes) else { continue };
            let Some(title) = trailer_title(token) else { continue };
            let key = (crate::model_names::model_id(token), crate::garage::joaat(token));
            self.trailers.insert(key, title);
        }
    }

    pub(crate) fn finish(self) {
        if !self.tables.is_empty() && !crate::stopping() {
            let _ = TRAILERS.set(self.trailers);
            let _ = TABLES.set(self.tables);
        }
    }
}

pub(super) fn available() -> bool {
    TABLES.get().is_some()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Region {
    start: u64,
    size: usize,
}

impl Region {
    fn at(at: u64, kind: u32, limit: usize) -> Option<Self> {
        let [pair, start] = read::<[u64; 2]>(at)?;
        let size = (pair >> 32) as usize;
        (pair as u32 == kind && ptr_ok(start) && (1..=limit).contains(&size))
            .then_some(Self { start, size })
    }

    fn offset(self, ptr: u64) -> Option<usize> {
        let off = ptr.checked_sub(self.start)? as usize;
        (off < self.size).then_some(off)
    }
}

#[derive(PartialEq, Eq)]
struct Table {
    values: Region,
    slots: Region,
    count: usize,
    pages: Vec<Region>,
}

impl Table {
    fn read(at: u64) -> Option<Self> {
        if !ptr_ok(at) { return None; }
        let values = Region::at(at, VALUES, MAX_VALUES * 16)?;
        let (map, meta) = match read::<u32>(at + 16)? {
            SLOTS => (at + 16, at + 32),
            COUNTS => (at + 32, at + 16),
            _ => return None,
        };
        let slots = Region::at(map, SLOTS, MAX_SLOTS_BYTES)?;
        let counts = Region::at(meta, COUNTS, 16)?;
        if counts.size != 16 { return None; }
        let count = read::<u32>(counts.start + 4)? as usize;
        if count == 0 || count > MAX_VALUES || values.size != count * 16 || slots.size < count * 16 {
            return None;
        }
        let mut pages = Vec::new();
        for i in 3..35 {
            let Some(page) = Region::at(at + i * 16, PAGE, 1 << 20) else { break };
            pages.push(page);
        }
        (!pages.is_empty()).then_some(Self { values, slots, count, pages })
    }

    // Both packed references and already resolved addresses must land
    // inside this same table. A value record is exactly sixteen bytes.
    fn value(&self, reference: u64) -> Option<String> {
        let index = if let Some(off) = self.values.offset(reference) {
            if off % 16 != 0 { return None; }
            off / 16
        } else if reference & 0x00ff_ffff == 1 {
            (reference >> 24) as usize
        } else { return None };
        if index >= self.count { return None; }
        let string = read::<u64>(self.values.start + (index * 16 + 8) as u64)?;
        let (page, off) = self.pages.iter().find_map(|p| p.offset(string).map(|off| (p, off)))
            .or_else(|| {
                let i = (string as usize & 0xfffff).checked_sub(4)?;
                Some((self.pages.get(i)?, (string >> 20) as usize))
            })?;
        let len = page.size.checked_sub(off)?.min(241);
        let bytes = read_bytes(page.start + off as u64, len)?;
        let end = bytes.iter().position(|&b| b == 0)?;
        let text = crate::radio::scrub_gxt(std::str::from_utf8(&bytes[..end]).ok()?);
        valid_text(&text).then_some(text)
    }

    fn matches(&self, wanted: &HashSet<u32>) -> Option<Vec<(u32, String)>> {
        let bytes = read_bytes(self.slots.start, self.slots.size)?;
        let mut found = Vec::new();
        // Control bytes precede the aligned (label, padding, reference) slots.
        // Skip empty slots and never follow a key outside the requested set.
        for slot in bytes.windows(16).step_by(4) {
            if word(&slot[4..]) != 0 { continue; }
            let key = word(slot);
            if key != 0 && wanted.contains(&key)
                && let Some(s) = self.value(u64::from_le_bytes(slot[8..].try_into().ok()?))
            {
                found.push((key, s));
                if found.len() > self.count { return None; }
            }
        }
        Some(found)
    }
}

fn collect(tables: &[u64], wanted: &HashSet<u32>) -> HashMap<u32, String> {
    let mut names = HashMap::new();
    let mut conflicts = HashSet::new();
    let mut remaining = 32 << 20;
    for &at in tables {
        if crate::stopping() || wanted.is_empty() { break; }
        let Some(table) = Table::read(at) else { continue };
        if table.slots.size > remaining { break; }
        remaining -= table.slots.size;
        let Some(rows) = table.matches(wanted) else { continue };
        // A table can be streamed out while copying. Discard changed layouts.
        if rows.is_empty() || Table::read(at).as_ref() != Some(&table) { continue; }
        for (id, name) in rows {
            if names.get(&id).is_some_and(|s| *s != name) { conflicts.insert(id); }
            names.insert(id, name);
        }
    }
    names.retain(|id, _| !conflicts.contains(id));
    names
}

pub(super) fn lookup(wanted: &HashSet<u32>) -> HashMap<u32, String> {
    TABLES.get().map(|tables| collect(tables, wanted)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(kind: u32, buf: &[u64]) -> [u64; 2] {
        [u64::from(kind) | ((std::mem::size_of_val(buf) as u64) << 32), buf.as_ptr() as u64]
    }

    #[test]
    fn resolves_only_requested_resident_strings_and_rejects_bad_references() {
        let page = [u64::from_le_bytes(*b"Orbit\0RX"), u64::from_le_bytes(*b"\0unended")];
        let page_two = [u64::from_le_bytes(*b"Test 42\0")];
        let values = [0, 4, 0, page.as_ptr() as u64 + 6, 0, 5, 0, (9 << 20) | 4];
        let counts = [4 << 32, 0];
        let mut slots = [0xff, 0, 100, 1, 200, values.as_ptr() as u64 + 16,
                         300, (2 << 24) | 1, 400, (3 << 24) | 1];
        let mut regions = [
            region(VALUES, &values), region(SLOTS, &slots), region(COUNTS, &counts),
            region(PAGE, &page), region(PAGE, &page_two), [0, 0],
        ];
        let start = regions.as_ptr() as u64;
        let mut scan = TableScan::default();
        scan.observe(start, regions[0][0]);
        let wanted = HashSet::from([100, 200, 300, 400, 500]);
        std::hint::black_box((&regions, &counts, &slots, &values, &page, &page_two));
        let names = collect(&scan.tables, &wanted);
        assert_eq!(names, HashMap::from([(100, "Orbit".into()), (200, "RX".into()), (300, "Test 42".into())]));
        assert_eq!(collect(&scan.tables, &HashSet::from([200])).len(), 1);
        slots[3] = (4 << 24) | 1;
        slots[5] += 1;
        std::hint::black_box(&slots);
        assert_eq!(collect(&scan.tables, &wanted).len(), 1);
        regions[0][0] += 16 << 32;
        std::hint::black_box(&regions);
        assert!(collect(&scan.tables, &wanted).is_empty());
    }

    #[test]
    fn trailer_descriptions_handle_alignment_and_require_both_ids() {
        for token in ["orchardtrailer", "trailerorchard"] {
            let hash = crate::model_names::model_id(token);
            let joaat = crate::garage::joaat(token);
            for shift in 0..8 {
                let mut area = [0u8; 128];
                area[48 + shift..48 + shift + token.len()].copy_from_slice(token.as_bytes());
                let mut scan = TableScan::default();
                for off in (40..80).step_by(8) {
                    scan.observe(area.as_ptr() as u64 + off as u64,
                        u64::from_le_bytes(area[off..off+8].try_into().unwrap()));
                }
                assert_eq!(scan.trailers.get(&(hash, joaat)).unwrap(), "Orchard Trailer");
                assert!(!scan.trailers.contains_key(&(hash, joaat ^ 1)));
            }
        }
        assert!(trailer_title("trailer").is_none());
        assert!(trailer_title("trailer/parts").is_none());
    }
}
