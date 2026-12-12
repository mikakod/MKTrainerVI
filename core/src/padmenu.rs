// Controller menu. The button layout matches WorldSmith by worldsmithh.
// PlayStation pads use the same positions: R1 is RB, Cross is A, Circle is B, Triangle is Y.
//
// Every gamepad Windows knows is read here: any HID interface whose report
// descriptor declares a Gamepad or Joystick collection is opened and decoded
// through that descriptor (HidP_*), so pads do not have to be listed by vendor
// id and report bytes do not need to be hard-coded. Sony-style, Xbox-style,
// licensed (Victrix) and generic DirectInput pads all parse the same way.
// Only the face buttons differ between controller families, and the menu
// reads them by position. Xbox pads and Steam's virtual pads also arrive
// through the XInput poll (hotkey.rs), and machines where Microsoft's
// GameInput service runs get every OS-known pad through gameinput.rs; this
// file is the fallback that needs nothing but the HID stack itself.

use crate::hotkey::{PAD_A, PAD_B, PAD_BACK, PAD_DPAD_DOWN, PAD_DPAD_LEFT, PAD_DPAD_RIGHT, PAD_DPAD_UP, PAD_L3, PAD_LB, PAD_LT, PAD_R3, PAD_RB, PAD_RT, PAD_START, PAD_X, PAD_Y};
use crate::log;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetHidGuid, HidD_GetPreparsedData, HidP_GetCaps, HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps, HidP_Input, HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS, PHIDP_PREPARSED_DATA,
};
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const ERROR_IO_PENDING: u32 = 997;

/// Usage page: Generic Desktop (sticks, hat, the Gamepad usage itself).
const PAGE_GENERIC: u16 = 0x01;
/// Usage page: Button (button 1..N on it).
const PAGE_BUTTON: u16 = 0x09;
/// Top-level usages we accept as a gamepad.
const USAGE_JOYSTICK: u16 = 0x04;
const USAGE_GAMEPAD: u16 = 0x05;
/// The D-pad hat switch.
const USAGE_HAT: u16 = 0x39;

static ENABLED: AtomicBool = AtomicBool::new(true);
static DRIVING: AtomicBool = AtomicBool::new(false);
static GAMEPADS: AtomicU32 = AtomicU32::new(0);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub(crate) fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    if !on {
        DRIVING.store(false, Ordering::Relaxed);
    }
}

pub(crate) fn driving() -> bool {
    DRIVING.load(Ordering::Relaxed)
}

pub(crate) fn hid_mask() -> u32 {
    GAMEPADS.load(Ordering::Relaxed)
}

pub fn start() {
    let mut slot = THREAD.lock().unwrap_or_else(|p| p.into_inner());
    if slot.is_some() {
        return;
    }
    *slot = Some(std::thread::spawn(run));
}

pub fn stop() {
    if let Some(t) = THREAD.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = t.join();
    }
    DRIVING.store(false, Ordering::Relaxed);
    GAMEPADS.store(0, Ordering::Relaxed);
}

const DELAY: Duration = Duration::from_millis(450);
const REPEAT: Duration = Duration::from_millis(160);
/// A direction has to stay released this long before the next press counts.
/// The hat can bounce (or wobble through a diagonal) for a report or two,
/// which used to read as several presses from one press.
const RELEASE: Duration = Duration::from_millis(90);

/// The one direction in charge. A held direction stays in charge, so a
/// diagonal wobble on the hat does not also fire the other axis.
fn dpad_dir(bits: u32, current: u32) -> Option<u32> {
    const ORDER: [u32; 4] = [PAD_DPAD_UP, PAD_DPAD_DOWN, PAD_DPAD_LEFT, PAD_DPAD_RIGHT];
    if bits & current != 0 {
        return Some(current);
    }
    ORDER.into_iter().find(|&d| (bits & d) != 0)
}

fn dpad_key(dir: u32) -> &'static str {
    match dir {
        PAD_DPAD_UP => "up",
        PAD_DPAD_DOWN => "down",
        PAD_DPAD_LEFT => "left",
        _ => "right",
    }
}

fn run() {
    let (mut prev, mut pads, mut scanned) = (0u32, Vec::new(), Instant::now() - Duration::from_secs(10));
    // D-pad state: the direction in charge, when it was last held, when the
    // next auto-repeat is due, and the last ten-row jump.
    let (mut dpad, mut dpad_at, mut repeat_at, mut page_at) = (0u32, Instant::now() - RELEASE, Instant::now(), Instant::now() - RELEASE);
    // Buttons held when the open/close combo fired stay swallowed until they
    // are released, so the combo's own D-pad left does not also navigate.
    let mut stale = 0u32;
    let mut pad_count = usize::MAX;
    while wait(Duration::from_millis(15)) {
        if scanned.elapsed() > Duration::from_secs(2) {
            rescan(&mut pads);
            scanned = Instant::now();
            if pads.len() != pad_count {
                // One line per plug / unplug, so "the trainer never saw the
                // pad" is answerable from the log alone.
                log!("pad: {} gamepad interface(s) open (any pad Windows knows)", pads.len());
                pad_count = pads.len();
            }
        }
        GAMEPADS.store(if crate::game_focused() { read_pads(&mut pads) } else { 0 }, Ordering::Relaxed);
        if !enabled() {
            DRIVING.store(false, Ordering::Relaxed);
            prev = 0;
            dpad = 0;
            stale = 0;
            continue;
        }
        let held = crate::hotkey::pad_mask();
        stale &= held;
        let down = held & !prev & !stale;
        prev = held;
        let now = Instant::now();
        let open = crate::menu::is_open();
        if held & PAD_RB != 0 && down & PAD_DPAD_LEFT != 0 {
            stale = held;
            if open && driving() {
                crate::menu::remote("close");
                DRIVING.store(false, Ordering::Relaxed);
                log!("pad: R1 / RB + D-pad left closes the menu");
            } else {
                if !open {
                    crate::menu::remote("open");
                }
                DRIVING.store(true, Ordering::Relaxed);
                log!("pad: R1 / RB + D-pad left, the controller drives the menu");
            }
            continue;
        }
        if driving() && !open {
            DRIVING.store(false, Ordering::Relaxed);
        }
        if !driving() {
            dpad = 0;
            continue;
        }
        // L1 (LB) + D-pad up / down jumps ten rows, like PgUp / PgDn.
        if held & PAD_LB != 0 {
            if down & PAD_DPAD_UP != 0 && now.duration_since(page_at) >= RELEASE {
                crate::menu::remote("pgup");
                page_at = now;
            } else if down & PAD_DPAD_DOWN != 0 && now.duration_since(page_at) >= RELEASE {
                crate::menu::remote("pgdn");
                page_at = now;
            }
            dpad = 0;
        } else {
            let bits = held & !stale & (PAD_DPAD_UP | PAD_DPAD_DOWN | PAD_DPAD_LEFT | PAD_DPAD_RIGHT);
            match dpad_dir(bits, dpad) {
                Some(d) if d == dpad => {
                    dpad_at = now;
                    if now >= repeat_at {
                        crate::menu::remote(dpad_key(d));
                        repeat_at = now + REPEAT;
                    }
                }
                Some(d) => {
                    // A new direction counts only after the old one has been
                    // released long enough to rule out a bouncing hat.
                    if dpad == 0 || now.duration_since(dpad_at) >= RELEASE {
                        crate::menu::remote(dpad_key(d));
                        dpad = d;
                        dpad_at = now;
                        repeat_at = now + DELAY;
                    }
                }
                None => {
                    if dpad != 0 && now.duration_since(dpad_at) >= RELEASE {
                        dpad = 0;
                    }
                }
            }
        }
        if down & PAD_A != 0 {
            crate::menu::remote("run");
        }
        if down & PAD_Y != 0 {
            crate::menu::remote("tab");
        }
        if down & PAD_B != 0 {
            crate::menu::pad_back();
        }
    }
    close_pads(&mut pads);
    GAMEPADS.store(0, Ordering::Relaxed);
}

fn wait(d: Duration) -> bool {
    let end = Instant::now() + d;
    while Instant::now() < end {
        if crate::stopping() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    !crate::stopping()
}

const BLOCKED: [&str; 16] = [
    "INPUT_FRONTEND_UP",
    "INPUT_FRONTEND_DOWN",
    "INPUT_FRONTEND_LEFT",
    "INPUT_FRONTEND_RIGHT",
    "INPUT_FRONTEND_ACCEPT",
    "INPUT_FRONTEND_CANCEL",
    "INPUT_FRONTEND_LB",
    "INPUT_FRONTEND_RB",
    "INPUT_SCRIPT_PAD_UP",
    "INPUT_SCRIPT_PAD_DOWN",
    "INPUT_SCRIPT_PAD_LEFT",
    "INPUT_SCRIPT_PAD_RIGHT",
    "INPUT_SCRIPT_RDOWN",
    "INPUT_SCRIPT_RRIGHT",
    "INPUT_PHONE",
    "INPUT_JUMP",
];

pub(crate) fn block_game_controls() {
    if !driving() {
        return;
    }
    const DISABLE_CONTROL_ACTION: u64 = 0xf863_0943_0166_4992;
    for name in BLOCKED {
        crate::scriptthread::native(DISABLE_CONTROL_ACTION, &[0, u64::from(crate::garage::joaat(name)), 1]);
    }
}

/// Which de-facto button order a family wires into its descriptor. Buttons
/// 5-12 land the same everywhere; only the face buttons move.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Family {
    XInput,
    Ps,
    Nintendo,
}

fn family_of(vid: u16, pid: u16) -> Family {
    match vid {
        // Sony: DualShock 4 and DualSense, wired or Bluetooth.
        0x054c => Family::Ps,
        // Licensed PS pads under their own vendor id, captured live: the
        // Victrix Pro BFG Reloaded (PDP) in PS4 mode numbers its buttons
        // Sony-style. Other PDP ids default to the Xbox order until one is
        // confirmed the same way.
        0x0e6f if pid == 0x0257 => Family::Ps,
        // Nintendo pads: B A Y X around the face.
        0x057e => Family::Nintendo,
        // Everything else, Xbox-style, is the DirectInput de-facto.
        _ => Family::XInput,
    }
}

/// A usages value the decoder reads: where it lives and its logical range.
#[derive(Clone, Copy)]
struct Axis {
    page: u16,
    usage: u16,
    min: i32,
    max: i32,
}

struct Pad {
    path: String,
    handle: HANDLE,
    event: HANDLE,
    pending: bool,
    preparsed: PHIDP_PREPARSED_DATA,
    hat: Option<Axis>,
    family: Family,
    buf: Vec<u8>,
    overlapped: OVERLAPPED,
    /// The last decoded report, held until the next one arrives. A pad only
    /// sends a report when its state changes (or at its own rate), so the
    /// mask must stay at the last report between reads — requiring a report
    /// to complete on the very tick we poll made held buttons flicker, which
    /// re-edged the open combo and drove the menu by itself.
    last: u32,
    last_at: Instant,
}

/// A report older than this means the pad went quiet (unplugged, asleep);
/// its bits stop counting. Same freshness window Kerosene uses.
const STALE: Duration = Duration::from_millis(500);

/// vid or pid out of an interface path ("vid_0e6f", "pid_0257").
fn id_of(path: &str, key: &str) -> u16 {
    path.split_once(key)
        .and_then(|(_, rest)| rest.get(..4))
        .and_then(|hex| u16::from_str_radix(hex, 16).ok())
        .unwrap_or(0)
}

/// Every HID interface path present right now (gamepad or not; open_pad
/// keeps only the gamepad collections).
fn hid_paths() -> Vec<String> {
    let mut guid = windows_sys::core::GUID::from_u128(0);
    unsafe { HidD_GetHidGuid(&mut guid) };
    let list = unsafe { SetupDiGetClassDevsW(&guid, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) };
    if list == 0 || list == -1 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut index = 0u32;
    loop {
        let mut iface = SP_DEVICE_INTERFACE_DATA { cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, InterfaceClassGuid: guid, Flags: 0, Reserved: 0 };
        if unsafe { SetupDiEnumDeviceInterfaces(list, std::ptr::null_mut(), &guid, index, &mut iface) } == 0 {
            break;
        }
        index += 1;
        let mut needed = 0u32;
        unsafe { SetupDiGetDeviceInterfaceDetailW(list, &iface, std::ptr::null_mut(), 0, &mut needed, std::ptr::null_mut()) };
        if needed < 8 || needed > 4096 {
            continue;
        }
        let mut detail = vec![0u8; needed as usize];
        detail[..4].copy_from_slice(&8u32.to_le_bytes());
        if unsafe { SetupDiGetDeviceInterfaceDetailW(list, &iface, detail.as_mut_ptr().cast(), needed, &mut needed, std::ptr::null_mut()) } == 0 {
            continue;
        }
        let path = unsafe { std::slice::from_raw_parts(detail[4..].as_ptr().cast::<u16>(), (detail.len() - 4) / 2) };
        let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
        out.push(String::from_utf16_lossy(&path[..end]).to_ascii_lowercase());
    }
    unsafe { SetupDiDestroyDeviceInfoList(list) };
    out
}

/// Open newly arrived interfaces and close gone ones, keeping every pad that
/// is still present — and its latched report — untouched. Closing and
/// reopening everything on each rescan used to drop all held bits for a tick,
/// which re-edged the open combo while it was held.
fn rescan(pads: &mut Vec<Pad>) {
    let paths = hid_paths();
    pads.retain_mut(|p| {
        if paths.iter().any(|t| *t == p.path) {
            return true;
        }
        close_pad(p);
        false
    });
    for text in paths {
        if pads.iter().any(|p| p.path == text) {
            continue;
        }
        if let Some(pad) = open_pad(&text) {
            pads.push(pad);
        }
    }
}

/// Opens one interface and keeps it only if it is a gamepad collection.
fn open_pad(text: &str) -> Option<Pad> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let mut handle = unsafe { CreateFileW(wide.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, std::ptr::null_mut()) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        // Another input stack (the game's own reads, GameInput, Steam) may
        // hold the pad for rumble writes already; reading alone still works,
        // and reading is all this menu does.
        handle = unsafe { CreateFileW(wide.as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, std::ptr::null_mut()) };
    }
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut preparsed: PHIDP_PREPARSED_DATA = 0;
    if !unsafe { HidD_GetPreparsedData(handle, &mut preparsed) } {
        unsafe { CloseHandle(handle) };
        return None;
    }
    let mut caps = HIDP_CAPS::default();
    if unsafe { HidP_GetCaps(preparsed, &mut caps) } != HIDP_STATUS_SUCCESS {
        unsafe {
            HidD_FreePreparsedData(preparsed);
            CloseHandle(handle);
        }
        return None;
    }
    if caps.UsagePage != PAGE_GENERIC || (caps.Usage != USAGE_GAMEPAD && caps.Usage != USAGE_JOYSTICK) {
        unsafe {
            HidD_FreePreparsedData(preparsed);
            CloseHandle(handle);
        }
        return None;
    }
    let hat = find_axis(preparsed, caps.NumberInputValueCaps, PAGE_GENERIC, USAGE_HAT);
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if event.is_null() {
        unsafe {
            HidD_FreePreparsedData(preparsed);
            CloseHandle(handle);
        }
        return None;
    }
    Some(Pad {
        path: text.to_string(),
        handle,
        event,
        pending: false,
        preparsed,
        hat,
        family: family_of(id_of(text, "vid_"), id_of(text, "pid_")),
        buf: vec![0u8; caps.InputReportByteLength.max(1) as usize],
        overlapped: unsafe { std::mem::zeroed() },
        last: 0,
        last_at: Instant::now() - STALE,
    })
}

/// The first value cap matching a usage, with its logical range.
fn find_axis(preparsed: PHIDP_PREPARSED_DATA, count: u16, page: u16, usage: u16) -> Option<Axis> {
    let mut caps = vec![HIDP_VALUE_CAPS::default(); count.max(1) as usize];
    let mut n = count.max(1);
    if unsafe { HidP_GetValueCaps(HidP_Input, caps.as_mut_ptr(), &mut n, preparsed) } != HIDP_STATUS_SUCCESS {
        return None;
    }
    caps[..n as usize].iter().find(|vc| vc.UsagePage == page && !vc.IsRange && unsafe { vc.Anonymous.NotRange.Usage } == usage).map(|vc| Axis { page, usage, min: vc.LogicalMin, max: vc.LogicalMax })
}

fn close_pad(pad: &Pad) {
    unsafe {
        if pad.pending {
            CancelIoEx(pad.handle, &pad.overlapped);
        }
        HidD_FreePreparsedData(pad.preparsed);
        CloseHandle(pad.event);
        CloseHandle(pad.handle);
    }
}

fn close_pads(pads: &mut Vec<Pad>) {
    for pad in pads.drain(..) {
        close_pad(&pad);
    }
}

fn read_pads(pads: &mut [Pad]) -> u32 {
    let mut mask = 0u32;
    let now = Instant::now();
    for pad in pads {
        if !pad.pending {
            pad.buf.iter_mut().for_each(|b| *b = 0);
            pad.overlapped = unsafe { std::mem::zeroed() };
            pad.overlapped.hEvent = pad.event;
            let ok = unsafe { windows_sys::Win32::Storage::FileSystem::ReadFile(pad.handle, pad.buf.as_mut_ptr().cast(), pad.buf.len() as u32, std::ptr::null_mut(), &mut pad.overlapped) };
            if ok == 0 && unsafe { windows_sys::Win32::Foundation::GetLastError() } == ERROR_IO_PENDING {
                pad.pending = true;
            }
        }
        if pad.pending && unsafe { WaitForSingleObject(pad.event, 0) } == WAIT_OBJECT_0 {
            let mut n = 0u32;
            unsafe { GetOverlappedResult(pad.handle, &pad.overlapped, &mut n, 0) };
            pad.pending = false;
            pad.last = report_mask(pad, n);
            pad.last_at = now;
        } else if !pad.pending {
            // A read that finished in place: the buffer holds a whole report.
            pad.last = report_mask(pad, pad.buf.len() as u32);
            pad.last_at = now;
        }
        // Between reports the last one stays in charge; a pad that went quiet
        // for half a second stops counting.
        if now.duration_since(pad.last_at) < STALE {
            mask |= pad.last;
        }
    }
    mask
}

/// One report, decoded through the pad's own descriptor.
fn report_mask(pad: &Pad, len: u32) -> u32 {
    if len == 0 || len > pad.buf.len() as u32 {
        return 0;
    }
    let report = pad.buf.as_ptr();
    let mut mask = 0u32;
    // Buttons: the pressed list on the Button page.
    let mut usages = [0u16; 64];
    let mut count = usages.len() as u32;
    let status = unsafe { HidP_GetUsages(HidP_Input, PAGE_BUTTON, 0, usages.as_mut_ptr(), &mut count, pad.preparsed, report as *mut u8, len) };
    if status == HIDP_STATUS_SUCCESS {
        for &usage in &usages[..count as usize] {
            mask |= button_bits(pad.family, usage);
        }
    }
    if let Some(h) = pad.hat {
        let mut value = 0u32;
        let status = unsafe { HidP_GetUsageValue(HidP_Input, h.page, 0, h.usage, &mut value, pad.preparsed, report, len) };
        if status == HIDP_STATUS_SUCCESS {
            mask |= hat_bits(value);
        }
    }
    mask
}

/// Button 1-12 to PAD_* bits. Buttons 5-12 are the same on every family;
/// only the face order moves.
fn button_bits(family: Family, usage: u16) -> u32 {
    match (family, usage) {
        (Family::XInput, 1) => PAD_A,
        (Family::XInput, 2) => PAD_B,
        (Family::XInput, 3) => PAD_X,
        (Family::XInput, 4) => PAD_Y,
        (Family::Ps, 1) => PAD_X,
        (Family::Ps, 2) => PAD_A,
        (Family::Ps, 3) => PAD_B,
        (Family::Ps, 4) => PAD_Y,
        (Family::Nintendo, 1) => PAD_B,
        (Family::Nintendo, 2) => PAD_A,
        (Family::Nintendo, 3) => PAD_Y,
        (Family::Nintendo, 4) => PAD_X,
        (_, 5) => PAD_LB,
        (_, 6) => PAD_RB,
        (_, 7) => PAD_LT,
        (_, 8) => PAD_RT,
        (_, 9) => PAD_BACK,
        (_, 10) => PAD_START,
        (_, 11) => PAD_L3,
        (_, 12) => PAD_R3,
        _ => 0,
    }
}

/// A hat switch position, 0-7 clockwise from up; anything else is released.
fn hat_bits(hat: u32) -> u32 {
    match hat {
        0 => PAD_DPAD_UP,
        1 => PAD_DPAD_UP | PAD_DPAD_RIGHT,
        2 => PAD_DPAD_RIGHT,
        3 => PAD_DPAD_DOWN | PAD_DPAD_RIGHT,
        4 => PAD_DPAD_DOWN,
        5 => PAD_DPAD_DOWN | PAD_DPAD_LEFT,
        6 => PAD_DPAD_LEFT,
        7 => PAD_DPAD_UP | PAD_DPAD_LEFT,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_map_by_position_for_each_family() {
        // Sony and licensed PS pads: 1 square, 2 cross, 3 circle, 4 triangle.
        assert_eq!(button_bits(Family::Ps, 1), PAD_X);
        assert_eq!(button_bits(Family::Ps, 2), PAD_A);
        assert_eq!(button_bits(Family::Ps, 3), PAD_B);
        assert_eq!(button_bits(Family::Ps, 4), PAD_Y);
        // Xbox-style DirectInput pads: 1 A, 2 B, 3 X, 4 Y.
        assert_eq!(button_bits(Family::XInput, 1), PAD_A);
        assert_eq!(button_bits(Family::XInput, 2), PAD_B);
        assert_eq!(button_bits(Family::XInput, 3), PAD_X);
        assert_eq!(button_bits(Family::XInput, 4), PAD_Y);
        // Nintendo pads: 1 B, 2 A, 3 Y, 4 X.
        assert_eq!(button_bits(Family::Nintendo, 1), PAD_B);
        assert_eq!(button_bits(Family::Nintendo, 2), PAD_A);
        assert_eq!(button_bits(Family::Nintendo, 3), PAD_Y);
        assert_eq!(button_bits(Family::Nintendo, 4), PAD_X);
        // Shoulders, triggers and stick presses agree on every family.
        for family in [Family::XInput, Family::Ps, Family::Nintendo] {
            assert_eq!(button_bits(family, 5), PAD_LB);
            assert_eq!(button_bits(family, 6), PAD_RB);
            assert_eq!(button_bits(family, 7), PAD_LT);
            assert_eq!(button_bits(family, 8), PAD_RT);
            assert_eq!(button_bits(family, 9), PAD_BACK);
            assert_eq!(button_bits(family, 10), PAD_START);
            assert_eq!(button_bits(family, 11), PAD_L3);
            assert_eq!(button_bits(family, 12), PAD_R3);
            assert_eq!(button_bits(family, 13), 0);
        }
    }

    #[test]
    fn families_follow_the_vendor() {
        assert_eq!(family_of(0x054c, 0x0ce6), Family::Ps);
        assert_eq!(family_of(0x054c, 0x05c4), Family::Ps);
        // The Victrix Pro BFG Reloaded on its dongle, captured live.
        assert_eq!(family_of(0x0e6f, 0x0257), Family::Ps);
        assert_eq!(family_of(0x0e6f, 0x1388), Family::XInput);
        assert_eq!(family_of(0x057e, 0x2006), Family::Nintendo);
        assert_eq!(family_of(0x045e, 0x0b12), Family::XInput);
    }

    #[test]
    fn interface_paths_carry_the_ids() {
        let path = "\\\\?\\hid#vid_0e6f&pid_0257&mi_03&col01#8&b1788e2&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(id_of(path, "vid_"), 0x0e6f);
        assert_eq!(id_of(path, "pid_"), 0x0257);
        assert_eq!(id_of("no ids here", "vid_"), 0);
    }

    #[test]
    fn the_hat_reads_eight_ways() {
        assert_eq!(hat_bits(0), PAD_DPAD_UP);
        assert_eq!(hat_bits(2), PAD_DPAD_RIGHT);
        assert_eq!(hat_bits(4), PAD_DPAD_DOWN);
        assert_eq!(hat_bits(6), PAD_DPAD_LEFT);
        assert_eq!(hat_bits(5), PAD_DPAD_DOWN | PAD_DPAD_LEFT);
        assert_eq!(hat_bits(8), 0);
        assert_eq!(hat_bits(15), 0);
    }

    #[test]
    fn the_dpad_keeps_one_direction() {
        assert_eq!(dpad_dir(PAD_DPAD_UP, 0), Some(PAD_DPAD_UP));
        // A diagonal wobble keeps whatever direction is already in charge.
        assert_eq!(dpad_dir(PAD_DPAD_UP | PAD_DPAD_RIGHT, PAD_DPAD_UP), Some(PAD_DPAD_UP));
        assert_eq!(dpad_dir(PAD_DPAD_RIGHT, PAD_DPAD_UP), Some(PAD_DPAD_RIGHT));
        assert_eq!(dpad_dir(0, PAD_DPAD_UP), None);
        assert_eq!(dpad_key(PAD_DPAD_DOWN), "down");
    }

}
