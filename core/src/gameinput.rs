// GameInput: Microsoft's universal controller layer, the input stack GDK
// games (and so this game host) already run on. Every pad Windows knows -
// Xbox pads, DualShock 4, DualSense, licensed pads like the Victrix Pro BFG,
// generic HID gamepads - arrives here already translated into one canonical
// layout by Microsoft's own device database, so no per-vendor report
// parsing is needed and a pad behaves exactly like it does in the game.
// The XInput and direct-HID reads in hotkey / padmenu stay as fallbacks for
// systems without GameInput (Windows 10 older than 2004, broken service).
//
// FFI written against GameInput.h from the GDK (261000): GameInputCreate is
// a plain C export; the IGameInput vtable's GetCurrentReading is slot 4 and
// IGameInputReading's GetGamepadState is slot 22 (IUnknown takes 0-2); the
// button bits are copied from GameInputGamepadButtons. On a Sony pad the
// mapping is by position, same as the rest of the trainer: Cross is A,
// Circle is B, Square is X, Triangle is Y, L1 is LeftShoulder, R1 is
// RightShoulder.

use crate::hotkey::{
    PAD_A, PAD_B, PAD_BACK, PAD_DPAD_DOWN, PAD_DPAD_LEFT, PAD_DPAD_RIGHT, PAD_DPAD_UP, PAD_L3, PAD_LB, PAD_LT, PAD_R3, PAD_RB, PAD_RT, PAD_START, PAD_X, PAD_Y,
};
use crate::log;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering};
use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE,
    VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// GameInputKindGamepad.
const KIND_GAMEPAD: u32 = 0x0004_0000;

// GameInputGamepadButtons, GameInput.h.
const GI_MENU: u32 = 0x0001;
const GI_VIEW: u32 = 0x0002;
const GI_A: u32 = 0x0004;
const GI_B: u32 = 0x0008;
const GI_X: u32 = 0x0010;
const GI_Y: u32 = 0x0020;
const GI_DPAD_UP: u32 = 0x0040;
const GI_DPAD_DOWN: u32 = 0x0080;
const GI_DPAD_LEFT: u32 = 0x0100;
const GI_DPAD_RIGHT: u32 = 0x0200;
const GI_LB: u32 = 0x0400;
const GI_RB: u32 = 0x0800;
const GI_L3: u32 = 0x1000;
const GI_R3: u32 = 0x2000;

/// Same trigger pressure the XInput path takes (60 of 255), with the same
/// release gap so a resting finger does not flicker the bit.
const TRIGGER_ON: f32 = 60.0 / 255.0;
const TRIGGER_OFF: f32 = 30.0 / 255.0;

/// Trigger bits (LT, RT) held between polls for the hysteresis above.
static TRIG: AtomicU32 = AtomicU32::new(0);

/// The last good reading, packed with its tick: `(tick_ms << 32) | mask`.
/// A poll that fails (service hiccup, no reading this instant) keeps the last
/// mask for a moment instead of dropping every held bit for a tick.
static LAST: AtomicU64 = AtomicU64::new(0);
const LATCH_MS: u64 = 250;

static AX_LX: AtomicU32 = AtomicU32::new(0);
static AX_LY: AtomicU32 = AtomicU32::new(0);
static AX_LT: AtomicU32 = AtomicU32::new(0);
static AX_RT: AtomicU32 = AtomicU32::new(0);
static AX_AT: AtomicU64 = AtomicU64::new(0);

/// GameInputGamepadState.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GamepadState {
    buttons: u32,
    left_trigger: f32,
    right_trigger: f32,
    left_thumb_x: f32,
    left_thumb_y: f32,
    right_thumb_x: f32,
    right_thumb_y: f32,
}

type Create = unsafe extern "system" fn(*mut *mut c_void) -> i32;

/// The GameInput singleton; a newtype because a raw pointer cannot sit in a
/// static on its own. GameInput is free-threaded by contract.
#[derive(Clone, Copy)]
struct Gi(*mut c_void);
unsafe impl Send for Gi {}
unsafe impl Sync for Gi {}

fn create() -> Option<Gi> {
    static FOUND: OnceLock<Option<Gi>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        // The inbox GameInput.dll, or a copy a GDK app ships beside itself.
        let mut lib: windows_sys::Win32::Foundation::HMODULE = std::ptr::null_mut();
        for dll in ["GameInput.dll", "C:\\Windows\\System32\\GameInput.dll"] {
            let name: Vec<u16> = dll.encode_utf16().chain(std::iter::once(0)).collect();
            let loaded = unsafe { LoadLibraryW(name.as_ptr()) };
            if !loaded.is_null() {
                lib = loaded;
                break;
            }
        }
        if lib.is_null() {
            log!("pad: GameInput unavailable, XInput and the direct HID reads stay on their own");
            return None;
        }
        let proc = unsafe { GetProcAddress(lib, c"GameInputCreate".as_ptr() as *const u8) };
        let Some(proc) = proc else {
            log!("pad: GameInput.dll has no GameInputCreate, XInput and the direct HID reads stay on their own");
            unsafe { FreeLibrary(lib) };
            return None;
        };
        let create: Create = unsafe { std::mem::transmute(proc) };
        let mut gi: *mut c_void = std::ptr::null_mut();
        if unsafe { create(&mut gi) } != 0 || gi.is_null() {
            log!("pad: GameInputCreate failed, XInput and the direct HID reads stay on their own");
            unsafe { FreeLibrary(lib) };
            return None;
        }
        // One probe, so the log tells the truth on machines where the
        // GameInput service is stopped and it can offer no devices (the HID
        // scan in padmenu covers those, this layer is a bonus).
        let seen = probe_device(gi);
        log!(
            "pad: GameInput ready, {} pads visible{}",
            if seen { "some" } else { "no" },
            if seen { "" } else { " (its Windows service, GameInputSvc, may be stopped; the HID scan still covers every connected gamepad)" }
        );
        Some(Gi(gi))
    })
}

/// Whether GameInput can produce a gamepad reading right now.
fn probe_device(gi: *mut c_void) -> bool {
    let Some(get_reading) = (unsafe {
        slot::<unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut *mut c_void) -> i32>(gi, 4)
    }) else {
        return false;
    };
    let mut reading: *mut c_void = std::ptr::null_mut();
    let ok = unsafe { get_reading(gi, KIND_GAMEPAD, std::ptr::null_mut(), &mut reading) } == 0 && !reading.is_null();
    if ok {
        if let Some(release) = unsafe { slot::<unsafe extern "system" fn(*mut c_void) -> u32>(reading, 2) } {
            unsafe { release(reading) };
        }
    }
    ok
}

fn executable(addr: *const c_void) -> bool {
    const EXEC: u32 = PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
    let a = addr as usize;
    if a < 0x1_0000 || (a >> 47) != 0 {
        return false;
    }
    let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { VirtualQuery(addr, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
        return false;
    }
    mbi.State == MEM_COMMIT && (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) == 0 && (mbi.Protect & EXEC) != 0
}

/// One vtable slot off a COM object, validated before dereferencing.
unsafe fn raw_slot(obj: *mut c_void, index: usize) -> Option<*const c_void> {
    if obj.is_null() {
        return None;
    }
    let vt = crate::mem::read::<u64>(obj as usize as u64)?;
    if !crate::mem::ptr_ok(vt) {
        return None;
    }
    let slot_addr = vt.checked_add((index as u64).checked_mul(8)?)?;
    let fp = crate::mem::read::<u64>(slot_addr)? as *const c_void;
    executable(fp).then_some(fp)
}

/// One vtable slot off a COM object, as a typed function pointer.
///
/// # Safety
/// `index` must be a valid method index for this interface.
unsafe fn slot<T>(obj: *mut c_void, index: usize) -> Option<T> {
    unsafe {
        let fp = raw_slot(obj, index)?;
        assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*const c_void>());
        Some(std::mem::transmute_copy(&fp))
    }
}

// ---------------------------------------------------------------------------
// GameInput GetGamepadState filter
//
// Compatibility layers (Larp, Vodka, Darner, VIctory, etc.) deliver controller
// input to the game through the Xbox GDK GameInput interface imported by the
// game image (GameInput.dll!GameInputCreate). While the mod menu is open via
// controller (`padmenu::driving()`), we mask the menu's navigation buttons
// (D-pad Up/Down/Left/Right, A, B, X, Y) out of IGameInputReading::GetGamepadState
// so D-pad Up does not open the in-game phone and menu navigation never leaks
// into gameplay.
//
// The hook is a tiny self-contained x86-64 stub allocated in its own memory
// with zero pointers into this DLL, so unloading or hot-reloading MKTrainerVI
// can never leave the game calling into unmapped code. It only masks buttons
// while `GetTickCount64() < until`, which expires automatically if we stop
// renewing and resets immediately to 0 on unload.
// ---------------------------------------------------------------------------

const SLOT_GAMEPAD_STATE: usize = 22;

/// Buttons hidden from the game while the controller drives the mod menu:
/// D-pad (including D-pad Up, which opens the in-game phone), A, B, X, Y, and LB / RB.
const NAV_BLOCK: u32 = GI_A | GI_B | GI_X | GI_Y | GI_LB | GI_RB | GI_DPAD_UP | GI_DPAD_DOWN | GI_DPAD_LEFT | GI_DPAD_RIGHT;

/// Magic tag ("MKGI") identifying a StubData block created by MKTrainerVI so a
/// hot-reloaded copy reuses the existing vtable stub instead of stacking one.
const STUB_MAGIC: u32 = 0x4947_4B4D;

#[repr(C)]
struct StubData {
    orig: *const c_void, // +0x00: original IGameInputReading::GetGamepadState
    until: AtomicU64,    // +0x08: mask buttons while GetTickCount64() < until
    now: *const c_void,  // +0x10: kernel32!GetTickCount64
    keep: u32,           // +0x18: bitmask ANDed into state.buttons (!NAV_BLOCK)
    magic: u32,          // +0x1C: STUB_MAGIC
}

// Self-contained x86-64 wrapper for:
//   extern "system" fn(reading: *mut c_void, state: *mut GamepadState) -> u8
//
// 00: 53                   push rbx
// 01: 56                   push rsi
// 02: 57                   push rdi
// 03: 48 83 EC 20          sub rsp, 0x20           ; 16-byte aligned before call
// 07: 48 89 D6             mov rsi, rdx            ; save state pointer
// 0A: 48 BB <imm64>        mov rbx, &StubData      ; imm64 at offset 12..20
// 14: FF 13                call qword ptr [rbx]    ; orig(rcx, rdx) -> al
// 16: 89 C7                mov edi, eax            ; preserve return value
// 18: 84 C0                test al, al
// 1A: 74 1A                je .done
// 1C: 48 85 F6             test rsi, rsi
// 1F: 74 15                je .done
// 21: 48 83 7B 08 00       cmp qword ptr [rbx+8], 0 ; fast path when inactive
// 26: 74 0E                je .done
// 28: FF 53 10             call qword ptr [rbx+0x10] ; GetTickCount64()
// 2B: 48 3B 43 08          cmp rax, qword ptr [rbx+8]
// 2F: 73 05                jae .done
// 31: 8B 43 18             mov eax, dword ptr [rbx+0x18]
// 34: 21 06                and dword ptr [rsi], eax ; state.buttons &= keep
// 36: .done:
// 36: 89 F8                mov eax, edi
// 38: 48 83 C4 20          add rsp, 0x20
// 3C: 5F                   pop rdi
// 3D: 5E                   pop rsi
// 3E: 5B                   pop rbx
// 3F: C3                   ret
#[rustfmt::skip]
const STUB_TMPL: [u8; 64] = [
    0x53, 0x56, 0x57, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xD6, 0x48, 0xBB,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xFF, 0x13, 0x89, 0xC7, 0x84, 0xC0, 0x74, 0x1A, 0x48, 0x85, 0xF6, 0x74,
    0x15, 0x48, 0x83, 0x7B, 0x08, 0x00, 0x74, 0x0E, 0xFF, 0x53, 0x10, 0x48,
    0x3B, 0x43, 0x08, 0x73, 0x05, 0x8B, 0x43, 0x18, 0x21, 0x06, 0x89, 0xF8,
    0x48, 0x83, 0xC4, 0x20, 0x5F, 0x5E, 0x5B, 0xC3,
];
const STUB_IMM_OFFSET: usize = 12;

static GAME_GI: Mutex<Option<Gi>> = Mutex::new(None);
static GAME_GI_FAILED: AtomicBool = AtomicBool::new(false);
static FILTER_DONE: AtomicBool = AtomicBool::new(false);
static FILTER_NEXT_TRY: AtomicU64 = AtomicU64::new(0);
static HOOK_LOCK: Mutex<()> = Mutex::new(());
static STUBS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn readable(addr: *const c_void, len: usize) -> bool {
    if addr.is_null() || len == 0 {
        return false;
    }
    let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { VirtualQuery(addr, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
        return false;
    }
    if mbi.State != MEM_COMMIT || (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0 {
        return false;
    }
    let start = addr as usize;
    let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
    start.checked_add(len).is_some_and(|end| end <= region_end)
}

/// If `code` is an MKTrainerVI GetGamepadState stub, returns its `StubData` pointer.
fn stub_at(code: *const c_void) -> Option<*mut StubData> {
    if !readable(code, STUB_TMPL.len()) {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(code as *const u8, STUB_TMPL.len()) };
    for (i, &b) in bytes.iter().enumerate() {
        if (STUB_IMM_OFFSET..STUB_IMM_OFFSET + 8).contains(&i) {
            continue;
        }
        if b != STUB_TMPL[i] {
            return None;
        }
    }
    let ptr_val = u64::from_le_bytes(bytes[STUB_IMM_OFFSET..STUB_IMM_OFFSET + 8].try_into().ok()?);
    let data = ptr_val as *mut StubData;
    if !readable(data as *const c_void, std::mem::size_of::<StubData>()) {
        return None;
    }
    let magic = unsafe { (*data).magic };
    (magic == STUB_MAGIC).then_some(data)
}

/// Unwraps our own stub so `gamepad_mask()` always reads raw, unfiltered buttons.
fn orig_of(fn_ptr: *const c_void) -> *const c_void {
    if let Some(data) = stub_at(fn_ptr) {
        unsafe { (*data).orig }
    } else {
        fn_ptr
    }
}

fn tick_count64_addr() -> *const c_void {
    let name: Vec<u16> = "kernel32.dll".encode_utf16().chain(std::iter::once(0)).collect();
    let k32 = unsafe { GetModuleHandleW(name.as_ptr()) };
    if k32.is_null() {
        return std::ptr::null();
    }
    unsafe { GetProcAddress(k32, c"GetTickCount64".as_ptr() as *const u8) }
        .map_or(std::ptr::null(), |f| f as *const c_void)
}

/// Allocates a permanent `StubData` + executable stub wrapping `orig`.
fn make_stub(orig: *const c_void) -> Option<(*mut StubData, *const c_void)> {
    let now_fn = tick_count64_addr();
    if now_fn.is_null() {
        return None;
    }
    let data_mem = unsafe {
        VirtualAlloc(std::ptr::null(), std::mem::size_of::<StubData>(), MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE)
    } as *mut StubData;
    if data_mem.is_null() {
        return None;
    }
    unsafe {
        data_mem.write(StubData {
            orig,
            until: AtomicU64::new(0),
            now: now_fn,
            keep: !NAV_BLOCK,
            magic: STUB_MAGIC,
        });
    }
    let code_mem = unsafe {
        VirtualAlloc(std::ptr::null(), STUB_TMPL.len(), MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE)
    } as *mut u8;
    if code_mem.is_null() {
        unsafe { VirtualFree(data_mem as *mut c_void, 0, MEM_RELEASE) };
        return None;
    }
    let mut buf = STUB_TMPL;
    buf[STUB_IMM_OFFSET..STUB_IMM_OFFSET + 8].copy_from_slice(&(data_mem as u64).to_le_bytes());
    unsafe {
        std::ptr::copy_nonoverlapping(buf.as_ptr(), code_mem, buf.len());
        let mut old = 0u32;
        if VirtualProtect(code_mem as *const c_void, buf.len(), PAGE_EXECUTE_READ, &mut old) == 0 {
            VirtualFree(code_mem as *mut c_void, 0, MEM_RELEASE);
            VirtualFree(data_mem as *mut c_void, 0, MEM_RELEASE);
            return None;
        }
        FlushInstructionCache(GetCurrentProcess(), code_mem as *const c_void, buf.len());
    }
    Some((data_mem, code_mem as *const c_void))
}

fn register_stub(data: *mut StubData) {
    let addr = data as usize;
    let mut list = STUBS.lock().unwrap_or_else(|p| p.into_inner());
    if !list.contains(&addr) {
        list.push(addr);
    }
}

fn hook_reading_vtable(vtbl: *mut *const c_void) -> bool {
    let _guard = HOOK_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    if vtbl.is_null() || !crate::mem::ptr_ok(vtbl as usize as u64) {
        return false;
    }
    let slot_ptr = unsafe { vtbl.add(SLOT_GAMEPAD_STATE) };
    let Some(cur_val) = crate::mem::read::<u64>(slot_ptr as usize as u64) else {
        return false;
    };
    let cur = cur_val as *const c_void;
    if let Some(existing) = stub_at(cur) {
        // Keep mask up to date in case a reloaded version changed NAV_BLOCK.
        unsafe { (*existing).keep = !NAV_BLOCK };
        register_stub(existing);
        return true;
    }
    if !executable(cur) {
        return false;
    }
    let Some((data, code)) = make_stub(cur) else {
        return false;
    };
    let mut old = 0u32;
    if unsafe { VirtualProtect(slot_ptr as *const c_void, std::mem::size_of::<*const c_void>(), PAGE_READWRITE, &mut old) } == 0 {
        unsafe {
            VirtualFree(code as *mut c_void, 0, MEM_RELEASE);
            VirtualFree(data as *mut c_void, 0, MEM_RELEASE);
        }
        return false;
    }
    let atomic_slot = unsafe { &*(slot_ptr as *const AtomicPtr<c_void>) };
    atomic_slot.store(code as *mut c_void, Ordering::Release);
    unsafe { VirtualProtect(slot_ptr as *const c_void, std::mem::size_of::<*const c_void>(), old, &mut old) };
    register_stub(data);
    true
}

fn read_cstr_ci(addr: u64, expected_lower: &str) -> bool {
    let Some(bytes) = crate::mem::read_bytes(addr, expected_lower.len() + 1) else {
        return false;
    };
    bytes[expected_lower.len()] == 0
        && bytes[..expected_lower.len()]
            .iter()
            .zip(expected_lower.bytes())
            .all(|(&a, b)| a.to_ascii_lowercase() == b)
}

/// Finds `GameInputCreate` via the game image's PE import directory.
fn find_game_input_create_iat(base: u64) -> Option<Create> {
    if crate::mem::read::<u16>(base)? != 0x5A4D {
        return None;
    }
    let lfanew = u64::from(crate::mem::read::<u32>(base + 0x3C)?);
    if crate::mem::read::<u32>(base + lfanew)? != 0x0000_4550 {
        return None;
    }
    let image_size = u64::from(crate::mem::read::<u32>(base + lfanew + 80)?);
    let num_dirs = crate::mem::read::<u32>(base + lfanew + 132)?;
    if num_dirs <= 1 {
        return None;
    }
    let import_rva = u64::from(crate::mem::read::<u32>(base + lfanew + 144)?);
    if import_rva == 0 || import_rva >= image_size {
        return None;
    }
    for idx in 0..512u64 {
        let desc = base + import_rva + idx * 20;
        let orig_ft = u64::from(crate::mem::read::<u32>(desc)?);
        let name_rva = u64::from(crate::mem::read::<u32>(desc + 12)?);
        let first_thunk = u64::from(crate::mem::read::<u32>(desc + 16)?);
        if name_rva == 0 {
            break;
        }
        if name_rva >= image_size || first_thunk == 0 || first_thunk >= image_size {
            continue;
        }
        if !read_cstr_ci(base + name_rva, "gameinput.dll") {
            continue;
        }
        for i in 0..64u64 {
            let fn_addr = crate::mem::read::<u64>(base + first_thunk + i * 8)?;
            if fn_addr == 0 {
                break;
            }
            let matched = if orig_ft == 0 || orig_ft >= image_size {
                true
            } else {
                let thunk = crate::mem::read::<u64>(base + orig_ft + i * 8)?;
                if thunk & (1u64 << 63) != 0 {
                    (thunk & 0xFFFF) == 1
                } else {
                    thunk < image_size && read_cstr_ci(base + thunk + 2, "gameinputcreate")
                }
            };
            if matched && (fn_addr < base || fn_addr >= base + image_size) && executable(fn_addr as *const c_void) {
                return Some(unsafe { std::mem::transmute::<u64, Create>(fn_addr) });
            }
        }
        return None;
    }
    None
}

/// Fallback for layers (Larp, Vodka, Darner) that clear or advance the PE
/// import directory header after binding: locate the `"GameInput.dll\0"` name
/// and its 20-byte `IMAGE_IMPORT_DESCRIPTOR` in readable non-executable sections.
fn find_game_input_create_by_name(base: u64) -> Option<Create> {
    if crate::mem::read::<u16>(base)? != 0x5A4D {
        return None;
    }
    let lfanew = u64::from(crate::mem::read::<u32>(base + 0x3C)?);
    if crate::mem::read::<u32>(base + lfanew)? != 0x0000_4550 {
        return None;
    }
    let num_sections = crate::mem::read::<u16>(base + lfanew + 6)?;
    let opt_size = u64::from(crate::mem::read::<u16>(base + lfanew + 20)?);
    let image_size = u64::from(crate::mem::read::<u32>(base + lfanew + 80)?);
    let first_sec = base + lfanew + 24 + opt_size;
    const NEEDLE: &[u8] = b"GameInput.dll\0";
    const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
    const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;

    for si in 0..u64::from(num_sections) {
        let sh = first_sec + si * 40;
        let vsize = u64::from(crate::mem::read::<u32>(sh + 8)?);
        let vaddr = u64::from(crate::mem::read::<u32>(sh + 12)?);
        let chars = crate::mem::read::<u32>(sh + 36)?;
        if (chars & IMAGE_SCN_MEM_EXECUTE) != 0 || (chars & IMAGE_SCN_MEM_READ) == 0 || vaddr >= image_size {
            continue;
        }
        let len = vsize.min(image_size - vaddr) as usize;
        let Some(sec) = crate::mem::read_bytes(base + vaddr, len) else {
            continue;
        };
        let mut pos = 0usize;
        while pos + NEEDLE.len() <= sec.len() {
            let Some(rel) = sec[pos..].windows(NEEDLE.len()).position(|w| w == NEEDLE) else {
                break;
            };
            let hit = pos + rel;
            pos = hit + 1;
            let name_rva = (vaddr as usize + hit) as u32;
            let needle_rva = name_rva.to_le_bytes();
            let mut j = 12usize;
            while j + 8 <= sec.len() {
                if sec[j..j + 4] == needle_rva {
                    let orig_ft = u64::from(u32::from_le_bytes(sec[j - 12..j - 8].try_into().ok()?));
                    let time_stamp = u32::from_le_bytes(sec[j - 8..j - 4].try_into().ok()?);
                    let fwd_chain = u32::from_le_bytes(sec[j - 4..j].try_into().ok()?);
                    let first_thunk = u64::from(u32::from_le_bytes(sec[j + 4..j + 8].try_into().ok()?));
                    let hdr_ok = (time_stamp == 0 || time_stamp == u32::MAX) && (fwd_chain == 0 || fwd_chain == u32::MAX);
                    if hdr_ok && first_thunk != 0 && first_thunk < image_size && orig_ft < image_size {
                        for i in 0..64u64 {
                            let Some(fn_addr) = crate::mem::read::<u64>(base + first_thunk + i * 8) else {
                                break;
                            };
                            if fn_addr == 0 {
                                break;
                            }
                            let matched = if orig_ft == 0 {
                                i == 0 && time_stamp == 0 && fwd_chain == 0
                            } else {
                                let Some(thunk) = crate::mem::read::<u64>(base + orig_ft + i * 8) else {
                                    break;
                                };
                                if thunk == 0 {
                                    break;
                                }
                                if thunk & (1u64 << 63) != 0 {
                                    (thunk & 0xFFFF) == 1
                                } else {
                                    thunk < image_size && read_cstr_ci(base + thunk + 2, "gameinputcreate")
                                }
                            };
                            if matched && (fn_addr < base || fn_addr >= base + image_size) && executable(fn_addr as *const c_void) {
                                return Some(unsafe { std::mem::transmute::<u64, Create>(fn_addr) });
                            }
                        }
                    }
                }
                j += 4;
            }
        }
    }
    None
}

fn game_gi() -> Option<Gi> {
    if GAME_GI_FAILED.load(Ordering::Relaxed) {
        return None;
    }
    let mut slot = GAME_GI.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(gi) = *slot {
        return Some(gi);
    }
    let base = crate::scriptthread::game_base();
    if base == 0 {
        return None;
    }
    let create = find_game_input_create_iat(base).or_else(|| find_game_input_create_by_name(base));
    let Some(create) = create else {
        GAME_GI_FAILED.store(true, Ordering::Relaxed);
        log!("pad: game image has no bound GameInputCreate; falling back to script control blocking only");
        return None;
    };
    let mut gi: *mut c_void = std::ptr::null_mut();
    if unsafe { create(&mut gi) } != 0 || gi.is_null() {
        GAME_GI_FAILED.store(true, Ordering::Relaxed);
        log!("pad: game GameInputCreate failed; falling back to script control blocking only");
        return None;
    }
    *slot = Some(Gi(gi));
    Some(Gi(gi))
}

fn try_hook_gi(gi: Gi) -> bool {
    let Some(get_reading) = (unsafe {
        slot::<unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut *mut c_void) -> i32>(gi.0, 4)
    }) else {
        return false;
    };
    let mut reading: *mut c_void = std::ptr::null_mut();
    if unsafe { get_reading(gi.0, KIND_GAMEPAD, std::ptr::null_mut(), &mut reading) } != 0 || reading.is_null() {
        return false;
    }
    let vtbl = crate::mem::read::<u64>(reading as usize as u64).unwrap_or(0) as *mut *const c_void;
    let hooked = hook_reading_vtable(vtbl);
    if let Some(release) = unsafe { slot::<unsafe extern "system" fn(*mut c_void) -> u32>(reading, 2) } {
        unsafe { release(reading) };
    }
    hooked
}

/// Installs the `IGameInputReading::GetGamepadState` filter on the game's
/// GameInput instance once a gamepad reading is available. Throttled to avoid
/// repeated scans before a controller is active.
pub(crate) fn ensure_game_filter() {
    if FILTER_DONE.load(Ordering::Acquire) || GAME_GI_FAILED.load(Ordering::Acquire) {
        return;
    }
    let now = unsafe { GetTickCount64() };
    let next = FILTER_NEXT_TRY.load(Ordering::Acquire);
    if now < next {
        return;
    }
    if FILTER_NEXT_TRY
        .compare_exchange(next, now.saturating_add(1500), Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    let Some(gi) = game_gi() else {
        return;
    };
    if try_hook_gi(gi) {
        FILTER_DONE.store(true, Ordering::Release);
        log!("pad: GameInput filter installed on GetGamepadState (blocks D-pad / A / B / X / Y from game while controller menu is open)");
    }
}

/// Masks menu navigation buttons (including D-pad Up, which opens the in-game
/// phone) out of the game's `GetGamepadState` for the next `duration_ms` ms.
pub(crate) fn block_game_pad(duration_ms: u64) {
    if !FILTER_DONE.load(Ordering::Relaxed) {
        // Attempt immediately when the controller menu opens so frame 0 is covered.
        FILTER_NEXT_TRY.store(0, Ordering::Relaxed);
        ensure_game_filter();
    }
    let until = unsafe { GetTickCount64() }.saturating_add(duration_ms);
    let list = STUBS.lock().unwrap_or_else(|p| p.into_inner());
    for &addr in list.iter() {
        let data = addr as *mut StubData;
        unsafe { (*data).until.store(until, Ordering::Relaxed) };
    }
}

/// Immediately restores all gamepad buttons to the game (used on unload or when
/// controller menu support is disabled).
pub(crate) fn unblock_game_pad() {
    let list = STUBS.lock().unwrap_or_else(|p| p.into_inner());
    for &addr in list.iter() {
        let data = addr as *mut StubData;
        unsafe { (*data).until.store(0, Ordering::Relaxed) };
    }
}

fn poll_state() -> Option<(u64, GamepadState)> {
    let gi = create()?;
    let now = unsafe { GetTickCount64() };
    let get_reading = unsafe {
        slot::<unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut *mut c_void) -> i32>(gi.0, 4)
    }?;
    let mut reading: *mut c_void = std::ptr::null_mut();
    if unsafe { get_reading(gi.0, KIND_GAMEPAD, std::ptr::null_mut(), &mut reading) } != 0
        || reading.is_null()
    {
        return None;
    }
    let raw_get_gamepad = unsafe { raw_slot(reading, SLOT_GAMEPAD_STATE) };
    let release = unsafe { slot::<unsafe extern "system" fn(*mut c_void) -> u32>(reading, 2) };
    let Some(raw_get_gamepad) = raw_get_gamepad else {
        if let Some(release) = release {
            unsafe { release(reading) };
        }
        return None;
    };
    let orig = orig_of(raw_get_gamepad);
    if !executable(orig) {
        if let Some(release) = release {
            unsafe { release(reading) };
        }
        return None;
    }
    let get_gamepad: unsafe extern "system" fn(*mut c_void, *mut GamepadState) -> u8 =
        unsafe { std::mem::transmute(orig) };
    let mut st = GamepadState::default();
    // bool returns arrive in AL only, so read the byte, not the word.
    let ok = unsafe { get_gamepad(reading, &mut st) } != 0;
    if let Some(release) = release {
        unsafe { release(reading) };
    }
    if !ok {
        return None;
    }
    let clean = |v: f32| if v.is_finite() { v } else { 0.0 };
    AX_LX.store(clean(st.left_thumb_x).to_bits(), Ordering::Relaxed);
    AX_LY.store(clean(st.left_thumb_y).to_bits(), Ordering::Relaxed);
    AX_LT.store(clean(st.left_trigger).to_bits(), Ordering::Relaxed);
    AX_RT.store(clean(st.right_trigger).to_bits(), Ordering::Relaxed);
    AX_AT.store(now, Ordering::Relaxed);
    Some((now, st))
}

/// The current pad state as PAD_* bits, from every gamepad together. Cheap
/// enough to poll each tick: it is the same call a game loop makes.
pub(crate) fn gamepad_mask() -> u32 {
    if create().is_none() {
        return 0;
    }
    let now = unsafe { GetTickCount64() };
    let latched = || {
        let p = LAST.load(Ordering::Relaxed);
        if now.saturating_sub(p >> 32) < LATCH_MS { (p & 0xffff_ffff) as u32 } else { 0 }
    };
    let Some((now, st)) = poll_state() else {
        return latched();
    };
    let (mask, trig) = mask_of(&st, TRIG.load(Ordering::Relaxed));
    TRIG.store(trig, Ordering::Relaxed);
    LAST.store((now << 32) | u64::from(mask), Ordering::Relaxed);
    mask
}

/// Returns `(left_thumb_x, left_thumb_y, left_trigger, right_trigger)`.
pub(crate) fn gamepad_axes() -> (f32, f32, f32, f32) {
    if !crate::game_focused() || create().is_none() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let now = unsafe { GetTickCount64() };
    let last_at = AX_AT.load(Ordering::Relaxed);
    if last_at == 0 || now.saturating_sub(last_at) > 25 {
        let _ = poll_state();
    }
    let at = AX_AT.load(Ordering::Relaxed);
    if at == 0 || now.saturating_sub(at) > LATCH_MS {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let load = |a: &AtomicU32| {
        let v = f32::from_bits(a.load(Ordering::Relaxed));
        if v.is_finite() { v } else { 0.0 }
    };
    (load(&AX_LX), load(&AX_LY), load(&AX_LT), load(&AX_RT))
}

fn mask_of(st: &GamepadState, prev_trig: u32) -> (u32, u32) {
    let b = st.buttons;
    let mut m = 0u32;
    if b & GI_DPAD_UP != 0 {
        m |= PAD_DPAD_UP;
    }
    if b & GI_DPAD_DOWN != 0 {
        m |= PAD_DPAD_DOWN;
    }
    if b & GI_DPAD_LEFT != 0 {
        m |= PAD_DPAD_LEFT;
    }
    if b & GI_DPAD_RIGHT != 0 {
        m |= PAD_DPAD_RIGHT;
    }
    if b & GI_MENU != 0 {
        m |= PAD_START;
    }
    if b & GI_VIEW != 0 {
        m |= PAD_BACK;
    }
    if b & GI_A != 0 {
        m |= PAD_A;
    }
    if b & GI_B != 0 {
        m |= PAD_B;
    }
    if b & GI_X != 0 {
        m |= PAD_X;
    }
    if b & GI_Y != 0 {
        m |= PAD_Y;
    }
    if b & GI_LB != 0 {
        m |= PAD_LB;
    }
    if b & GI_RB != 0 {
        m |= PAD_RB;
    }
    if b & GI_L3 != 0 {
        m |= PAD_L3;
    }
    if b & GI_R3 != 0 {
        m |= PAD_R3;
    }
    let mut trig = prev_trig;
    if st.left_trigger > TRIGGER_ON {
        trig |= 1;
    } else if st.left_trigger < TRIGGER_OFF {
        trig &= !1;
    }
    if st.right_trigger > TRIGGER_ON {
        trig |= 2;
    } else if st.right_trigger < TRIGGER_OFF {
        trig &= !2;
    }
    if trig & 1 != 0 {
        m |= PAD_LT;
    }
    if trig & 2 != 0 {
        m |= PAD_RT;
    }
    (m, trig)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_bits_stay_where_gameinput_h_puts_them() {
        // Copied from GameInput.h (GDK 261000); drift here would scramble pads.
        assert_eq!(GI_MENU, 0x1);
        assert_eq!(GI_VIEW, 0x2);
        assert_eq!(GI_A, 0x4);
        assert_eq!(GI_B, 0x8);
        assert_eq!(GI_X, 0x10);
        assert_eq!(GI_Y, 0x20);
        assert_eq!(GI_DPAD_UP, 0x40);
        assert_eq!(GI_DPAD_DOWN, 0x80);
        assert_eq!(GI_DPAD_LEFT, 0x100);
        assert_eq!(GI_DPAD_RIGHT, 0x200);
        assert_eq!(GI_LB, 0x400);
        assert_eq!(GI_RB, 0x800);
        assert_eq!(GI_L3, 0x1000);
        assert_eq!(GI_R3, 0x2000);
        assert_eq!(KIND_GAMEPAD, 0x40000);
    }

    #[test]
    fn a_sony_pad_reads_by_position_through_the_canonical_layout() {
        // R1 + D-pad left opens the menu; cross is A.
        let st = GamepadState { buttons: GI_RB | GI_DPAD_LEFT | GI_A, ..GamepadState::default() };
        let (m, t) = mask_of(&st, 0);
        assert_eq!(m, PAD_RB | PAD_DPAD_LEFT | PAD_A);
        // A centered stick and light triggers read as nothing.
        let idle = GamepadState::default();
        assert_eq!(mask_of(&idle, t).0, 0);
        let held = GamepadState { left_trigger: 0.5, right_trigger: 0.5, ..GamepadState::default() };
        assert_eq!(mask_of(&held, 0).0, PAD_LT | PAD_RT);
    }

    #[test]
    fn triggers_use_a_release_gap_so_a_resting_finger_does_not_flicker() {
        // Press past the on threshold: the bit sets.
        let on = GamepadState { left_trigger: 0.5, ..GamepadState::default() };
        let (m, t) = mask_of(&on, 0);
        assert_ne!(m & PAD_LT, 0);
        // Hovering between off and on keeps the bit held (no flicker)...
        let hover = GamepadState { left_trigger: 45.0 / 255.0, ..GamepadState::default() };
        let (m, t) = mask_of(&hover, t);
        assert_ne!(m & PAD_LT, 0);
        // ...and dropping below the off threshold releases it.
        let off = GamepadState { left_trigger: 10.0 / 255.0, ..GamepadState::default() };
        let (m, t) = mask_of(&off, t);
        assert_eq!(m & PAD_LT, 0);
        // Hovering again from released stays released until a real press.
        assert_eq!(mask_of(&hover, t).0 & PAD_LT, 0);
        // Exactly on the threshold is not a press; it holds the prior state.
        let edge = GamepadState { right_trigger: TRIGGER_ON, ..GamepadState::default() };
        assert_eq!(mask_of(&edge, 0).0 & PAD_RT, 0);
        let (m, t) = mask_of(&GamepadState { right_trigger: 0.5, ..GamepadState::default() }, 0);
        assert_ne!(m & PAD_RT, 0);
        assert_ne!(mask_of(&edge, t).0 & PAD_RT, 0);
    }

    #[test]
    fn stub_data_layout_matches_machine_code_offsets() {
        assert_eq!(std::mem::offset_of!(StubData, orig), 0x00);
        assert_eq!(std::mem::offset_of!(StubData, until), 0x08);
        assert_eq!(std::mem::offset_of!(StubData, now), 0x10);
        assert_eq!(std::mem::offset_of!(StubData, keep), 0x18);
        assert_eq!(std::mem::offset_of!(StubData, magic), 0x1C);
    }

    #[test]
    fn get_gamepad_state_stub_masks_nav_only_while_active() {
        unsafe extern "system" fn mock_ok(_reading: *mut c_void, st: *mut GamepadState) -> u8 {
            unsafe {
                (*st).buttons = GI_DPAD_UP | GI_DPAD_DOWN | GI_DPAD_LEFT | GI_DPAD_RIGHT | GI_A | GI_B | GI_Y | GI_X | GI_LB | GI_RB | GI_MENU;
                (*st).left_trigger = 0.75;
            }
            1
        }
        unsafe extern "system" fn mock_fail(_reading: *mut c_void, _st: *mut GamepadState) -> u8 {
            0
        }

        let (data, code) = make_stub(mock_ok as *const c_void).expect("stub allocation");
        assert_eq!(stub_at(code), Some(data));
        assert_eq!(orig_of(code), mock_ok as *const c_void);
        assert_eq!(stub_at(mock_ok as *const c_void), None);
        assert_eq!(orig_of(mock_ok as *const c_void), mock_ok as *const c_void);

        let wrapped: unsafe extern "system" fn(*mut c_void, *mut GamepadState) -> u8 =
            unsafe { std::mem::transmute(code) };

        // Inactive (until == 0): every button passes through.
        let mut st = GamepadState::default();
        assert_eq!(unsafe { wrapped(std::ptr::null_mut(), &mut st) }, 1);
        assert_ne!(st.buttons & GI_DPAD_UP, 0);
        assert_ne!(st.buttons & GI_A, 0);
        assert_ne!(st.buttons & GI_X, 0);
        assert_eq!(st.left_trigger, 0.75);

        // Active (until in the future): D-pad / A / B / X / Y / LB / RB are masked, others stay.
        let now = unsafe { GetTickCount64() };
        unsafe { (*data).until.store(now + 5_000, Ordering::Relaxed) };
        let mut st = GamepadState::default();
        assert_eq!(unsafe { wrapped(std::ptr::null_mut(), &mut st) }, 1);
        assert_eq!(st.buttons & NAV_BLOCK, 0);
        assert_eq!(st.buttons & GI_X, 0, "Favourites must not reach gameplay");
        assert_eq!(st.buttons & (GI_LB | GI_RB), 0, "Page jumps must not reach gameplay");
        assert_eq!(st.buttons, GI_MENU);
        assert_eq!(st.left_trigger, 0.75);

        // Expired (until <= now): every button passes through again.
        unsafe { (*data).until.store(now.saturating_sub(1), Ordering::Relaxed) };
        let mut st = GamepadState::default();
        assert_eq!(unsafe { wrapped(std::ptr::null_mut(), &mut st) }, 1);
        assert_ne!(st.buttons & GI_DPAD_UP, 0);
        assert_ne!(st.buttons & GI_B, 0);
        assert_ne!(st.buttons & GI_X, 0);

        // When orig returns false (0), the stub returns 0 and leaves state alone.
        let (data_fail, code_fail) = make_stub(mock_fail as *const c_void).expect("fail stub allocation");
        unsafe { (*data_fail).until.store(now + 5_000, Ordering::Relaxed) };
        let wrapped_fail: unsafe extern "system" fn(*mut c_void, *mut GamepadState) -> u8 =
            unsafe { std::mem::transmute(code_fail) };
        let mut st = GamepadState { buttons: GI_DPAD_UP, ..GamepadState::default() };
        assert_eq!(unsafe { wrapped_fail(std::ptr::null_mut(), &mut st) }, 0);
        assert_eq!(st.buttons, GI_DPAD_UP);
    }
}
