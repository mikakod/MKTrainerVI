
use crate::locate::Game;
use crate::mem::{ptr_ok, read};


pub fn joaat(s: &str) -> u32 {
    let mut h: u32 = 0;
    for &c in s.as_bytes() {
        h = h.wrapping_add(u32::from(c));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

const REASON_ADD: u32 = 0xBC94_03C8;

pub fn create_item(g: &Game, ped: u64, parent: u64, slot: u32, hash: u32) -> Result<(), String> {
    create_stack(g, ped, parent, slot, hash, 1).map(|_| ())
}

pub fn create_stack(g: &Game, ped: u64, parent: u64, slot: u32, hash: u32, count: i64) -> Result<u32, String> {
    if !ptr_ok(ped) || !ptr_ok(parent) {
        return Err("invalid entity".into());
    }
    let Some(guid) = read::<[u64; 2]>(parent + 0x20) else { return Err("parent unreadable".into()) };
    let Some(id) = read::<u32>(ped + 0x9c) else { return Err("ped unreadable".into()) };
    let g = *g;
    crate::gamethread::call_if_pending(move || unsafe {
        if read::<[u64; 2]>(parent + 0x20) != Some(guid) || read::<u32>(ped + 0x9c) != Some(id) {
            return Err("inventory changed".to_string());
        }
        let base = g.base;
        let inv_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(base + 0x050a_b0d0);
        let inv = inv_of(id);
        if !ptr_ok(inv) {
            return Err("no inventory".to_string());
        }
        let begin: unsafe extern "system" fn(u64, u32, u8, u64) -> u64 = std::mem::transmute(base + 0x02ec_2410);
        let mut txn = begin(inv, REASON_ADD, 0, 0);
        if !ptr_ok(txn) {
            return Err("begin refused".to_string());
        }
        #[repr(C, align(16))]
        struct Op([u8; 0x240]);
        let mut op = Op([0; 0x240]);
        let zero = [0u64; 2];
        let init: unsafe extern "system" fn(*mut Op, u32, i64, *const [u64; 2], u32, u8, u32, *const [u64; 2], u64, u8) =
            std::mem::transmute(base + 0x02eb_a520);
        init(&mut op, hash, count, &guid, slot, 0, REASON_ADD, &zero, 0, 1);
        let add: unsafe extern "system" fn(u64, *mut Op, u8) -> u8 = std::mem::transmute(base + 0x015a_4f20);
        let ok = add(txn, &mut op, 0);
        let drop_op: unsafe extern "system" fn(*mut Op) = std::mem::transmute(base + 0x00bf_e920);
        drop_op(&mut op);
        let submit: unsafe extern "system" fn(u64, *mut u32, *mut u64) = std::mem::transmute(base + 0x00da_aba0);
        let mut out = 0u32;
        submit(inv, &mut out, &mut txn);
        if ok == 0 { Err(format!("op refused (txn id {out:#x})")) } else { Ok(out) }
    })
    .unwrap_or_else(|| Err("game thread timeout".into()))
}

// The resolver's out list and one resolved destination, matching the layout
// INV_ADD_ITEMS_CHECKED (0x011fc930) uses on its stack: capacity, count and a
// data pointer, then inline entries of 0x38 bytes with the guid at +0, the
// amount at +0x20 and the slot at +0x30.
#[repr(C, align(16))]
struct ResolveOut {
    _cap: u32,
    count: u32,
    data: u64,
    entries: [Entry; 4],
}

const _: () = assert!(std::mem::size_of::<Entry>() == 0x38);
const _: () = assert!(std::mem::size_of::<ResolveOut>() == 0xF0);

#[repr(C)]
struct Entry {
    guid: [u64; 2],
    _mid: [u64; 2],
    amount: i64,
    _pre_slot: u64,
    slot: u32,
    _tail: u32,
}

const EMPTY_ENTRY: Entry = Entry {
    guid: [0; 2],
    _mid: [0; 2],
    amount: 0,
    _pre_slot: 0,
    slot: 0,
    _tail: 0,
};

impl ResolveOut {
    // Boxed so the inline-storage pointer stored below can never dangle.
    fn new() -> Box<Self> {
        let mut out = Box::new(Self { _cap: 4, count: 0, data: 0, entries: [EMPTY_ENTRY; 4] });
        // The resolver frees this pointer unless it is the inline storage,
        // so it must be correct before the call.
        out.data = std::ptr::addr_of_mut!(out.entries) as u64;
        out
    }

    fn inline_addr(&self) -> u64 {
        std::ptr::addr_of!(self.entries) as u64
    }
}

// The game releases a transaction it will not submit through the handle's own
// vtable, exactly as INV_ADD_ITEMS_CHECKED does when no operation was accepted.
fn release_txn(txn: u64) {
    unsafe {
        let Some(vtable) = read::<u64>(txn).filter(|&v| ptr_ok(v)) else { return };
        let Some(func) = read::<u64>(vtable + 0x18).filter(|&f| ptr_ok(f)) else { return };
        let release: unsafe extern "system" fn(u64, u32) = std::mem::transmute(func);
        release(txn, 1);
    }
}

/// Credit `count` of `hash` into the inventory bucket selected by `pathset`,
/// running the game's own pay sequence: begin, resolve the destination under
/// the pathset, one operation per resolved entry, submit. This mirrors
/// INV_ADD_ITEMS_CHECKED at 0x011fc930, which passes no pathset and therefore
/// resolves under the item's default (the wallet); passing the bank pathset
/// here routes the identical machinery to BuckMe with the destination the
/// game itself would pick instead of a hand-chosen parent and slot.
///
/// `Ok(Some(id))` submitted and the id is not the none sentinel, `Ok(None)`
/// found no destination and submitted nothing (an explicit fallback is safe),
/// `Err` failed and must not be retried blindly.
pub fn credit_pathset(g: &Game, ped: u64, pathset: u32, hash: u32, count: i64) -> Result<Option<u32>, String> {
    if !ptr_ok(ped) {
        return Err("invalid entity".into());
    }
    if count <= 0 {
        return Err("invalid amount".into());
    }
    let Some(id) = read::<u32>(ped + 0x9c) else { return Err("ped unreadable".into()) };
    let g = *g;
    crate::gamethread::call_if_pending(move || unsafe {
        if read::<u32>(ped + 0x9c) != Some(id) {
            return Err("inventory changed".to_string());
        }
        let base = g.base;
        let inv_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(base + 0x050a_b0d0);
        let inv = inv_of(id);
        if !ptr_ok(inv) {
            return Err("no inventory".to_string());
        }
        let Some(query) = read::<u64>(inv + 0x198).filter(|&q| ptr_ok(q)) else {
            return Err("no transaction query".to_string());
        };
        let pathset_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(base + 0x0333_8d40);
        let def = pathset_of(pathset);
        if !ptr_ok(def) {
            return Err("pathset unavailable".to_string());
        }
        let begin: unsafe extern "system" fn(u64, u32, u8, u64) -> u64 = std::mem::transmute(base + 0x02ec_2410);
        let mut txn = begin(query, REASON_ADD, 0, 0);
        if !ptr_ok(txn) {
            return Err("begin refused".to_string());
        }
        let mut out = ResolveOut::new();
        let resolve: unsafe extern "system" fn(u64, u32, i64, *mut ResolveOut, u64, u64) -> u32 =
            std::mem::transmute(base + 0x008f_8c70);
        let found = resolve(query, hash, count, &mut *out, def, 0) != 0;
        let entries = out.count;
        let data = out.data;
        let mut usable = 0u32;
        let mut added = 0u32;
        if found && entries != 0 && ptr_ok(data) {
            for i in 0..entries.min(64) {
                let entry = std::ptr::read((data + u64::from(i) * 0x38) as *const Entry);
                if entry.slot == 0 || entry.guid == [0; 2] || entry.amount <= 0 {
                    continue;
                }
                usable += 1;
                #[repr(C, align(16))]
                struct Op([u8; 0x240]);
                let mut op = Op([0; 0x240]);
                let zero = [0u64; 2];
                let init: unsafe extern "system" fn(*mut Op, u32, i64, *const [u64; 2], u32, u8, u32, *const [u64; 2], u64, u8) =
                    std::mem::transmute(base + 0x02eb_a520);
                init(&mut op, hash, entry.amount, &entry.guid, entry.slot, 0, REASON_ADD, &zero, 0, 1);
                let add: unsafe extern "system" fn(u64, *mut Op, u8) -> u8 = std::mem::transmute(base + 0x015a_4f20);
                if add(txn, &mut op, 0) != 0 {
                    added += 1;
                }
                let drop_op: unsafe extern "system" fn(*mut Op) = std::mem::transmute(base + 0x00bf_e920);
                drop_op(&mut op);
            }
        }
        // The game frees a resolver-grown entry buffer the same way.
        if out.data != 0 && out.data != out.inline_addr() {
            let free: unsafe extern "system" fn(u64) = std::mem::transmute(base + 0x044d_9c130);
            free(out.data);
        }
        let state = read::<u32>(txn + 0x16c).unwrap_or(0);
        if usable == 0 {
            crate::log!("bank: resolve found no destination (ok {found}, entries {entries})");
            release_txn(txn);
            return Ok(None);
        }
        if state == 0 {
            crate::log!("bank: resolve refused (usable {usable}, added {added}, state {state})");
            release_txn(txn);
            return Err(format!("operation refused (usable {usable}, added {added})"));
        }
        let submit: unsafe extern "system" fn(u64, *mut u32, *mut u64) = std::mem::transmute(base + 0x00da_aba0);
        let none = read::<u32>(base + 0x0ab3_cd80).unwrap_or(0);
        let mut out_id = none;
        submit(query, &mut out_id, &mut txn);
        if out_id == none {
            crate::log!("bank: submission refused (usable {usable}, added {added}, state {state})");
            return Err("submission refused".to_string());
        }
        crate::log!("bank: submitted {out_id:#x}, delta {count}, entries {entries}, added {added}");
        Ok(Some(out_id))
    })
    .unwrap_or_else(|| Err("game thread timeout".into()))
}

const REASON_REMOVE: u32 = 0x3B8F_078A;

pub(crate) fn remove_item(g: &Game, ped: u64, item: ItemSelection) -> Result<(), String> {
    remove_checked(g, ped, item, None)
}

fn remove_checked(g: &Game, ped: u64, selected: ItemSelection, car: Option<ItemSelection>) -> Result<(), String> {
    if !ptr_ok(ped) || !selected.live() {
        return Err("invalid item".into());
    }
    let (key, count, hash) = (selected.guid, selected.count, selected.item.hash);
    let Some(id) = read::<u32>(ped + 0x9c) else { return Err("ped unreadable".into()) };
    let g = *g;
    crate::gamethread::call_if_pending(move || unsafe {
        if read::<u32>(ped + 0x9c) != Some(id)
            || crate::game::player_ped(&g).ok() != Some(ped)
            || !selected.live() || car.is_some_and(|c| !c.live())
        {
            return Err("inventory changed".to_string());
        }
        let base = g.base;
        let inv_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(base + 0x050a_b0d0);
        let inv = inv_of(id);
        if !ptr_ok(inv) {
            return Err("no inventory".to_string());
        }
        let begin: unsafe extern "system" fn(u64, u32, u8, u64) -> u64 = std::mem::transmute(base + 0x02ec_2410);
        let mut txn = begin(inv, REASON_REMOVE, 0, 0);
        if !ptr_ok(txn) {
            return Err("begin refused".to_string());
        }
        #[repr(C, align(16))]
        struct Op([u8; 0x40]);
        let mut op = Op([0; 0x40]);
        op.0[0x10..0x14].copy_from_slice(&REASON_REMOVE.to_le_bytes());
        op.0[0x18..0x20].copy_from_slice(&key[0].to_le_bytes());
        op.0[0x20..0x28].copy_from_slice(&key[1].to_le_bytes());
        op.0[0x28..0x30].copy_from_slice(&count.to_le_bytes());
        op.0[0x30..0x34].copy_from_slice(&hash.to_le_bytes());
        let add: unsafe extern "system" fn(u64, *mut Op, u8) -> u8 = std::mem::transmute(base + 0x01d8_2990);
        let ok = add(txn, &mut op, 0);
        let submit: unsafe extern "system" fn(u64, *mut u32, *mut u64) = std::mem::transmute(base + 0x00da_aba0);
        let mut out = 0u32;
        submit(inv, &mut out, &mut txn);
        if ok == 0 { Err("op refused".to_string()) } else { Ok(()) }
    })
    .unwrap_or_else(|| Err("game thread timeout".into()))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Item {
    pub ptr: u64,
    pub hash: u32,
    pub parent: u64,
    pub slot: u32,
}

// Inventory addresses can be reused between selection and dispatch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ItemSelection {
    item: Item,
    guid: [u64; 2],
    pub(crate) count: i64,
}

impl ItemSelection {
    #[cfg(test)]
    pub(crate) fn test_row(id: u64) -> Self {
        Self { item: Item { ptr: 0, hash: 1, parent: 0, slot: 1 }, guid: [id, 1], count: 1 }
    }

    pub(crate) fn capture(item: Item) -> Option<Self> {
        if !ptr_ok(item.ptr) || item.hash == 0 { return None; }
        let guid = read::<[u64; 2]>(item.ptr + 0x20).filter(|id| *id != [0; 2])?;
        let selected = Self { item, guid, count: read(item.ptr + 0x18)? };
        selected.live().then_some(selected)
    }

    fn live(self) -> bool {
        let Item { ptr, hash, parent, slot } = self.item;
        ptr_ok(ptr) && read::<i64>(ptr + 0x18) == Some(self.count)
            && read::<u64>(ptr + 0x30) == Some(parent)
            && read::<u32>(ptr + 0x40) == Some(slot)
            && read::<u64>(ptr + 0x38).filter(|&p| ptr_ok(p)).and_then(|d| read::<u32>(d + 8)) == Some(hash)
            && read::<[u64; 2]>(ptr + 0x20) == Some(self.guid)
    }

    fn resolve(self, all: &[Item]) -> Result<Item, String> {
        if spot_of(self.item.slot).is_some() && all.contains(&self.item) && self.live() {
            Ok(self.item)
        } else {
            Err("garage changed, select the car again".into())
        }
    }
}

pub(crate) fn inventory(g: &Game, ped: u64) -> u64 {
    if !ptr_ok(ped) {
        return 0;
    }
    let Some(id) = read::<u32>(ped + 0x9c) else { return 0 };
    let base = g.base;
    crate::gamethread::call(move || unsafe {
        let inv_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(base + 0x050a_b0d0);
        inv_of(id)
    })
    .unwrap_or(0)
}

pub fn items(g: &Game, ped: u64) -> Vec<Item> {
    read_items(inventory(g, ped), false).unwrap_or_default()
}

// A partial list is useful for display. It cannot establish that a garage
// spot is free or that all children of a vehicle were accounted for.
pub(crate) fn checked_items(g: &Game, ped: u64) -> Result<Vec<Item>, String> {
    let all = read_items(inventory(g, ped), true).ok_or("incomplete inventory")?;
    if crate::game::player_ped(g).ok() != Some(ped) { return Err("player changed".into()); }
    Ok(all)
}

fn read_items(inv: u64, strict: bool) -> Option<Vec<Item>> {
    if !ptr_ok(inv) { return None; }
    let c = read::<u64>(inv + 0x10).filter(|&c| ptr_ok(c))?;
    let n = read::<u32>(c + 0x60)?;
    let groups = read::<u64>(c + 0x68).filter(|&p| ptr_ok(p))?;
    if strict && n > 4096 { return None; }
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for gi in 0..u64::from(n.min(4096)) {
        let grp = groups + gi * 400;
        let Some(ctl) = read::<[u8; 16]>(grp) else {
            if strict { return None; }
            continue;
        };
        for (k, &cb) in ctl.iter().enumerate() {
            if cb >= 0x80 {
                continue;
            }
            let Some(ptr) = read::<u64>(grp + 16 + k as u64 * 24 + 16).filter(|&p| ptr_ok(p)) else {
                if strict { return None; }
                continue;
            };
            let hash = read::<u64>(ptr + 0x38).filter(|&d| ptr_ok(d)).and_then(|d| read::<u32>(d + 0x08));
            let parent = read::<u64>(ptr + 0x30);
            let slot = read::<u32>(ptr + 0x40);
            if strict && (hash.is_none() || parent.is_none() || slot.is_none() || !seen.insert(ptr)) {
                return None;
            }
            out.push(Item { ptr, hash: hash.unwrap_or(0), parent: parent.unwrap_or(0), slot: slot.unwrap_or(0) });
        }
        if strict && read::<[u8; 16]>(grp) != Some(ctl) { return None; }
    }
    if strict && (read::<u64>(inv + 0x10) != Some(c) || read::<u32>(c + 0x60) != Some(n) || read::<u64>(c + 0x68) != Some(groups)) {
        return None;
    }
    Some(out)
}

fn spot_of(slot: u32) -> Option<u32> {
    (0..40).find(|&k| joaat(&format!("slotid_vehicle_{k}")) == slot)
}

pub struct Garage {
    pub item: u64,
    pub spots: u32,
    pub property: u32,
}

pub fn garages(all: &[Item]) -> Vec<Garage> {
    let size = |h: u32| (1..=9).find(|&n| joaat(&format!("garage_0{n}")) == h);
    let by = |p: u64| all.iter().find(|i| i.ptr == p);
    all.iter()
        .filter_map(|i| {
            let spots = size(i.hash)?;
            let property = by(by(i.parent)?.parent)?.hash;
            Some(Garage { item: i.ptr, spots, property })
        })
        .collect()
}

pub fn cars(all: &[Item]) -> Vec<Item> {
    all.iter().filter(|i| spot_of(i.slot).is_some() && i.hash != 0).copied().collect()
}

fn shown_spots(n: u32) -> std::ops::Range<u32> {
    if n == 1 { 0..1 } else { 1..n }
}

pub fn free_spot(all: &[Item]) -> Option<(Garage, u32)> {
    let mut gs = garages(all);
    gs.sort_by_key(|g| g.spots);
    gs.into_iter().find_map(|g| {
        let spot = shown_spots(g.spots).find(|&k| !all.iter().any(|i| i.parent == g.item && spot_of(i.slot) == Some(k)))?;
        Some((g, spot))
    })
}

fn wait_new(g: &Game, ped: u64, parent: u64, slot: u32, hash: u32, before: &[Item]) -> Option<ItemSelection> {
    for _ in 0..30 {
        if !crate::nap(std::time::Duration::from_millis(100)) {
            return None;
        }
        let Ok(all) = checked_items(g, ped) else { continue };
        let mut matches = all.into_iter().filter(|i| i.parent == parent && i.slot == slot);
        if let Some(i) = matches.next() {
            if matches.next().is_some() || i.hash != hash || before.iter().any(|b| b.ptr == i.ptr) {
                return None;
            }
            return ItemSelection::capture(i);
        }
    }
    None
}

// Capture the item's ID before waiting for parts. A readable slot may have
// been recycled by the time the game thread processes the final update.
fn write_car_copy(root: u64, id: [u64; 2], block: &[u8; 0x38]) -> bool {
    if !ptr_ok(root) || !crate::mem::is_writable(root + 0x50, block.len())
        || read::<[u64; 2]>(root + 0x20) != Some(id)
    {
        return false;
    }
    unsafe { std::ptr::copy_nonoverlapping(block.as_ptr(), (root + 0x50) as *mut u8, block.len()) };
    true
}

pub(crate) fn copy_car(g: &Game, ped: u64, selected: ItemSelection) -> Result<String, String> {
    let all = checked_items(g, ped)?;
    let car = selected.resolve(&all)?;
    let src = car.ptr;
    let Some((garage, spot)) = free_spot(&all) else { return Err("no free garage spot".into()) };
    let slot = joaat(&format!("slotid_vehicle_{spot}"));
    let mut block = read::<[u8; 0x38]>(src + 0x50).ok_or("source vehicle data unreadable")?;
    if !selected.live() { return Err("source vehicle changed".into()); }
    create_item(g, ped, garage.item, slot, car.hash)?;
    let copy = wait_new(g, ped, garage.item, slot, car.hash, &all).ok_or("the car item did not appear")?;
    let root = copy.item.ptr;
    if !crate::nap(std::time::Duration::from_millis(500)) { return Err("cancelled".into()); }
    let now = checked_items(g, ped)?;
    copy.resolve(&now)?;
    let mut made = 0;
    for part in all.iter().filter(|i| i.parent == src) {
        if now.iter().any(|i| i.parent == root && i.slot == part.slot) {
            continue;
        }
        if !copy.live() { return Err("car item changed".into()); }
        create_item(g, ped, root, part.slot, part.hash)?;
        made += 1;
    }
    let serial = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos()) | 1).to_le_bytes();
    block[0x0c..0x10].copy_from_slice(&serial);
    block[0x1c] = 0x30;
    block[0x20..0x24].copy_from_slice(&garage.property.to_le_bytes());
    match crate::gamethread::call_if_pending(move || copy.live() && write_car_copy(root, copy.guid, &block)) {
        Some(true) => {}
        Some(false) => return Err("car item changed or is no longer writable".into()),
        None => return Err("game thread timeout while updating the car".into()),
    }
    Ok(format!("copied with {made} parts to spot {spot} of garage {:08x}", garage.property))
}

struct Snapshot {
    hash: u32,
    parts: Vec<(u32, u32)>,
    block: Vec<u8>,
    mark: u8,
}

fn snapshot(all: &[Item], car: &Item) -> Option<Snapshot> {
    Some(Snapshot {
        hash: car.hash,
        parts: all.iter().filter(|i| i.parent == car.ptr).map(|i| (i.slot, i.hash)).collect(),
        block: crate::mem::read_bytes(car.ptr + 0x50, 0x38)?,
        mark: read::<u8>(car.ptr + 0x44)?,
    })
}

fn rebuild(g: &Game, ped: u64, s: &Snapshot, parent: u64, slot: u32, place: (u8, u32, u8)) -> Result<u64, String> {
    let before = items(g, ped);
    create_item(g, ped, parent, slot, s.hash)?;
    let replacement = wait_new(g, ped, parent, slot, s.hash, &before).ok_or("the car item did not appear")?;
    let root = replacement.item.ptr;
    if !crate::nap(std::time::Duration::from_millis(500)) { return Err("cancelled".into()); }
    let now = items(g, ped);
    replacement.resolve(&now)?;
    for &(pslot, phash) in &s.parts {
        if !now.iter().any(|i| i.parent == root && i.slot == pslot) {
            if !replacement.live() { return Err("car item changed".into()); }
            create_item(g, ped, root, pslot, phash)?;
        }
    }
    let mut block: [u8; 0x38] = s.block.as_slice().try_into().map_err(|_| "invalid vehicle data")?;
    block[0x1c] = place.0;
    block[0x20..0x24].copy_from_slice(&place.1.to_le_bytes());
    let mark = place.2;
    match crate::gamethread::call_if_pending(move || {
        if !replacement.live() || !crate::mem::is_writable(root + 0x44, 1)
            || !write_car_copy(root, replacement.guid, &block)
        {
            return false;
        }
        unsafe { *((root + 0x44) as *mut u8) = mark; }
        replacement.live() && read::<u8>(root + 0x44) == Some(mark) && read::<[u8; 0x38]>(root + 0x50) == Some(block)
    }) {
        Some(true) => Ok(root),
        Some(false) => Err("could not verify the rebuilt car".into()),
        None => Err("game thread timeout while updating the car".into()),
    }
}

pub fn swap_cars(g: &Game, ped: u64, a: u64, b: u64) -> Result<String, String> {
    let all = items(g, ped);
    let (Some(ca), Some(cb)) = (all.iter().find(|i| i.ptr == a).copied(), all.iter().find(|i| i.ptr == b).copied()) else { return Err("car not found".into()) };
    let (Some(sa), Some(sb)) = (snapshot(&all, &ca), snapshot(&all, &cb)) else { return Err("car unreadable".into()) };
    let place = |s: &Snapshot| (s.block[0x1c], u32::from_le_bytes(s.block[0x20..0x24].try_into().unwrap()), s.mark);
    let a = ItemSelection::capture(ca).ok_or("car unreadable")?;
    let b = ItemSelection::capture(cb).ok_or("car unreadable")?;
    remove_selected(g, ped, a)?;
    remove_selected(g, ped, b)?;
    rebuild(g, ped, &sa, cb.parent, cb.slot, place(&sb))?;
    rebuild(g, ped, &sb, ca.parent, ca.slot, place(&sa))?;
    Ok("swapped".into())
}

pub fn model_name(veh: u64) -> Option<String> {
    if !ptr_ok(veh) {
        return None;
    }
    let mi = read::<u64>(veh + 0x20).filter(|&p| ptr_ok(p))?;
    let h = read::<u32>(mi + 0x68)?;
    crate::vehicles::name_for_joaat(h)
}

const STOCK_PRESET: u32 = 0xa9a6_5866;

fn add_record(g: &Game, veh: u64) -> Option<u32> {
    if !crate::spawn::is_live_vehicle(g, veh) {
        return None;
    }
    let g2 = *g;
    let r = crate::scriptthread::call(move || {
        if !crate::spawn::is_live_vehicle(&g2, veh) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, veh);
        if h[0] == 0 {
            return None;
        }
        crate::scriptthread::native(0xB06B_500D_CD93_7238, &[h[0], h[1], 1])
    })??;
    Some(r[0] as u32).filter(|&k| k != 0)
}

pub fn make_mine(g: &Game, ped: u64, veh: u64) -> Result<String, String> {
    if !ptr_ok(ped) || !crate::spawn::is_live_vehicle(g, veh) {
        return Err("vehicle not found".into());
    }
    let name = model_name(veh).filter(|n| n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).ok_or("spawn name is not exposed by the scan")?;
    let hash = joaat(&format!("vehiclespec_{name}_base_spec_item"));
    let all = items(g, ped);
    let owner = cars(&all)
        .iter()
        .filter(|c| read::<u8>(c.ptr + 0x6d).is_some_and(|f| f & 0x08 != 0))
        .find_map(|c| read::<u32>(c.ptr + 0x58))
        .ok_or("no active car out: take your active car out once, so the mod knows who you are")?;
    let (garage, spot) = free_spot(&all).ok_or("no free garage spot")?;
    crate::spawn::clear_slot(g, veh, crate::spawn::TRACKER_SLOT);
    let key = add_record(g, veh).ok_or("the game made no record (50 in use?)")?;
    let mut block = vec![0u8; 0x38];
    block[0x18..0x1c].copy_from_slice(&key.to_le_bytes());
    block[0x08..0x0c].copy_from_slice(&owner.to_le_bytes());
    block[0x0c..0x10].copy_from_slice(&car_serial(g, veh).to_le_bytes());
    block[0x2c..0x30].copy_from_slice(&STOCK_PRESET.to_le_bytes());
    block[0x30] = 1;
    let s = Snapshot { hash, parts: Vec::new(), block, mark: 0 };
    rebuild(g, ped, &s, garage.item, joaat(&format!("slotid_vehicle_{spot}")), (0x30, garage.property, 0))?;
    Ok(format!("{name} is yours, as it looks: spot {spot} of garage {:08x} (record {key:08x})", garage.property))
}


pub fn copy_look(g: &Game, from: u64, to: u64) -> usize {
    if !crate::spawn::is_live_vehicle(g, from) || !crate::spawn::is_live_vehicle(g, to) {
        return 0;
    }
    let hashes = look_of(g, from);
    crate::log!("copy_look: {} items from {from:#x}", hashes.len());
    crate::spawn::install_items(g, to, &hashes)
}

pub(crate) fn look_of(g: &Game, veh: u64) -> Vec<u32> {
    if !crate::spawn::is_live_vehicle(g, veh) {
        return Vec::new();
    }
    let Some(id) = read::<u32>(veh + 0x9c) else { return Vec::new() };
    let g2 = *g;
    crate::gamethread::call(move || unsafe {
        if !crate::spawn::is_live_vehicle(&g2, veh) {
            return Vec::new();
        }
        let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g2.base + 0x04e6_8150);
        let comp = comp_of(id);
        if !ptr_ok(comp) {
            return Vec::new();
        }
        let (n, list) = (read::<u32>(comp + 0x304).unwrap_or(0), read::<u64>(comp + 0x308).unwrap_or(0));
        if !ptr_ok(list) {
            return Vec::new();
        }
        (0..u64::from(n.min(512))).filter_map(|i| read::<u64>(list + 8 * i).filter(|&d| ptr_ok(d)).and_then(|d| read::<u32>(d + 0x20))).collect()
    })
    .unwrap_or_default()
}

const OWNED_DECOR: u32 = 0x05c8_8851;

const SERIAL_DECOR: u32 = 0x45ee_bd7d;

fn marker_of(owner: u32) -> Option<u32> {
    match owner {
        0x072b_3ff4 => Some(0x0d37_d8c8),
        0xd058_819f => Some(0xd283_e361),
        _ => None,
    }
}

pub fn attach_marker(g: &Game, owner: u32, veh: u64) -> bool {
    let Some(m) = marker_of(owner) else { return false };
    if !crate::spawn::is_live_vehicle(g, veh) {
        return false;
    }
    let g2 = *g;
    crate::scriptthread::call(move || {
        if !crate::spawn::is_live_vehicle(&g2, veh) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, veh);
        if h[0] == 0 {
            return None;
        }
        let r = crate::scriptthread::native(0x65F4_5909_812A_5248, &[u64::from(m), h[0], h[1]]);
        for f in [9u64, 7, 8] {
            crate::scriptthread::native(0xC663_AE0D_5D96_8A80, &[u64::from(m), f]);
        }
        crate::scriptthread::native(0x4800_14E5_4CD3_3903, &[u64::from(m), 1]);
        r
    })
    .flatten()
    .is_some()
}

fn cars_with_serial(g: &Game, serial: u32, keep: u64) -> Vec<u64> {
    let Some(p) = crate::game::player_ped(g).ok().and_then(crate::game::world_position) else { return Vec::new() };
    let cars: Vec<u64> = crate::spawn::vehicles_near(g, [p[0], p[1]], 100_000.0).into_iter().filter(|&v| v != keep).collect();
    let g2 = *g;
    crate::scriptthread::call(move || {
        cars.into_iter()
            .filter(|&v| {
                if !crate::spawn::is_live_vehicle(&g2, v) {
                    return false;
                }
                let h = crate::scriptthread::handle_of(g2.base, v);
                h[0] != 0
                    && crate::scriptthread::native(0xCB9B_2320_262E_3240, &[h[0], h[1], u64::from(SERIAL_DECOR)]).is_some_and(|r| r[0] & 0xff != 0)
                    && crate::scriptthread::native(0x889D_0264_BB24_9D8D, &[h[0], h[1], u64::from(SERIAL_DECOR)]).is_some_and(|r| r[0] as u32 == serial)
            })
            .collect()
    })
    .unwrap_or_default()
}

pub fn my_car(g: &Game, ped: u64) -> Result<u64, String> {
    let all = items(g, ped);
    let owner = character(g).ok_or("no player character")?;
    let storage = all.iter().find(|i| i.hash == PERSONAL_STORAGE).copied().ok_or("no personal storage")?;
    let car = cars(&all).into_iter().find(|c| c.parent == storage.ptr && read::<u32>(c.ptr + 0x58) == Some(owner)).ok_or("you have no active car")?;
    let serial = read::<u32>(car.ptr + 0x5c).ok_or("car unreadable")?;
    cars_with_serial(g, serial, 0).into_iter().next().ok_or_else(|| "your car is too far away (not loaded): call it from a garage".into())
}

fn send_away(g: &Game, serial: u32, keep: u64) -> usize {
    let hit = cars_with_serial(g, serial, keep);
    let g2 = *g;
    let in_old = crate::scriptthread::call({
        let hit = hit.clone();
        move || {
            let Some(ped) = crate::scriptthread::native(0x6471_F11F_F69D_8A77, &[]) else { return false };
            hit.iter().any(|&v| {
                if !crate::spawn::is_live_vehicle(&g2, v) {
                    return false;
                }
                let h = crate::scriptthread::handle_of(g2.base, v);
                h[0] != 0 && crate::scriptthread::native(0xD864_4624_5C11_B5F8, &[ped[0], ped[1], h[0], h[1], 0]).is_some_and(|r| r[0] & 0xff != 0)
            })
        }
    })
    .unwrap_or(false);
    if in_old && let Ok(ped) = crate::game::player_ped(g) {
        crate::spawn::seat_driver(g, ped, keep);
        crate::nap(std::time::Duration::from_millis(300));
    }
    for &v in &hit {
        crate::spawn::delete_one(g, v);
    }
    hit.len()
}

pub fn legitimize(g: &Game, veh: u64, item: u64) -> bool {
    if !ptr_ok(item) || !crate::spawn::is_live_vehicle(g, veh) {
        return false;
    }
    let (Some(guid), Some(serial), Some(d60), Some(d64), Some(d78), Some(flags)) = (
        read::<[u8; 16]>(item + 0x20),
        read::<u32>(item + 0x5c),
        read::<u32>(item + 0x60),
        read::<u32>(item + 0x64),
        read::<u32>(item + 0x78),
        read::<u32>(item + 0x6c),
    ) else {
        return false;
    };
    let g2 = *g;
    let ok = crate::scriptthread::call(move || {
        if !crate::spawn::is_live_vehicle(&g2, veh) {
            return false;
        }
        let h = crate::scriptthread::handle_of(g2.base, veh);
        if h[0] == 0 {
            return false;
        }
        let n = |id: u64, args: &[u64]| crate::scriptthread::native(id, args);
        let (set_int, set_bool) = (0xAD59_F6F0_1770_B280u64, 0x64E3_C88D_01D9_1B9Fu64);
        n(set_int, &[h[0], h[1], u64::from(SERIAL_DECOR), u64::from(serial)]);
        for (d, v) in [(0x7DCD_F36Du32, d60), (0x46AC_052A, d64), (0x8966_D371, d78)] {
            if v != 0 {
                n(set_int, &[h[0], h[1], u64::from(d), u64::from(v)]);
            }
        }
        for (bit, d) in [(32u32, OWNED_DECOR), (0x2_0000, 0x0C56_C4CE), (0x4_0000, 0x50B8_B193), (0x8_0000, 0xF150_65F5)] {
            if flags & bit != 0 {
                n(set_bool, &[h[0], h[1], u64::from(d), 1]);
            }
        }
        n(set_bool, &[h[0], h[1], 0x2819_DF1C, 1]);
        n(set_bool, &[h[0], h[1], 0xEFBE_AB71, 0]);
        n(0x61DE_A2C9_752A_9062, &[h[0], h[1], 0]);
        n(0x12C6_863A_44A5_C057, &[h[0], h[1], 1]);
        let Some(ped) = n(0x6471_F11F_F69D_8A77, &[]) else { return false };
        let Some(inv) = n(0x5C09_919C_EC2D_CB5D, &[ped[0], ped[1]]).map(|r| r[0]) else { return false };
        let (lo, hi) = (u64::from_le_bytes(guid[..8].try_into().unwrap()), u64::from_le_bytes(guid[8..].try_into().unwrap()));
        let words: [u32; 4] = [(lo >> 32) as u32, lo as u32, (hi >> 32) as u32, hi as u32];
        n(0x9B10_D2F1_0DC7_C11E, &[inv, h[0], h[1], words.as_ptr() as u64]).is_some()
    })
    .unwrap_or(false);
    let linked = linked_item(g, veh);
    crate::log!("legitimize {veh:#x} item {item:#x}: ran {ok}, engine link {linked:x?} (want {guid:02x?})");
    ok && linked == Some(guid)
}

pub fn linked_item(g: &Game, veh: u64) -> Option<[u8; 16]> {
    if !crate::spawn::is_live_vehicle(g, veh) {
        return None;
    }
    let (base, id) = (g.base, read::<u32>(veh + 0x9c)?);
    let comp = crate::gamethread::call(move || unsafe {
        let f: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(base + 0x050d_a490);
        f(id)
    })?;
    if !ptr_ok(comp) {
        return None;
    }
    read::<[u8; 16]>(comp + 0x1038).filter(|g| g.iter().any(|&b| b != 0))
}

fn vehicle_of_handle(g: &Game, near: [f32; 3], h: [u64; 2]) -> Option<u64> {
    let cars = crate::spawn::vehicles_near(g, [near[0], near[1]], 30.0);
    let g2 = *g;
    crate::scriptthread::call(move || {
        cars.into_iter().find(|&v| crate::spawn::is_live_vehicle(&g2, v) && crate::scriptthread::handle_of(g2.base, v) == h)
    })
    .flatten()
}

fn car_serial(g: &Game, veh: u64) -> u32 {
    let g2 = *g;
    let fresh = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos()) | 1) as u64;
    crate::scriptthread::call(move || {
        if !crate::spawn::is_live_vehicle(&g2, veh) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, veh);
        if h[0] == 0 {
            return None;
        }
        let has = crate::scriptthread::native(0xCB9B_2320_262E_3240, &[h[0], h[1], u64::from(SERIAL_DECOR)]).is_some_and(|r| r[0] & 0xff != 0);
        if has {
            return crate::scriptthread::native(0x889D_0264_BB24_9D8D, &[h[0], h[1], u64::from(SERIAL_DECOR)]).map(|r| r[0] as u32);
        }
        crate::scriptthread::native(0xAD59_F6F0_1770_B280, &[h[0], h[1], u64::from(SERIAL_DECOR), fresh]);
        Some(fresh as u32)
    })
    .flatten()
    .unwrap_or(fresh as u32)
}

pub fn make_active(g: &Game, ped: u64, veh: u64) -> Result<String, String> {
    if !ptr_ok(ped) || !crate::spawn::is_live_vehicle(g, veh) {
        return Err("vehicle not found".into());
    }
    let name = model_name(veh).ok_or("unknown model")?;
    let hash = joaat(&format!("vehiclespec_{name}_base_spec_item"));
    let all = items(g, ped);
    let owner = character(g).ok_or("no player character")?;
    let storage = all.iter().find(|i| i.hash == PERSONAL_STORAGE).copied().ok_or("no personal storage")?;
    let old = cars(&all).into_iter().find(|c| c.parent == storage.ptr && read::<u32>(c.ptr + 0x58) == Some(owner));
    let serial = car_serial(g, veh);
    let mut parked = String::new();
    let (parent, slot, old_serial) = match old {
        Some(old) => {
            let mut s_old = snapshot(&all, &old).ok_or("active car unreadable")?;
            s_old.block[0x1d] &= !0x08;
            let old_serial = u32::from_le_bytes(s_old.block[0x0c..0x10].try_into().unwrap_or_default());
            if serial == old_serial {
                return Ok(format!("{name} is already your active car"));
            }
            let (garage, spot) = free_spot(&all).ok_or("no free garage spot for the old active car")?;
            remove_selected(g, ped, ItemSelection::capture(old).ok_or("active car unreadable")?)?;
            rebuild(g, ped, &s_old, garage.item, joaat(&format!("slotid_vehicle_{spot}")), (0x30, garage.property, 0))?;
            parked = format!("; the old one is parked at spot {spot} of garage {:08x}", garage.property);
            (old.parent, old.slot, Some(old_serial))
        }
        None => {
            let used = |k: u32| all.iter().any(|i| i.parent == storage.ptr && i.slot == joaat(&format!("slotid_vehicle_{k}")));
            let pref = if owner == 0xd058_819f { 2 } else { 1 };
            let k = std::iter::once(pref).chain(0..40).find(|&k| !used(k)).ok_or("personal storage is full")?;
            (storage.ptr, joaat(&format!("slotid_vehicle_{k}")), None)
        }
    };
    crate::spawn::clear_slot(g, veh, crate::spawn::TRACKER_SLOT);
    let key = add_record(g, veh).ok_or("the game made no record (50 in use?)")?;
    let mut block = vec![0u8; 0x38];
    block[0x08..0x0c].copy_from_slice(&owner.to_le_bytes());
    block[0x0c..0x10].copy_from_slice(&serial.to_le_bytes());
    block[0x18..0x1c].copy_from_slice(&key.to_le_bytes());
    block[0x1d] = 0x08;
    block[0x2c..0x30].copy_from_slice(&STOCK_PRESET.to_le_bytes());
    block[0x30] = 1;
    let item = rebuild(g, ped, &Snapshot { hash, parts: Vec::new(), block, mark: 1 }, parent, slot, (0x30, 0, 1))?;
    legitimize(g, veh, item);
    attach_marker(g, owner, veh);
    let gone = old_serial.map_or(0, |s| send_away(g, s, veh));
    Ok(format!("{name} is your active car (record {key:08x}, {gone} old car(s) sent away){parked}"))
}

const PERSONAL_STORAGE: u32 = 0x9d96_6c16;

fn character(g: &Game) -> Option<u32> {
    let _ = g;
    crate::scriptthread::call(|| {
        let p = crate::scriptthread::native(0x26A8_372B_B81C_7A4F, &[])?;
        crate::scriptthread::native(0x6BB6_83FC_651C_CE47, &[p[0]]).map(|r| r[0] as u32)
    })
    .flatten()
    .filter(|&c| c == 0x072b_3ff4 || c == 0xd058_819f)
}

fn car_command(g: &Game, id: u64, veh: u64, key: u32) -> Option<u64> {
    if !crate::spawn::is_live_vehicle(g, veh) {
        return None;
    }
    let g2 = *g;
    let r = crate::scriptthread::call(move || {
        if !crate::spawn::is_live_vehicle(&g2, veh) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, veh);
        if h[0] == 0 {
            return None;
        }
        crate::scriptthread::native(id, &[h[0], h[1], u64::from(key)])
    })??;
    Some(r[0])
}

pub fn link_record(g: &Game, veh: u64, key: u32) -> bool {
    car_command(g, 0x2EC7_87B5_B683_9B3A, veh, key).is_some_and(|r| r & 0xff != 0)
}

pub fn apply_record(g: &Game, veh: u64, key: u32) -> bool {
    car_command(g, 0xDE70_2723_84A8_16A7, veh, key).is_some_and(|r| r & 0xff != 0)
}

fn item_model_name(_item_hash: u32) -> Option<String> {
    None
}

fn model_hash64(g: &Game, name: &str) -> Option<u64> {
    crate::vehicles::hash_by_model(g, name)
}

pub fn bring_car(g: &Game, ped: u64, root: u64) -> Result<String, String> {
    let all = items(g, ped);
    let car = all.iter().find(|i| i.ptr == root).copied().ok_or("car not found")?;
    let key = read::<u32>(root + 0x68).filter(|&k| k != 0).ok_or("the car has no record yet")?;
    let (name, veh) = spawn_owned(g, ped, car.hash)?;
    let linked = link_record(g, veh, key);
    let looks = apply_record(g, veh, key);
    if let Some(car) = crate::spawn::VehicleId::capture(g, veh) {
        crate::car::allow_spawned_start(g, car);
    }
    crate::log!("garage: brought {name} {veh:#x}, record {key:08x}: linked {linked}, look {looks}");
    Ok(format!("{name} brought (record {key:08x}: linked {linked}, look {looks})"))
}

fn spawn_owned(g: &Game, ped: u64, item_hash: u32) -> Result<(String, u64), String> {
    let name = item_model_name(item_hash).ok_or("unknown model")?;
    let model = model_hash64(g, &name).and_then(|h| crate::spawn::model_by_hash(g, h)).ok_or("model not spawnable here")?;
    let p = crate::game::world_position(ped).filter(|p| p.iter().all(|x| x.is_finite())).ok_or("no player position")?;
    let f = {
        let h = read::<[f32; 2]>(ped + 0x50).filter(|h| h.iter().all(|x| x.is_finite())).unwrap_or([0.0, 1.0]);
        let l = (h[0] * h[0] + h[1] * h[1]).sqrt().max(1e-3);
        [h[0] / l, h[1] / l]
    };
    let bottom = crate::spawn::model_info(g, model).and_then(|mi| read::<f32>(mi + 0x38)).unwrap_or(-0.5);
    let at = [p[0] + f[0] * 5.0, p[1] + f[1] * 5.0, p[2] - 1.0 - bottom + 0.05];
    let dir = [-f[1], f[0]];
    let veh = crate::spawn::spawn_vehicle_real(g, model, at, dir, Default::default()).ok_or("the car could not be made")?;
    if !crate::nap(std::time::Duration::from_millis(1500)) {
        return Err("cancelled".into());
    }
    let car = crate::spawn::vehicle_to_world(g, veh, at, dir).ok_or("the car could not enter the world")?;
    crate::car::allow_spawned_start(g, car);
    Ok((name, car.ptr))
}

// Delivery only. The game has no verified atomic swap here. Removing either
// owned item to change the active slot risks losing it on a later failure.
fn delivery_record(all: &[Item], selected: ItemSelection) -> Result<u32, String> {
    let car = selected.resolve(all)?;
    if !garages(all).iter().any(|garage| garage.item == car.parent) {
        return Err("select a car stored in a garage".into());
    }
    let key = read::<u32>(car.ptr + 0x68).filter(|&k| k != 0).ok_or("the car has no record yet")?;
    if !selected.live() { return Err("garage changed, select the car again".into()); }
    Ok(key)
}

pub(crate) fn call_car(g: &Game, ped: u64, selected: ItemSelection) -> Result<String, String> {
    character(g).ok_or("no player character")?;
    let key = delivery_record(&items(g, ped), selected)?;
    let p = crate::game::world_position(ped).filter(|p| p.iter().all(|x| x.is_finite())).ok_or("no player position")?;
    let f = {
        let h = read::<[f32; 2]>(ped + 0x50).filter(|h| h.iter().all(|x| x.is_finite())).unwrap_or([0.0, 1.0]);
        let l = (h[0] * h[0] + h[1] * h[1]).sqrt().max(1e-3);
        [h[0] / l, h[1] / l]
    };
    let at = [p[0] + f[0] * 5.0, p[1] + f[1] * 5.0, p[2]];
    let heading = (-f[0]).atan2(f[1]).to_degrees();
    if crate::game::player_ped(g).ok() != Some(ped) || !selected.live() {
        return Err("garage changed, select the car again".into());
    }
    let h = crate::scriptspawn::vehicle_from_record(g, key, at, heading).ok_or("delivery unconfirmed, check nearby before retrying")?;
    let veh = vehicle_of_handle(g, at, h).ok_or("delivery unconfirmed, check nearby before retrying")?;
    if let Some(car) = crate::spawn::VehicleId::capture(g, veh) {
        crate::car::allow_spawned_start(g, car);
    }
    Ok(crate::lang::tr("Temporary vehicle delivered. Your active car is unchanged.").into())
}

// Capture every part before the first removal. Reject cycles and duplicate
// entries rather than walking a changing inventory recursively.
fn removal_plan(all: &[Item], selected: ItemSelection) -> Result<Vec<ItemSelection>, String> {
    let car = selected.resolve(all)?;
    let mut children = std::collections::HashMap::<u64, Vec<Item>>::new();
    for &item in all {
        children.entry(item.parent).or_default().push(item);
    }
    let mut seen = std::collections::HashSet::new();
    let mut order = Vec::new();
    let mut todo = vec![car];
    while let Some(item) = todo.pop() {
        if !seen.insert(item.ptr) { return Err("inconsistent garage inventory".into()); }
        let entry = ItemSelection::capture(item).ok_or("vehicle item unreadable")?;
        if item.ptr == car.ptr && entry != selected { return Err("garage changed".into()); }
        if item.ptr != car.ptr && spot_of(item.slot).is_some() {
            return Err("unexpected nested vehicle".into());
        }
        order.push(entry);
        if let Some(parts) = children.remove(&item.ptr) { todo.extend(parts); }
    }
    order.reverse();
    Ok(order)
}

pub(crate) fn remove_selected(g: &Game, ped: u64, selected: ItemSelection) -> Result<usize, String> {
    let order = removal_plan(&checked_items(g, ped)?, selected)?;
    for (done, &entry) in order.iter().enumerate() {
        if let Err(why) = remove_checked(g, ped, entry, Some(selected)) {
            return Err(format!("{why} ({done}/{} removals submitted)", order.len()));
        }
    }
    Ok(order.len())
}

#[cfg(test)]
mod tests {
    #[test]
    fn incomplete_scans_cannot_authorize_garage_changes() {
        let definition = [0u64, 0x1234];
        let mut item = [0u64; 9];
        item[7] = definition.as_ptr() as u64;
        let mut group = [0u64; 50];
        group[..2].fill(u64::MAX);
        group[0] &= !0xff;
        group[4] = item.as_ptr() as u64;
        let mut table = [0u64; 14];
        table[12] = 1;
        table[13] = group.as_ptr() as u64;
        let inv = [0u64, 0, table.as_ptr() as u64];
        let scan = |strict| super::read_items(inv.as_ptr() as u64, strict);
        assert_eq!(scan(true).unwrap().len(), 1);
        // A second occupied bucket with no readable pointer must abort.
        group[0] &= !0xff00;
        assert_eq!(scan(false).unwrap().len(), 1);
        assert!(scan(true).is_none());
        group[7] = group[4];
        assert_eq!(scan(false).unwrap().len(), 2);
        assert!(scan(true).is_none());
        group[0] |= 0xff00;
        assert_eq!(scan(true).unwrap().len(), 1);
        table[12] = 4097;
        assert!(scan(true).is_none());
        std::hint::black_box((&group, &table, &item, &definition));
    }

    #[test]
    fn garage_delivery_only_reads_a_stable_stored_record() {
        use super::{ItemSelection, Item, delivery_record, joaat};
        let definition = [0u64, 0x1234];
        let mut data = [0u64; 17];
        data[4] = 77;
        data[6] = 3;
        data[7] = definition.as_ptr() as u64;
        data[8] = u64::from(joaat("slotid_vehicle_0"));
        data[13] = 0x5678;
        let car = Item { ptr: data.as_ptr() as u64, hash: 0x1234, parent: 3, slot: data[8] as u32 };
        let mut all = vec![
            Item { ptr: 1, hash: 42, parent: 0, slot: 0 },
            Item { ptr: 2, hash: 43, parent: 1, slot: 0 },
            Item { ptr: 3, hash: joaat("garage_01"), parent: 2, slot: 0 },
            car,
        ];
        let selected = ItemSelection::capture(car).unwrap();
        let before = data;
        assert!(super::free_spot(&all).is_none());
        assert_eq!(delivery_record(&all, selected), Ok(0x5678));
        assert_eq!(data, before);
        assert!(delivery_record(&[], selected).is_err());
        all[2].hash = super::PERSONAL_STORAGE;
        assert!(delivery_record(&all, selected).is_err());
        all[2].hash = joaat("garage_01");
        data[13] = 0;
        assert!(delivery_record(&all, selected).is_err());
        data[13] = 0x5678;
        data[4] = 78;
        assert!(delivery_record(&all, selected).is_err());
        assert!(super::removal_plan(&all, selected).is_err());
        assert_eq!(data[4], 78);
    }

    #[test]
    fn removal_validates_the_whole_tree_and_rejects_reuse() {
        use super::{ItemSelection, Item, joaat, removal_plan};
        let definition = [0u64, 0x1234];
        let mut data = [[0u64; 9]; 3];
        let mut all = Vec::new();
        let mut parent = 42;
        for (i, row) in data.iter_mut().enumerate() {
            let slot = if i == 0 { joaat("slotid_vehicle_1") } else { i as u32 };
            row[4] = i as u64 + 1;
            row[6] = parent;
            row[7] = definition.as_ptr() as u64;
            row[8] = u64::from(slot);
            let ptr = row.as_ptr() as u64;
            all.push(Item { ptr, hash: 0x1234, parent, slot });
            parent = ptr;
        }
        let selected = ItemSelection::capture(all[0]).unwrap();
        let order = removal_plan(&all, selected).unwrap();
        assert_eq!(order.iter().map(|e| e.item).collect::<Vec<_>>(), [all[2], all[1], all[0]]);
        all.push(all[1]);
        assert!(removal_plan(&all, selected).is_err());
        all.pop();
        data[2][3] = 2;
        assert!(!order[0].live());
        data[2][3] = 0;
        assert!(order[0].live());
        data[2][4] = 0;
        assert!(!order[0].live());
        assert!(removal_plan(&all, selected).is_err());
        assert_eq!(data[2][4], 0);
    }

    #[test]
    fn copied_vehicle_data_cannot_land_on_a_reused_item() {
        let mut item = [0u64; 17];
        item[4] = 123;
        item[5] = 456;
        let root = item.as_mut_ptr() as u64;
        let block = [0xa5; 0x38];
        assert!(!super::write_car_copy(root, [123, 457], &block));
        assert_eq!(&item[10..], &[0; 7]);
        assert!(super::write_car_copy(root, [123, 456], &block));
        assert_eq!(&item[10..], &[0xa5a5_a5a5_a5a5_a5a5; 7]);
    }

    #[test]
    fn joaat_matches_the_game() {
        assert_eq!(super::joaat("slotid_vehicle_0"), 0x2255_fa35);
        assert_eq!(super::joaat("vehiclespec_vivanite_base_spec_item"), 0x42a3_9b7a);
        assert_eq!(super::spot_of(0x1142_580e), Some(1));
    }

    #[test]
    fn free_spot_skips_taken_and_prefers_small_garages() {
        use super::{Item, free_spot, joaat};
        let it = |ptr, hash, parent, slot| Item { ptr, hash, parent, slot };
        let s0 = joaat("slotid_vehicle_0");
        let all = [
            it(1, 0x3ce7_6600, 0, 0), it(2, 0xeaaf_1456, 1, 0), it(3, joaat("garage_01"), 2, 0), it(4, 0x3a96_d083, 3, s0),
            it(5, 0x6b73_f22b, 0, 0), it(6, 0x1111, 5, 0), it(7, joaat("garage_02"), 6, 0),
            it(8, 0x2222, 0, 0), it(9, 0x3333, 8, 0), it(10, joaat("garage_01"), 9, 0),
        ];
        let (g, spot) = free_spot(&all).unwrap();
        assert_eq!((g.item, g.spots, g.property, spot), (10, 1, 0x2222, 0));
        let mut more = all.to_vec();
        more.push(it(11, 0x3a96_d083, 10, s0));
        let (g, spot) = free_spot(&more).unwrap();
        assert_eq!((g.item, spot), (7, 1));
    }
}
