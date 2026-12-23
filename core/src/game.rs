use crate::locate::Game;
use crate::log;
use crate::mem::{ptr_ok, read};

const ENTITY_TYPE_PED: u8 = 3;
const HANDLE_IDX: u32 = 0x0001_ffff;
const ENTITY_POS: u64 = 0x70;

const ENTITY_CELL: u64 = 0x7c;
const CELL_UNIT: f32 = 32.0;

pub fn position(entity: u64) -> Option<[f32; 3]> {
    read(entity + ENTITY_POS)
}

pub fn world_position(entity: u64) -> Option<[f32; 3]> {
    let [x, y, z] = position(entity)?;
    let [cx, cy]: [i16; 2] = read(entity + ENTITY_CELL)?;
    Some([x + f32::from(cx) * CELL_UNIT, y + f32::from(cy) * CELL_UNIT, z])
}

pub fn player_ped(g: &Game) -> Result<u64, String> {
    let o = &g.build.offsets;
    let player: u64 = read(g.base + o.local_player).ok_or("local player global unreadable")?;
    if !ptr_ok(player) {
        return Err(format!("local player pointer {player:#x} not a pointer"));
    }
    let handle: u32 = read(player + 0x9c).ok_or("handle at player+0x9c unreadable")?;
    let idx = handle & HANDLE_IDX;
    if idx == HANDLE_IDX {
        return Err(format!("player {player:#x}: no ped handle ({handle:#x})"));
    }
    let mut why = Vec::new();
    for (name, rva) in [("entity_pools[3]", o.entity_pools + 3 * 8), ("ped_pool", o.ped_pool)] {
        let Some(pool) = read::<u64>(g.base + rva).filter(|&p| ptr_ok(p)) else {
            why.push(format!("{name}: no pool"));
            continue;
        };
        let storage: u64 = read(pool).unwrap_or(0);
        let elem = u64::from(read::<u32>(pool + 0x08).unwrap_or(0));
        let cap: u32 = read(pool + 0x0c).unwrap_or(0);
        let flags: u64 = read(pool + 0x28).unwrap_or(0);
        let occ: u32 = read(pool + 0x30).unwrap_or(0);
        if !ptr_ok(storage) || !ptr_ok(flags) || occ == 0 || !(1..=0x4_0000).contains(&elem) || (cap != 0 && idx >= cap) {
            why.push(format!("{name} {pool:#x}: bad header/slot (storage {storage:#x} elem {elem:#x} cap {cap} idx {idx} occ {occ:#x})"));
            continue;
        }
        let flag: u32 = read(flags + u64::from(idx) * 4).unwrap_or(0);
        let ped = storage + u64::from(idx) * elem;
        if !ptr_ok(ped) {
            why.push(format!("{name}: bad ped ptr {ped:#x}"));
            continue;
        }
        let ty = read::<u8>(ped + 0x30).unwrap_or(0xff);
        if flag & occ == occ && ty == ENTITY_TYPE_PED {
            static NOTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            if flag & 0x07fe_0000 != handle & 0xfffe_0000 && NOTED.swap(handle, std::sync::atomic::Ordering::Relaxed) != handle {
                log!("F5: note: generation mismatch, flag {flag:#x} handle {handle:#x} (used anyway)");
            }
            return Ok(ped);
        }
        why.push(format!("{name}: slot {idx} flag {flag:#x} type {ty} handle {handle:#x}"));
    }
    Err(why.join("; "))
}

pub fn ped_from_handle(g: &Game, handle: u32) -> Option<u64> {
    if handle == 0 {
        return None;
    }
    let idx = handle & HANDLE_IDX;
    if idx == HANDLE_IDX {
        return None;
    }
    let o = &g.build.offsets;
    for rva in [o.entity_pools + 3 * 8, o.ped_pool] {
        let Some(pool) = read::<u64>(g.base + rva).filter(|&p| ptr_ok(p)) else {
            continue;
        };
        let storage: u64 = read(pool).unwrap_or(0);
        let elem = u64::from(read::<u32>(pool + 0x08).unwrap_or(0));
        let cap: u32 = read(pool + 0x0c).unwrap_or(0);
        let flags: u64 = read(pool + 0x28).unwrap_or(0);
        let occ: u32 = read(pool + 0x30).unwrap_or(0);
        if !ptr_ok(storage) || !ptr_ok(flags) || occ == 0 || !(1..=0x4_0000).contains(&elem) || (cap != 0 && idx >= cap) {
            continue;
        }
        let flag: u32 = read(flags + u64::from(idx) * 4).unwrap_or(0);
        let ped = storage + u64::from(idx) * elem;
        if !ptr_ok(ped) {
            continue;
        }
        let ty = read::<u8>(ped + 0x30).unwrap_or(0xff);
        if flag & occ == occ && ty == ENTITY_TYPE_PED {
            return Some(ped);
        }
    }
    None
}
