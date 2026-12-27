// Controller menu. The button layout matches WorldSmith by worldsmithh.
// PlayStation pads use the same positions: R1 is RB, Cross is A, Circle is B, Triangle is Y.
//
// Every gamepad Windows (or Wine/Proton) knows is read here:
//   - Sony DualSense / DualSense Edge (054c:0ce6, 054c:0df2) over USB (report 0x01)
//     and Bluetooth (both boot report 0x01 and enhanced report 0x31, whose HID
//     descriptor is vendor-defined 0xFF00 so HidP_GetUsages cannot decode it).
//   - Sony DualShock 4 (054c:05c4, 054c:09cc, 054c:0ba0) over USB (report 0x01)
//     and Bluetooth (both boot report 0x01 and enhanced report 0x11).
//   - Nintendo Switch Pro / 8BitDo Switch mode (057e:2009) in both full report
//     mode (0x30 / 0x21 / 0x31) and simple Bluetooth HID mode (0x3F).
//   - Any other HID interface whose report descriptor declares a Gamepad or
//     Joystick collection (licensed PS pads like Victrix Pro BFG, generic
//     DirectInput pads, Nintendo pads, Wine/Proton virtual HID gamepads),
//     decoded through its own HID descriptor (HidP_*).
//
// Handles are probed with zero access first and opened GENERIC_READ + shared
// only, so the game/launcher's own reads, rumble, light bar, and adaptive
// triggers are never disturbed. Xbox pads and Steam's virtual pads also arrive
// through XInput (hotkey.rs), and machines with GameInput also feed gameinput.rs.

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
    HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS, HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData, HidP_GetCaps, HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps, HidP_Input, PHIDP_PREPARSED_DATA,
};
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};

const ERROR_IO_PENDING: u32 = 997;
const ERROR_IO_INCOMPLETE: u32 = 996;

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
static PROMPTS: AtomicU32 = AtomicU32::new(Family::XInput as u32);
static GAMEPADS: AtomicU32 = AtomicU32::new(0);
static ACTION_PENDING: AtomicBool = AtomicBool::new(false);
static WATCH_ACTIONS: AtomicBool = AtomicBool::new(false);

// Latch short taps between radio ticks without polling XInput on the script thread.
pub(crate) fn take_vehicle_action(seated: bool) -> bool {
    WATCH_ACTIONS.store(seated, Ordering::Relaxed);
    ACTION_PENDING.swap(false, Ordering::Relaxed) && seated
}

fn vehicle_action(mask: u32) -> bool {
    mask & (PAD_DPAD_UP | PAD_DPAD_DOWN | PAD_DPAD_LEFT | PAD_DPAD_RIGHT
        | PAD_A | PAD_B | PAD_X | PAD_Y | PAD_LB | PAD_RB | PAD_L3 | PAD_R3) != 0
}

#[test]
fn driving_triggers_do_not_interrupt_jam() {
    assert!(!vehicle_action(PAD_LT | PAD_RT));
    assert!(vehicle_action(PAD_RT | PAD_DPAD_LEFT));
    assert!(vehicle_action(PAD_LB | PAD_A));
}
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub(crate) fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    if !on {
        DRIVING.store(false, Ordering::Relaxed);
        crate::gameinput::unblock_game_pad();
    }
}

pub(crate) fn driving() -> bool {
    DRIVING.load(Ordering::Relaxed)
}

pub(crate) fn prompt_family() -> Option<Family> {
    driving().then(|| match PROMPTS.load(Ordering::Relaxed) {
        v if v == Family::Ps as u32 => Family::Ps,
        v if v == Family::Nintendo as u32 => Family::Nintendo,
        _ => Family::XInput,
    })
}

/// Hands control of the already-open menu to the gamepad immediately,
/// matching opening it with R1 (RB) + D-pad left.
pub(crate) fn engage() -> bool {
    if !enabled() {
        ENABLED.store(true, Ordering::Relaxed);
    }
    let was_driving = DRIVING.swap(true, Ordering::Relaxed);
    crate::gameinput::block_game_pad(300);
    if !was_driving {
        log!("pad: Engage Controller, the controller drives the menu");
    }
    !was_driving
}

pub(crate) fn hid_mask() -> u32 {
    GAMEPADS.load(Ordering::Relaxed)
}

pub fn start(g: crate::locate::Game) {
    let mut slot = THREAD.lock().unwrap_or_else(|p| p.into_inner());
    if slot.is_some() {
        return;
    }
    *slot = Some(std::thread::spawn(move || crate::guard("padmenu thread", || run(g))));
}

pub fn stop() {
    if let Some(t) = THREAD.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = t.join();
    }
    DRIVING.store(false, Ordering::Relaxed);
    GAMEPADS.store(0, Ordering::Relaxed);
    crate::gameinput::unblock_game_pad();
}

/// Treat the whole hat as one switch. Fire immediately, require a stable
/// neutral interval before a fresh press counts (blocking bounce and diagonal
/// rolls), and repeat only while the exact initial cardinal direction stays
/// cleanly held.
#[derive(Default)]
struct Dpad {
    locked: Option<u32>,
    can_repeat: bool,
    next_repeat: Option<Instant>,
    neutral_since: Option<Instant>,
}

const DPAD_MASK: u32 = PAD_DPAD_UP | PAD_DPAD_DOWN | PAD_DPAD_LEFT | PAD_DPAD_RIGHT;
const DPAD_RELEASE: Duration = Duration::from_millis(25);
const DPAD_REPEAT_DELAY: Duration = Duration::from_millis(420);
const DPAD_REPEAT_INTERVAL: Duration = Duration::from_millis(85);

impl Dpad {
    fn step(&mut self, held: u32, now: Instant, allow_repeat: bool) -> Option<(u32, bool)> {
        let hat = held & DPAD_MASK;
        let dir = [PAD_DPAD_UP, PAD_DPAD_DOWN, PAD_DPAD_LEFT, PAD_DPAD_RIGHT]
            .into_iter().find(|&d| hat & d != 0);
        let Some(dir) = dir else {
            self.neutral_since.get_or_insert(now);
            self.can_repeat = false;
            return None;
        };
        let released = self.neutral_since.take().is_some_and(|t| now.duration_since(t) >= DPAD_RELEASE);
        if self.locked.is_none() || released {
            self.locked = Some(dir);
            self.can_repeat = allow_repeat && hat == dir;
            self.next_repeat = Some(now + DPAD_REPEAT_DELAY);
            return Some((dir, false));
        }
        let locked = self.locked?;
        // A diagonal wobble, roll onto another axis, or chord modifier disarms
        // repeat until the hat returns cleanly to neutral.
        if !allow_repeat || hat != locked {
            self.can_repeat = false;
            return None;
        }
        if self.can_repeat && self.next_repeat.is_some_and(|t| now >= t) {
            self.next_repeat = Some(now + DPAD_REPEAT_INTERVAL);
            return Some((locked, true));
        }
        None
    }
}

/// Fires RB page-down only on a clean, short, unchorded release so holding RB
/// for RB + D-pad Left (open/close menu) or cancelling a hold never jumps first.
#[derive(Default)]
struct RbTap {
    pressed_at: Option<Instant>,
}

const RB_TAP_MAX: Duration = Duration::from_millis(350);

impl RbTap {
    fn reset(&mut self) {
        self.pressed_at = None;
    }

    fn update(&mut self, held: u32, down: u32, prev: u32, stale: u32, now: Instant) -> bool {
        if stale & PAD_RB != 0 {
            self.pressed_at = None;
            return false;
        }
        if down & PAD_RB != 0 {
            self.pressed_at = ((held & !PAD_RB) == 0).then_some(now);
        } else if held & PAD_RB != 0 {
            if (held & !PAD_RB) != 0 {
                self.pressed_at = None;
            }
        } else if prev & PAD_RB != 0 {
            return self.pressed_at.take().is_some_and(|t| now.duration_since(t) <= RB_TAP_MAX);
        }
        false
    }
}

fn dpad_key(dir: u32, repeat: bool) -> &'static str {
    match (dir, repeat) {
        (PAD_DPAD_UP, false) => "up",
        (PAD_DPAD_UP, true) => "pad-up-repeat",
        (PAD_DPAD_DOWN, false) => "down",
        (PAD_DPAD_DOWN, true) => "pad-down-repeat",
        (PAD_DPAD_LEFT, false) => "left",
        (PAD_DPAD_LEFT, true) => "pad-left-repeat",
        (_, false) => "right",
        (_, true) => "pad-right-repeat",
    }
}

fn needs_discovery(menu: bool, watch: bool, toggles: u64) -> bool {
    use crate::toggles::{JETPACK, NOCLIP};
    menu || watch || toggles & ((1 << NOCLIP) | (1 << JETPACK)) != 0
}

#[test]
fn discovery_sleeps_only_when_no_input_consumer_needs_it() {
    assert!(!needs_discovery(false, false, 0));
    assert!(!needs_discovery(false, false, 1 << crate::toggles::SPEEDO));
    assert!(needs_discovery(true, false, 0));
    assert!(needs_discovery(false, true, 0));
    assert!(needs_discovery(false, false, 1 << crate::toggles::NOCLIP));
    assert!(needs_discovery(false, false, 1 << crate::toggles::JETPACK));
}

fn run(g: crate::locate::Game) {
    let (mut prev, mut pads, mut scanned) = (0u32, Vec::<Box<Pad>>::new(), None::<Instant>);
    let mut rejected = std::collections::HashSet::<String>::new();
    let mut dpad = Dpad::default();
    let mut rb_tap = RbTap::default();
    // Buttons held when the open/close combo fired stay swallowed until they
    // are released, so the combo's own D-pad left does not also navigate.
    let mut stale = 0u32;
    let mut pad_count = usize::MAX;
    while crate::nap(Duration::from_millis(if driving() { 5 } else { 15 })) {
        // Preserve input for flight and radio actions even with controller
        // navigation disabled. Resume discovery immediately on demand.
        if !needs_discovery(enabled(), WATCH_ACTIONS.load(Ordering::Relaxed), crate::toggles::bits()) {
            scanned = None;
            pads.retain_mut(|pad| {
                if !pad.disconnected { return true; }
                close_pad(pad);
                false
            });
        } else if scanned.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            rescan(&mut pads, &mut rejected);
            // Engage Controller can happen before the first button press.
            if pads.len() != pad_count {
                let family = match pads.as_slice() {
                    [only] => only.family,
                    _ => Family::XInput,
                };
                PROMPTS.store(family as u32, Ordering::Relaxed);
            }
            scanned = Some(Instant::now());
            if pads.len() != pad_count {
                // One line per plug / unplug, so "the trainer never saw the
                // pad" is answerable from the log alone.
                log!("pad: {} gamepad interface(s) open (any pad Windows knows)", pads.len());
                pad_count = pads.len();
            }
            if enabled() {
                crate::gameinput::ensure_game_filter();
            }
        }
        // Keep draining existing handles so old reports cannot replay when
        // the menu is re-enabled. An empty list needs no focus query.
        let (hid, pressed) = if !pads.is_empty() && crate::game_focused() { read_pads(&mut pads) } else { (0, None) };
        GAMEPADS.store(hid, Ordering::Relaxed);
        // Playback or seating may have changed during device discovery.
        let watch = WATCH_ACTIONS.load(Ordering::Relaxed);
        let held = if enabled() || watch { crate::hotkey::pad_mask() } else { 0 };
        if watch && vehicle_action(held) {
            ACTION_PENDING.store(true, Ordering::Relaxed);
        }
        if !enabled() {
            DRIVING.store(false, Ordering::Relaxed);
            crate::gameinput::unblock_game_pad();
            prev = 0;
            dpad = Dpad::default();
            rb_tap.reset();
            stale = 0;
            continue;
        }
        stale &= held;
        let was_held = prev;
        let down = held & !was_held & !stale;
        // Prefer physical HID edges over a duplicate virtual Xbox report.
        // A held button on an idle pad must not steal another pad's prompts.
        if let Some(family) = pressed.or_else(|| (down & !hid != 0).then_some(Family::XInput)) {
            PROMPTS.store(family as u32, Ordering::Relaxed);
        }
        prev = held;
        let now = Instant::now();
        let open = crate::menu::is_open();
        let welcome = crate::menu::welcome_open();
        let allow_repeat = driving() && (held & PAD_RB) == 0 && (stale & DPAD_MASK) == 0;
        let direction = dpad.step(held, now, allow_repeat);
        if held & PAD_RB != 0 && direction == Some((PAD_DPAD_LEFT, false)) {
            stale = held;
            rb_tap.reset();
            if welcome {
                crate::menu::pad_dismiss_welcome();
            }
            if open && driving() {
                crate::menu::remote("close");
                DRIVING.store(false, Ordering::Relaxed);
                // Short tail so releasing the close combo does not leak into the game.
                crate::gameinput::block_game_pad(180);
                log!("pad: R1 / RB + D-pad left closes the menu");
            } else {
                if !open {
                    crate::outfit::note_player(&g);
                    crate::menu::remote("open");
                }
                DRIVING.store(true, Ordering::Relaxed);
                crate::gameinput::block_game_pad(300);
                log!("pad: R1 / RB + D-pad left, the controller drives the menu");
            }
            continue;
        }
        if welcome && !open {
            rb_tap.reset();
            if down & (PAD_A | PAD_B) != 0 {
                stale = held;
                crate::menu::pad_dismiss_welcome();
                crate::gameinput::block_game_pad(180);
                log!("pad: A / B closed first-time help");
            }
            continue;
        }
        if driving() && !open {
            DRIVING.store(false, Ordering::Relaxed);
            rb_tap.reset();
            crate::gameinput::block_game_pad(180);
        }
        if !driving() {
            rb_tap.reset();
            continue;
        }
        crate::gameinput::block_game_pad(300);
        if let Some((dir, repeat)) = direction {
            if stale & dir == 0 {
                crate::menu::remote(dpad_key(dir, repeat));
            }
        }
        if down & PAD_LB != 0 {
            crate::menu::pad_page(false);
        }
        if rb_tap.update(held, down, was_held, stale, now) {
            crate::menu::pad_page(true);
        }
        if down & PAD_A != 0 {
            crate::menu::remote("run");
        }
        if down & PAD_X != 0 {
            crate::menu::pad_pin();
        }
        if down & PAD_Y != 0 {
            crate::menu::pad_top();
        }
        if down & PAD_B != 0 {
            crate::menu::pad_back();
        }
    }
    close_pads(&mut pads);
    GAMEPADS.store(0, Ordering::Relaxed);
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
    if enabled() {
        crate::gameinput::ensure_game_filter();
    }
    if !driving() {
        return;
    }
    crate::gameinput::block_game_pad(300);
    const DISABLE_CONTROL_ACTION: u64 = 0xf863_0943_0166_4992;
    for name in BLOCKED {
        crate::scriptthread::native(DISABLE_CONTROL_ACTION, &[0, u64::from(crate::garage::joaat(name)), 1]);
    }
}

/// Which de-facto button order a family wires into its descriptor. Buttons
/// 5-12 land the same everywhere; only the face buttons move.
#[derive(Clone, Copy, PartialEq, Debug, Hash)]
pub(crate) enum Family {
    XInput,
    Ps,
    Nintendo,
}

/// Raw-report protocol for controllers whose enhanced Bluetooth (or full-mode)
/// reports are vendor-defined in their HID descriptor and cannot be decoded
/// through HidP_GetUsages alone. Everything else uses the generic HID parser.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Protocol {
    DualSense,
    Ds4,
    SwitchPro,
    Generic,
}

fn protocol_of(vid: u16, pid: u16) -> Protocol {
    match (vid, pid) {
        // Sony DualSense, DualSense Edge.
        (0x054c, 0x0ce6 | 0x0df2) => Protocol::DualSense,
        // Sony DualShock 4 v1, v2, and DS4 USB Wireless Adapter.
        (0x054c, 0x05c4 | 0x09cc | 0x0ba0) => Protocol::Ds4,
        // Nintendo Switch Pro Controller (and 8BitDo / third-party pads in Switch Pro mode).
        (0x057e, 0x2009) => Protocol::SwitchPro,
        _ => Protocol::Generic,
    }
}

fn protocol_name(p: Protocol) -> &'static str {
    match p {
        Protocol::DualSense => "DualSense",
        Protocol::Ds4 => "DualShock 4",
        Protocol::SwitchPro => "Switch Pro",
        Protocol::Generic => "HID gamepad",
    }
}

fn family_of(vid: u16, pid: u16) -> Family {
    match vid {
        // Sony: DualShock 4 and DualSense, wired or Bluetooth.
        0x054c => Family::Ps,
        // Licensed PS pads under their own vendor id:
        // - Victrix Pro BFG Reloaded (PDP) in PS5 (0256) or PS4 (0257) mode
        // - Zeroplus / Brook PS4 adapters (0x0c12)
        // - Nacon / BigBen PS4 controllers (0x146b)
        // - Astro C40 TR (0x9886)
        0x0e6f if matches!(pid, 0x0256 | 0x0257) => Family::Ps,
        0x0c12 | 0x146b | 0x9886 => Family::Ps,
        // Nintendo pads: B A Y X around the face.
        0x057e => Family::Nintendo,
        // Everything else, Xbox-style, is the DirectInput / Wine de-facto.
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
    vid: u16,
    pid: u16,
    protocol: Protocol,
    handle: HANDLE,
    event: HANDLE,
    pending: bool,
    disconnected: bool,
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
    last_at: Option<Instant>,
}

/// A report older than this means the pad went quiet (unplugged, asleep);
/// its bits stop counting. Same freshness window Kerosene uses.
const STALE: Duration = Duration::from_millis(500);

/// Maximum queued reports drained per pad per tick so high-rate pads (250-1000 Hz)
/// never lag behind the HID driver's ring buffer.
const MAX_DRAIN: usize = 32;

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
        let mut detail = vec![0u32; (needed as usize).div_ceil(4)];
        detail[0] = 8u32;
        if unsafe { SetupDiGetDeviceInterfaceDetailW(list, &iface, detail.as_mut_ptr().cast(), needed, &mut needed, std::ptr::null_mut()) } == 0 {
            continue;
        }
        let max_chars = detail.len().saturating_sub(1) * 2;
        let path_len = ((needed as usize).saturating_sub(4) / 2).min(max_chars);
        let path = unsafe { std::slice::from_raw_parts(detail.as_ptr().add(1).cast::<u16>(), path_len) };
        let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
        out.push(String::from_utf16_lossy(&path[..end]).to_ascii_lowercase());
    }
    unsafe { SetupDiDestroyDeviceInfoList(list) };
    out
}

/// Open newly arrived interfaces and close gone ones, keeping every pad that
/// is still present — and its latched report — untouched. Stored behind Box
enum OpenPad {
    Opened(Box<Pad>),
    NotGamepad,
    Retry,
}

/// Scans HID interfaces, keeps live pads, drops disconnected ones, and skips
/// paths already confirmed not to be a gamepad/joystick until unplugged.
/// Pads are heap-allocated (`Box<Pad>`)
/// so pending OVERLAPPED pointers stay pinned in memory across Vec resizes.
fn rescan(pads: &mut Vec<Box<Pad>>, rejected: &mut std::collections::HashSet<String>) {
    let paths = hid_paths();
    pads.retain_mut(|p| {
        if !p.disconnected && paths.iter().any(|t| *t == p.path) {
            return true;
        }
        close_pad(p);
        false
    });
    rejected.retain(|p| paths.iter().any(|t| t == p));
    for text in paths {
        if pads.iter().any(|p| p.path == text) || rejected.contains(&text) {
            continue;
        }
        match open_pad(&text) {
            OpenPad::Opened(pad) => {
                log!(
                    "pad: opened {} ({:04x}:{:04x}, report {}B)",
                    protocol_name(pad.protocol),
                    pad.vid,
                    pad.pid,
                    pad.buf.len()
                );
                pads.push(pad);
            }
            OpenPad::NotGamepad => {
                rejected.insert(text);
            }
            OpenPad::Retry => {}
        }
    }
}

/// Probes one HID interface with zero access first (safe on keyboards, mice,
/// audio endpoints, and Wine/Proton), then opens it read-only + shared if it
/// is a gamepad or joystick collection.
fn open_pad(text: &str) -> OpenPad {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let probe = unsafe { CreateFileW(wide.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
    if probe.is_null() || probe == INVALID_HANDLE_VALUE {
        return OpenPad::Retry;
    }
    let mut attrs = HIDD_ATTRIBUTES { Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32, VendorID: 0, ProductID: 0, VersionNumber: 0 };
    let (vid, pid) = if unsafe { HidD_GetAttributes(probe, &mut attrs) } {
        (attrs.VendorID, attrs.ProductID)
    } else {
        (id_of(text, "vid_"), id_of(text, "pid_"))
    };
    let mut preparsed: PHIDP_PREPARSED_DATA = 0;
    if !unsafe { HidD_GetPreparsedData(probe, &mut preparsed) } {
        unsafe { CloseHandle(probe) };
        return OpenPad::Retry;
    }
    let mut caps = HIDP_CAPS::default();
    let caps_ok = unsafe { HidP_GetCaps(preparsed, &mut caps) } == HIDP_STATUS_SUCCESS;
    unsafe { CloseHandle(probe) };
    if !caps_ok {
        unsafe { HidD_FreePreparsedData(preparsed) };
        return OpenPad::Retry;
    }
    if caps.UsagePage != PAGE_GENERIC || (caps.Usage != USAGE_GAMEPAD && caps.Usage != USAGE_JOYSTICK) {
        unsafe { HidD_FreePreparsedData(preparsed) };
        return OpenPad::NotGamepad;
    }
    // Open read-only and shared so the game/launcher's own reads, rumble,
    // light bar, and adaptive triggers are never disturbed.
    let handle = unsafe { CreateFileW(wide.as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, std::ptr::null_mut()) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        unsafe { HidD_FreePreparsedData(preparsed) };
        return OpenPad::Retry;
    }
    let hat = find_axis(preparsed, caps.NumberInputValueCaps, PAGE_GENERIC, USAGE_HAT);
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if event.is_null() {
        unsafe {
            HidD_FreePreparsedData(preparsed);
            CloseHandle(handle);
        }
        return OpenPad::Retry;
    }
    OpenPad::Opened(Box::new(Pad {
        path: text.to_string(),
        vid,
        pid,
        protocol: protocol_of(vid, pid),
        handle,
        event,
        pending: false,
        disconnected: false,
        preparsed,
        hat,
        family: family_of(vid, pid),
        buf: vec![0u8; caps.InputReportByteLength.max(1) as usize],
        overlapped: unsafe { std::mem::zeroed() },
        last: 0,
        last_at: None,
    }))
}

/// The first value cap matching a usage, with its logical range.
fn find_axis(preparsed: PHIDP_PREPARSED_DATA, count: u16, page: u16, usage: u16) -> Option<Axis> {
    let mut caps = vec![HIDP_VALUE_CAPS::default(); count.max(1) as usize];
    let mut n = count.max(1);
    if unsafe { HidP_GetValueCaps(HidP_Input, caps.as_mut_ptr(), &mut n, preparsed) } != HIDP_STATUS_SUCCESS {
        return None;
    }
    let valid = (n as usize).min(caps.len());
    caps[..valid].iter().find(|vc| vc.UsagePage == page && !vc.IsRange && unsafe { vc.Anonymous.NotRange.Usage } == usage).map(|vc| Axis { page, usage, min: vc.LogicalMin, max: vc.LogicalMax })
}

fn close_pad(pad: &mut Pad) {
    unsafe {
        if pad.pending {
            CancelIoEx(pad.handle, &pad.overlapped);
            let mut got = 0u32;
            GetOverlappedResult(pad.handle, &pad.overlapped, &mut got, 1);
            pad.pending = false;
        }
        HidD_FreePreparsedData(pad.preparsed);
        CloseHandle(pad.event);
        CloseHandle(pad.handle);
    }
}

fn close_pads(pads: &mut Vec<Box<Pad>>) {
    for mut pad in pads.drain(..) {
        close_pad(&mut pad);
    }
}

fn read_pads(pads: &mut [Box<Pad>]) -> (u32, Option<Family>) {
    let mut mask = 0u32;
    let mut pressed = None;
    let now = Instant::now();
    for pad in pads {
        if pad.disconnected {
            continue;
        }
        let previous = pad.last;
        // Drain up to MAX_DRAIN queued reports so high-polling pads (250-1000 Hz)
        // always reflect the latest input rather than lagging in the HID queue.
        for _ in 0..MAX_DRAIN {
            if pad.pending {
                if unsafe { WaitForSingleObject(pad.event, 0) } != WAIT_OBJECT_0 {
                    break;
                }
                let mut n = 0u32;
                let got = unsafe { GetOverlappedResult(pad.handle, &pad.overlapped, &mut n, 0) };
                if got == 0 {
                    if unsafe { windows_sys::Win32::Foundation::GetLastError() } == ERROR_IO_INCOMPLETE {
                        break;
                    }
                    pad.pending = false;
                    pad.disconnected = true;
                    break;
                }
                pad.pending = false;
                if let Some(m) = report_mask(pad, n) {
                    pad.last = m;
                    pad.last_at = Some(now);
                }
            }
            // Start the next overlapped read.
            unsafe { ResetEvent(pad.event) };
            pad.overlapped = unsafe { std::mem::zeroed() };
            pad.overlapped.hEvent = pad.event;
            let mut n = 0u32;
            let ok = unsafe { windows_sys::Win32::Storage::FileSystem::ReadFile(pad.handle, pad.buf.as_mut_ptr().cast(), pad.buf.len() as u32, &mut n, &mut pad.overlapped) };
            if ok != 0 {
                // Completed synchronously (another report was already queued).
                let len = if n > 0 { n } else { pad.buf.len() as u32 };
                if let Some(m) = report_mask(pad, len) {
                    pad.last = m;
                    pad.last_at = Some(now);
                }
                continue;
            }
            let err = unsafe { windows_sys::Win32::Foundation::GetLastError() };
            if err == ERROR_IO_PENDING {
                pad.pending = true;
                break;
            }
            // Device removed or handle invalidated; drop on next rescan.
            pad.disconnected = true;
            break;
        }
        // Between reports the last one stays in charge; a pad that went quiet
        // for half a second stops counting.
        if !pad.disconnected && pad.last_at.is_some_and(|t| now.saturating_duration_since(t) < STALE) {
            mask |= pad.last;
            if pad.last & !previous != 0 {
                pressed = Some(pad.family);
            }
        }
    }
    (mask, pressed)
}

/// Decodes one input report. Known protocols with vendor-defined Bluetooth
/// reports (DualSense, DS4, Switch Pro) are parsed from raw bytes first,
/// falling back to the generic HID descriptor parser (HidP_*) if the report
/// ID is unrecognized (e.g. Wine/Proton translated HID).
fn report_mask(pad: &Pad, len: u32) -> Option<u32> {
    let n = len as usize;
    if n == 0 || n > pad.buf.len() {
        return None;
    }
    let slice = &pad.buf[..n];
    match pad.protocol {
        Protocol::DualSense => {
            if let Some(m) = parse_sony(true, pad.buf.len(), slice) {
                return Some(m);
            }
        }
        Protocol::Ds4 => {
            if let Some(m) = parse_sony(false, pad.buf.len(), slice) {
                return Some(m);
            }
        }
        Protocol::SwitchPro => {
            if let Some(m) = parse_switch_pro(slice) {
                return Some(m);
            }
        }
        Protocol::Generic => {}
    }
    Some(report_mask_hidp(pad, len))
}

/// Trigger threshold for raw Sony reports, matching XInput / GameInput (60 of 255).
const RAW_TRIGGER_ON: u8 = 60;

/// PlayStation button bytes (b0 = hat + face buttons, b1 = shoulders/triggers/menu/sticks).
fn sony_buttons(b0: u8, b1: u8, lt: u8, rt: u8) -> u32 {
    let mut m = hat_bits(u32::from(b0 & 0x0f));
    if b0 & 0x10 != 0 { m |= PAD_X; }       // Square -> X
    if b0 & 0x20 != 0 { m |= PAD_A; }       // Cross  -> A
    if b0 & 0x40 != 0 { m |= PAD_B; }       // Circle -> B
    if b0 & 0x80 != 0 { m |= PAD_Y; }       // Triangle -> Y
    if b1 & 0x01 != 0 { m |= PAD_LB; }      // L1 -> LB
    if b1 & 0x02 != 0 { m |= PAD_RB; }      // R1 -> RB
    if b1 & 0x04 != 0 || lt > RAW_TRIGGER_ON { m |= PAD_LT; } // L2 -> LT
    if b1 & 0x08 != 0 || rt > RAW_TRIGGER_ON { m |= PAD_RT; } // R2 -> RT
    if b1 & 0x10 != 0 { m |= PAD_BACK; }    // Share / Create -> Back
    if b1 & 0x20 != 0 { m |= PAD_START; }   // Options -> Start
    if b1 & 0x40 != 0 { m |= PAD_L3; }
    if b1 & 0x80 != 0 { m |= PAD_R3; }
    m
}

/// Raw Sony DualSense / DualShock 4 report parser (USB and Bluetooth).
///
/// - DualSense USB (reportSize 64, report 0x01): payload at +1 -> l2=+4, r2=+5, b0=+7, b1=+8
/// - DualSense BT full (report 0x31):            payload at +2 -> l2=+4, r2=+5, b0=+7, b1=+8
/// - DualSense BT short (report 0x01, 78B):      DS4 layout at +1 -> b0=+4, b1=+5, l2=+7, r2=+8
/// - DualShock 4 USB / BT short (report 0x01):   DS4 layout at +1 -> b0=+4, b1=+5, l2=+7, r2=+8
/// - DualShock 4 BT full (report 0x11):          DS4 layout at +3 -> b0=+4, b1=+5, l2=+7, r2=+8
fn parse_sony(is_dualsense: bool, report_size: usize, buf: &[u8]) -> Option<u32> {
    if buf.len() < 10 {
        return None;
    }
    match buf[0] {
        0x01 => {
            if is_dualsense && report_size == 64 && buf.len() >= 11 {
                let p = &buf[1..];
                Some(sony_buttons(p[7], p[8], p[4], p[5]))
            } else {
                let p = &buf[1..];
                Some(sony_buttons(p[4], p[5], p[7], p[8]))
            }
        }
        0x11 if !is_dualsense && buf.len() >= 12 => {
            let p = &buf[3..];
            Some(sony_buttons(p[4], p[5], p[7], p[8]))
        }
        0x31 if is_dualsense && buf.len() >= 12 => {
            let p = &buf[2..];
            Some(sony_buttons(p[7], p[8], p[4], p[5]))
        }
        _ => None,
    }
}

/// Raw Nintendo Switch Pro / 8BitDo Switch-mode report parser.
/// Maps face buttons by position (bottom B -> A, right A -> B, left Y -> X, top X -> Y).
/// Handles both full reports (0x30 / 0x21 / 0x31) and simple Bluetooth HID reports (0x3F).
fn parse_switch_pro(buf: &[u8]) -> Option<u32> {
    if buf.len() < 12 {
        return None;
    }
    match buf[0] {
        0x30 | 0x21 | 0x31 => {
            let (r, mid, l) = (buf[3], buf[4], buf[5]);
            let mut m = 0u32;
            if l & 0x02 != 0 { m |= PAD_DPAD_UP; }
            if l & 0x01 != 0 { m |= PAD_DPAD_DOWN; }
            if l & 0x08 != 0 { m |= PAD_DPAD_LEFT; }
            if l & 0x04 != 0 { m |= PAD_DPAD_RIGHT; }
            if r & 0x04 != 0 { m |= PAD_A; }       // B (bottom) -> A
            if r & 0x08 != 0 { m |= PAD_B; }       // A (right)  -> B
            if r & 0x01 != 0 { m |= PAD_X; }       // Y (left)   -> X
            if r & 0x02 != 0 { m |= PAD_Y; }       // X (top)    -> Y
            if l & 0x40 != 0 { m |= PAD_LB; }      // L
            if r & 0x40 != 0 { m |= PAD_RB; }      // R
            if l & 0x80 != 0 { m |= PAD_LT; }      // ZL
            if r & 0x80 != 0 { m |= PAD_RT; }      // ZR
            if mid & 0x01 != 0 { m |= PAD_BACK; }  // Minus
            if mid & 0x02 != 0 { m |= PAD_START; } // Plus
            if mid & 0x08 != 0 { m |= PAD_L3; }
            if mid & 0x04 != 0 { m |= PAD_R3; }
            Some(m)
        }
        0x3f => {
            let (b1, b2) = (buf[1], buf[2]);
            let mut m = hat_bits(u32::from(buf[3]));
            if b1 & 0x01 != 0 { m |= PAD_A; }      // B -> A
            if b1 & 0x02 != 0 { m |= PAD_B; }      // A -> B
            if b1 & 0x04 != 0 { m |= PAD_X; }      // Y -> X
            if b1 & 0x08 != 0 { m |= PAD_Y; }      // X -> Y
            if b1 & 0x10 != 0 { m |= PAD_LB; }     // L
            if b1 & 0x20 != 0 { m |= PAD_RB; }     // R
            if b1 & 0x40 != 0 { m |= PAD_LT; }     // ZL
            if b1 & 0x80 != 0 { m |= PAD_RT; }     // ZR
            if b2 & 0x01 != 0 { m |= PAD_BACK; }   // Minus
            if b2 & 0x02 != 0 { m |= PAD_START; }  // Plus
            if b2 & 0x04 != 0 { m |= PAD_L3; }
            if b2 & 0x08 != 0 { m |= PAD_R3; }
            Some(m)
        }
        _ => None,
    }
}

/// One report, decoded through the pad's own HID descriptor.
fn report_mask_hidp(pad: &Pad, len: u32) -> u32 {
    let report = pad.buf.as_ptr();
    let mut mask = 0u32;
    // Buttons: the pressed list on the Button page.
    let mut usages = [0u16; 64];
    let mut count = usages.len() as u32;
    let status = unsafe { HidP_GetUsages(HidP_Input, PAGE_BUTTON, 0, usages.as_mut_ptr(), &mut count, pad.preparsed, report as *mut u8, len) };
    if status == HIDP_STATUS_SUCCESS {
        let valid = (count as usize).min(usages.len());
        for &usage in &usages[..valid] {
            mask |= button_bits(pad.family, usage);
        }
    }
    if let Some(h) = pad.hat {
        let mut value = 0u32;
        let status = unsafe { HidP_GetUsageValue(HidP_Input, h.page, 0, h.usage, &mut value, pad.preparsed, report, len) };
        if status == HIDP_STATUS_SUCCESS {
            mask |= hat_bits_with_min(value, h.min);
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

/// Normalizes a HID hat value using the descriptor's LogicalMin (0 on Sony/Xbox,
/// 1 on many DirectInput / Logitech / Wine HID pads where 1..=8 is up..up-left
/// and 0 or 9+ is released).
fn hat_bits_with_min(value: u32, logical_min: i32) -> u32 {
    if logical_min > 0 {
        let min = logical_min as u32;
        if value < min {
            return 0;
        }
        hat_bits(value - min)
    } else {
        hat_bits(value)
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
    fn victrix_face_buttons_follow_the_selected_mode() {
        for pid in [0x0256, 0x0257] {
            assert_eq!(protocol_of(0x0e6f, pid), Protocol::Generic);
            let family = family_of(0x0e6f, pid);
            // Square, Cross, Circle, Triangle in HID usage order.
            assert_eq!([1, 2, 3, 4].map(|u| button_bits(family, u)), [PAD_X, PAD_A, PAD_B, PAD_Y]);
        }
        assert_eq!(family_of(0x0e6f, 0x0258), Family::XInput);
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
    fn dpad_fires_once_per_press_even_with_lb() {
        let start = Instant::now();
        for dir in [PAD_DPAD_UP, PAD_DPAD_DOWN, PAD_DPAD_LEFT, PAD_DPAD_RIGHT] {
            let mut pad = Dpad::default();
            let mut press = |bits, ms| pad.step(bits, start + Duration::from_millis(ms), false);
            assert_eq!(press(dir | PAD_LB, 0), Some((dir, false)));
            assert_eq!(press(dir, 500), None);
            assert_eq!(press(dir | PAD_LB, 2000), None);
            assert_eq!(press(PAD_LB, 2005), None);
            assert_eq!(press(dir, 2040), Some((dir, false)));
        }
    }

    #[test]
    fn dpad_ignores_diagonal_rolls_and_brief_neutral_reports() {
        let start = Instant::now();
        let mut pad = Dpad::default();
        let mut press = |bits, ms| pad.step(bits, start + Duration::from_millis(ms), true);
        assert_eq!(press(PAD_DPAD_UP | PAD_DPAD_RIGHT, 0), Some((PAD_DPAD_UP, false)));
        assert_eq!(press(PAD_DPAD_RIGHT, 100), None);
        assert_eq!(press(PAD_DPAD_RIGHT, 600), None, "rolled axis must never start repeating");
        assert_eq!(press(0, 610), None);
        assert_eq!(press(PAD_DPAD_RIGHT, 625), None);
        assert_eq!(press(PAD_DPAD_RIGHT, 1200), None);
        assert_eq!(press(0, 1210), None);
        assert_eq!(press(0, 1230), None);
        assert_eq!(press(PAD_DPAD_LEFT, 1240), Some((PAD_DPAD_LEFT, false)));
    }

    #[test]
    fn dpad_repeats_clean_cardinal_hold_and_disarms_on_wobble() {
        let start = Instant::now();
        let mut pad = Dpad::default();
        let mut step = |bits, ms| pad.step(bits, start + Duration::from_millis(ms), true);
        assert_eq!(step(PAD_DPAD_DOWN, 0), Some((PAD_DPAD_DOWN, false)));
        assert_eq!(step(PAD_DPAD_DOWN, 410), None);
        assert_eq!(step(PAD_DPAD_DOWN, 420), Some((PAD_DPAD_DOWN, true)));
        assert_eq!(step(PAD_DPAD_DOWN, 490), None);
        assert_eq!(step(PAD_DPAD_DOWN, 505), Some((PAD_DPAD_DOWN, true)));
        // Diagonal wobble disarms repeat until a >=25 ms neutral release.
        assert_eq!(step(PAD_DPAD_DOWN | PAD_DPAD_RIGHT, 520), None);
        assert_eq!(step(PAD_DPAD_DOWN, 700), None);
        assert_eq!(step(0, 710), None);
        assert_eq!(step(PAD_DPAD_DOWN, 740), Some((PAD_DPAD_DOWN, false)));
        assert_eq!(dpad_key(PAD_DPAD_LEFT, true), "pad-left-repeat");
        assert_eq!(dpad_key(PAD_DPAD_UP, true), "pad-up-repeat");
        assert_eq!(dpad_key(PAD_DPAD_DOWN, true), "pad-down-repeat");
        assert_eq!(dpad_key(PAD_DPAD_RIGHT, true), "pad-right-repeat");
    }

    #[test]
    fn rb_tap_fires_only_on_clean_unchorded_release() {
        let start = Instant::now();
        let t = |ms| start + Duration::from_millis(ms);
        let mut rb = RbTap::default();
        // Clean tap: press then release within RB_TAP_MAX -> fires on release.
        assert!(!rb.update(PAD_RB, PAD_RB, 0, 0, t(0)));
        assert!(!rb.update(PAD_RB, 0, PAD_RB, 0, t(80)));
        assert!(rb.update(0, 0, PAD_RB, 0, t(140)));

        // Long hold (cancelled chord): never fires on release.
        assert!(!rb.update(PAD_RB, PAD_RB, 0, 0, t(500)));
        assert!(!rb.update(0, 0, PAD_RB, 0, t(950)));

        // Chorded with D-pad Left (open/close combo): never fires on release.
        assert!(!rb.update(PAD_RB, PAD_RB, 0, 0, t(1000)));
        assert!(!rb.update(PAD_RB | PAD_DPAD_LEFT, PAD_DPAD_LEFT, PAD_RB, 0, t(1050)));
        assert!(!rb.update(PAD_RB, 0, PAD_RB | PAD_DPAD_LEFT, 0, t(1100)));
        assert!(!rb.update(0, 0, PAD_RB, 0, t(1150)));

        // Stale RB left over from opening the menu: never fires on release.
        assert!(!rb.update(PAD_RB, 0, PAD_RB, PAD_RB, t(1200)));
        assert!(!rb.update(0, 0, PAD_RB, 0, t(1250)));
    }

    #[test]
    fn hat_supports_one_based_logical_min() {
        assert_eq!(hat_bits_with_min(0, 1), 0);
        assert_eq!(hat_bits_with_min(1, 1), PAD_DPAD_UP);
        assert_eq!(hat_bits_with_min(3, 1), PAD_DPAD_RIGHT);
        assert_eq!(hat_bits_with_min(5, 1), PAD_DPAD_DOWN);
        assert_eq!(hat_bits_with_min(7, 1), PAD_DPAD_LEFT);
        assert_eq!(hat_bits_with_min(9, 1), 0);
    }

    #[test]
    fn protocols_match_known_vid_pids() {
        assert_eq!(protocol_of(0x054c, 0x0ce6), Protocol::DualSense);
        assert_eq!(protocol_of(0x054c, 0x0df2), Protocol::DualSense);
        assert_eq!(protocol_of(0x054c, 0x05c4), Protocol::Ds4);
        assert_eq!(protocol_of(0x054c, 0x09cc), Protocol::Ds4);
        assert_eq!(protocol_of(0x054c, 0x0ba0), Protocol::Ds4);
        assert_eq!(protocol_of(0x057e, 0x2009), Protocol::SwitchPro);
        assert_eq!(protocol_of(0x0e6f, 0x0257), Protocol::Generic);
        assert_eq!(protocol_of(0x045e, 0x0b12), Protocol::Generic);
    }

    #[test]
    fn dualsense_usb_and_bluetooth_reports_decode_open_combo_and_face_buttons() {
        // DualSense USB (64B, report 0x01): payload at +1 -> b0 at [8], b1 at [9], l2 at [5], r2 at [6].
        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[8] = 6 | 0x20; // D-pad left (6) + Cross (0x20 -> PAD_A)
        usb[9] = 0x02;     // R1 (0x02 -> PAD_RB)
        assert_eq!(parse_sony(true, 64, &usb), Some(PAD_DPAD_LEFT | PAD_A | PAD_RB));

        // DualSense Bluetooth enhanced (78B, report 0x31): payload at +2 -> b0 at [9], b1 at [10], l2 at [6], r2 at [7].
        let mut bt_full = [0u8; 78];
        bt_full[0] = 0x31;
        bt_full[6] = 200; // L2 analog > 60 -> PAD_LT
        bt_full[9] = 6 | 0x40; // D-pad left (6) + Circle (0x40 -> PAD_B)
        bt_full[10] = 0x02;    // R1 (0x02 -> PAD_RB)
        assert_eq!(parse_sony(true, 78, &bt_full), Some(PAD_DPAD_LEFT | PAD_B | PAD_RB | PAD_LT));

        // DualSense Bluetooth boot/short (78B, report 0x01): DS4 layout at +1 -> b0 at [5], b1 at [6].
        let mut bt_short = [0u8; 78];
        bt_short[0] = 0x01;
        bt_short[5] = 0 | 0x80; // D-pad up (0) + Triangle (0x80 -> PAD_Y)
        bt_short[6] = 0x01;     // L1 (0x01 -> PAD_LB)
        assert_eq!(parse_sony(true, 78, &bt_short), Some(PAD_DPAD_UP | PAD_Y | PAD_LB));

        // Unrecognized report ID returns None so HidP_* fallback can try it.
        let unknown = [0x99u8; 64];
        assert_eq!(parse_sony(true, 64, &unknown), None);
    }

    #[test]
    fn ds4_usb_and_bluetooth_reports_decode() {
        // DS4 USB (64B, report 0x01): payload at +1 -> b0 at [5], b1 at [6].
        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[5] = 6 | 0x10; // D-pad left + Square (PAD_X)
        usb[6] = 0x02;     // R1 (PAD_RB)
        assert_eq!(parse_sony(false, 64, &usb), Some(PAD_DPAD_LEFT | PAD_X | PAD_RB));

        // DS4 Bluetooth full (78B, report 0x11): payload at +3 -> b0 at [7], b1 at [8].
        let mut bt = [0u8; 78];
        bt[0] = 0x11;
        bt[7] = 4 | 0x20; // D-pad down + Cross (PAD_A)
        bt[8] = 0x02;     // R1 (PAD_RB)
        assert_eq!(parse_sony(false, 78, &bt), Some(PAD_DPAD_DOWN | PAD_A | PAD_RB));
    }

    #[test]
    fn switch_pro_full_and_simple_reports_decode_by_position() {
        // Full mode (0x30): R + D-pad left + B (bottom -> A).
        let mut full = [0u8; 49];
        full[0] = 0x30;
        full[3] = 0x40 | 0x04; // R (PAD_RB) + B (PAD_A)
        full[5] = 0x08;        // D-pad left
        assert_eq!(parse_switch_pro(&full), Some(PAD_RB | PAD_A | PAD_DPAD_LEFT));

        // Simple BT mode (0x3F): R + D-pad left (hat 6) + X (top -> Y).
        let mut simple = [0u8; 12];
        simple[0] = 0x3f;
        simple[1] = 0x20 | 0x08; // R (PAD_RB) + X (PAD_Y)
        simple[3] = 6;           // D-pad left
        assert_eq!(parse_switch_pro(&simple), Some(PAD_RB | PAD_Y | PAD_DPAD_LEFT));
    }

}
