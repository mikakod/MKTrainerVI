//! Build a player-local model index once on a discovery worker.
//! The menu and ESP only consult the published snapshot. No I/O on either path.
use crate::fingerprint::sha256;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static INDEX: OnceLock<Index> = OnceLock::new();
const MAX_INPUT: usize = 64 << 20;
const MAX_ROWS: usize = 1_500_000;
const MAGIC: &[u8; 8] = b"MKNAME01";
const HEADER: usize = 8 + 32 + 4;
const RECORD: usize = 12;

// MurmurHash3 x64 128, seed zero, low word. Model IDs are non-cryptographic.
// Written from the public-domain algorithm by Austin Appleby.
pub(crate) fn model_id(name: &str) -> u64 {
    fn finish(mut x: u64) -> u64 {
        x = (x ^ (x >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
        x = (x ^ (x >> 33)).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        x ^ (x >> 33)
    }
    const C1: u64 = 0x87c3_7b91_1142_53d5;
    const C2: u64 = 0x4cf5_ad43_2745_937f;
    let (mut a, mut b) = (0u64, 0u64);
    for chunk in name.as_bytes().chunks(16) {
        let mut block = [0; 16];
        block[..chunk.len()].copy_from_slice(chunk);
        let x = u64::from_le_bytes(block[..8].try_into().unwrap());
        let y = u64::from_le_bytes(block[8..].try_into().unwrap());
        a ^= x.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        if chunk.len() == 16 {
            a = a
                .rotate_left(27)
                .wrapping_add(b)
                .wrapping_mul(5)
                .wrapping_add(0x52dc_e729);
        }
        b ^= y.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        if chunk.len() == 16 {
            b = b
                .rotate_left(31)
                .wrapping_add(a)
                .wrapping_mul(5)
                .wrapping_add(0x3849_5ab5);
        }
    }
    a ^= name.len() as u64;
    b ^= name.len() as u64;
    a = a.wrapping_add(b);
    finish(a).wrapping_add(finish(b.wrapping_add(a)))
}

fn valid(name: &str) -> bool {
    (1..=128).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}

#[derive(Default)]
struct Index {
    // Sorted (ID, offset) records and length-prefixed ASCII names. No pointers on disk.
    data: Vec<u8>,
    count: usize,
}

impl Index {
    fn build(source: &str, digest: &[u8; 32]) -> Option<Self> {
        let mut rows = Vec::new();
        for line in source.trim_start_matches('\u{feff}').lines() {
            let name = line.trim();
            if !valid(name) {
                continue;
            }
            if rows.len() == MAX_ROWS {
                return None;
            }
            rows.push((model_id(name), name));
        }
        rows.sort_unstable();
        rows.dedup();
        // Omit ambiguous IDs rather than labeling the wrong model.
        let mut count = 0;
        for i in 0..rows.len() {
            let id = rows[i].0;
            if id == 0 || (i > 0 && rows[i - 1].0 == id) || rows.get(i + 1).is_some_and(|r| r.0 == id) {
                continue;
            }
            rows[count] = rows[i];
            count += 1;
        }
        if count == 0 {
            return None;
        }
        rows.truncate(count);
        let mut data =
            Vec::with_capacity(HEADER + RECORD * count + rows.iter().map(|r| r.1.len() + 1).sum::<usize>() + 32);
        data.extend(MAGIC);
        data.extend(digest);
        data.extend((count as u32).to_le_bytes());
        let mut offset = (HEADER + RECORD * count) as u32;
        for &(id, name) in &rows {
            data.extend(id.to_le_bytes());
            data.extend(offset.to_le_bytes());
            offset += name.len() as u32 + 1;
        }
        for (_, name) in rows {
            data.push(name.len() as u8);
            data.extend(name.as_bytes());
        }
        let check = sha256(&data)?;
        data.extend(check);
        Some(Self { data, count })
    }

    fn decode(data: Vec<u8>, digest: &[u8; 32]) -> Option<Self> {
        if data.len() < HEADER + 32 || &data[..8] != MAGIC || &data[8..40] != digest {
            return None;
        }
        let count = u32::from_le_bytes(data[40..HEADER].try_into().ok()?) as usize;
        let end = data.len() - 32;
        if count == 0 || count > MAX_ROWS || HEADER + count * RECORD >= end || sha256(&data[..end])? != data[end..] {
            return None;
        }
        Some(Self { data, count })
    }

    fn get(&self, id: u64) -> Option<&str> {
        let records = self
            .data
            .get(HEADER..HEADER + RECORD * self.count)?
            .as_chunks::<RECORD>()
            .0;
        let i = records
            .binary_search_by_key(&id, |r| u64::from_le_bytes(r[..8].try_into().unwrap()))
            .ok()?;
        let start = u32::from_le_bytes(records[i][8..].try_into().ok()?) as usize;
        let len = *self.data.get(start)? as usize;
        let name = std::str::from_utf8(self.data.get(start + 1..start + 1 + len)?).ok()?;
        valid(name).then_some(name)
    }
}

pub(crate) fn read_limited(path: &Path, max: usize) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let info = file.metadata().ok()?;
    if !info.is_file() || info.len() > max as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(info.len() as usize);
    file.take(max as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= max).then_some(bytes)
}

fn save(path: &Path, bytes: &[u8]) {
    let tmp = path.with_extension(format!("idx.{}.tmp", std::process::id()));
    let Ok(mut file) = std::fs::File::create_new(&tmp) else {
        return;
    };
    let written = file.write_all(bytes).and_then(|_| file.flush()).is_ok();
    drop(file);
    if !written || std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(tmp);
    }
}

fn load(path: &Path, cache: &Path) -> Option<Index> {
    let source = read_limited(path, MAX_INPUT)?;
    let digest = sha256(&source)?;
    if let Some(data) = read_limited(cache, MAX_INPUT + MAX_ROWS * RECORD + HEADER + 33)
        && let Some(index) = Index::decode(data, &digest)
    {
        return Some(index);
    }
    let index = Index::build(std::str::from_utf8(&source).ok()?, &digest)?;
    save(cache, &index.data);
    Some(index)
}

fn local_index() -> Option<Index> {
    let cache = crate::log::beside("world-names.idx")?;
    let custom = crate::log::beside("world-names.txt")?;
    let configured = std::env::var_os("VICERPF_NAMES").map(PathBuf::from);
    let default = std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("vicerpf").join("names.txt"));
    [Some(custom), configured, default]
        .into_iter()
        .flatten()
        .filter(|p| p.is_absolute() && p.is_file())
        .find_map(|p| load(&p, &cache))
}

pub(crate) fn prepare() -> bool {
    !INDEX.get_or_init(|| local_index().unwrap_or_default()).data.is_empty()
}

pub(crate) fn lookup(id: u64) -> &'static str {
    INDEX.get().and_then(|index| index.get(id)).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_ids_and_cache_validation() {
        assert_eq!(model_id("abc"), 0xb4963f3f3fad7867);
        assert_eq!(model_id("12345678"), 0x3b4a640638b1419c);
        assert_eq!(model_id("0123456789abcdef"), 0x4be06d94cf4ad1a7);
        let input = "\u{feff}example_test_prop\r\nexample_test_building\nexample_test_prop\nbad/name\nfoo.txt\n";
        let digest = sha256(input.as_bytes()).unwrap();
        let index = Index::build(input, &digest).unwrap();
        assert_eq!(index.count, 2);
        assert_eq!(index.get(0x6fa135a9cf3fa25c), Some("example_test_prop"));
        assert_eq!(index.get(0x505475f46579b534), Some("example_test_building"));
        assert_eq!(index.get(0x505475f46579b535), None);
        let mut data = index.data;
        assert!(Index::decode(data.clone(), &digest).is_some());
        assert!(Index::decode(data.clone(), &[0; 32]).is_none());
        assert!(Index::decode(data[..30].to_vec(), &digest).is_none());
        data[HEADER + 1] ^= 1;
        assert!(Index::decode(data, &digest).is_none());
        assert!(Index::build("# no names\n", &digest).is_none());
        assert!(Index::default().get(7).is_none());
    }

    #[test]
    fn rebuilds_only_from_valid_local_input() {
        let dir = std::env::temp_dir().join(format!("mktrainer-world-rebuild-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let source = dir.join("world-names.txt");
        let cache = dir.join("world-names.idx");
        assert!(load(&source, &cache).is_none());
        assert!(!cache.exists());
        std::fs::write(&source, "a\nb\na\n").unwrap();
        let index = load(&source, &cache).unwrap();
        assert_eq!(index.count, 2);
        assert_eq!(index.get(model_id("a")), Some("a"));
        std::fs::write(&cache, b"truncated").unwrap();
        let recovered = load(&source, &cache).unwrap();
        assert_eq!(index.data, recovered.data);
        std::fs::write(&source, "c\nd\n").unwrap();
        let fresh = load(&source, &cache).unwrap();
        assert!(fresh.get(model_id("a")).is_none());
        assert_eq!(fresh.get(model_id("c")), Some("c"));
        assert_ne!(index.data, std::fs::read(&cache).unwrap());
        std::fs::remove_file(&source).unwrap();
        assert!(load(&source, &cache).is_none());
        std::fs::remove_file(&cache).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn compare_local_reference_when_supplied() {
        let (Some(source), Some(reference)) =
            (std::env::var_os("MK_TEST_NAMES"), std::env::var_os("MK_TEST_REFERENCE"))
        else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("mktrainer-world-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("world-names.idx");
        let text = std::fs::read_to_string(reference).unwrap();
        for round in ["build", "reload"] {
            let started = std::time::Instant::now();
            let index = load(Path::new(&source), &path).unwrap();
            let elapsed = started.elapsed();
            let mut verified = 0;
            for line in text.lines() {
                let (hex, name) = line.split_once('\t').unwrap();
                assert_eq!(index.get(u64::from_str_radix(hex, 16).unwrap()), Some(name));
                verified += 1;
            }
            assert!(verified > 0);
            eprintln!(
                "{round}: {verified} matches, {} local names, {} bytes, {elapsed:?}",
                index.count,
                index.data.len()
            );
            assert!(path.is_file());
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
