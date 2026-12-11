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
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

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

/// Same trigger pressure the XInput path takes (60 of 255).
const TRIGGER_ON: f32 = 60.0 / 255.0;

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
    let get_reading = unsafe {
        slot::<unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut *mut c_void) -> i32>(gi, 4)
    };
    let mut reading: *mut c_void = std::ptr::null_mut();
    let ok = unsafe { get_reading(gi, KIND_GAMEPAD, std::ptr::null_mut(), &mut reading) } == 0 && !reading.is_null();
    if ok {
        let release = unsafe { slot::<unsafe extern "system" fn(*mut c_void) -> u32>(reading, 2) };
        unsafe { release(reading) };
    }
    ok
}

/// One vtable slot off a COM object, as a typed function pointer.
///
/// # Safety
/// `slot` must be a valid method index for this interface.
unsafe fn slot<T>(obj: *mut c_void, index: usize) -> T {
    unsafe {
        let vt = *(obj as *const *const *const c_void);
        let fp = *(vt.add(index));
        assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*const c_void>());
        std::mem::transmute_copy(&fp)
    }
}

/// The current pad state as PAD_* bits, from every gamepad together. Cheap
/// enough to poll each tick: it is the same call a game loop makes.
pub(crate) fn gamepad_mask() -> u32 {
    let Some(gi) = create() else { return 0 };
    let get_reading = unsafe {
        slot::<unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut *mut c_void) -> i32>(gi.0, 4)
    };
    let mut reading: *mut c_void = std::ptr::null_mut();
    let mut mask = 0u32;
    if unsafe { get_reading(gi.0, KIND_GAMEPAD, std::ptr::null_mut(), &mut reading) } == 0
        && !reading.is_null()
    {
        let get_gamepad = unsafe { slot::<unsafe extern "system" fn(*mut c_void, *mut GamepadState) -> u8>(reading, 22) };
        let release = unsafe { slot::<unsafe extern "system" fn(*mut c_void) -> u32>(reading, 2) };
        let mut st = GamepadState::default();
        // bool returns arrive in AL only, so read the byte, not the word.
        if unsafe { get_gamepad(reading, &mut st) } != 0 {
            mask = mask_of(&st);
        }
        unsafe { release(reading) };
    }
    mask
}

fn mask_of(st: &GamepadState) -> u32 {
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
    if st.left_trigger > TRIGGER_ON {
        m |= PAD_LT;
    }
    if st.right_trigger > TRIGGER_ON {
        m |= PAD_RT;
    }
    m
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
        let m = mask_of(&st);
        assert_eq!(m, PAD_RB | PAD_DPAD_LEFT | PAD_A);
        // A centered stick and light triggers read as nothing.
        let idle = GamepadState::default();
        assert_eq!(mask_of(&idle), 0);
        let drifting = GamepadState { right_trigger: TRIGGER_ON, ..GamepadState::default() };
        assert_eq!(mask_of(&drifting), 0);
        let held = GamepadState { left_trigger: 0.5, right_trigger: 0.5, ..GamepadState::default() };
        assert_eq!(mask_of(&held), PAD_LT | PAD_RT);
    }
}
