#![allow(unsafe_op_in_unsafe_fn)]
//! In-memory WKTT station slot silencing for Custom Radio.
//!
//! When Custom Radio is enabled, we replace the WKTT (`0x8aa15692`, index `20`)
//! entry in the game's radio manager table with a 0-track silent station cloned
//! from an empty template. That lets the player tune WKTT on the native radio
//! wheel while the game engine outputs silence.
//!
//! All offsets are verified by byte patterns before touching memory, and the
//! original station pointer is restored cleanly on disable or DLL unload.

use crate::log;
use crate::mem::{ptr_ok, read};
use crate::scriptthread::game_base;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;

pub const CUSTOM_STATION_KEY: u32 = 0x8aa1_5692; // WKTT
pub const CUSTOM_STATION_INDEX: usize = 20;

const TEMPLATE_KEY: u32 = 0xc774_fde1;
const TEMPLATE_CATEGORY: u32 = 0x10;
const TEMPLATE_SIZE: usize = 80;
const STOCK_COUNT: u32 = 141;
const STOCK_UNLOCKED: u32 = 22;
const CATEGORY_MASK: u32 = 0x3c;

const MANAGER_GLOBAL: u64 = 0xab5c_df8;
const NATIVE_LOCK: u64 = 0xaad4_4e0;
const ENTER_LOCK_CODE: u64 = 0x4b40;
const LEAVE_LOCK_CODE: u64 = 0x4d9d_ab0;
const STATION_ALLOCATOR: u64 = 0x4f97_130;
const STATION_CONSTRUCTOR: u64 = 0x1984_410;
const STATION_INITIALIZER: u64 = 0x242e_cb0;

const TABLE_OFFSET: u64 = 0x40;
const TABLE_COUNT_OFFSET: u64 = 0x840;
const UNLOCKED_OFFSET: u64 = 0x964;
const STATION_METADATA_OFFSET: u64 = 0x360;
const METADATA_FLAGS_OFFSET: u64 = 1;
const METADATA_KEY_OFFSET: u64 = 8;
const METADATA_ORDER_OFFSET: u64 = 12;
const METADATA_TRACK_COUNT_OFFSET: u64 = 0x3c;
const STATION_SIZE: usize = 0x660;

static INSTALLED: AtomicBool = AtomicBool::new(false);
static ORIGINAL_STATION: AtomicU64 = AtomicU64::new(0);
static REPLACEMENT_STATION: AtomicU64 = AtomicU64::new(0);

fn matches(addr: u64, expected: &[u8]) -> bool {
    // Instruction signatures can start at any byte, unlike aligned object pointers.
    // Keep the entire read within the same user address range as ptr_ok.
    if expected.is_empty() || addr < 0x1_0000
        || addr.checked_add(expected.len() as u64).is_none_or(|end| end > (1u64 << 47))
    {
        return false;
    }
    crate::mem::read_bytes(addr, expected.len()).as_deref() == Some(expected)
}

#[test]
fn radio_signatures_match_at_byte_boundaries_only_when_exact() {
    #[repr(align(4))]
    struct Code([u8; 8]);
    let code = Code([1, 2, 3, 4, 5, 6, 7, 8]);
    let base = code.0.as_ptr() as u64;
    for offset in 0..4 {
        let addr = base + offset as u64;
        let mut bytes = code.0[offset..offset + 4].to_vec();
        assert!(matches(addr, &bytes));
        bytes[3] ^= 1;
        assert!(!matches(addr, &bytes));
    }
    assert!(!matches(base, &[]));
    assert!(!matches(0, &[1]));
    assert!(!matches((1u64 << 47) - 1, &[1, 2]));
    assert!(!matches(u64::MAX, &[1]));
}

fn signatures_ok(base: u64) -> bool {
    const ALLOC: &[u8] = &[0xba, 0x10, 0, 0, 0, 0xe9, 0x36, 0x50, 0xe0, 0xff];
    const CTOR: &[u8] = &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x38];
    const INIT: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];
    const ENTER: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28];
    const LEAVE: &[u8] = &[0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a];
    matches(base + STATION_ALLOCATOR, ALLOC)
        && matches(base + STATION_CONSTRUCTOR, CTOR)
        && matches(base + STATION_INITIALIZER, INIT)
        && matches(base + ENTER_LOCK_CODE, ENTER)
        && matches(base + LEAVE_LOCK_CODE, LEAVE)
}

/// Installs the silent WKTT replacement station if not already installed.
pub fn ensure_installed() -> bool {
    if INSTALLED.load(Ordering::Relaxed) {
        return true;
    }
    let base = game_base();
    if base == 0 || !signatures_ok(base) {
        return false;
    }
    let Some(manager) = read::<u64>(base + MANAGER_GLOBAL).filter(|&m| m != 0 && ptr_ok(m)) else {
        return false;
    };

    unsafe {
        let enter: extern "C" fn(*mut std::ffi::c_void) = std::mem::transmute((base + ENTER_LOCK_CODE) as usize);
        let leave: extern "C" fn(*mut std::ffi::c_void) = std::mem::transmute((base + LEAVE_LOCK_CODE) as usize);
        let lock_obj = (base + NATIVE_LOCK) as *mut std::ffi::c_void;
        enter(lock_obj);
        let ok = install_locked(base, manager);
        leave(lock_obj);
        ok
    }
}

unsafe fn install_locked(base: u64, manager: u64) -> bool {
    let Some(total) = read::<u32>(manager + TABLE_COUNT_OFFSET) else { return false };
    let Some(unlocked) = read::<u32>(manager + UNLOCKED_OFFSET) else { return false };
    if total != STOCK_COUNT || unlocked != STOCK_UNLOCKED {
        return false;
    }

    let mut template_desc = [0u8; TEMPLATE_SIZE];
    let mut found_template = false;
    let mut order = 0u32;
    let mut orig_wktt = 0u64;

    for i in 0..(total as usize) {
        let Some(st) = read::<u64>(manager + TABLE_OFFSET + (i as u64) * 8) else { return false };
        if st == 0 || !ptr_ok(st) {
            return false;
        }
        let Some(meta) = read::<u64>(st + STATION_METADATA_OFFSET) else { return false };
        if meta == 0 || !ptr_ok(meta) || read::<u8>(meta) != Some(0x10) {
            return false;
        }
        let Some(flags) = read::<u32>(meta + METADATA_FLAGS_OFFSET) else { return false };
        let Some(key) = read::<u32>(meta + METADATA_KEY_OFFSET) else { return false };
        let Some(ord) = read::<u32>(meta + METADATA_ORDER_OFFSET) else { return false };

        if i == CUSTOM_STATION_INDEX {
            if key != CUSTOM_STATION_KEY {
                return false;
            }
            order = ord;
            orig_wktt = st;
        }
        if key == TEMPLATE_KEY && (flags & CATEGORY_MASK) == TEMPLATE_CATEGORY {
            if read::<u32>(meta + METADATA_TRACK_COUNT_OFFSET) == Some(0) {
                for (b_idx, slot) in template_desc.iter_mut().enumerate() {
                    *slot = read::<u8>(meta + b_idx as u64).unwrap_or(0);
                }
                found_template = true;
            }
        }
    }

    if !found_template || orig_wktt == 0 {
        return false;
    }

    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
    let meta_mem = VirtualAlloc(std::ptr::null(), TEMPLATE_SIZE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as *mut u8;
    if meta_mem.is_null() {
        return false;
    }
    std::ptr::copy_nonoverlapping(template_desc.as_ptr(), meta_mem, TEMPLATE_SIZE);

    let mut flags = u32::from_le_bytes(template_desc[1..5].try_into().unwrap());
    flags &= !CATEGORY_MASK;
    std::ptr::copy_nonoverlapping(flags.to_le_bytes().as_ptr(), meta_mem.add(METADATA_FLAGS_OFFSET as usize), 4);
    std::ptr::copy_nonoverlapping(
        CUSTOM_STATION_KEY.to_le_bytes().as_ptr(),
        meta_mem.add(METADATA_KEY_OFFSET as usize),
        4,
    );
    std::ptr::copy_nonoverlapping(order.to_le_bytes().as_ptr(), meta_mem.add(METADATA_ORDER_OFFSET as usize), 4);

    let alloc: extern "C" fn(usize) -> *mut std::ffi::c_void =
        std::mem::transmute((base + STATION_ALLOCATOR) as usize);
    let ctor: extern "C" fn(*mut std::ffi::c_void, *const std::ffi::c_void) -> *mut std::ffi::c_void =
        std::mem::transmute((base + STATION_CONSTRUCTOR) as usize);
    let init: extern "C" fn(*mut std::ffi::c_void) =
        std::mem::transmute((base + STATION_INITIALIZER) as usize);

    let station = alloc(STATION_SIZE);
    if station.is_null() {
        return false;
    }
    ctor(station, meta_mem as *const std::ffi::c_void);
    init(station);

    let table = (manager + TABLE_OFFSET) as *mut u64;
    ORIGINAL_STATION.store(orig_wktt, Ordering::Relaxed);
    REPLACEMENT_STATION.store(station as u64, Ordering::Relaxed);
    *table.add(CUSTOM_STATION_INDEX) = station as u64;
    INSTALLED.store(true, Ordering::Relaxed);
    log!("custom_radio: silenced WKTT slot ({:#x}) in memory", CUSTOM_STATION_KEY);
    true
}

/// Restores the original WKTT station pointer if we replaced it.
pub fn restore() {
    if !INSTALLED.swap(false, Ordering::Relaxed) {
        return;
    }
    let orig = ORIGINAL_STATION.load(Ordering::Relaxed);
    let base = game_base();
    if orig == 0 || base == 0 {
        return;
    }
    let Some(manager) = read::<u64>(base + MANAGER_GLOBAL).filter(|&m| m != 0 && ptr_ok(m)) else {
        return;
    };
    unsafe {
        let enter: extern "C" fn(*mut std::ffi::c_void) = std::mem::transmute((base + ENTER_LOCK_CODE) as usize);
        let leave: extern "C" fn(*mut std::ffi::c_void) = std::mem::transmute((base + LEAVE_LOCK_CODE) as usize);
        let lock_obj = (base + NATIVE_LOCK) as *mut std::ffi::c_void;
        enter(lock_obj);
        let table = (manager + TABLE_OFFSET) as *mut u64;
        *table.add(CUSTOM_STATION_INDEX) = orig;
        leave(lock_obj);
    }
    log!("custom_radio: restored original WKTT slot");
}

const APP_MANAGER_RVA: u64 = 0x999a_bd8;
const APP_STATE_GETTER_RVA: u64 = 0x4df8_430;
const MAP_APP_KEY: u32 = 0x8646_b488;
const PAUSE_APP_KEY: u32 = 0x01c4_6ad2;

fn app_is_open(base: u64, table: u64, count: u16, key: u32) -> bool {
    let mut lo = 0usize;
    let mut hi = count as usize;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let Some(k) = read::<u32>(table + (mid as u64) * 16) else { return false };
        if k < key {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo >= count as usize {
        return false;
    }
    let addr = table + (lo as u64) * 16;
    if read::<u32>(addr) != Some(key) {
        return false;
    }
    let Some(app) = read::<u64>(addr + 8).filter(|&a| a != 0 && ptr_ok(a)) else {
        return false;
    };
    let Some(vtbl) = read::<u64>(app).filter(|&v| v != 0 && ptr_ok(v)) else {
        return false;
    };
    if read::<u64>(vtbl + 0x28) != Some(base + APP_STATE_GETTER_RVA) {
        return false;
    }
    read::<u8>(app + 0x3a).is_some_and(|s| s >= 2)
}

/// Returns `true` if the game's pause/main menu or map screen is currently open.
pub fn is_game_paused() -> bool {
    if !pause_check_supported() {
        return false;
    }
    let base = game_base();
    let Some(mgr) = read::<u64>(base + APP_MANAGER_RVA).filter(|&m| m != 0 && ptr_ok(m)) else {
        return false;
    };
    let Some(table) = read::<u64>(mgr + 0x20).filter(|&t| t != 0 && ptr_ok(t)) else {
        return false;
    };
    let Some(count) = read::<u16>(mgr + 0x28).filter(|&c| (1..=1024).contains(&c)) else {
        return false;
    };
    app_is_open(base, table, count, MAP_APP_KEY) || app_is_open(base, table, count, PAUSE_APP_KEY)
}

pub fn pause_check_supported() -> bool {
    static PAUSE_SIG_OK: OnceLock<bool> = OnceLock::new();
    let base = game_base();
    if base == 0 {
        return false;
    }
    *PAUSE_SIG_OK.get_or_init(|| matches(base + APP_STATE_GETTER_RVA, &[0x48, 0x8d, 0x41, 0x18, 0xc3]))
}

// ---------------------------------------------------------------------------
// World / static / boombox radio emitter table
// ---------------------------------------------------------------------------

const WORLD_EMITTER_UPDATE_RVA: u64 = 0x00ad_7be0;
const WORLD_EMITTER_SIG2_RVA: u64 = 0x00ad_7bfb;
const WORLD_EMITTER_SIG3_RVA: u64 = 0x00ad_7c21;
const WORLD_EMITTER_POS_FN_RVA: u64 = 0x04ea_6040;
const WORLD_EMITTER_COUNT_RVA: u64 = 0x075a_0ac4;
const WORLD_EMITTER_ARRAY_RVA: u64 = 0x075a_0ac8;
const WORLD_EMITTER_LOCK_RVA: u64 = 0x075a_0ad0;
const WORLD_EMITTER_ENTRY_STRIDE: u64 = 0x20;

const EMITTER_STATION_OFFSET: u64 = 0x1c0;
const EMITTER_STATE_OFFSET: u64 = 0x38c;
const EMITTER_ON_OFFSET: u64 = 0x3d7;
const EMITTER_POS_OFFSET: u64 = 0x3f0;
const EMITTER_PARENT_OFFSET: u64 = 0x410;
const EMITTER_IS_FRONTEND_VT_OFFSET: u64 = 0x118;

#[derive(Clone, Copy, Debug)]
pub struct WorldEmitter {
    pub pos: [f32; 3],
    pub max_distance: f32,
    pub is_frontend: bool,
    pub is_static: bool,
}

pub fn replacement_station() -> u64 {
    REPLACEMENT_STATION.load(Ordering::Relaxed)
}

/// Returns `true` if `station_ptr` points to our replacement WKTT station or a
/// station object whose metadata key is `CUSTOM_STATION_KEY`.
pub fn station_is_custom(station_ptr: u64) -> bool {
    if station_ptr == 0 {
        return false;
    }
    let repl = replacement_station();
    if repl != 0 && station_ptr == repl {
        return true;
    }
    if !ptr_ok(station_ptr) {
        return false;
    }
    let Some(meta) = read::<u64>(station_ptr + STATION_METADATA_OFFSET).filter(|&m| m != 0 && ptr_ok(m)) else {
        return false;
    };
    read::<u32>(meta + METADATA_KEY_OFFSET) == Some(CUSTOM_STATION_KEY)
}

/// Returns `true` if `emitter` is an active (`on == 1` or `state in 1..=4`) radio emitter tuned to WKTT.
pub fn emitter_is_active_wktt(emitter: u64) -> bool {
    if emitter == 0 || !ptr_ok(emitter) {
        return false;
    }
    let on = read::<u8>(emitter + EMITTER_ON_OFFSET).unwrap_or(0);
    let state = read::<u32>(emitter + EMITTER_STATE_OFFSET).unwrap_or(0);
    let st = read::<u64>(emitter + EMITTER_STATION_OFFSET).unwrap_or(0);
    let custom = station_is_custom(st);
    custom && (on == 1 || (1..=4).contains(&state))
}

pub fn world_emitters_supported(base: u64) -> bool {
    static WORLD_SIG_OK: OnceLock<bool> = OnceLock::new();
    if base == 0 {
        return false;
    }
    *WORLD_SIG_OK.get_or_init(|| {
        const SIG_UPDATE: &[u8] = &[
            0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48,
        ];
        const SIG_2: &[u8] = &[0x8b, 0x35, 0xc3, 0x8e, 0xac, 0x06, 0x48, 0x85, 0xf6, 0x75, 0x1b, 0x48];
        const SIG_3: &[u8] = &[0x48, 0x8b, 0x3d, 0xa0, 0x8e, 0xac, 0x06, 0x48, 0xc1, 0xe6, 0x05, 0x31];
        const SIG_POS: &[u8] = &[
            0x56, 0x48, 0x83, 0xec, 0x30, 0xc5, 0xf8, 0x28, 0x81, 0xf0, 0x03, 0x00, 0x00, 0x48, 0x89, 0xd6,
        ];
        signatures_ok(base)
            && matches(base + WORLD_EMITTER_UPDATE_RVA, SIG_UPDATE)
            && matches(base + WORLD_EMITTER_SIG2_RVA, SIG_2)
            && matches(base + WORLD_EMITTER_SIG3_RVA, SIG_3)
            && matches(base + WORLD_EMITTER_POS_FN_RVA, SIG_POS)
    })
}

struct EmitterLockGuard {
    leave: extern "C" fn(*mut std::ffi::c_void),
    lock_obj: *mut std::ffi::c_void,
}

impl Drop for EmitterLockGuard {
    fn drop(&mut self) {
        (self.leave)(self.lock_obj);
    }
}

/// Scans the game's active world/static/boombox radio emitter table and returns
/// all active emitters currently tuned to WKTT.
pub fn active_wktt_world_emitters() -> Vec<WorldEmitter> {
    let base = game_base();
    if base == 0 || !world_emitters_supported(base) {
        return Vec::new();
    }

    let mut out = Vec::new();
    collect_primary_wktt_emitters(base, &mut out);
    collect_static_cluster_wktt_emitters(base, &mut out);
    collect_object_pool_wktt_emitters(base, &mut out);
    out
}

// An empty primary table says nothing about the independent cluster and object pools.
// Release the primary lock before entering either of those collectors.
fn collect_primary_wktt_emitters(base: u64, out: &mut Vec<WorldEmitter>) {
    unsafe {
        let enter: extern "C" fn(*mut std::ffi::c_void) =
            std::mem::transmute((base + ENTER_LOCK_CODE) as usize);
        let leave: extern "C" fn(*mut std::ffi::c_void) =
            std::mem::transmute((base + LEAVE_LOCK_CODE) as usize);
        let lock_obj = (base + WORLD_EMITTER_LOCK_RVA) as *mut std::ffi::c_void;
        enter(lock_obj);
        let _guard = EmitterLockGuard { leave, lock_obj };

        let count = read::<u32>(base + WORLD_EMITTER_COUNT_RVA).unwrap_or(0).min(512);
        let arr = read::<u64>(base + WORLD_EMITTER_ARRAY_RVA).unwrap_or(0);
        if count == 0 || arr == 0 || !ptr_ok(arr) {
            return;
        }

        let pos_fn: unsafe extern "system" fn(u64, *mut [f32; 4]) -> *mut [f32; 4] =
            std::mem::transmute((base + WORLD_EMITTER_POS_FN_RVA) as usize);

        for i in 0..u64::from(count) {
            let entry = arr + i * WORLD_EMITTER_ENTRY_STRIDE;
            let emitter = read::<u64>(entry).unwrap_or(0);
            if !emitter_is_active_wktt(emitter) {
                continue;
            }

            let raw_dist = read::<f32>(entry + 8).unwrap_or(28.0);
            let max_distance = if raw_dist.is_finite() && raw_dist > 1.0 {
                raw_dist.clamp(8.0, 65.0)
            } else {
                28.0
            };

            let parent = read::<u64>(emitter + EMITTER_PARENT_OFFSET).unwrap_or(0);
            let pos = if parent == 0 {
                let Some(p) = read::<[f32; 3]>(emitter + EMITTER_POS_OFFSET) else { continue };
                p
            } else {
                #[repr(C, align(16))]
                struct AlignedVec4([f32; 4]);
                let mut v = AlignedVec4([0.0; 4]);
                pos_fn(emitter, &mut v.0);
                [v.0[0], v.0[1], v.0[2]]
            };

            if !pos.iter().all(|x| x.is_finite())
                || pos[0].abs() + pos[1].abs() + pos[2].abs() < 0.01
            {
                continue;
            }

            let is_frontend = read::<u64>(emitter)
                .filter(|&vt| ptr_ok(vt))
                .and_then(|vt| read::<u64>(vt + EMITTER_IS_FRONTEND_VT_OFFSET))
                .filter(|&fn_ptr| ptr_ok(fn_ptr))
                .is_some_and(|fn_ptr| {
                    let f: unsafe extern "system" fn(u64) -> u8 = std::mem::transmute(fn_ptr as usize);
                    f(emitter) != 0
                });


            out.push(WorldEmitter {
                pos,
                max_distance,
                is_frontend,
                is_static: false,
            });
        }
    }
}

// ---------------------------------------------------------------------------
// CObject boombox / stereo radio component pool (0x075A_0AA0)
// ---------------------------------------------------------------------------

const OBJ_POOL_UPDATE_RVA: u64 = 0x0522_ea30;
const OBJ_COMP_UPDATE_RVA: u64 = 0x0522_ebc0;
const OBJ_POOL_GLOBAL_RVA: u64 = 0x075a_0aa0;
const OBJ_POOL_LOCK_RVA: u64 = 0x0ab5_65e8;
const OBJ_OWNER_RESOLVE_RVA: u64 = 0x0000_7d70;

fn obj_radio_pool_supported(base: u64) -> bool {
    static OBJ_POOL_OK: OnceLock<bool> = OnceLock::new();
    if base == 0 {
        return false;
    }
    *OBJ_POOL_OK.get_or_init(|| {
        const SIG_LOOP: &[u8] = &[
            0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8d, 0x0d,
            0xa6, 0x7b, 0x92, 0x05, 0xe8, 0xf9, 0x60, 0xdd, 0xfa, 0x48, 0x8b, 0x3d, 0x52, 0x20,
            0x37, 0x02, 0x48, 0x85,
        ];
        const SIG_COMP: &[u8] = &[0x48, 0x8b, 0x49, 0x68, 0xe9, 0xd7, 0x40, 0x16, 0xfb];
        signatures_ok(base)
            && matches(base + OBJ_POOL_UPDATE_RVA, SIG_LOOP)
            && matches(base + OBJ_COMP_UPDATE_RVA, SIG_COMP)
    })
}

// Only cache a single block within this scan. Never read beyond the pool or
// treat an unreadable block as empty. Unlocked callers recheck live candidates.
pub(crate) fn radio_pool_candidates<const RECHECK: bool>(
    flags: u64, count: u32, mask: u32,
) -> impl Iterator<Item = u64> {
    const BLOCK: u64 = 64;
    let end = u64::from(count.min(65536));
    let mut block = None;
    let mut occupied = 0;
    (0..end).filter(move |&i| {
        let offset = i % BLOCK;
        if offset == 0 {
            // Dense unlocked blocks save few calls. Use individual reads for
            // the next block until at least a quarter of slots are empty.
            let dense = RECHECK && occupied > BLOCK * 3 / 4;
            occupied = 0;
            block = if !dense && end - i >= BLOCK {
                read::<[u32; BLOCK as usize]>(flags + i * 4)
            } else {
                None
            };
        }
        if let Some(values) = &block {
            if values[offset as usize] & mask != mask {
                return false;
            }
            if !RECHECK {
                return true;
            }
        }
        let live = read::<u32>(flags + i * 4).unwrap_or(0) & mask == mask;
        if RECHECK && live {
            occupied += 1;
        }
        live
    })
}

#[test]
fn radio_pool_candidates_match_scalar_scan() {
    let flags: Vec<u32> = (0..65540).map(|i| [0, 1, 4, 5, 7][i % 5]).collect();
    for count in [0, 1, 63, 64, 65, 127, 128, 129, 65540] {
        let expected = flags.iter().take(count.min(65536)).enumerate()
            .filter_map(|(i, &v)| (v & 5 == 5).then_some(i as u64));
        let addr = flags.as_ptr() as u64;
        assert!(radio_pool_candidates::<false>(addr, count as u32, 5).eq(expected.clone()));
        assert!(radio_pool_candidates::<true>(addr, count as u32, 5).eq(expected));
    }
    let mut dense = [1u32; 192];
    dense[64..128].fill(0);
    assert!(radio_pool_candidates::<true>(dense.as_ptr() as u64, 192, 1).eq((0..64).chain(128..192)));
    assert_eq!(radio_pool_candidates::<false>(0, 64, 1).count(), 0);
}

#[test]
fn unlocked_radio_scan_rechecks_removed_vehicles() {
    let mut flags = [1u32; 64];
    let mut scan = radio_pool_candidates::<true>(flags.as_ptr() as u64, 64, 1);
    assert_eq!(scan.next(), Some(0));
    flags[1] = 0;
    std::hint::black_box(&flags);
    assert_eq!(scan.next(), Some(2));
}

fn collect_object_pool_wktt_emitters(base: u64, out: &mut Vec<WorldEmitter>) {
    if base == 0 || !obj_radio_pool_supported(base) {
        return;
    }
    unsafe {
        let enter: extern "C" fn(*mut std::ffi::c_void) =
            std::mem::transmute((base + ENTER_LOCK_CODE) as usize);
        let leave: extern "C" fn(*mut std::ffi::c_void) =
            std::mem::transmute((base + LEAVE_LOCK_CODE) as usize);
        let lock_obj = (base + OBJ_POOL_LOCK_RVA) as *mut std::ffi::c_void;
        enter(lock_obj);
        let _guard = EmitterLockGuard { leave, lock_obj };

        let Some(pool) = read::<u64>(base + OBJ_POOL_GLOBAL_RVA).filter(|&p| p != 0 && ptr_ok(p)) else {
            return;
        };
        if read::<u32>(pool + 0x10).unwrap_or(0) == 0 {
            return;
        }
        let storage = read::<u64>(pool).unwrap_or(0);
        let elem = u64::from(read::<u32>(pool + 0x08).unwrap_or(0));
        let cap = read::<u32>(pool + 0x0c).unwrap_or(0).min(65536);
        let flags = read::<u64>(pool + 0x28).unwrap_or(0);
        let occ = read::<u32>(pool + 0x30).unwrap_or(0);
        if !ptr_ok(storage)
            || !ptr_ok(flags)
            || occ == 0
            || !(0x70..=0x4_0000).contains(&elem)
        {
            return;
        }

        let pos_fn: Option<unsafe extern "system" fn(u64, *mut [f32; 4]) -> *mut [f32; 4]> =
            if world_emitters_supported(base) {
                Some(std::mem::transmute((base + WORLD_EMITTER_POS_FN_RVA) as usize))
            } else {
                None
            };
        let resolve_owner: unsafe extern "system" fn(u64) -> u64 =
            std::mem::transmute((base + OBJ_OWNER_RESOLVE_RVA) as usize);
        let valid_pos = |p: [f32; 3]| {
            p.iter().all(|x| x.is_finite()) && p[0].abs() + p[1].abs() + p[2].abs() >= 0.01
        };

        for i in radio_pool_candidates::<false>(flags, cap, occ) {
            let comp = storage + i * elem;
            let vt = read::<u64>(comp).unwrap_or(0);
            if vt == 0 || !ptr_ok(vt) {
                continue;
            }
            if read::<u64>(vt + 0x10) != Some(base + OBJ_COMP_UPDATE_RVA) {
                continue;
            }
            let emitter = read::<u64>(comp + 0x68).unwrap_or(0);
            if emitter == 0 || !ptr_ok(emitter) {
                continue;
            }
            let st = read::<u64>(emitter + EMITTER_STATION_OFFSET).unwrap_or(0);
            if !station_is_custom(st) {
                continue;
            }

            let on = read::<u8>(emitter + EMITTER_ON_OFFSET).unwrap_or(0);
            let state = read::<u32>(emitter + EMITTER_STATE_OFFSET).unwrap_or(0);

            let parent = read::<u64>(emitter + EMITTER_PARENT_OFFSET).unwrap_or(0);
            let mut pos = if parent == 0 {
                read::<[f32; 3]>(emitter + EMITTER_POS_OFFSET).filter(|&p| valid_pos(p))
            } else if let Some(pf) = pos_fn {
                #[repr(C, align(16))]
                struct AlignedVec4([f32; 4]);
                let mut v = AlignedVec4([0.0; 4]);
                pf(emitter, &mut v.0);
                let p = [v.0[0], v.0[1], v.0[2]];
                valid_pos(p).then_some(p)
            } else {
                None
            };
            if pos.is_none() {
                let owner = read::<u64>(comp + 0x40).unwrap_or(0);
                if owner != 0 && ptr_ok(owner) {
                    let ent = resolve_owner(owner);
                    if ent != 0 && ptr_ok(ent) {
                        pos = crate::game::world_position(ent).filter(|&p| valid_pos(p));
                    }
                }
            }
            let Some(pos) = pos else { continue };


            if !(on == 1 || (1..=4).contains(&state)) {
                continue;
            }

            let dup = out.iter().any(|w| {
                let dx = w.pos[0] - pos[0];
                let dy = w.pos[1] - pos[1];
                let dz = w.pos[2] - pos[2];
                dx * dx + dy * dy + dz * dz < 0.25 * 0.25
            });
            if dup {
                continue;
            }

            let is_frontend = read::<u64>(emitter)
                .filter(|&evt| ptr_ok(evt))
                .and_then(|evt| read::<u64>(evt + EMITTER_IS_FRONTEND_VT_OFFSET))
                .filter(|&fn_ptr| ptr_ok(fn_ptr))
                .is_some_and(|fn_ptr| {
                    let f: unsafe extern "system" fn(u64) -> u8 =
                        std::mem::transmute(fn_ptr as usize);
                    f(emitter) != 0
                });

            out.push(WorldEmitter {
                pos,
                max_distance: 28.0,
                is_frontend,
                is_static: false,
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Static world emitter cluster registry (stereos, boomboxes, venue speakers)
// ---------------------------------------------------------------------------

const STATIC_CLUSTER_SIG1_RVA: u64 = 0x00c9_c30f;
const STATIC_CLUSTER_SIG2_RVA: u64 = 0x0518_5ae0;
const STATIC_CLUSTER_COUNT_RVA: u64 = 0x0a9f_3f0c;
const STATIC_CLUSTER_ARRAY_RVA: u64 = 0x0a9f_3f10;
const STATIC_CLUSTER_SENTINEL1_RVA: u64 = 0x0a9f_48e8;
const STATIC_CLUSTER_SENTINEL2_RVA: u64 = 0x0a9f_48e0;
const STATIC_ENTRY_STRIDE: u64 = 0x110;

const VEH_EMITTER_GETTER_RVA: u64 = 0x04fd_45c0;

fn static_clusters_supported(base: u64) -> bool {
    static STATIC_SIG_OK: OnceLock<bool> = OnceLock::new();
    if base == 0 {
        return false;
    }
    *STATIC_SIG_OK.get_or_init(|| {
        const SIG1: &[u8] = &[
            0x8b, 0x05, 0xf7, 0x7b, 0xd5, 0x09, 0x85, 0xc0, 0x0f, 0x84, 0x8a, 0x00, 0x00, 0x00,
            0x48, 0x8b, 0x15, 0xec, 0x7b, 0xd5, 0x09, 0x4c, 0x8b, 0x05,
        ];
        const SIG2: &[u8] = &[
            0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x38, 0x48,
            0x8b, 0x41,
        ];
        signatures_ok(base)
            && matches(base + STATIC_CLUSTER_SIG1_RVA, SIG1)
            && matches(base + STATIC_CLUSTER_SIG2_RVA, SIG2)
    })
}

fn collect_static_cluster_wktt_emitters(base: u64, out: &mut Vec<WorldEmitter>) {
    if base == 0 || !static_clusters_supported(base) {
        return;
    }
    let count = read::<u32>(base + STATIC_CLUSTER_COUNT_RVA).unwrap_or(0).min(256);
    let arr = read::<u64>(base + STATIC_CLUSTER_ARRAY_RVA).unwrap_or(0);
    if count == 0 || arr == 0 || !ptr_ok(arr) {
        return;
    }
    let s1 = read::<u64>(base + STATIC_CLUSTER_SENTINEL1_RVA).unwrap_or(0);
    let s2 = read::<u64>(base + STATIC_CLUSTER_SENTINEL2_RVA).unwrap_or(0);

    for i in 0..u64::from(count) {
        let cluster = read::<u64>(arr + i * 8).unwrap_or(0);
        if cluster == 0 || cluster == s1 || cluster == s2 || !ptr_ok(cluster) {
            continue;
        }
        let list = read::<u64>(cluster + 0x08).unwrap_or(0);
        if list == 0 || !ptr_ok(list) {
            continue;
        }
        let sub_count = read::<u32>(list + 0x34).unwrap_or(0).min(256);
        let sub_arr = read::<u64>(list + 0x38).unwrap_or(0);
        if sub_count == 0 || sub_arr == 0 || !ptr_ok(sub_arr) {
            continue;
        }

        for j in 0..u64::from(sub_count) {
            let entry = sub_arr + j * STATIC_ENTRY_STRIDE;
            let ov = read::<u64>(entry + 0x58).unwrap_or(0);
            if ov != 0 && ptr_ok(ov) && read::<u8>(ov + 0x2c) == Some(1) {
                continue;
            }
            let emitter = read::<u64>(entry + 0x60).unwrap_or(0);
            if !emitter_is_active_wktt(emitter) {
                continue;
            }

            let valid_pos = |p: [f32; 3]| {
                p.iter().all(|x| x.is_finite()) && p[0].abs() + p[1].abs() + p[2].abs() >= 0.01
            };
            let pos = match read::<[f32; 3]>(emitter + EMITTER_POS_OFFSET).filter(|&p| valid_pos(p)) {
                Some(p) => p,
                None => match read::<[f32; 3]>(entry).filter(|&p| valid_pos(p)) {
                    Some(p) => p,
                    None => continue,
                },
            };

            if let Some(existing) = out.iter_mut().find(|w| {
                let dx = w.pos[0] - pos[0];
                let dy = w.pos[1] - pos[1];
                let dz = w.pos[2] - pos[2];
                dx * dx + dy * dy + dz * dz < 0.25 * 0.25
            }) {
                // Keep the primary entry's range when both registries report this speaker.
                existing.is_static = true;
                continue;
            }

            let is_frontend = unsafe {
                read::<u64>(emitter)
                    .filter(|&vt| ptr_ok(vt))
                    .and_then(|vt| read::<u64>(vt + EMITTER_IS_FRONTEND_VT_OFFSET))
                    .filter(|&fn_ptr| ptr_ok(fn_ptr))
                    .is_some_and(|fn_ptr| {
                        let f: unsafe extern "system" fn(u64) -> u8 =
                            std::mem::transmute(fn_ptr as usize);
                        f(emitter) != 0
                    })
            };


            out.push(WorldEmitter {
                pos,
                max_distance: 28.0,
                is_frontend,
                is_static: true,
            });
        }
    }
}

/// Zero-allocation lookup of a `CVehicle*`'s existing `audRadioEmitter*` (`0x04FD_45C0`).
pub fn vehicle_ptr_emitter(veh_ptr: u64) -> Option<u64> {
    static VEH_GETTER_OK: OnceLock<bool> = OnceLock::new();
    let base = game_base();
    if base == 0 || veh_ptr == 0 || !ptr_ok(veh_ptr) || read::<u8>(veh_ptr + 0x30) != Some(2) {
        return None;
    }
    let supported = *VEH_GETTER_OK.get_or_init(|| {
        const SIG: &[u8] = &[
            0x48, 0x83, 0xec, 0x28, 0x48, 0x85, 0xc9, 0x74, 0x3e, 0x8b, 0x89, 0x9c, 0x00, 0x00,
            0x00, 0xe8,
        ];
        matches(base + VEH_EMITTER_GETTER_RVA, SIG)
    });
    if !supported {
        return None;
    }
    let getter: unsafe extern "system" fn(u64) -> u64 =
        unsafe { std::mem::transmute((base + VEH_EMITTER_GETTER_RVA) as usize) };
    let emitter = unsafe { getter(veh_ptr) };
    if emitter != 0 && ptr_ok(emitter) {
        Some(emitter)
    } else {
        None
    }
}
