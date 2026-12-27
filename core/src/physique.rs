//! Story ownership and native adapters. Layout research: Kerosene #134 / #160 / #100
//! (research/training/NOTES.md) and our existing worldsmith by worldsmithh body editor.
//! Only the script thread owns live bindings. Menu objects never dereference them.
use crate::body::{Stats, Track};
use crate::mem::{read, read_bytes};
use crate::scriptthread::{has_native, native};
use std::sync::atomic::{AtomicU64, Ordering};
use windows_sys::Win32::System::{
    Diagnostics::Debug::WriteProcessMemory,
    Memory::{MEM_COMMIT, MEM_MAPPED, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery},
    Threading::GetCurrentProcess,
};

static IMAGE: AtomicU64 = AtomicU64::new(0);
pub fn configure(g: &crate::locate::Game) {
    // locate already matched image size, CodeView GUID and age. Don't inherit
    // this layout when another executable is added to the build table.
    IMAGE.store(if g.build.name == "1.0.2.1" { g.base } else { 0 }, Ordering::Release);
}

const CHAR: [u32; 2] = [0x072b_3ff4, 0xd058_819f];
const SCOPE: [u32; 2] = [0x2535_0e5c, 0xb363_4b85];
const TRACK: [u32; 3] = [0xba36_579a, 0x151f_a137, 0xe391_e9e5];
const ATTR: [u32; 5] = [30, 31, 29, 14, 33]; // capacity, appearance, max focus
const FOCUS: u32 = 3;
const GET_ID: u64 = 0x0CDE_8ACB_5D22_736D;
const GET: u64 = 0x5BEA_2E0B_9957_1F5A;
const SET: u64 = 0xC944_1974_E6FA_0BD7;
const PED_GET: u64 = 0xD6FB_F21F_5B37_1DC1;
const PED_SET: u64 = 0xA2B8_2B1A_A25E_D1FD;
const VALID: u64 = 0xE368_BC00_3B70_1E68;
const READ_LEVEL: u64 = 0x37FD_10C1_8980_43D5;
const WRITE_LEVEL: u64 = 0x6A19_A111_5B22_0A20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Arena {
    start: u64,
    end: u64,
    map_type: u64,
}

impl Arena {
    pub fn current() -> Option<Self> {
        let image = IMAGE.load(Ordering::Acquire);
        if image == 0 { return None; }
        let start = read::<u64>(image + 0xabce178)?;
        let size = read::<u64>(image + 0xabce1b0)?;
        if !crate::mem::ptr_ok(start) || start % 8 != 0 || !(4096..=64 << 20).contains(&size) { return None; }
        let end = start.checked_add(size)?;
        if end > 1 << 47 { return None; }
        let mut p = start;
        while p < end {
            let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            if unsafe { VirtualQuery(p as *const _, &mut m, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0
                || m.State != MEM_COMMIT || !matches!(m.Type, MEM_PRIVATE | MEM_MAPPED)
                || !matches!(m.Protect, PAGE_READWRITE | PAGE_WRITECOPY) { return None; }
            let next = (m.BaseAddress as u64).checked_add(m.RegionSize as u64)?;
            if next <= p { return None; }
            p = next;
        }
        Some(Self { start, end, map_type: image + 0xabc4750 })
    }

    fn fits(self, p: u64, n: u64) -> bool {
        p >= self.start && p % 8 == 0 && p.checked_add(n).is_some_and(|end| end <= self.end)
    }

    fn slots(self, map: u64) -> Option<u64> {
        if !self.fits(map, 40) { return None; }
        let [kind, counts, stride] = read::<[u64; 3]>(map)?;
        let (used, cap) = (counts & 0xffff_ffff, counts >> 32);
        (kind == self.map_type && stride == 24 && used > 0 && used <= cap && cap <= 256
            && self.fits(map, 40 + cap * 24)).then_some(cap)
    }

    fn resolve(self, map: u64, slot: u64, who: usize) -> Option<Binding> {
        let key = *CHAR.get(who)?;
        if slot >= self.slots(map)? { return None; }
        let [tag, owner] = read::<[u64; 2]>(map + 48 + slot * 24)?;
        if tag != u64::from(key) || !self.fits(owner, 0x60)
            || read::<[u32; 3]>(owner + 12)? != [key, who as u32, SCOPE[who]] { return None; }
        let object = read::<u64>(owner + 0x50)?;
        if !self.fits(object, 0x40) || read::<u32>(object + 8)? != key { return None; }
        Some(Binding { arena: self, map, slot, owner, object, who })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    arena: Arena,
    map: u64,
    slot: u64,
    owner: u64,
    object: u64,
    pub who: usize,
}

#[derive(Default)]
pub struct Search {
    offset: u64,
    candidates: [Option<Binding>; 2],
    conflicts: [bool; 2],
}

impl Search {
    // Only publish after examining the entire arena. A second owner is a
    // conflict even when both objects happen to contain identical progression.
    // Each step covers one megabyte, the same budget the working story-VM
    // readers use, so a crowded map type still reaches the character records.
    pub fn advance(&mut self, a: Arena) -> Result<Option<[Option<Binding>; 2]>, ()> {
        let pos = a.start + self.offset;
        let size = (a.end - pos).min(1 << 20);
        let bytes = read_bytes(pos, size as usize).ok_or(())?;
        for (i, word) in bytes.chunks_exact(8).enumerate() {
            if word != a.map_type.to_le_bytes() { continue; }
            let map = pos + i as u64 * 8;
            let Some(cap) = a.slots(map) else { continue };
            let entries = read_bytes(map + 40, cap as usize * 24).ok_or(())?;
            for (slot, entry) in entries.chunks_exact(24).enumerate() {
                let Some(who) = CHAR.iter().position(|&id| entry[8..16] == u64::from(id).to_le_bytes()) else { continue };
                if let Some(b) = a.resolve(map, slot as u64, who) {
                    if self.candidates[who].is_some_and(|old| (old.owner, old.object) != (b.owner, b.object)) {
                        self.conflicts[who] = true;
                    }
                    self.candidates[who] = Some(b);
                }
            }
        }
        self.offset += size;
        if pos + size < a.end { return Ok(None); }
        Ok(Some(std::array::from_fn(|i| self.candidates[i].filter(|b| !self.conflicts[i] && b.attached()))))
    }
}

impl Binding {
    pub fn attached(self) -> bool {
        // The character map, scoped owner and physique pointer are the live chain.
        self.arena.resolve(self.map, self.slot, self.who) == Some(self)
    }

    fn word(self, offset: u64) -> Option<u32> {
        read(self.object + offset)
    }

    fn stats(self) -> Option<Stats> {
        if !self.attached() { return None; }
        let words = read::<[u32; 14]>(self.object + 8)?;
        if words[0] != CHAR[self.who] || !f32::from_bits(words[4]).is_finite() { return None; }
        let mut ranks = [0; 5];
        for (r, attr) in ranks.iter_mut().zip(ATTR) { *r = self.rank(attr)?; }
        let stats = Stats {
            shape: words[1], weight: words[2],
            tracks: [
                Track::new(words[5], words[6], words[7]),
                Track::new(words[8], words[9], words[10]),
                Track::new(words[11], words[12], 0),
            ],
            ranks,
        };
        // Retain a bad shape for read-only inspection. Never use it to write.
        let mut normalized = stats;
        normalized.shape = stats.body_type();
        normalized.valid(self.who).then_some(stats)
    }

    fn id(self) -> Option<u64> {
        // The character-id native returns the attribute owner for this lead.
        // A missing character returns 0.
        let id = native(GET_ID, &[CHAR[self.who] as u64])?[0] as i32;
        (id > 0).then_some(id as u64)
    }

    fn rank(self, attr: u32) -> Option<u32> {
        Some(native(GET, &[self.id()?, attr as u64])?[0] as u32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Context {
    pub arena: Arena,
    pub ped: [u64; 2],
    pub active: usize,
}

impl Context {
    pub fn current() -> Option<Self> {
        let ped = crate::profile::ready_ped()?;
        let active = crate::character::lead()?;
        for fade in [0x005D_10DB_F313_339C, 0x1847_72FF_FD0C_6410] {
            if native(fade, &[])?[0] & 255 != 0 { return None; }
        }
        if native(0x726F_FB79_50D1_EB82, &[])?[0] as u32 != crate::character::LEADS[active]
            || native(0x7736_AFC7_CCE8_2124, &[ped[0], ped[1], 0])?[0] & 255 != 0 { return None; }
        for slot in crate::spawn::MISSION_GPS_SLOTS {
            if native(0xA622_71C0_366E_CBA9, &[slot])?[0] & 255 != 0 { return None; }
        }
        Some(Self { arena: Arena::current()?, ped, active })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Live {
    pub session: u64,
    pub ctx: Context,
    pub binding: Binding,
    pub stats: Stats,
    pub revision: u64,
}

impl Live {
    pub fn read(session: u64, revision: u64, ctx: Context, binding: Binding) -> Option<Self> {
        if ctx.arena != binding.arena { return None; }
        Some(Self { session, revision, ctx, binding, stats: binding.stats()? })
    }

    pub fn who(self) -> usize { self.binding.who }

    pub fn meters(self) -> [Option<u32>; 2] {
        [0, 1].map(|attr| if self.ctx.active == self.who() {
            self.ped_rank(attr)
        } else { self.binding.rank(attr) }.filter(|&v| v <= 1000))
    }

    fn ped_rank(self, attr: u32) -> Option<u32> {
        let [lo, hi] = self.ctx.ped;
        Some(native(PED_GET, &[lo, hi, attr as u64])?[0] as u32)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Word(u64),
    Level(usize),
    Rank(usize),
    Ped(usize),
}

#[derive(Clone, Copy, Debug)]
struct Change {
    field: Field,
    old: u32,
    new: u32,
}

fn changes(before: Stats, after: Stats, active: bool) -> Vec<Change> {
    let mut list = Vec::new();
    let mut push = |field, old, new| {
        if old != new { list.push(Change { field, old, new }); }
    };
    for (i, offset) in [0x1c, 0x28, 0x34].into_iter().enumerate() {
        let (a, b) = (before.tracks[i], after.tracks[i]);
        push(Field::Word(offset + 4), a.points, b.points);
        if i < 2 { push(Field::Word(offset + 8), a.workouts, b.workouts); }
        push(Field::Word(offset), a.tier, b.tier);
    }
    push(Field::Word(0x10), before.weight, after.weight);
    push(Field::Word(0x0c), before.shape, after.shape);
    for i in 0..3 {
        push(Field::Level(i), before.tracks[i].tier, after.tracks[i].tier);
    }
    for i in 0..5 {
        push(Field::Rank(i), before.ranks[i], after.ranks[i]);
        if active { push(Field::Ped(i), before.ranks[i], after.ranks[i]); }
    }
    list
}

trait Store {
    fn valid(&self) -> bool;
    fn available(&self, field: Field) -> bool;
    fn get(&self, field: Field) -> Option<u32>;
    fn put(&mut self, field: Field, value: u32) -> bool;
    fn matches(&self, stats: Stats) -> bool;
}

#[repr(C, align(16))]
struct StatKey([u32; 4]);

impl Live {
    fn key(self, k: usize) -> StatKey {
        StatKey([0x29bf_0dee, TRACK[k], SCOPE[self.who()], u32::MAX])
    }

    // Cross-check the selected shape against the game's body table before
    // changing appearance. Never edit the game's event queue or force a switch.
    fn body_entry(self, stats: Stats) -> Option<[u32; 2]> {
        let mut ok = 0u64;
        let args = [CHAR[self.who()] as u64, stats.shape as u64, &mut ok as *mut u64 as u64];
        let p = native(0x27BF_C989_DE9F_7B5B, &args)?[0];
        if ok as u32 == 0 || !crate::mem::ptr_ok(p) { return None; }
        read(p + 8)
    }

    pub fn mirrors(self) -> Mirrors {
        Mirrors {
            levels: std::array::from_fn(|i| self.get(Field::Level(i))),
            ped: (self.ctx.active == self.who()).then(|| std::array::from_fn(|i| self.get(Field::Ped(i)))),
            body: self.stats.valid(self.who()).then(|| self.body_entry(self.stats)).flatten(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mirrors {
    pub levels: [Option<u32>; 3],
    pub ped: Option<[Option<u32>; 5]>,
    pub body: Option<[u32; 2]>,
}

impl Store for Live {
    fn valid(&self) -> bool {
        Context::current() == Some(self.ctx) && self.binding.attached()
    }

    fn available(&self, field: Field) -> bool {
        match field {
            Field::Word(offset) => crate::mem::is_writable(self.binding.object + offset, 4),
            Field::Level(_) => has_native(WRITE_LEVEL),
            Field::Rank(_) => has_native(SET),
            Field::Ped(_) => self.ctx.active == self.who() && has_native(PED_SET),
        }
    }

    fn get(&self, field: Field) -> Option<u32> {
        match field {
            Field::Word(offset) => self.binding.word(offset),
            Field::Rank(i) => self.binding.rank(ATTR[i]),
            Field::Ped(i) => self.ped_rank(ATTR[i]),
            Field::Level(i) => {
                let key = self.key(i);
                let ptr = &key as *const _ as u64;
                let mut out = StatKey([u32::MAX; 4]);
                if native(VALID, &[ptr])?[0] & 255 == 0 { return None; }
                let result = native(READ_LEVEL, &[ptr, &mut out as *mut _ as u64])?;
                (result[0] & 255 != 0).then_some(out.0[0])
            }
        }
    }

    fn put(&mut self, field: Field, value: u32) -> bool {
        let arg = u64::from(value);
        match field {
            Field::Word(offset) => {
                let addr = self.binding.object + offset;
                let mut written = 0;
                unsafe {
                    WriteProcessMemory(GetCurrentProcess(), addr as *const _,
                        (&value as *const u32).cast(), 4, &mut written) != 0 && written == 4
                }
            }
            Field::Level(i) => {
                let key = self.key(i);
                native(WRITE_LEVEL, &[&key as *const _ as u64, arg]).is_some_and(|r| r[0] & 255 != 0)
            }
            Field::Rank(i) => self.binding.id().is_some_and(|id| native(SET, &[id, ATTR[i] as u64, arg]).is_some()),
            Field::Ped(i) => {
                let [lo, hi] = self.ctx.ped;
                native(PED_SET, &[lo, hi, ATTR[i] as u64, arg]).is_some()
            }
        }
    }

    fn matches(&self, stats: Stats) -> bool {
        self.binding.stats() == Some(stats)
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Failure { Changed, Unavailable, Reverted, Unverified }

// One script job, including all related levels and rewards. A native may
// mirror a rank onto the ped itself. Never pay it twice, and on failure
// only undo values still equal to this request's writes.
fn transact(io: &mut impl Store, before: Stats, after: Stats, active: bool) -> Result<(), Failure> {
    if !io.valid() || !io.matches(before) { return Err(Failure::Changed); }
    let list = changes(before, after, active);
    if list.iter().any(|c| !io.available(c.field) || io.get(c.field).is_none()
        || (!matches!(c.field, Field::Ped(_) | Field::Level(_)) && io.get(c.field) != Some(c.old))) {
        return Err(Failure::Unavailable);
    }
    // CurrentLevel is a stat mirror of the physique record, and ped GET returns
    // base plus bonus rather than the rank SET writes. The record and the
    // character ranks are the values that must read back.
    let settled = |io: &dyn Store, c: &Change, forward: bool| {
        matches!(c.field, Field::Ped(_) | Field::Level(_))
            || io.get(c.field) == Some(if forward { c.new } else { c.old })
    };
    let check = |io: &dyn Store, target, forward| io.valid() && io.matches(target)
        && list.iter().all(|c| settled(io, c, forward));
    let mut attempted = 0;
    let mut completed = true;
    for (index, c) in list.iter().enumerate() {
        if !io.valid() { completed = false; break; }
        let current = io.get(c.field);
        if matches!(c.field, Field::Ped(_) | Field::Level(_)) {
            attempted = index + 1;
            if current != Some(c.new) && !io.put(c.field, c.new) {
                crate::log!("training: edit failed, {:?} write refused", c.field);
                completed = false;
                break;
            }
            continue;
        }
        if current == Some(c.new) { attempted = index + 1; continue; }
        if current != Some(c.old) { completed = false; break; }
        attempted = index + 1;
        if !io.put(c.field, c.new) || io.get(c.field) != Some(c.new) {
            crate::log!("training: edit failed, {:?} did not keep {}", c.field, c.new);
            completed = false;
            break;
        }
    }
    if completed && check(io, after, true) { return Ok(()); }
    if attempted == 0 { return Err(Failure::Changed); }
    for c in list[..attempted].iter().rev() {
        if !io.valid() { break; }
        if matches!(c.field, Field::Ped(_) | Field::Level(_)) || io.get(c.field) == Some(c.new) {
            io.put(c.field, c.old);
        }
    }
    if check(io, before, false) { Err(Failure::Reverted) } else { Err(Failure::Unverified) }
}

pub fn commit(mut live: Live, after: Stats) -> Result<(), Failure> {
    let before = live.stats;
    if !before.valid(live.who()) || !after.valid(live.who()) || !live.valid() { return Err(Failure::Changed); }
    if (before.shape != after.shape || before.weight != after.weight || before.ranks[2..4] != after.ranks[2..4])
        && live.body_entry(after) != Some(after.appearance(live.who())) { return Err(Failure::Unavailable); }
    let active = live.ctx.active == live.who();
    // Read current Focus before Max Focus moves. The game can adjust the
    // live meter itself, and a later read would double-apply that change.
    let focus = (before.ranks[4] != after.ranks[4]).then(|| live.binding.rank(FOCUS)).flatten();
    transact(&mut live, before, after, active)?;
    if let Some(old) = focus { live.sync_focus(before.ranks[4], after.ranks[4], old); }
    Ok(())
}

impl Live {
    fn sync_focus(self, old_max: u32, new_max: u32, old_cur: u32) {
        if old_cur > 1000 { return; }
        let target = new_max.saturating_sub(old_max.saturating_sub(old_cur)).min(new_max);
        if let Some(id) = self.binding.id() {
            let _ = native(SET, &[id, FOCUS as u64, target as u64]);
        }
        if self.ctx.active == self.who() {
            let [lo, hi] = self.ctx.ped;
            let _ = native(PED_SET, &[lo, hi, FOCUS as u64, target as u64]);
        }
    }
}

#[cfg(test)]
pub(crate) fn fixture(who: usize, stats: Stats) -> Live {
    let arena = Arena { start: 0, end: 0, map_type: 0 };
    let ctx = Context { arena, ped: [1, 0], active: 0 };
    let binding = Binding { arena, map: 0, slot: 0, owner: 0, object: 0, who };
    Live { session: 1, revision: 0, ctx, binding, stats }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Field::*;

    fn arena(words: &mut [u64]) -> Arena {
        let start = words.as_ptr() as u64;
        Arena { start, end: start + size_of_val(words) as u64, map_type: 0x1234_5678 }
    }

    fn insert(data: &mut [u64], a: Arena, slot: usize, who: usize) {
        data[0] = a.map_type;
        data[1] = (3 << 32) + 3;
        data[2] = 24;
        let owner = 32 + slot * 32;
        let obj = owner + 16;
        data[6 + slot * 3] = CHAR[who] as u64;
        data[7 + slot * 3] = a.start + owner as u64 * 8;
        data[owner + 1] = (CHAR[who] as u64) << 32;
        data[owner + 2] = ((SCOPE[who] as u64) << 32) + who as u64;
        data[owner + 10] = a.start + obj as u64 * 8;
        data[obj + 1] = CHAR[who] as u64;
    }

    #[test]
    fn search_requires_the_full_pass_and_one_live_owner_per_character() {
        let mut data = vec![0; (1 << 17) + 128];
        let a = arena(&mut data);
        insert(&mut data, a, 0, 0);
        insert(&mut data, a, 1, 1);
        let mut scan = Search::default();
        assert_eq!(scan.advance(a), Ok(None));
        let [j, l] = scan.advance(a).unwrap().unwrap();
        assert!(j.unwrap().attached() && l.unwrap().attached());
        data[64 + 2] ^= 1 << 32;
        assert!(!l.unwrap().attached());
        insert(&mut data, a, 1, 1);
        let second = Arena { start: a.start + (1 << 20), ..a };
        insert(&mut data[1 << 17..], second, 0, 0);
        let mut scan = Search::default();
        assert_eq!(scan.advance(a), Ok(None));
        assert_eq!(scan.advance(a), Ok(Some([None, l])));
    }

    #[test]
    fn dense_map_types_do_not_abort_or_hide_a_later_record() {
        let mut data = vec![0; (1 << 17) + 256];
        let a = arena(&mut data);
        data[..200].fill(a.map_type);
        insert(&mut data[220..], Arena { start: a.start + 220 * 8, ..a }, 0, 1);
        let mut scan = Search::default();
        assert_eq!(scan.advance(a), Ok(None));
        assert!(scan.advance(a).unwrap().unwrap()[1].is_some());
    }

    #[test]
    #[ignore = "synthetic release timing, run with --ignored --nocapture"]
    fn fitness_cost_discovery() {
        use std::time::Instant;
        for leads in [1,2] {
            let mut data = vec![0; 8 << 17];
            let a = arena(&mut data);
            for who in 0..leads { insert(&mut data,a,who,who); }
            let mut times = Vec::new();
            for _ in 0..20 {
                let mut scan = Search::default();
                loop {
                    let start = Instant::now();
                    let found = scan.advance(a).unwrap();
                    times.push(start.elapsed());
                    if let Some(result) = found {
                        assert_eq!(result.iter().flatten().count(),leads);
                        break;
                    }
                }
            }
            times.sort();
            eprintln!("{leads} leads, 1 MiB scan step median {:?}, p95 {:?}",
                times[times.len()/2],times[times.len()*95/100]);
        }
    }

    #[test]
    fn raw_progress_changes_only_the_requested_word_in_an_owned_buffer() {
        let mut data = vec![0u64; 128];
        let a = arena(&mut data);
        insert(&mut data, a, 0, 0);
        let mut live = fixture(0, Stats::sample());
        live.binding = a.resolve(a.start,0,0).unwrap();
        for offset in [0x20,0x24,0x2c,0x30,0x38] {
            let f = Field::Word(offset);
            let original = data.clone();
            assert!(live.available(f) && live.put(f,2));
            assert_eq!(live.get(f),Some(2));
            assert_eq!(data.iter().zip(&original).filter(|(a,b)|a != b).count(),1);
            assert!(live.put(f,0));
            assert_eq!(data,original);
        }
    }

    #[test]
    fn invalid_headers_stale_slots_and_outside_objects_fail_closed() {
        let mut data = vec![0; 128];
        let a = arena(&mut data);
        insert(&mut data, a, 0, 0);
        let b = a.resolve(a.start, 0, 0).unwrap();
        for (i, bad) in [(0, 0), (1, 0), (1, 257 << 32 | 3), (2, 8), (6, 8),
            (7, u64::MAX - 7), (42, a.end - 8), (49, 0)] {
            let old = std::mem::replace(&mut data[i], bad);
            assert!(!b.attached(), "word {i}");
            data[i] = old;
        }
        assert!(b.attached());
        assert!(!a.fits(u64::MAX - 7, 32));
    }

    #[test]
    fn allowed_fields_are_narrow_and_focus_has_no_session_word() {
        let s = Stats::sample();
        let mut t = s;
        t.weight(0, 2);
        let fields = |s, t| changes(s, t, false).iter().map(|c| c.field).collect::<Vec<_>>();
        assert_eq!(fields(s,t), [Word(0x10), Word(0xc), Rank(3)]);
        t = s;
        t.tracks[1].workouts = 2;
        assert_eq!(fields(s,t), [Word(0x30)]);
        t = s;
        t.level(0, 2, 3).unwrap();
        assert_eq!(t.ranks[4], s.ranks[4] + 20);
        assert_eq!(fields(s,t), [Word(0x38), Word(0x34), Level(2), Rank(4)]);
        let all = changes(s, s.preset(0,6).unwrap(), true);
        assert!(!all.iter().any(|c| matches!(c.field, Word(0x14 | 0x18 | 0x3c..))));
        assert_eq!(all.iter().filter(|c| matches!(c.field, Ped(_))).count(), 4);
    }

    struct Sim {
        cells: Vec<(Field, u32)>,
        failed: Option<usize>,
        unavailable: Option<Field>,
        count: usize,
        detached: bool,
        detach_on_error: bool,
        corrupt_on_error: bool,
        partial: bool,
        interrupt_rollback: bool,
        mirror: bool,
        lag_ped: bool,
        lag_level: bool,
    }

    impl Sim {
        fn new(list: &[Change]) -> Self {
            Self { cells: list.iter().map(|c| (c.field, c.old)).collect(), failed: None, unavailable: None, count: 0,
                detached: false, detach_on_error: false, corrupt_on_error: false, partial: false, interrupt_rollback: false, mirror: false, lag_ped: false, lag_level: false }
        }
        fn change(&mut self, field: Field, n: u32) {
            self.cells.iter_mut().find(|c| c.0 == field).unwrap().1 = n;
        }
    }

    impl Store for Sim {
        fn valid(&self) -> bool { !self.detached }
        fn available(&self, field: Field) -> bool { self.unavailable != Some(field) }
        fn get(&self, field: Field) -> Option<u32> { self.cells.iter().find(|c| c.0 == field).map(|c| c.1) }
        fn put(&mut self, field: Field, n: u32) -> bool {
            assert!(!self.detached);
            self.count += 1;
            if self.failed == Some(self.count) {
                if self.partial { self.change(field, n); }
                self.detached = self.detach_on_error;
                if self.corrupt_on_error { self.cells[0].1 = 999; }
                return false;
            }
            if self.interrupt_rollback && self.failed.is_some_and(|at| self.count > at) {
                self.detached = true;
                return false;
            }
            if (self.lag_ped && matches!(field, Ped(_))) || (self.lag_level && matches!(field, Level(_))) { return true; }
            self.change(field, n);
            if self.mirror && let Rank(k) = field { self.change(Ped(k), n); }
            true
        }
        fn matches(&self, _: Stats) -> bool { true }
    }

    #[test]
    fn failure_at_each_step_rolls_back_and_missing_dependencies_never_start() {
        let a = Stats::sample();
        let b = a.preset(0, 6).unwrap();
        let list = changes(a,b,true);
        for (i, c) in list.iter().enumerate() {
            let mut sim = Sim::new(&list);
            sim.unavailable = Some(c.field);
            assert_eq!(transact(&mut sim, a,b,true), Err(Failure::Unavailable));
            assert_eq!(sim.count, 0);
            sim.unavailable = None;
            sim.failed = Some(i + 1);
            assert_eq!(transact(&mut sim, a,b,true), Err(Failure::Reverted));
            assert_eq!(sim.cells, Sim::new(&list).cells);
        }
        let mut sim = Sim::new(&list);
        sim.mirror = true;
        transact(&mut sim,a,b,true).unwrap();
        assert_eq!(sim.count, list.len() - 4);
        assert!(list.iter().all(|c| sim.get(c.field) == Some(c.new)));
        let n = sim.count;
        transact(&mut sim,b,b,true).unwrap();
        assert_eq!(sim.count,n);
        let mut sim = Sim::new(&list);
        sim.lag_ped = true;
        sim.change(Ped(0), 7);
        transact(&mut sim,a,b,true).unwrap();
        assert!(list.iter().filter(|c| !matches!(c.field, Ped(_))).all(|c| sim.get(c.field) == Some(c.new)));
        assert_eq!(sim.get(Ped(0)), Some(7));
        let mut sim = Sim::new(&list);
        sim.lag_level = true;
        sim.change(Level(0), 7);
        transact(&mut sim,a,b,true).unwrap();
        assert!(list.iter().filter(|c| matches!(c.field, Word(_) | Rank(_))).all(|c| sim.get(c.field) == Some(c.new)));
        assert_eq!(sim.get(Level(0)), Some(7));
    }

    #[test]
    fn never_restore_over_an_external_update_or_after_detachment() {
        let a = Stats::sample();
        let b = a.preset(0,6).unwrap();
        let list = changes(a,b,false);
        let mut sim = Sim::new(&list);
        sim.cells[0].1 = 42;
        assert_eq!(transact(&mut sim,a,b,false), Err(Failure::Unavailable));
        assert_eq!(sim.count, 0);
        for detach in [false, true] {
            let mut sim = Sim::new(&list);
            sim.failed = Some(3);
            sim.detach_on_error = detach;
            sim.corrupt_on_error = !detach;
            assert_eq!(transact(&mut sim,a,b,false), Err(Failure::Unverified));
            if detach { assert_eq!(sim.count, 3); } else { assert_eq!(sim.cells[0].1, 999); }
        }
    }

    #[test]
    fn native_failure_after_mutation_and_interrupted_rollback() {
        let a = Stats::sample();
        let b = a.preset(0,6).unwrap();
        let list = changes(a,b,true);
        for (i,c) in list.iter().enumerate().filter(|(_,c)| !matches!(c.field, Word(_))) {
            for interrupted in [false,true] {
                let mut sim = Sim::new(&list);
                sim.partial = true;
                sim.failed = Some(i+1);
                sim.interrupt_rollback = interrupted;
                let failure = if interrupted { Failure::Unverified } else { Failure::Reverted };
                assert_eq!(transact(&mut sim,a,b,true), Err(failure), "{c:?}");
                if !interrupted { assert_eq!(sim.cells, Sim::new(&list).cells); }
            }
        }
    }
}
