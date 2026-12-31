
use crate::game::{player_ped, world_position};
use crate::lang::tr;
use crate::locate::Game;
use crate::log;
use crate::mem::read;
#[path = "profile_menu.rs"]
mod profile_menu;
use profile_menu::Item as ProfileItem;
#[path = "training_menu.rs"]
mod training_menu;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, GetKeyboardLayout, HKL, ToUnicodeEx};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(crate) static KEY_QUICK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub(crate) static KEY_OPEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x7a);
pub(crate) static KEY_ACT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x75);

const F_LO: u32 = 0x70;
const F_HI: u32 = 0x7b;

fn key_name(bind: u32) -> String {
    crate::hotkey::bind_name(bind)
}

fn all_keys() -> [&'static std::sync::atomic::AtomicU32; 42] {
    [
        &KEY_OPEN,
        &KEY_QUICK,
        &KEY_ACT,
        &crate::hotkey::KEY_FP,
        &crate::hotkey::KEY_NOCLIP,
        &crate::hotkey::KEY_HEAL,
        &crate::hotkey::KEY_REPAIR,
        &crate::hotkey::KEY_WAYPOINT,
        &crate::hotkey::KEY_WANTED,
        &crate::hotkey::KEY_AUTOPILOT,
        &crate::hotkey::KEY_GOD,
        &crate::hotkey::KEY_NEVER_WANTED,
        &crate::hotkey::KEY_ESCAPE,
        &crate::hotkey::KEY_WEAPONS,
        &crate::hotkey::KEY_SUMMON,
        &crate::hotkey::KEY_ESP,
        &crate::hotkey::KEY_NEXT_SONG,
        &crate::hotkey::KEY_PREV_SONG,
        &crate::hotkey::KEY_BOOST,
        &crate::hotkey::KEY_FREECAM,
        &crate::hotkey::KEY_HIDE_HUD,
        &crate::hotkey::KEY_SLOWMO,
        &crate::hotkey::KEY_OBJECTIVE,
        &crate::hotkey::KEY_FORWARD_50,
        &crate::hotkey::KEY_FLIP,
        &crate::hotkey::KEY_BRING_VEH,
        &crate::hotkey::KEY_WARP_LAST,
        &crate::hotkey::KEY_NEXT_STATION,
        &crate::hotkey::KEY_PREV_STATION,
        &crate::hotkey::KEY_RADIO_POWER,
        &crate::hotkey::KEY_CAPTURE_TRACK,
        &crate::hotkey::KEY_ARMOR,
        &crate::hotkey::KEY_INF_AMMO,
        &crate::hotkey::KEY_NO_RELOAD,
        &crate::hotkey::KEY_KILL_NEAR,
        &crate::hotkey::KEY_CLEAR_AREA,
        &crate::hotkey::KEY_NUKE_WP,
        &crate::hotkey::KEY_JETPACK,
        &crate::hotkey::KEY_GHOST_OBS,
        &crate::hotkey::KEY_SWITCH_LEAD,
        &crate::hotkey::KEY_SKIP_CP,
        &crate::hotkey::KEY_IGNITE,
    ]
}

pub(crate) fn is_bound(bind: u32) -> bool {
    bind != 0 && all_keys().iter().any(|k| k.load(Ordering::Relaxed) == bind)
}

fn advance_fkey(k: u32, optional: bool, fwd: bool) -> u32 {
    match (optional, fwd) {
        (true, true) => if k == 0 { F_LO } else if (F_LO..F_HI).contains(&k) { k + 1 } else { 0 },
        (true, false) => if k == 0 { F_HI } else if (F_LO + 1..=F_HI).contains(&k) { k - 1 } else { 0 },
        (false, true) => if (F_LO..F_HI).contains(&k) { k + 1 } else { F_LO },
        (false, false) => if (F_LO + 1..=F_HI).contains(&k) { k - 1 } else { F_HI },
    }
}

fn step_key(key: &std::sync::atomic::AtomicU32, others: &[&std::sync::atomic::AtomicU32], optional: bool, fwd: bool) -> u32 {
    let start = key.load(Ordering::Relaxed);
    let mut k = start;
    for _ in 0..32 {
        k = advance_fkey(k, optional, fwd);
        if k == 0 || others.iter().all(|o| std::ptr::eq(*o, key) || o.load(Ordering::Relaxed) != k) {
            key.store(k, Ordering::Relaxed);
            return k;
        }
        if k == start {
            break;
        }
    }
    start
}

fn key_bind(i: usize) -> Option<(&'static std::sync::atomic::AtomicU32, bool)> {
    Some(match i {
        92 => (&KEY_OPEN, false),
        234 => (&KEY_QUICK, true),
        93 => (&KEY_ACT, false),
        112 => (&crate::hotkey::KEY_FP, true),
        101 => (&crate::hotkey::KEY_NOCLIP, true),
        102 => (&crate::hotkey::KEY_HEAL, true),
        113 => (&crate::hotkey::KEY_REPAIR, true),
        103 => (&crate::hotkey::KEY_WAYPOINT, true),
        104 => (&crate::hotkey::KEY_WANTED, true),
        111 => (&crate::hotkey::KEY_AUTOPILOT, true),
        155 => (&crate::hotkey::KEY_GOD, true),
        156 => (&crate::hotkey::KEY_NEVER_WANTED, true),
        157 => (&crate::hotkey::KEY_ESCAPE, true),
        158 => (&crate::hotkey::KEY_WEAPONS, true),
        159 => (&crate::hotkey::KEY_SUMMON, true),
        160 => (&crate::hotkey::KEY_ESP, true),
        153 => (&crate::hotkey::KEY_NEXT_SONG, true),
        154 => (&crate::hotkey::KEY_PREV_SONG, true),
        188 => (&crate::hotkey::KEY_BOOST, true),
        189 => (&crate::hotkey::KEY_FREECAM, true),
        190 => (&crate::hotkey::KEY_HIDE_HUD, true),
        191 => (&crate::hotkey::KEY_SLOWMO, true),
        192 => (&crate::hotkey::KEY_OBJECTIVE, true),
        193 => (&crate::hotkey::KEY_FORWARD_50, true),
        194 => (&crate::hotkey::KEY_FLIP, true),
        195 => (&crate::hotkey::KEY_BRING_VEH, true),
        196 => (&crate::hotkey::KEY_WARP_LAST, true),
        197 => (&crate::hotkey::KEY_NEXT_STATION, true),
        198 => (&crate::hotkey::KEY_PREV_STATION, true),
        199 => (&crate::hotkey::KEY_RADIO_POWER, true),
        200 => (&crate::hotkey::KEY_CAPTURE_TRACK, true),
        201 => (&crate::hotkey::KEY_ARMOR, true),
        202 => (&crate::hotkey::KEY_INF_AMMO, true),
        203 => (&crate::hotkey::KEY_NO_RELOAD, true),
        285 => (&crate::hotkey::KEY_IGNITE, true),
        204 => (&crate::hotkey::KEY_KILL_NEAR, true),
        205 => (&crate::hotkey::KEY_CLEAR_AREA, true),
        206 => (&crate::hotkey::KEY_NUKE_WP, true),
        207 => (&crate::hotkey::KEY_JETPACK, true),
        208 => (&crate::hotkey::KEY_GHOST_OBS, true),
        209 => (&crate::hotkey::KEY_SWITCH_LEAD, true),
        210 => (&crate::hotkey::KEY_SKIP_CP, true),
        _ => return None,
    })
}

fn retarget(i: usize, fwd: bool) -> String {
    let Some((key, optional)) = key_bind(i) else { return String::new() };
    let name = ROOT.get(i).copied().unwrap_or("");
    format!("{}: {}", tr(name), key_name(step_key(key, &all_keys(), optional, fwd)))
}

fn request_unload() -> String {
    let Some(p) = crate::log::beside("unload.request") else { return "no folder to write the request".into() };
    if let Err(why) = crate::swap::prepare_unload() {
        return format!("{}: {}", tr("Unload cancelled"), crate::swap::return_reason(why));
    }
    if std::fs::write(&p, b"").is_err() {
        crate::swap::cancel_unload();
        return "could not write the request".into();
    }
    log!("menu: unload requested");
    if crate::nap(std::time::Duration::from_secs(4)) {
        let _ = std::fs::remove_file(&p);
        crate::swap::cancel_unload();
        return "this loader cannot unload: restart the game once with this build's loader".into();
    }
    tr("unloading").into()
}

fn next_key(key: &std::sync::atomic::AtomicU32, other: &std::sync::atomic::AtomicU32) -> u32 {
    step_key(key, &[other], false, true)
}
const NUM: [u16; 6] = [0x68, 0x62, 0x64, 0x66, 0x65, 0];
const ARROWS: [&[u16]; 6] = [&[0x26], &[0x28], &[0x25], &[0x27], &[0x0d], &[0x08]];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Key {
    Pin,
    Delete,
    Move(usize),
    Tab,
    Esc,
    Bksp,
    BkspRepeat,
    RunRepeat(usize),
    Char(char),
    PadAdd,
    PadDel,
    PadRepeat(usize, std::time::Instant),
    SlideRepeat(bool),
    Jump(i32),
}

// Skip Checkpoint must validate the objective at the original press, even
// when a previous action kept the worker busy before dequeue.
struct QueuedKey(Key, std::time::Instant);

impl QueuedKey {
    fn new(key: Key) -> Self {
        Self(key, std::time::Instant::now())
    }

    fn activation_time(&self) -> Option<std::time::Instant> {
        matches!(self.0, Key::Move(4 | 5)).then_some(self.1)
    }

    fn dequeue(self) -> Key {
        self.0
    }
}

static KEYS: Mutex<std::collections::VecDeque<QueuedKey>> = Mutex::new(std::collections::VecDeque::new());

// Keep a held direction from filling the queue behind a long-running spawn.
// Fresh taps are separate events and are never merged with a repeat.
fn queue_pad_repeat(q: &mut std::collections::VecDeque<QueuedKey>, dir: usize, now: std::time::Instant) {
    if q.is_empty() {
        q.push_back(QueuedKey::new(Key::PadRepeat(dir, now)));
    }
}

fn pending_key(key: Key, now: std::time::Instant) -> Option<Key> {
    let Key::PadRepeat(dir, at) = key else { return Some(key) };
    if now.saturating_duration_since(at) >= std::time::Duration::from_millis(170) { return None; }
    match dir {
        1 | 2 => Some(Key::Move(dir)),
        3 | 4 => Some(Key::SlideRepeat(dir == 4)),
        _ => None,
    }
}

#[test]
fn delayed_pad_repeats_are_bounded_and_do_not_displace_taps() {
    let mut q = std::collections::VecDeque::new();
    let now = std::time::Instant::now();
    for _ in 0..20 { queue_pad_repeat(&mut q, 2, now); }
    q.push_back(QueuedKey::new(Key::Move(5)));
    queue_pad_repeat(&mut q, 2, now);
    assert_eq!(q.len(), 2);
    let later = now + std::time::Duration::from_millis(1500);
    assert_eq!(pending_key(q.pop_front().unwrap().0, later), None);
    assert_eq!(pending_key(q.pop_front().unwrap().0, later), Some(Key::Move(5)));
    assert_eq!(pending_key(Key::PadRepeat(4, now), now), Some(Key::SlideRepeat(true)));
}

#[derive(Clone)]
struct Spot {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
    at: usize,
    search: bool,
    back: bool,
    slider_track: Option<(i32, i32)>,
}

#[derive(Clone, Copy)]
enum PointerClick {
    Left(i32, i32, std::time::Instant),
    Right(i32, i32),
}

enum PointerHit {
    Back,
    Left(Spot, i32, std::time::Instant),
    Miss,
}

static SPOTS: Mutex<Vec<Spot>> = Mutex::new(Vec::new());
static CARD_RECT: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);
static POINTER: Mutex<Option<(i32, i32)>> = Mutex::new(None);
static CLICK: Mutex<Option<PointerClick>> = Mutex::new(None);
static AIMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WHEEL_ACCUM: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TYPING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CAPTURING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CAPTURED: Mutex<Option<u32>> = Mutex::new(None);

pub(crate) fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

fn nav(vk: u16) -> Option<usize> {
    (0..6).find(|&k| (NUM[k] == vk && vk != 0) || ARROWS[k].contains(&vk)).map(|k| k + 1)
}

static DEAD_KEY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn allowed_text_char(c: char) -> bool {
    !c.is_control() && (c.is_alphanumeric() || matches!(c, ' ' | '-' | '\'' | '.' | '_'))
}

fn decode_text_units(units: &[u16]) -> ([char; 4], usize) {
    let mut out = ['\0'; 4];
    let mut len = 0;
    for c in char::decode_utf16(units.iter().copied()).filter_map(Result::ok) {
        if allowed_text_char(c) && len < out.len() {
            out[len] = c;
            len += 1;
        }
    }
    (out, len)
}

fn typing_control_key(vk: u16) -> Option<Key> {
    match vk {
        0x08 => Some(Key::Bksp),
        0x1b => Some(Key::Esc),
        0x09 => Some(Key::Tab),
        0x60..=0x69 => Some(Key::Char((b'0' + (vk - 0x60) as u8) as char)),
        0x6d => Some(Key::Char('-')),
        0x6e => Some(Key::Char('.')),
        0x21 => Some(Key::Jump(-10)),
        0x22 => Some(Key::Jump(10)),
        0x24 => Some(Key::Jump(i32::MIN)),
        0x23 => Some(Key::Jump(i32::MAX)),
        _ => nav(vk).map(Key::Move),
    }
}

unsafe fn active_layout() -> HKL {
    unsafe {
        let fg = GetForegroundWindow();
        let tid = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
        GetKeyboardLayout(tid)
    }
}

unsafe fn flush_dead_key() {
    if DEAD_KEY.swap(false, Ordering::Relaxed) {
        let state = [0u8; 256];
        let mut buf = [0u16; 8];
        unsafe {
            let _ = ToUnicodeEx(0x20, 0, state.as_ptr(), buf.as_mut_ptr(), buf.len() as i32, 0, active_layout());
        }
    }
}

unsafe fn translate_key(vk: u16, scan_code: u32, altgr: bool) -> ([char; 4], usize) {
    let mut state = [0u8; 256];
    let is_down = |k: i32| unsafe { (GetAsyncKeyState(k) as u16) & 0x8000 != 0 };
    if is_down(0xa0) {
        state[0xa0] = 0x80;
        state[0x10] = 0x80;
    }
    if is_down(0xa1) {
        state[0xa1] = 0x80;
        state[0x10] = 0x80;
    }
    if is_down(0x10) {
        state[0x10] = 0x80;
    }
    if altgr {
        state[0x11] = 0x80;
        state[0xa2] = 0x80;
        state[0x12] = 0x80;
        state[0xa5] = 0x80;
    }
    if unsafe { (GetKeyState(0x14) & 1) != 0 } {
        state[0x14] = 0x01;
    }
    if unsafe { (GetKeyState(0x90) & 1) != 0 } {
        state[0x90] = 0x01;
    }
    let mut buf = [0u16; 8];
    let n = unsafe { ToUnicodeEx(vk as u32, scan_code, state.as_ptr(), buf.as_mut_ptr(), buf.len() as i32, 0, active_layout()) };
    if n < 0 {
        DEAD_KEY.store(true, Ordering::Relaxed);
        return (['\0'; 4], 0);
    }
    DEAD_KEY.store(false, Ordering::Relaxed);
    if n > 0 {
        decode_text_units(&buf[..(n as usize).min(buf.len())])
    } else {
        (['\0'; 4], 0)
    }
}

fn key_of(vk: u16, typing: bool) -> Option<Key> {
    if typing {
        match vk {
            0x08 => return Some(Key::Bksp),
            0x1b => return Some(Key::Esc),
            0x20 => return Some(Key::Char(' ')),
            0x60..=0x69 => return Some(Key::Char((b'0' + (vk - 0x60) as u8) as char)),
            0x6d | 0xbd => return Some(Key::Char('-')),
            0x6e | 0xbe => return Some(Key::Char('.')),
            0xde => return Some(Key::Char('\'')),
            0x30..=0x39 | 0x41..=0x5a => return Some(Key::Char((vk as u8).to_ascii_lowercase() as char)),
            _ => {}
        }
    }
    match vk {
        0x51 if !typing => Some(Key::Pin),
        0x2e if !typing => Some(Key::Delete),
        0x09 => Some(Key::Tab),
        0x21 => Some(Key::Jump(-10)),
        0x22 => Some(Key::Jump(10)),
        0x24 => Some(Key::Jump(i32::MIN)),
        0x23 => Some(Key::Jump(i32::MAX)),
        _ => nav(vk).map(Key::Move),
    }
}

fn wheel_steps(accum: &std::sync::atomic::AtomicI32, delta: i16) -> i32 {
    if delta == 0 {
        return 0;
    }
    let total = accum.load(Ordering::Relaxed).saturating_add(i32::from(delta));
    let steps = (total / 120).clamp(-3, 3);
    accum.store(total - steps * 120, Ordering::Relaxed);
    steps
}

unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(|| unsafe { mouse_hook_inner(code, wp, lp) }) {
        Ok(r) => r,
        Err(_) => unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) },
    }
}

unsafe fn mouse_hook_inner(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && wp == WM_MOUSEWHEEL as usize && lp != 0 && AIMING.load(Ordering::Relaxed)
        && !crate::custom_radio::picking_folder() {
        let delta = unsafe { ((*(lp as *const MSLLHOOKSTRUCT)).mouseData >> 16) as i16 };
        let steps = wheel_steps(&WHEEL_ACCUM, delta);
        if steps != 0 && let Ok(mut q) = KEYS.try_lock() {
            let key = if steps > 0 { Key::Move(1) } else { Key::Move(2) };
            for _ in 0..steps.unsigned_abs() {
                if q.len() < 32 {
                    q.push_back(QueuedKey::new(key));
                }
            }
        }
        return 1;
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) }
}

unsafe extern "system" fn keyboard(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(|| unsafe { keyboard_inner(code, wp, lp) }) {
        Ok(r) => r,
        Err(_) => unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) },
    }
}

// Observe key-up even when focus or menu state changes between presses.
fn activation_repeat(held: &std::sync::atomic::AtomicU32, vk: u32, down: bool) -> bool {
    let bit = match vk {
        0x0d => 1, 0x27 => 2, 0x65 => 4, 0x66 => 8, 0x2e => 16,
        _ => return false,
    };
    if down {
        held.fetch_or(bit, Ordering::Relaxed) & bit != 0
    } else {
        held.fetch_and(!bit, Ordering::Relaxed);
        false
    }
}

fn keyboard_action(key: Key, repeat: bool) -> Option<Key> {
    match key {
        Key::Delete if repeat => None,
        Key::Move(k @ (4 | 5)) if repeat => Some(Key::RunRepeat(k)),
        _ => Some(key),
    }
}

unsafe fn keyboard_inner(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Observe releases even after the menu closes or focus moves elsewhere.
    static BACKSPACE_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let down = wp == WM_KEYDOWN as usize || wp == WM_SYSKEYDOWN as usize;
    let repeated = code == HC_ACTION as i32 && lp != 0
        && unsafe { (*(lp as *const KBDLLHOOKSTRUCT)).vkCode } == 0x08
        && BACKSPACE_DOWN.swap(down, Ordering::Relaxed);
    // Distinguish held activation keys from a second deliberate press.
    static RUN_DOWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let repeat_run = code == HC_ACTION as i32 && lp != 0
        && activation_repeat(&RUN_DOWN, unsafe { (*(lp as *const KBDLLHOOKSTRUCT)).vkCode }, down);
    let welcome = WELCOME.load(Ordering::Relaxed);
    let menu_open = OPEN.load(Ordering::Relaxed);
    if code == HC_ACTION as i32 && lp != 0 && (menu_open || welcome) && crate::game_focused() {
        let k = unsafe { &*(lp as *const KBDLLHOOKSTRUCT) };
        let (vk, typing) = (k.vkCode as u16, TYPING.load(Ordering::Relaxed));
        if welcome && !menu_open {
            if let Some(m) = key_of(vk, false).filter(|m| matches!(m, Key::Move(4) | Key::Move(5) | Key::Esc)) {
                if down && let Ok(mut q) = KEYS.try_lock() && q.len() < 32 {
                    q.push_back(QueuedKey::new(m));
                }
                if down {
                    return 1;
                }
            }
            return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) };
        }
        if repeated && down && !typing && k.flags & LLKHF_ALTDOWN == 0 {
            return 1;
        }
        if CAPTURING.load(Ordering::Relaxed) {
            if !crate::hotkey::is_modifier(vk) {
                if down {
                    let mods = crate::hotkey::current_mods();
                    let ctrl = mods & crate::hotkey::MOD_CTRL != 0;
                    let shift = mods & crate::hotkey::MOD_SHIFT != 0;
                    let alt = (k.flags & LLKHF_ALTDOWN != 0) || (mods & crate::hotkey::MOD_ALT != 0);
                    let bind = crate::hotkey::pack(vk, ctrl, shift, alt);
                    if let Ok(mut slot) = CAPTURED.try_lock()
                        && slot.is_none()
                    {
                        *slot = Some(bind);
                    }
                }
                return 1;
            }
            return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) };
        }
        let alt = k.flags & LLKHF_ALTDOWN != 0;
        if typing {
            let ralt = unsafe { (GetAsyncKeyState(0xa5) as u16) & 0x8000 != 0 };
            let ctrl = unsafe { ((GetAsyncKeyState(0xa2) as u16) | (GetAsyncKeyState(0xa3) as u16)) & 0x8000 != 0 };
            let altgr = ralt || (alt && ctrl);
            let plain_alt = alt && !altgr;
            let plain_ctrl = ctrl && !alt;
            if plain_alt || (0x70..=0x87).contains(&vk) || matches!(vk, 0x10..=0x12 | 0x14 | 0x5b | 0x5c | 0x90 | 0x91 | 0xa0..=0xa5) {
                return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) };
            }
            if let Some(m) = typing_control_key(vk) {
                if down && !matches!(m, Key::Char(_)) {
                    unsafe { flush_dead_key() };
                }
                let Some(m) = keyboard_action(m, repeat_run) else { return 1 };
                let m = if repeated { Key::BkspRepeat } else { m };
                if down && let Ok(mut q) = KEYS.try_lock() && q.len() < 32 {
                    q.push_back(QueuedKey::new(m));
                }
                return 1;
            }
            if down && !plain_ctrl {
                let (chars, len) = unsafe { translate_key(vk, k.scanCode, altgr) };
                if len > 0 && let Ok(mut q) = KEYS.try_lock() {
                    for &c in &chars[..len] {
                        if q.len() < 32 {
                            q.push_back(QueuedKey::new(Key::Char(c)));
                        }
                    }
                }
            }
            return 1;
        }
        unsafe { flush_dead_key() };
        if let Some(m) = key_of(vk, false).filter(|_| !alt) {
            let Some(m) = keyboard_action(m, repeat_run) else { return 1 };
            if down && let Ok(mut q) = KEYS.try_lock() && q.len() < 32 {
                q.push_back(QueuedKey::new(m));
            }
            if down || matches!(m, Key::Move(_)) {
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) }
}
const ROWS: usize = 12;
const MAX_ROWS: usize = 15;

fn list_window(count: usize) -> usize {
    // Compact only when it eliminates scrolling altogether.
    if count <= MAX_ROWS { count.max(ROWS) } else { ROWS }
}

fn scroll_start(first: usize, sel: usize, count: usize, win: usize) -> usize {
    // Keep two neighbours visible on each side without re-centring on every move.
    let margin = 2.min((win - 1) / 2);
    first.clamp(sel.saturating_sub(win - 1 - margin), sel.saturating_sub(margin))
        .min(count.saturating_sub(win))
}

fn row_height(win: usize, scaled_height: i32) -> i32 {
    // Divide the original list budget after scaling to avoid rounding past it.
    scaled_height * ROWS as i32 / win.max(ROWS) as i32
}
const CLASS: &str = "mktrainervi_menu";

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Prop,
    Building,
    Vehicle,
    Person,
    Song,
    Place,
    Weapon,
}

const CATALOG_COUNT: usize = Kind::Weapon as usize + 1;
const WEAPON_LIST: usize = 288;

impl Kind {
    fn action(self) -> usize {
        match self {
            Self::Prop => 0,
            Self::Building => 1,
            Self::Vehicle => 2,
            Self::Person => 45,
            Self::Song => 125,
            Self::Place => 212,
            Self::Weapon => WEAPON_LIST,
        }
    }
}

struct Entry {
    name: String,
    hash: u64,
    size: f32,
    path: Vec<String>,
}

#[derive(Clone)]
enum Row {
    Group(String, usize),
    RecentGroup(usize),
    Leaf(usize),
    Action(usize),
    Var(usize),
    VarGroup(&'static str, usize),
    Car(usize),
    Section(usize),
    Bond(usize),
    Profile(usize, ProfileItem),
    Training(training_menu::Item),
    Search,
    Slot(usize),
    Build(usize, usize),
    History(usize),
    Empty,
    Saved(usize),
    Track(usize),
    /// Saved Tracks page stepper (Left / Right); slots below are that page's ten.
    TrackPage,
    Active(crate::active_effects::Effect),
}

const SYNONYMS: &[(&str, &[&str])] = &[
    ("people", &["npc"]),
    ("person", &["npc"]),
    ("ped", &["npc"]),
    ("clothes", &["wardrobe", "clothing"]),
    ("clothing", &["wardrobe", "clothes"]),
    ("tuning", &["performance"]),
    ("handling", &["speed controls"]),
    ("fix", &["repair"]),
    ("capture", &["save current track"]),
    ("cash", &["wallet"]),
    ("engage", &["use controller now"]),
    ("switch", &["character models"]),
    ("defaults", &["reset"]),
    ("criminal", &["profile"]),
    ("profile", &["relationship"]),
    ("police", &["wanted", "suspect"]),
    ("active", &["cheats", "effects", "toggles"]),
    ("cheats", &["active effects", "turn off all cheats"]),
    ("cop", &["wanted", "suspect", "police"]),
    ("cops", &["wanted", "suspect", "police"]),
    ("stars", &["wanted", "suspect"]),
    ("car", &["vehicle"]),
    ("cars", &["vehicle"]),
    ("tp", &["teleport", "waypoint", "objective"]),
    ("teleport", &["waypoint", "objective", "forward", "position"]),
    ("money", &["cash", "bank", "wallet"]),
    ("health", &["heal", "god"]),
    ("invincible", &["god", "proof", "protections"]),
    ("noclip", &["fly"]),
    ("jiggle", &["physics"]),
    ("upgrades", &["tuning", "max out"]),
    ("tune", &["performance", "max out"]),
    ("skin", &["outfit", "person"]),
    ("color", &["colour", "vignette", "theme"]),
    ("colour", &["vignette", "theme"]),
    ("theme", &["color", "colour", "palette"]),
    ("fire", &["incendiary", "fireproof"]),
    ("bars", &["letterbox"]),
    ("filthy", &["dirt"]),
    ("dirty", &["dirt"]),
    ("stagger", &["knockdown"]),
    ("keys", &["hotkeys"]),
    ("run", &["sprint"]),
    ("transparent", &["ghost"]),
    ("die", &["killable"]),
    ("gamepad", &["controller"]),
    ("r1", &["controller"]),
    ("rb", &["controller"]),
    ("music", &["radio", "song", "score"]),
    ("score", &["music", "mission"]),
    // Bare "skip" and "track" also match mission actions and Remove Tracker.
    ("song", &["restart track", "current track", "saved tracks"]),
    ("seek", &["restart", "back 15s", "forward 15s"]),
    ("escape", &["wanted", "police"]),
    ("getaway", &["escape", "wanted"]),
    ("frame", &["report", "police"]),
    ("dj", &["radio", "skip station 30s"]),
    ("calendar", &["date", "clock"]),
    ("atmosphere", &["weather", "rain", "sea state"]),
    ("playback", &["next song", "restart", "station"]),
    ("library", &["find song", "saved tracks", "capture"]),
    ("smite", &["lightning"]),
    ("storm", &["weather", "sea state", "rain"]),
    ("wet", &["soak", "rain"]),
    ("diving", &["breath", "soak"]),
    ("face", &["mood", "facial"]),
];

fn rank(label: &str, section: &str, query: &str) -> Option<u8> {
    let hit = |hay: &str, w: &str| hay.contains(w) || SYNONYMS.iter().any(|(k, alts)| *k == w && alts.iter().any(|a| hay.contains(a)));
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        None
    } else if words.iter().all(|w| hit(label, w)) {
        Some(0)
    } else if words.iter().all(|w| hit(label, w) || hit(section, w)) {
        Some(1)
    } else {
        None
    }
}

fn search_hits<'a>(index: impl Iterator<Item = (&'a str, &'a str)>, query: &str) -> Vec<usize> {
    let q = query.to_lowercase();
    let mut v: Vec<(u8, usize)> = index.enumerate().filter_map(|(i, (l, s))| rank(l, s, &q).map(|r| (r, i))).collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

struct Found {
    section: Option<usize>,
    row: Row,
    hay: String,
    sec: String,
}

struct Search {
    text: String,
    hits: Vec<usize>,
    sel: usize,
    cat: Option<Kind>,
}

fn section_name(s: Option<usize>) -> &'static str {
    s.map_or(tr("Main menu"), |k| tr(SECTIONS[k].0))
}

fn build_index(m: &Menu) -> Vec<Found> {
    let mk = |section: Option<usize>, row: Row| {
        let words = || {
            let mut label = row_view(row_label(m, &row)).0.to_lowercase();
            if matches!(row, Row::Action(289 | 290)) {
                // The editor's child rows are generated only after selecting a character.
                use crate::training::Mode;
                use training_menu::Item::*;
                label.push_str(" gym max regular training");
                for item in [
                    Skill(0), Skill(1), Skill(2), Progress, Points, Workouts, Preset, Max, Library,
                    Attributes, Cap(0), Cap(1), FocusCap, Tracking(0), Tracking(1), Factor, Measure, Bonus,
                    Control(Mode::PreventDecay), Control(Mode::LockLevel), Control(Mode::Freeze), Stop,
                    Tools, History, Snapshots, Checks, Review, Commit, Discard,
                ] {
                    label.push(' ');
                    label.push_str(&item.name().to_lowercase());
                }
            }
            if matches!(row, Row::Action(291)) {
                label.push_str(" fitness dashboard progress controls");
            }
            if matches!(row, Row::Action(141)) {
                label.push(' ');
                label.push_str(&tr("No Rain").to_lowercase());
            }
            if matches!(row, Row::Action(CHAMS_VISIBLE_COLOUR..=CHAMS_WALL_BRIGHTNESS | CHAMS_EMISSION_STRENGTH)) {
                label.push(' ');
                label.push_str(&tr("Chams").to_lowercase());
            }
            if matches!(row, Row::Action(CHAMS_EMISSION | CHAMS_EMISSION_STRENGTH)) {
                label.push_str(" glow");
            }
            if matches!(row, Row::Action(CHAMS_TARGETS)) {
                for mode in crate::esp::chams::TARGETS {
                    label.push(' ');
                    label.push_str(&tr(mode).to_lowercase());
                }
                label.push_str(" civilians allies");
            }
            if matches!(row, Row::Action(CHAMS_WALL_COLOUR | CHAMS_WALL_BRIGHTNESS)) {
                label.push_str(" occluded occlusion");
            }
            // Include ancestors so searches like "settings theme" survive regrouping.
            let mut path = section_name(section).to_lowercase();
            let mut next = section.and_then(parent);
            while let Some(k) = next {
                path.push(' ');
                path.push_str(&section_name(Some(k)).to_lowercase());
                next = parent(k);
            }
            (label, path)
        };
        let (mut hay, mut sec) = words();
        if crate::lang::active() {
            let (h, s) = crate::lang::english(words);
            hay = format!("{hay} {h}");
            sec = format!("{sec} {s}");
        }
        Found { section, row, hay, sec }
    };
    let mut v: Vec<Found> = MAIN_ORDER.into_iter().map(|k| mk(None, Row::Section(k))).collect();
    v.push(mk(None, Row::Action(FAVOURITES)));
    v.push(mk(None, Row::Action(ACTIVE_EFFECTS)));
    let in_sub = |i: usize| SECTIONS[TOP..].iter().any(|x| x.2.contains(&i));
    let mut seen = std::collections::HashSet::new();
    for (k, (_, _, rows)) in SECTIONS.iter().enumerate() {
        v.extend(rows.iter().filter(|&&i| (k >= TOP || !in_sub(i)) && (i != UPDATE || crate::updater::has_update()) && seen.insert(i)).map(|&i| mk(Some(k), item_row(i))));
    }
    v
}

fn jump(sel: usize, n: usize, d: i32) -> usize {
    (sel as i64 + d as i64).clamp(0, n.saturating_sub(1) as i64) as usize
}

pub(crate) const TOGGLE: usize = 300;

const SUB: usize = 900;
const TOP: usize = 11;

/// Snapshot of the pre-restructure menu IA (kept for restore / diff).
#[allow(dead_code)]
const OLD_SECTIONS: [(&str, &str, &[usize]); 28] = [
    ("Player", "God Mode, Heal, Armor, Stamina, Focus, Run Speed, Strength, No Ragdoll, Protections, Movement, Camera & HUD", &[26, 29, 51, 28, TOGGLE + 3, 164, TOGGLE + 38, TOGGLE + 1, TOGGLE + 16, SUB + 11, SUB + 12, SUB + 13]),
    ("Vehicles", "Fix, Flip, Spawn, Bring, Lock, Delete; Garage, Tuning, Customization, Controls", &[30, 36, 2, 3, 10, 40, 4, 11, SUB + 15, SUB + 16, SUB + 17, SUB + 18]),
    ("Police", "Clear/Max/Never Wanted, Instant Escape, Wanted Difficulty, Random Cops, Heat, Frame Nearest, Police Ignore, Ignored by Everyone, Suspect Stars & Lock", &[23, 24, 87, 25, 133, 135, 136, 137, 134, TOGGLE + 9, TOGGLE + 17, 52, TOGGLE + 26]),
    ("Teleport", "Teleport to Waypoint or Objective, Nuke Waypoint, Teleport Forward, Up 20m, Saved Positions", &[9, 53, 74, 5, 279, 6, 7]),
    ("Weapons", "Give Weapons, Infinite Ammo, No Reload, Special Ammo, Weapons Anywhere", &[49, 27, TOGGLE, SUB + 14, TOGGLE + 24]),
    ("Money & Profile", "Give Cash, Wallet & Bank, No Wallet Limit, Relationship, Criminal Profiles", &[13, 85, TOGGLE + 30, 35, 86, 50, 65, 79]),
    ("World", "ESP, Weather, Time of Day, Date, Time Flow, Season, Rain, Wind, Sea State, Lightning, Slow Motion, Population & Chaos, Props & Buildings, Riot, Story", &[SUB + 25, 41, 31, 138, 139, 140, 141, 142, 143, 144, TOGGLE + 15, TOGGLE + 14, SUB + 22, SUB + 23, TOGGLE + 40, TOGGLE + 41, SUB + 24]),
    ("People", "Quick Pick, Spawn Person & Enemies, Copy Nearest, Saved People, Bodyguards, Nearby People", &[64, 45, 46, 44, 88, 99, 89, 63, 47, 66, 48, 61, 54]),
    ("Character", "Switch Jason / Lucia, Play as Nearest Person, Switch Model, Clothes, Body, Condition", &[76, 77, SUB + 19, SUB + 20, SUB + 21, SUB + 27]),
    ("Settings", "Controller, Prompts, Alt + Mouse, Streamer Mode, Clean Recording Mode, Menu Position, Language, Hotkeys, Reset Everything, Unload MKTrainerVI", &[114, 115, 183, 116, 163, 42, 98, SUB + 26, 80, 91]),
    ("Radio", "Station, Now Playing, Duration, Next / Previous Song, Restart, Next / Previous Station, Skip 30s, Seek, Find Song, Saved Tracks, Radio On / Off, Freeze, Repeat, Nearest Car Radio", &[117, 120, 151, 124, 150, 121, 118, 119, 130, 122, 123, 125, 126, 127, 128, 129, 131, 132]),
    ("Protections", "Bulletproof, Fireproof, Explosion-Proof, No Knockdown, No Fall Damage", &[TOGGLE + 19, TOGGLE + 20, TOGGLE + 4, TOGGLE + 18, TOGGLE + 2]),
    ("Movement", "Noclip, Fly Speed, Return to Noclip Start, Fly (Jetpack)", &[TOGGLE + 23, 43, 100, TOGGLE + 39]),
    ("Camera & HUD", "First Person, Free Camera, Hide HUD, Ghost Mode, Ghost Observer, Remove Letterbox, Vignette", &[TOGGLE + 29, TOGGLE + 35, TOGGLE + 36, TOGGLE + 33, 162, TOGGLE + 42, TOGGLE + 43]),
    ("Special Ammo", "Incendiary Ammo, Explosive Ammo", &[TOGGLE + 37, TOGGLE + 10]),
    ("Garage", "Summon Personal Vehicle, Call from Garage, Copy, Remove Owned Car, Remove Tracker, Autopilot to Waypoint", &[71, 34, 20, 21, 32, 72]),
    ("Tuning & Repair", "Max Out Upgrades, Boost Forward, Refuel, Infinite Fuel, Invincible, Auto-Repair, Unlimited Nitrous", &[33, 37, 38, TOGGLE + 21, TOGGLE + 11, TOGGLE + 12, TOGGLE + 7]),
    ("Customization", "Auto-Clean, Max Dirt, Randomize Looks, Paint & Finish, Unique Look, Variants & Upgrades, Dirt Colour", &[TOGGLE + 13, 39, 19, 14, 15, 18, 16, 17, 12]),
    ("Controls", "Toggle Engine, Lights, Toggle All Doors, Hazard Lights, Speedometer", &[67, 68, 69, 70, TOGGLE + 31]),
    ("Switch Model", "Play as Vicki, Play as Mandy, or Back to Yourself", &[81, 82, 78]),
    ("Clothes", "Remove or Restore All Clothes, Cycle Outfit, Remove Next Piece, Restore Last Piece", &[60, 90, 57, 58, 59]),
    ("Body", "Chest Physics, Butt Physics, Muscle, Weight, Body Type, Apply Body Shape", &[83, 84, 95, 94, 96, 97]),
    ("Population & Chaos", "People, Traffic, Aggressive Traffic, Kill Nearby NPCs, Ignite Nearby NPCs, Ignition Range, Clear Area, Reveal Map", &[TOGGLE + 5, TOGGLE + 6, TOGGLE + 34, 73, 283, 284, 75, 161]),
    ("Props & Buildings", "Browse and spawn Props and Buildings", &[0, 1]),
    ("Story", "Skip Checkpoint, Auto-Skip Checkpoint on Fail, Skip Cutscenes", &[62, TOGGLE + 28, TOGGLE + 27]),
    ("ESP", "ESP, ESP Range, ESP Box Style, Loot Style, ESP Colours, Box Proportions, ESP Labels", &[55, 56, 105, 106, 107, 108, 109]),
    ("Hotkeys", "Bind keys for Menu Toggle, Prompt Action, First Person, Noclip, Heal, Repair Car, Teleport to Waypoint, Clear Wanted, Autopilot", &[280, 92, 93, 112, 101, 102, 113, 103, 104, 111]),
    ("Condition", "Sweat, Soak, Facial Mood, Infinite Breath, Clean Up", &[145, 146, 147, 148, 149]),
];

/// Snapshot of the Radio tree before the Playback / Stations / Library reorder
/// (kept for restore / diff).
#[allow(dead_code)]
const OLD_RADIO: [(&str, &str, &[usize]); 3] = [
    ("Radio", "Station, Now Playing, Duration, Playback, Library, Radio On / Off, Freeze, Repeat, Nearest Car Radio", &[117, 120, 151, SUB + 29, SUB + 30, 128, 129, 131, 132]),
    ("Playback", "Next / Previous Song, Restart, Seek, Next / Previous Station, Skip Station 30s", &[124, 150, 121, 122, 123, 118, 119, 130]),
    ("Library", "Find Song, Capture Current Track, Saved Tracks", &[125, 126, 127]),
];

// Page IDs are saved in Favourites. Change display order without renumbering pages.
const MAIN_ORDER: [usize; TOP] = [0, 8, 1, 3, 4, 2, 5, 6, 7, 9, 10];
const SECTIONS: [(&str, &str, &[usize]); 63] = [
    // 0..10: main pages in stable ID order
    ("Player", "Manage health, abilities, movement and player protections.", &[26, 29, 51, TOGGLE + 16, 28, TOGGLE + 3, 148, TOGGLE + 38, TOGGLE + 1, SUB + 11, SUB + 12, SUB + 13]),
    ("Vehicles", "Spawn, repair and customize vehicles or manage your garage.", &[30, 36, 2, 229, 3, 10, 40, 22, SUB + 14, SUB + 16, SUB + 15, SUB + 49, SUB + 17, SUB + 52]),
    ("Police", "Control wanted levels, police behaviour and pursuits.", &[23, 24, 87, 25, 133, 137, SUB + 57, SUB + 58]),
    ("Teleport", "Travel to a waypoint, objective or saved location.", &[9, 53, SUB + 32, 7, 232, 231, PAUSE_SAFE_TELEPORT, 5, 279, 6, 74]),
    ("Weapons", "Choose a loadout and adjust ammo and reload settings.", &[WEAPON_LIST, 49, SUB + 29, 27, TOGGLE, TOGGLE + 37, TOGGLE + 10, TOGGLE + 24]),
    ("Money", "Check your balance or change your cash and bank funds.", &[85, 13, TOGGLE + 30, 281, 282, 35, 86]),
    ("World", "Change the weather, manage crowds, unlock doors and build scenes.", &[SUB + 26, SUB + 21, SUB + 53, SUB + 23, UNLOCK_NEARBY_DOORS, SUB + 44, 0, 1, SUB + 22, 161]),
    ("NPCs", "Spawn NPCs, manage bodyguards and direct nearby characters.", &[64, 45, 46, 44, 63, 89, 88, SUB + 30, 54, SUB + 59, SUB + 61, SUB + 35, SUB + 31, 99]),
    ("Character", "Switch characters and edit appearance or identity.", &[76, 77, 78, SAVE_GUARD_MORPHED, SUB + 18, SUB + 19, SUB + 20, SUB + 60, SUB + 25, SUB + 51]),
    ("Radio", "Find songs, control playback and manage your music library.", &[117, 120, 151, 125, SUB + 27, SUB + 34, SUB + 28, SUB + 43, 128, 286]),
    ("Settings", "Configure controls, appearance, language and shortcuts.", &[UPDATE, 98, SUB + 54, SUB + 55, SUB + 24, SUB + 56, SUB + 42, TURN_OFF_ALL_CHEATS, 80, 91]),
    // 11..20: player, vehicle and character tools
    ("Protections", "Bulletproof, Fireproof, Explosion-Proof, No Knockdown, No Fall Damage", &[TOGGLE + 19, TOGGLE + 20, TOGGLE + 4, TOGGLE + 18, TOGGLE + 2]),
    ("Movement", "Adjust ground speed, fly with Noclip or use the jetpack.", &[164, TOGGLE + 23, 43, 100, TOGGLE + 39]),
    ("Camera & HUD", "First Person, First Person in Vehicles, Free Camera, Hide HUD, Ghost Mode, Ghost Observer, Remove Letterbox, Vignette", &[TOGGLE + 29, TOGGLE + 44, TOGGLE + 35, TOGGLE + 36, TOGGLE + 33, 162, TOGGLE + 42, TOGGLE + 43]),
    ("Garage", "Summon Personal Vehicle, Call from Garage, Copy, Remove Owned Car, Remove Tracker", &[71, 34, 20, 21, 32]),
    ("Performance & Repair", "Max Out Upgrades, Refuel, Infinite Fuel, Invincible, Auto-Repair, Unlimited Nitrous", &[33, 38, TOGGLE + 21, TOGGLE + 11, TOGGLE + 12, TOGGLE + 7]),
    ("Customization", "Parts, liveries, paint, finishes, live preview, dirt and alternate looks", &[SUB + 47, SUB + 48, LIVE_PREVIEW, 14, 15, 19, 18, 12, TOGGLE + 13, 39, 16, 17]),
    ("Vehicle Controls", "Autopilot to Waypoint, Toggle Engine, Lights, Toggle All Doors, Hazard Lights, Speedometer", &[72, 67, 68, 69, 70, TOGGLE + 31]),
    ("Character Models", "Play as Vicki or Play as Mandy", &[81, 82]),
    ("Wardrobe", "Manage saved outfits and clothing. Character Look also works on the selected NPC.", &[230, 176, 60, 90]),
    ("Body", "Chest Physics, Butt Physics, Muscle, Weight, Body Type, Apply Body Shape", &[83, 84, 95, 94, 96, 97]),
    // 21..29: world, shortcuts, condition, radio and loadouts
    ("Population", "Adjust pedestrian and traffic density or enable aggressive driving.", &[TOGGLE + 5, TOGGLE + 6, TOGGLE + 34]),
    ("Story & Missions", "Skip Checkpoint, Complete Mission, Auto-Skip Checkpoint on Fail, Skip Cutscenes", &[62, COMPLETE_MISSION, TOGGLE + 28, TOGGLE + 27]),
    ("ESP", "Choose ESP targets, boxes and labels or highlight NPCs with Chams.", &[55, 56, 105, 106, 107, 108, 109, CHAMS, CHAMS_TARGETS, CHAMS_VISIBLE_COLOUR, CHAMS_VISIBLE_BRIGHTNESS, CHAMS_WALL_COLOUR, CHAMS_WALL_BRIGHTNESS, CHAMS_EMISSION, CHAMS_EMISSION_STRENGTH]),
    ("Hotkeys", "Menu Toggle, Prompt Action, First Person, Quick Menu, and 38 quick-binds grouped by Player, Camera & World, Vehicles, Teleport, Police & Combat, and Radio", &[280, 92, 93, 112, 234, SUB + 36, SUB + 37, SUB + 38, SUB + 39, SUB + 40, SUB + 41]),
    ("Condition", "Adjust sweat, wetness and facial expression or clean up.", &[145, 146, 147, 149]),
    ("Weather & Time", "Weather, Mission-Safe Weather, Time of Day, Hour, Minute, Sync to PC Clock, Date, Time Flow, Freeze Time, Slow Motion, Rain, Visual Mood, Distant Lights Blackout, Sea State, Lightning", &[41, MISSION_SAFE_WEATHER, 31, CLOCK_HOUR, CLOCK_MINUTE, SYNC_PC_CLOCK, 138, 139, TOGGLE + 15, TOGGLE + 14, 141, VISUAL_MOOD, MOOD_STRENGTH, DISTANT_LIGHTS_BLACKOUT, 143, 144]),
    ("Playback", "Next Song, Previous Song, Restart Track, Back 15s, Forward 15s, Repeat", &[124, 150, 121, 122, 123, 131]),
    ("Music Library", "Browse saved tracks or save the current track.", &[127, 126]),
    ("Loadouts", "Built-in presets and your saved loadouts (clear places, then give — nothing dropped)", &[165, 166, 167, UNDO_LAST_LOADOUT]),
    // 30..35: NPCs, locations and stations
    ("NPC Inspector", "Select an NPC, give commands or choose clothing from the catalog.", &[168, 169, SUB + 33]),
    ("Scenarios", "Play a scenario animation on you or the selected NPC", &[170, 171, 172, 173]),
    ("Known Locations", "Search or browse named places by region", &[212, 174, 175]),
    ("NPC Clothes Catalog", "Choose an item for the selected NPC. With no selection, a nearby NPC is used.", &[179, 177, 178]),
    ("Stations", "Next Station, Previous Station, Skip Station 30s, Freeze Station, Nearest Car Radio", &[118, 119, 130, 129, 132]),
    ("Bodyguards", "Choose the group size, spawn or dismiss bodyguards and manage their outfits.", &[66, 47, 48, 61]),
    // 36..41: hotkey categories
    ("Player & Movement", "Hotkeys for God Mode, Heal, Armor, Noclip, Fly (Jetpack), and Switch Jason / Lucia", &[155, 102, 201, 101, 207, 209]),
    ("Camera & World", "Hotkeys for Free Camera, Hide HUD, Ghost Observer, ESP, Slow Motion, and Skip Checkpoint", &[189, 190, 208, 160, 191, 210]),
    ("Vehicles", "Hotkeys for Repair Vehicle, Flip Upright, Boost Forward, Summon Personal Vehicle, Bring Nearest Vehicle, Warp Into Last Spawn, and Autopilot", &[113, 194, 188, 159, 195, 196, 111]),
    ("Teleport", "Hotkeys for Teleport to Waypoint, Teleport to Objective, Teleport Forward, and Nuke Waypoint", &[103, 192, 193, 206]),
    ("Police & Combat", "Hotkeys for Clear Wanted, Never Wanted, Instant Escape, Give Weapons, Infinite Ammo, No Reload, Kill Nearby NPCs, Ignite Nearby NPCs, and Clear Area", &[104, 156, 157, 158, 202, 203, 204, 285, 205]),
    ("Radio", "Hotkeys for Next Song, Previous Song, Next Station, Previous Station, Radio On / Off, and Save Current Track", &[153, 154, 197, 198, 199, 200]),
    // 42..43: about and custom radio
    ("About", "Version, Author, License, Default Hotkeys, Build, Credits, GitHub", &[213, 214, 215, 216, 217, 218, 219]),
    ("Custom Radio", "Source, Status, Volume, Headphones Mode, Equalizer, Spotify Alt-Tab Pause, Shuffle, Subfolders, Spatial Audio, Jam Style, Rescan Folder, Open Music Folder, Choose Music Folder", &[221, 297, 222, HEADPHONES_MODE, SUB + 62, SPOTIFY_ALT_TAB_PAUSE, 223, 224, 225, 228, 227, 298, 299]),
    // 44..46: scene editor
    ("Scene Editor", "Place objects with the camera, edit transforms and save scenes", &[236, 237, 238, 239, SUB + 45, 240, 241, 242, 243, SUB + 46, TOGGLE + 35, 246]),
    ("Object Transform", "Adjust position, rotation, precision and physics", &[266, 244, 245, 255, 257, 247, 249, 250, 251, 248, 252, 253, 254, 256, 265]),
    ("Scene Library", "Save, rename, load, share or clear editor objects", &[258, 259, 260, 261, COPY_SCENE_CODE, IMPORT_SCENE_CODE, 263, 262, 264]),
    // 47..49: vehicle tools
    ("Parts & Liveries", "Choose a slot and fit one part to the current vehicle", &[268, 269, 270, 271, 267]),
    ("Paint Studio", "Select an available colour or finish for the current vehicle", &[272, 273, 274, 275, RESTORE_ORIGINAL_PAINT, 267]),
    ("Speed Controls", "Set forward speed, brake instantly or boost the current vehicle.", &[278, 276, 277, 37]),

    ("", "", &[]), // reserved page ID
    // 51..53: profiles, spawned vehicles and chaos
    ("Identity & Profiles", "Set relationship status and the criminal profiles for Jason and Lucia.", &[50, 65, 79]),
    ("Spawned Vehicles", "Remove the last vehicle you spawned or clear all spawned vehicles.", &[4, 11]),
    ("Chaos", "Start a riot, change story NPC protection or affect nearby NPCs.", &[TOGGLE + 40, TOGGLE + 41, 73, 283, 284, 75]),
    // 54..56: settings
    ("Appearance", "Choose the menu theme, size, opacity, screen position, button icons, row descriptions and share codes.", &[187, 42, 181, 182, 287, ROW_DESCRIPTIONS_ACT, COPY_THEME_CODE, IMPORT_THEME_CODE]),
    ("Input & Controls", "Configure the controller, mouse and gameplay prompts.", &[114, 211, 183, 115, FIRST_TIME_HELP]),
    ("Recording & Privacy", "Manage Streamer Mode and Clean Recording Mode.", &[116, 163]),
    // 57..59: police and nearby NPCs
    ("Police Behaviour", "Adjust pursuit difficulty, random patrols and who ignores you.", &[135, 136, TOGGLE + 9, TOGGLE + 17]),
    ("Suspect Settings", "Set or lock suspect stars and frame the nearest NPC.", &[52, TOGGLE + 26, 134]),
    ("Nearby Outfits", "Targets the last NPC spawned within 10 m, otherwise the closest within 3 m.", &[57, 58, 59]),
    ("Fitness & Stats", "Review strength, cardio and focus for both characters. Keep a separate save before editing.", &[289, 290, 291]),
    ("Crowd Outfits", "Change clothing for nearby adult NPCs. Mission and story characters are excluded.", &[292, 293, 294, 295]),
    ("Equalizer", "10-band stereo equalizer presets and per-band gain controls for Custom Radio audio", &[EQ_PRESET, EQ_BAND_0, EQ_BAND_0 + 1, EQ_BAND_0 + 2, EQ_BAND_0 + 3, EQ_BAND_0 + 4, EQ_BAND_0 + 5, EQ_BAND_0 + 6, EQ_BAND_0 + 7, EQ_BAND_0 + 8, EQ_BAND_0 + 9, EQ_RESET]),
];

fn parent(k: usize) -> Option<usize> {
    SECTIONS.iter().position(|x| x.2.contains(&(SUB + k)))
}

fn chain(k: usize) -> Vec<usize> {
    let mut v = vec![k];
    while let Some(p) = parent(v[0]) {
        v.insert(0, p);
    }
    v
}

fn item_row(i: usize) -> Row {
    if i >= SUB { Row::Section(i - SUB) } else { Row::Action(i) }
}

const VAR_GROUPS: [&str; 4] = ["Designed looks", "Logos & decals", "Paint liveries", "Props & extras"];

fn var_group(v: &(String, u32, bool)) -> &'static str {
    if v.2 {
        VAR_GROUPS[0]
    } else if v.0.starts_with("decal: ") {
        VAR_GROUPS[1]
    } else if v.0.starts_with("paint: ") {
        VAR_GROUPS[2]
    } else {
        VAR_GROUPS[3]
    }
}

const ROOT: [&str; 300] = [
    "Props", "Buildings", "Spawn Vehicle", "Bring Nearest Vehicle", "Delete Last Spawned Vehicle", "Teleport Forward", "Teleport Up 20m", "Saved Positions", "(retired: Go to saved position)", "Teleport to Waypoint", "Warp Into Last Spawn", "Delete All Spawned Vehicles", "Dirt Colour", "Fill Wallet", "Next Paint Colour", "Next Paint Finish", "Respawn as Next Variant", "Respawn with Next Upgrade", "Next Unique Look", "Randomize Looks", "Copy Owned Car to Free Garage", "Remove Owned Car", "No Key Needed", "Clear Wanted Level & Heat", "Wanted Level +1", "Never Wanted",
    "God Mode", "Infinite Ammo", "Infinite Stamina", "Heal", "Repair Vehicle", "Time of Day",
    "Remove Tracker", "Max Out Upgrades", "Call Vehicle from Garage", "Fill Bank",
    "Flip Upright", "Boost Forward", "Refuel", "Max Dirt",
    "Lock", "Weather", "Menu Position", "Fly Speed",
    "Spawn NPC", "NPC Model", "Spawn Count", "Bodyguards", "Dismiss Bodyguards", "Give Weapons",
    "Relationship Status", "Armor", "Suspect Stars", "Teleport to Objective", "Nearby NPCs", "ESP", "ESP Range",
    "Cycle Nearby Outfit", "Remove Next NPC Item", "Restore Last NPC Item",
    "Remove All Clothes", "Bodyguards: No Clothes",
    "Skip Checkpoint", "Spawn Enemies",
    "Quick Pick", "Jason's Profile", "Bodyguard Count",
    "Toggle Engine", "Lights", "Toggle All Doors", "Hazard Lights",
    "Summon Personal Vehicle", "Autopilot to Waypoint",
    "Kill Nearby NPCs", "Nuke Waypoint", "Clear Area",
    "Switch Jason / Lucia", "Play as Nearest NPC", "Restore Original Character", "Lucia's Profile", "Reset Everything",
    "Play as Vicki", "Play as Mandy",
    "Chest Physics", "Butt Physics",
    "Wallet & Bank", "Empty Bank", "Max Wanted Level",
    "Copy Nearest NPC", "Saved NPCs",
    "Restore All Clothes",
    "Unload MKTrainerVI", "Menu Toggle", "Prompt Action",
    "Weight", "Muscle", "Body Type", "Apply Body Shape",
    "Language",
    "Delete Spawned NPCs", "Return to Noclip Start",
    "Noclip", "Heal", "Teleport to Waypoint", "Clear Wanted",
    "ESP Box Style", "Loot Style", "ESP Colours", "Box Proportions", "ESP Labels",
    "(retired)",
    "Autopilot", "First Person", "Repair Vehicle", "Controller", "Gameplay Prompts", "Streamer Mode",
    "Station", "Next Station", "Previous Station", "Now Playing", "Restart Track", "Back 15s", "Forward 15s",
    "Next Song", "Find Song", "Save Current Track", "Saved Tracks", "Radio On / Off", "Freeze Station",
    "Skip Station 30s", "Repeat", /* 131: was Music Only; now session-only loop */ "Nearest Car Radio",
    "Instant Escape", "Frame Nearest NPC", "Wanted Difficulty", "Random Cops", "Heat",
    "Date", "Time Flow", "(retired)", "Rain", "(retired)", "Sea State", "Lightning",
    "Sweat", "Soak", "Facial Mood", "Infinite Breath", "Clean Up",
    "Previous Song",
    "Duration",
    "(retired)",
    // 153..160: optional Hotkeys bind rows (labels mirror the actions they fire)
    "Next Song", "Previous Song", "God Mode", "Never Wanted", "Instant Escape", "Give Weapons", "Summon Personal Vehicle", "ESP",
    // 161..164
    "Reveal Map", "Ghost Observer", "Clean Recording Mode", "Run Speed",
    // 165..178
    "Weapon Loadout", "Save What I Carry", "Saved Loadout",
    "Selected NPC", "NPC Action",
    "Scenario Group", "Scenario", "Scenario Target", "Stop Scenario",
    "Location Region", "Named Location",
    "Character Look", "Category", "Clothing Item",
    // 179
    "Gender Filter",
    "(retired)",
    // 181..182: Appearance size & opacity
    "Menu Scale", "Menu Opacity",
    // 183
    "Alt + Mouse",
    "(retired)",
    "(retired)",
    "(retired)",
    // 187
    "Theme",
    // 188..=210: optional Hotkeys bind rows
    "Boost Forward", "Free Camera", "Hide HUD", "Slow Motion", "Teleport to Objective", "Teleport Forward",
    "Flip Upright", "Bring Nearest Vehicle", "Warp Into Last Spawn",
    "Next Station", "Previous Station", "Radio On / Off", "Save Current Track",
    "Armor", "Infinite Ammo", "No Reload", "Kill Nearby NPCs", "Clear Area", "Nuke Waypoint",
    "Fly (Jetpack)", "Ghost Observer", "Switch Jason / Lucia", "Skip Checkpoint",
    // 211
    "Use Controller Now",
    // 212
    "Find Location",
    // 213..=219: Settings > About (220 retired)
    "Version", "Author", "License", "Default Hotkeys", "Build", "Credits", "GitHub", "(retired)",
    // 221..=227: Radio > Custom Radio
    "Source", "Volume", "Shuffle", "Subfolders", "Spatial Audio", "(retired)", "Rescan Folder",
    // 228: Radio > Custom Radio > Jam Style
    "Jam Style",
    "Saved Vehicles", "Saved Outfits", "Undo Last Teleport", "Teleport History", "Favourites", "Quick Menu", "Restore Original Outfit",
    // 236..=266: editor commands
    "Add Prop", "Add Building", "Selected Object", "Select at Crosshair", "Duplicate Object", "Delete Object",
    "Undo Edit", "Redo Edit", "Move to Crosshair", "Freeze Object", "Place Distance", "Move Step", "Rotation Step",
    "Move X", "Move Y", "Move Z", "Pitch", "Roll", "Yaw", "Snap to Ground", "Reset Rotation", "Movement Axes",
    "Scene Slot", "Save Scene", "Load at Original Location", "Load at Crosshair", "Clear Scene", "Cancel Operation",
    "Delete Saved Scene", "Align to Camera", "Carry with Camera",
    "Load Current Vehicle", "Part Slot", "Part Choice", "Fit Part", "Restore Original Part",
    "Paint Colour", "Apply Colour", "Finish", "Apply Finish", "Target Speed", "Set Forward Speed", "Instant Brake",
    "Forward Distance", "Pause Gameplay Hotkeys", "Add to Bank", "Add Exact Amount to Bank",
    "Ignite Nearby NPCs", "Ignition Range", "Ignite Nearby NPCs",
    "Radio with Engine Off",
    "Button Icons",
    "Weapon List",
    "Jason's Training", "Lucia's Training", "Compare Characters",
    "Clothing Range", "Remove All Clothes", "Remove Next Piece", "Restore All Clothes",
    "(retired)",
    "Status", "Open Music Folder", "Choose Music Folder",
];

const PROMPT_STYLES: [&str; 4] = ["Auto", "PC", "PlayStation", "Xbox"];
static PROMPT_STYLE: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn prompt_style() -> &'static str {
    PROMPT_STYLES[PROMPT_STYLE.load(Ordering::Relaxed)]
}

pub(crate) fn set_prompt_style(value: &str) {
    let index = PROMPT_STYLES.iter().position(|name| name.eq_ignore_ascii_case(value)).unwrap_or(0);
    PROMPT_STYLE.store(index, Ordering::Relaxed);
}

fn step_prompt_style(next: bool) -> String {
    let index = step1(PROMPT_STYLE.load(Ordering::Relaxed) + 1, PROMPT_STYLES.len(), next) - 1;
    PROMPT_STYLE.store(index, Ordering::Relaxed);
    format!("{}: {}", tr(ROOT[287]), tr(PROMPT_STYLES[index]))
}

const MENU_SCALES: [u32; 7] = [80, 90, 100, 110, 120, 130, 140];
const MENU_SCALE_DEFAULT: usize = 2; // 100%
static MENU_SCALE: AtomicUsize = AtomicUsize::new(MENU_SCALE_DEFAULT);

pub(crate) fn menu_scale_pct() -> u32 {
    MENU_SCALES[MENU_SCALE.load(Ordering::Relaxed) % MENU_SCALES.len()]
}

pub(crate) fn set_menu_scale_pct(pct: u32) {
    let index = MENU_SCALES.iter().position(|&v| v == pct).unwrap_or(MENU_SCALE_DEFAULT);
    MENU_SCALE.store(index, Ordering::Relaxed);
}

fn step_menu_scale(fwd: bool) -> String {
    let index = step1(MENU_SCALE.load(Ordering::Relaxed) + 1, MENU_SCALES.len(), fwd) - 1;
    MENU_SCALE.store(index, Ordering::Relaxed);
    format!("{}: {}%", tr(ROOT[181]), MENU_SCALES[index])
}

const MENU_OPACITIES: [u32; 9] = [60, 65, 70, 75, 80, 85, 90, 95, 100];
const MENU_OPACITY_DEFAULT: usize = 6; // 90%
static MENU_OPACITY: AtomicUsize = AtomicUsize::new(MENU_OPACITY_DEFAULT);

pub(crate) fn menu_opacity_pct() -> u32 {
    MENU_OPACITIES[MENU_OPACITY.load(Ordering::Relaxed) % MENU_OPACITIES.len()]
}

pub(crate) fn set_menu_opacity_pct(pct: u32) {
    let index = MENU_OPACITIES.iter().position(|&v| v == pct).unwrap_or(MENU_OPACITY_DEFAULT);
    MENU_OPACITY.store(index, Ordering::Relaxed);
}

fn step_menu_opacity(fwd: bool) -> String {
    let index = step1(MENU_OPACITY.load(Ordering::Relaxed) + 1, MENU_OPACITIES.len(), fwd) - 1;
    MENU_OPACITY.store(index, Ordering::Relaxed);
    format!("{}: {}%", tr(ROOT[182]), MENU_OPACITIES[index])
}

static CLOTHING_RANGE: AtomicUsize = AtomicUsize::new(3);
const CLOTHING_STEPS: usize = 20;

fn clothing_metres() -> usize {
    (CLOTHING_RANGE.load(Ordering::Relaxed) + 1) * 5
}

fn step_clothing_range(next: bool) -> String {
    let index = step1(CLOTHING_RANGE.load(Ordering::Relaxed) + 1, CLOTHING_STEPS, next) - 1;
    CLOTHING_RANGE.store(index, Ordering::Relaxed);
    format!("{}: {} m", tr(ROOT[292]), clothing_metres())
}

const IGNITE_RANGES: [usize; 5] = [5, 10, 25, 50, 100];
const IGNITE_DEFAULT: usize = 3;
static IGNITE_PICK: AtomicUsize = AtomicUsize::new(IGNITE_DEFAULT);

pub(crate) fn ignite_metres() -> usize {
    IGNITE_RANGES[IGNITE_PICK.load(Ordering::Relaxed)]
}

fn ignite_index(metres: usize) -> usize {
    IGNITE_RANGES.iter().position(|&m| m == metres).unwrap_or(IGNITE_DEFAULT)
}

pub(crate) fn set_ignite_metres(metres: usize) {
    IGNITE_PICK.store(ignite_index(metres), Ordering::Relaxed);
}

fn step_ignite(next: bool) -> String {
    let index = step1(IGNITE_PICK.load(Ordering::Relaxed) + 1, IGNITE_RANGES.len(), next) - 1;
    IGNITE_PICK.store(index, Ordering::Relaxed);
    format!("{}: {} m", tr(ROOT[284]), IGNITE_RANGES[index])
}

#[test]
fn ignition_presets_and_fallback() {
    for (i, metres) in [5, 10, 25, 50, 100].into_iter().enumerate() {
        assert_eq!(IGNITE_RANGES[ignite_index(metres)], metres);
        assert_eq!(ignite_index(metres), i);
    }
    for invalid in [0, 20, 101, usize::MAX] {
        assert_eq!(IGNITE_RANGES[ignite_index(invalid)], 50);
    }
}

const DISTANCES: [usize; 8] = [1, 2, 5, 10, 20, 25, 50, 100];
const BANK_AMOUNTS: [i64; 8] = [100, 500, 1_000, 5_000, 10_000, 50_000, 100_000, 1_000_000];
static BANK_PICK: AtomicUsize = AtomicUsize::new(4);

fn bank_pick() -> i64 { BANK_AMOUNTS[BANK_PICK.load(Ordering::Relaxed)] }

fn step_bank(next: bool) -> String {
    let index = step1(BANK_PICK.load(Ordering::Relaxed) + 1, BANK_AMOUNTS.len(), next) - 1;
    BANK_PICK.store(index, Ordering::Relaxed);
    crate::wallet::dollars(bank_pick())
}

static DISTANCE: AtomicUsize = AtomicUsize::new(6);
pub(crate) static PAUSED_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn forward_metres() -> usize {
    DISTANCES[DISTANCE.load(Ordering::Relaxed)]
}

fn distance_index(metres: usize) -> usize {
    DISTANCES.iter().position(|&m| m == metres).unwrap_or(6)
}

pub(crate) fn set_forward_metres(metres: usize) {
    DISTANCE.store(distance_index(metres), Ordering::Relaxed);
}

fn step_distance(next: bool) -> String {
    let index = step1(DISTANCE.load(Ordering::Relaxed) + 1, DISTANCES.len(), next) - 1;
    DISTANCE.store(index, Ordering::Relaxed);
    format!("{}: {} m", tr(ROOT[279]), DISTANCES[index])
}

fn pause_label() -> String {
    format!("{}: {}", tr(ROOT[280]), tr(if PAUSED_KEYS.load(Ordering::Relaxed) { "on" } else { "off" }))
}

#[test]
fn forward_distance_presets() {
    for (i, metres) in DISTANCES.into_iter().enumerate() {
        assert_eq!(distance_index(metres), i);
        assert_eq!(step1(step1(i + 1, DISTANCES.len(), true), DISTANCES.len(), false), i + 1);
    }
    for invalid in [0, 101, usize::MAX] {
        assert_eq!(DISTANCES[distance_index(invalid)], 50);
    }
}

const GITHUB_URL: &str = "https://github.com/mikakod/MKTrainerVI";

fn about_version() -> &'static str {
    concat!("v", env!("CARGO_PKG_VERSION"))
}

fn about_default_keys() -> String {
    format!("{} / {}", key_name(crate::host::default_fp()), key_name(crate::host::default_act()))
}

fn about_build() -> &'static str {
    if cfg!(feature = "shipped") {
        "Shipped release"
    } else {
        "Dev build"
    }
}

fn open_url(url: &str, name: &str) -> String {
    let op = wide("open");
    let target = wide(url);
    let rc = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        )
    } as isize;
    if rc > 32 {
        log!("about: opened {url}");
        match name {
            "GitHub" => tr("Opened GitHub in browser").to_string(),
            "Releases" => tr("Opened Releases in browser").to_string(),
            _ => format!("Opened {name} in browser"),
        }
    } else {
        log!("about: ShellExecuteW({url}) failed ({rc})");
        format!("{}: {url}", tr("Could not open browser"))
    }
}

const QUICK_PICKS: [(&str, u64); 11] = [
    ("Mandy", 0x9546_0bfd_b390_7738),
    ("Vicki", 0x6307_3d1e_e4a0_783a),
    ("Cal", 0x78b2_6fde_4636_0cd8),
    ("Brian", 0xb691_2a80_ed6c_91a8),
    ("Dre'Quan", 0x7bec_e054_2858_499b),
    ("Stefanie", 0x8b25_fb11_bca9_0835),
    ("Armored SWAT", 0xe309_3586_4a8f_db5a),
    ("Bodyguard", 0x4c52_6f3b_ba2d_8444),
    ("Legendary bear", 0x0a96_439a_0064_36d6),
    ("Black panther", 0xc6e7_e492_66b1_ee9f),
    ("Two-headed gator", 0x16ce_7804_4eed_2b21),
];
static QUICK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) static CORNER: AtomicUsize = AtomicUsize::new(2);
const CORNERS: [&str; 4] = ["top left", "top right", "bottom left", "bottom right"];

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub name: &'static str,
    pub accent: u32,
    pub accent_dim: u32,
    pub warn: u32,
    pub warn_dim: u32,
    pub header_bg: u32,
    pub card_bg: u32,
    pub surface: u32,
    pub border: u32,
    pub text_hi: u32,
    pub text_row: u32,
    pub text_mid: u32,
    pub text_dim: u32,
}

pub(crate) static THEME: AtomicUsize = AtomicUsize::new(0);
pub(crate) const THEMES: [Palette; 7] = [
    // Default: matches the obsidian & mint menu logo.
    Palette {
        name: "Obsidian & Mint",
        accent: 0x3ce8b5,
        accent_dim: 0x172b2a,
        warn: 0xff6b7a,
        warn_dim: 0x2d1720,
        header_bg: 0x131822,
        card_bg: 0x0e1117,
        surface: 0x171d29,
        border: 0x2a3344,
        text_hi: 0xf3f6fa,
        text_row: 0xd9e0ec,
        text_mid: 0x9aa6ba,
        text_dim: 0x67748a,
    },
    // Deep ocean navy with electric aqua-cyan.
    Palette {
        name: "Abyssal Teal",
        accent: 0x38d9f5,
        accent_dim: 0x132b38,
        warn: 0xff6b7a,
        warn_dim: 0x2e1722,
        header_bg: 0x0f1a26,
        card_bg: 0x0a121c,
        surface: 0x142334,
        border: 0x233b52,
        text_hi: 0xf0f8ff,
        text_row: 0xd0e2f0,
        text_mid: 0x8aa8c2,
        text_dim: 0x5a7691,
    },
    // Matte neutral carbon with lush emerald green.
    Palette {
        name: "Emerald Carbon",
        accent: 0x4ade80,
        accent_dim: 0x162b1e,
        warn: 0xfb7185,
        warn_dim: 0x2e171e,
        header_bg: 0x161817,
        card_bg: 0x0f1110,
        surface: 0x1d211f,
        border: 0x2f3833,
        text_hi: 0xf2f7f4,
        text_row: 0xd6e0da,
        text_mid: 0x94a39a,
        text_dim: 0x637068,
    },
    // Cool frosted steel-slate with glacial ice-mint.
    Palette {
        name: "Arctic Slate",
        accent: 0x67f0d8,
        accent_dim: 0x243f45,
        warn: 0xff7585,
        warn_dim: 0x3d232b,
        header_bg: 0x232d3b,
        card_bg: 0x1b232e,
        surface: 0x2a3647,
        border: 0x415269,
        text_hi: 0xf7fbff,
        text_row: 0xe1ebf5,
        text_mid: 0xa6b9cc,
        text_dim: 0x768a9e,
    },
    // Deep twilight indigo with hot Vice magenta.
    Palette {
        name: "Vice Neon",
        accent: 0xff5ca8,
        accent_dim: 0x32172c,
        warn: 0xffb84d,
        warn_dim: 0x332415,
        header_bg: 0x181326,
        card_bg: 0x110d1c,
        surface: 0x211a33,
        border: 0x3a2e54,
        text_hi: 0xf8f2ff,
        text_row: 0xdfd4f0,
        text_mid: 0xa694bf,
        text_dim: 0x73628c,
    },
    // Smoked espresso-charcoal with warm champagne gold.
    Palette {
        name: "Gilded Noir",
        accent: 0xf5b942,
        accent_dim: 0x2f2514,
        warn: 0xf06553,
        warn_dim: 0x301917,
        header_bg: 0x1a1714,
        card_bg: 0x12100e,
        surface: 0x24201b,
        border: 0x3d362d,
        text_hi: 0xfaf6f0,
        text_row: 0xe3dcd0,
        text_mid: 0xaba190,
        text_dim: 0x786e5e,
    },
    // Stealth gunmetal graphite with sharp crimson red.
    Palette {
        name: "Crimson Steel",
        accent: 0xff4d5e,
        accent_dim: 0x33161b,
        warn: 0xffb84d,
        warn_dim: 0x332415,
        header_bg: 0x191518,
        card_bg: 0x110e10,
        surface: 0x221d20,
        border: 0x3b3036,
        text_hi: 0xfaf2f3,
        text_row: 0xe3d5d7,
        text_mid: 0xa89498,
        text_dim: 0x756367,
    },
];

fn theme() -> &'static Palette {
    &THEMES[THEME.load(Ordering::Relaxed) % THEMES.len()]
}

fn step_theme(fwd: bool) -> String {
    let n = THEMES.len();
    let t = (THEME.load(Ordering::Relaxed) + if fwd { 1 } else { n - 1 }) % n;
    THEME.store(t, Ordering::Relaxed);
    format!("{}: {}", tr(ROOT[187]), tr(THEMES[t].name))
}

const PAD_CHARS: [char; 41] = [
    'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm',
    'n', 'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z',
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ' ', '-', '\'', '.', '_',
];
const PAD_DIGITS: [char; 10] = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PadStrip {
    cursor: usize,
    digits_only: bool,
}

#[derive(Default)]
struct Menu {
    open: bool,
    at: Option<Kind>,
    path: Vec<String>,
    sel: Vec<usize>,
    // Preserve each parent viewport while browsing children or searching.
    scroll: Vec<usize>,
    search_first: usize,
    pad_picker: Option<usize>,
    pad_weapon_results: bool,
    rows: Vec<Row>,
    cats: [Vec<Entry>; CATALOG_COUNT],
    slots: bool,
    book: usize,
    confirm_build: Option<(usize, usize, bool, std::time::Instant)>,
    confirm_settings: Option<(usize, std::time::Instant)>,
    confirm_car: Option<(crate::garage::ItemSelection, std::time::Instant)>,
    confirm_weapon: Option<(usize, std::time::Instant)>,
    activation_pressed: Option<std::time::Instant>,
    status: String,
    keys: [bool; 6],
    quick_down: bool,
    var: Option<(usize, Vec<(String, u32, bool)>)>,
    variant_pending: Option<u64>,
    variant_worker: bool,
    var_group: Option<&'static str>,
    cars: Option<(usize, Vec<(crate::garage::ItemSelection, String)>)>,
    section: Option<usize>,
    pick: Option<usize>,
    profile: profile_menu::Editor,
    training: training_menu::Editor,
    index: Vec<Found>,
    search: Option<Search>,
    saved: bool,
    recent: [Vec<usize>; CATALOG_COUNT],
    in_recent: bool,
    renaming: Option<(usize, String)>,
    capturing: Option<usize>,
    loaded: bool,
    vehicles_scanned: bool,
    people_scanned: bool,
    tracks: bool,
    /// 0..SAVED_PAGES when browsing Saved Tracks (10 slots per page).
    track_page: usize,
}

static MENU: std::sync::LazyLock<Mutex<Menu>> = std::sync::LazyLock::new(|| Mutex::new(Menu::default()));
static HWND_: AtomicUsize = AtomicUsize::new(0);
static STOP_UI: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static UI_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FAST_UI: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static HOOK_TID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static HOOK_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

pub(crate) fn is_overlay(h: HWND) -> bool {
    h as usize == HWND_.load(Ordering::Relaxed)
}
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static VARIANT_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static VEH_SCAN_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static PED_SCAN_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static WORLD_SCAN_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static CLOTHES_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static VEH_SCANNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PED_SCANNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WORLD_SCANNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LAST_WORLD_HARVEST: Mutex<Option<(std::time::Instant, [f32; 3])>> = Mutex::new(None);

fn store_bg_thread(slot: &Mutex<Option<JoinHandle<()>>>, handle: JoinHandle<()>) {
    let old = slot.lock().unwrap_or_else(|p| p.into_inner()).replace(handle);
    if let Some(t) = old {
        let _ = t.join();
    }
}

pub(crate) fn scene_model(hash: u64) -> Option<String> {
    let m = MENU.lock().unwrap_or_else(|p| p.into_inner());
    m.cats[..2].iter().flatten().find(|e| e.hash == hash).map(|e| e.name.clone())
}

fn world_entries(models: Vec<crate::props::WorldModel>, building: bool) -> Vec<Entry> {
    models
        .into_iter()
        .map(|m| {
            let size = m.size();
            let (name, path) = if m.named && !m.name.is_empty() {
                let label = crate::props::display_label(&m);
                let mut path: Vec<_> = m.name.split('_').filter(|s| !s.is_empty())
                    .take(3).map(str::to_string).collect();
                if path.len() < m.name.split('_').count() {
                    path.push(m.name);
                }
                (label, path)
            } else {
                let bucket = if building {
                    crate::props::building_bucket(size).1
                } else {
                    crate::props::prop_bucket(size).1
                };
                let label = crate::props::display_label(&m);
                (label.clone(), vec![bucket.to_string(), label])
            };
            Entry { name, hash: m.hash, size, path }
        })
        .collect()
}

fn apply_world_models(props: Option<Vec<crate::props::WorldModel>>, buildings: Option<Vec<crate::props::WorldModel>>) {
    if props.is_none() && buildings.is_none() {
        return;
    }
    let has_names = crate::props::data_file("names.txt").is_some();
    let has_names2 = crate::props::data_file("names2.txt").is_some();
    let prop_entries = (!has_names).then_some(props).flatten().map(|v| world_entries(v, false));
    let bldg_entries = (!has_names2).then_some(buildings).flatten().map(|v| world_entries(v, true));
    if prop_entries.is_none() && bldg_entries.is_none() {
        return;
    }
    let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
    for (kind, entries_opt) in [(Kind::Prop, prop_entries), (Kind::Building, bldg_entries)] {
        let Some(entries) = entries_opt else { continue };
        m.cats[kind as usize] = entries;
        if m.at == Some(kind) {
            while !m.path.is_empty() && !m.cats[kind as usize].iter().any(|e| e.path.starts_with(&m.path)) {
                m.path.pop();
                if m.sel.len() > 1 {
                    m.sel.pop();
                }
            }
            rebuild(&mut m);
            if let Some(level) = m.sel.len().checked_sub(1) {
                let max = m.rows.len().saturating_sub(1);
                m.sel[level] = m.sel[level].min(max);
            }
            if let Some(q) = m.search.as_ref().filter(|s| s.cat == Some(kind)).map(|s| s.text.clone()) {
                set_search(&mut m, q);
            }
        }
    }
}

pub(crate) fn preload_world_models(g: &Game) {
    let (cached_p, cached_b) = crate::props::load_world_caches();
    apply_world_models(
        (!cached_p.is_empty()).then_some(cached_p),
        (!cached_b.is_empty()).then_some(cached_b),
    );
    if WORLD_SCANNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let pos = crate::game::player_ped(g).ok().and_then(crate::game::world_position).unwrap_or([0.0; 3]);
    *LAST_WORLD_HARVEST.lock().unwrap_or_else(|p| p.into_inner()) = Some((std::time::Instant::now(), pos));
    let g_copy = *g;
    let t = std::thread::spawn(move || {
        crate::guard("world model harvest", || {
            let (p, b) = crate::props::harvest_world(&g_copy);
            apply_world_models(p, b);
            crate::props::index_cached_models(&g_copy);
        });
        WORLD_SCANNING.store(false, Ordering::SeqCst);
    });
    store_bg_thread(&WORLD_SCAN_THREAD, t);
}

/// Lightweight background hook: when the player moves > 120 m (at most once every 20 s),
/// harvests newly streamed props & buildings on a background thread.
pub(crate) fn harvest_world_tick(g: &Game) {
    if WORLD_SCANNING.load(Ordering::Relaxed) {
        return;
    }
    let now = std::time::Instant::now();
    let should_check = match *LAST_WORLD_HARVEST.lock().unwrap_or_else(|p| p.into_inner()) {
        Some((t, _)) if now.duration_since(t) < std::time::Duration::from_secs(20) => false,
        _ => true,
    };
    if !should_check {
        return;
    }
    let Some(pos) = crate::game::player_ped(g).ok().and_then(crate::game::world_position) else {
        return;
    };
    let moved_enough = {
        let mut last = LAST_WORLD_HARVEST.lock().unwrap_or_else(|p| p.into_inner());
        match *last {
            Some((_, prev)) => {
                let dx = pos[0] - prev[0];
                let dy = pos[1] - prev[1];
                if dx * dx + dy * dy < 120.0 * 120.0 {
                    last.as_mut().unwrap().0 = now;
                    false
                } else {
                    *last = Some((now, pos));
                    true
                }
            }
            None => {
                *last = Some((now, pos));
                true
            }
        }
    };
    if !moved_enough || WORLD_SCANNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let g_copy = *g;
    let t = std::thread::spawn(move || {
        crate::guard("world model harvest", || {
            let (p, b) = crate::props::harvest_world(&g_copy);
            apply_world_models(p, b);
        });
        WORLD_SCANNING.store(false, Ordering::SeqCst);
    });
    store_bg_thread(&WORLD_SCAN_THREAD, t);
}

fn vehicle_entries(found: Vec<crate::vehicles::Discovered>) -> Vec<Entry> {
    let sizes: std::collections::HashMap<u64, f32> = found.iter().map(|d| (d.hash, d.size)).collect();
    let mut entries: Vec<Entry> = found
        .into_iter()
        .map(|d| {
            let name = crate::vehicles::display_name(d.hash, &d.name);
            Entry { path: vec![d.category.to_string(), name.clone()], name, hash: d.hash, size: d.size }
        })
        .collect();
    if !cfg!(bundled_lists) {
        // Keep class groups contiguous when combining a named and a scanned list.
        let mut order = std::collections::HashMap::new();
        for e in &entries {
            let next = order.len();
            order.entry(e.path[0].clone()).or_insert(next);
        }
        entries.sort_by_cached_key(|e| (order[&e.path[0]], e.name.to_lowercase(), e.hash));
    }
    let police: Vec<Entry> = crate::vehicles::police_versions()
        .iter()
        .map(|v| Entry {
            path: vec!["Police".into(), v.name.clone()],
            name: v.name.clone(),
            hash: v.hash,
            size: sizes.get(&v.hash).copied().unwrap_or(5.0),
        })
        .collect();
    let at = entries
        .iter()
        .rposition(|e| e.path.first().map(String::as_str) == Some("Emergency"))
        .map(|i| i + 1)
        .unwrap_or(entries.len());
    entries.splice(at..at, police);
    entries
}

fn vehicle_plus(e: &Entry) -> bool {
    if let Some(looks) = crate::vehicles::police_looks(&e.name) {
        looks.len() > 1
    } else {
        crate::spawn::has_unique_variants(e.hash)
    }
}

fn police_var_rows(name: &str) -> Option<Vec<(String, u32, bool)>> {
    let looks = crate::vehicles::police_looks(name)?;
    Some(
        looks
            .iter()
            .enumerate()
            .map(|(i, &preset)| (format!("{} {}", tr("Look"), i + 1), preset, false))
            .collect(),
    )
}

fn same_vehicle(a: &Entry, hash: u64, name: &str, group: &str) -> bool {
    if a.hash != hash { return false; }
    let police = a.path.first().is_some_and(|s| s == "Police");
    police == (group == "Police") && (!police || a.name == name)
}

fn apply_vehicles(found: Vec<crate::vehicles::Discovered>) {
    let entries = vehicle_entries(found);
    let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
    let selected = if m.at == Some(Kind::Vehicle) && m.search.is_none() {
        m.sel.last().and_then(|&sel| m.rows.get(sel)).and_then(|row| match row {
            Row::Leaf(i) => m.cats[Kind::Vehicle as usize].get(*i)
                .map(|e| (e.hash, e.name.clone(), e.path.first().cloned().unwrap_or_default())),
            _ => None,
        })
    } else { None };
    let old_recent = std::mem::take(&mut m.recent[Kind::Vehicle as usize]);
    let old_keys: Vec<(u64, String, String)> = old_recent
        .iter()
        .filter_map(|&idx| {
            m.cats[Kind::Vehicle as usize].get(idx).map(|e| {
                (e.hash, e.name.clone(), e.path.first().cloned().unwrap_or_default())
            })
        })
        .collect();
    m.recent[Kind::Vehicle as usize] = old_keys
        .into_iter()
        .filter_map(|(h, name, group)| entries.iter().position(|e| same_vehicle(e, h, &name, &group)))
        .collect();
    if let Some((old_i, vars)) = m.var.take() {
        if let Some(old) = m.cats[Kind::Vehicle as usize].get(old_i)
            && let Some(new_i) = entries.iter().position(|e| same_vehicle(e, old.hash, &old.name, old.path.first().map(String::as_str).unwrap_or("")))
        {
            m.var = Some((new_i, vars));
        } else {
            m.variant_pending = None;
            if m.sel.len() > 1 { m.sel.pop(); }
        }
    }
    m.cats[Kind::Vehicle as usize] = entries;
    m.vehicles_scanned = true;
    if m.at == Some(Kind::Vehicle) {
        while !m.path.is_empty() && !m.cats[Kind::Vehicle as usize].iter().any(|e| e.path.starts_with(&m.path)) {
            m.path.pop();
            if m.sel.len() > 1 {
                m.sel.pop();
            }
        }
        if m.in_recent && m.recent[Kind::Vehicle as usize].is_empty() {
            m.in_recent = false;
            if m.sel.len() > 1 {
                m.sel.pop();
            }
        }
        rebuild(&mut m);
        if let Some(level) = m.sel.len().checked_sub(1) {
            let max = m.rows.len().saturating_sub(1);
            m.sel[level] = selected.and_then(|(id, name, group)| {
                m.rows.iter().position(|row| matches!(row, Row::Leaf(i)
                    if same_vehicle(&m.cats[Kind::Vehicle as usize][*i], id, &name, &group)))
            }).unwrap_or_else(|| m.sel[level].min(max));
        }
        if let Some(q) = m.search.as_ref().filter(|s| s.cat == Some(Kind::Vehicle)).map(|s| s.text.clone()) {
            set_search(&mut m, q);
        }
    }
}

fn apply_people(rows: Vec<(u64, String)>) {
    crate::people::remember(rows);
    let entries = people();
    let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
    let old_recent = std::mem::take(&mut m.recent[Kind::Person as usize]);
    let old_hashes: Vec<u64> = old_recent.iter().filter_map(|&idx| m.cats[Kind::Person as usize].get(idx).map(|e| e.hash)).collect();
    m.recent[Kind::Person as usize] = old_hashes.into_iter().filter_map(|h| entries.iter().position(|e| e.hash == h)).collect();
    m.cats[Kind::Person as usize] = entries;
    m.people_scanned = true;
    if m.at == Some(Kind::Person) {
        while !m.path.is_empty() && !m.cats[Kind::Person as usize].iter().any(|e| e.path.starts_with(&m.path)) {
            m.path.pop();
            if m.sel.len() > 1 {
                m.sel.pop();
            }
        }
        if m.in_recent && m.recent[Kind::Person as usize].is_empty() {
            m.in_recent = false;
            if m.sel.len() > 1 {
                m.sel.pop();
            }
        }
        rebuild(&mut m);
        if let Some(level) = m.sel.len().checked_sub(1) {
            let max = m.rows.len().saturating_sub(1);
            m.sel[level] = m.sel[level].min(max);
        }
        if let Some(q) = m.search.as_ref().filter(|s| s.cat == Some(Kind::Person)).map(|s| s.text.clone()) {
            set_search(&mut m, q);
        }
    }
}

pub(crate) fn preload_people(g: &Game) {
    if PED_SCANNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let g_copy = *g;
    let t = std::thread::spawn(move || {
        crate::guard("people scan", || {
            #[cfg(not(all(bundled_lists, feature = "shipped")))]
            crate::model_names::prepare();
            if crate::stopping() { return; }
            let found = crate::people::load_cache().unwrap_or_else(|| crate::people::discover(&g_copy));
            if !found.is_empty() {
                apply_people(found);
            }
        });
        PED_SCANNING.store(false, Ordering::SeqCst);
    });
    store_bg_thread(&PED_SCAN_THREAD, t);
}

fn finish_variants(m: &mut Menu, hash: u64, variants: Vec<(String, u32, bool)>) {
    if m.variant_pending != Some(hash) { return; }
    m.variant_pending = None;
    if let Some((i, list)) = &mut m.var
        && m.cats[Kind::Vehicle as usize].get(*i).is_some_and(|e| e.hash == hash && !crate::vehicles::is_police_name(&e.name))
    {
        *list = variants;
        rebuild(m);
    }
}

// One builder per session at a time. Both requests and worker retirement
// use MENU, so a selection cannot race the worker's final pending check.
fn start_variants(g: &Game, m: &mut Menu) {
    if m.variant_worker || crate::stopping() { return; }
    let game = *g;
    let worker = std::thread::Builder::new().name("vehicle variants".into()).spawn(move || {
        let ready = crate::guard("vehicle appearances", || !crate::spawn::appearance(&game).is_empty());
        loop {
            let hash = {
                let mut menu = MENU.lock().unwrap_or_else(|p| p.into_inner());
                match menu.variant_pending {
                    Some(hash) if !crate::stopping() => hash,
                    _ => {
                        menu.variant_worker = false;
                        return;
                    }
                }
            };
            let variants = if ready {
                crate::guard("vehicle variants", || crate::spawn::unique_variants(&game, hash))
            } else {
                // Keep Default available. Reopening the vehicle retries discovery.
                Vec::new()
            };
            let mut menu = MENU.lock().unwrap_or_else(|p| p.into_inner());
            finish_variants(&mut menu, hash, variants);
        }
    });
    match worker {
        Ok(t) => {
            m.variant_worker = true;
            store_bg_thread(&VARIANT_THREAD, t);
        }
        Err(err) => {
            m.variant_pending = None;
            log!("vehicle variant worker unavailable: {err}");
        }
    }
}

pub(crate) fn preload_vehicles(g: &Game) {
    if VEH_SCANNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let g_copy = *g;
    let t = std::thread::spawn(move || {
        crate::guard("vehicle scan", || {
            #[cfg(not(all(bundled_lists, feature = "shipped")))]
            crate::model_names::prepare();
            if crate::stopping() { return; }
            if !cfg!(bundled_lists) {
                refresh_public_catalogs(&g_copy);
                return;
            }
            if let Some(cached) = crate::vehicles::load_cache() {
                apply_vehicles(cached);
                if !crate::spawn::appearance_ready() {
                    start_variants(&g_copy, &mut MENU.lock().unwrap_or_else(|p| p.into_inner()));
                }
                return;
            }
            let found = crate::vehicles::discover(&g_copy);
            if !found.is_empty() {
                apply_vehicles(found);
            }
        });
        VEH_SCANNING.store(false, Ordering::SeqCst);
    });
    store_bg_thread(&VEH_SCAN_THREAD, t);
}

fn refresh_public_catalogs(g: &Game) {
    use crate::{catalog_labels, vehicles};
    catalog_labels::load();
    apply_weapon_names();
    let mut previous = vehicles::load_cache().unwrap_or_default();
    if !previous.is_empty() { apply_vehicles(previous.clone()); }
    if !crate::spawn::appearance_ready() && !crate::stopping() {
        start_variants(g, &mut MENU.lock().unwrap_or_else(|p| p.into_inner()));
    }
    // Let late-streaming tables settle. Keep the menu usable during retries,
    // even on upgrade from a small but otherwise valid first-run cache.
    for delay in [0, 5, 25] {
        if !crate::nap(std::time::Duration::from_secs(delay)) { return; }
        let models = catalog_labels::models(g).unwrap_or_default();
        if let Some(rows) = vehicles::registered(g, &models)
            && rows != previous
        {
            previous = rows;
            apply_vehicles(previous.clone());
        }
        if catalog_labels::refresh(g, &previous, &models) {
            if !previous.is_empty() { apply_vehicles(previous.clone()); }
            apply_weapon_names();
        }
    }
}

fn apply_weapon_names() {
    let entries = weapon_entries();
    let mut menu = MENU.lock().unwrap_or_else(|p| p.into_inner());
    menu.cats[Kind::Weapon as usize] = entries;
    if menu.at == Some(Kind::Weapon) {
        rebuild(&mut menu);
        if let Some(q) = menu.search.as_ref().filter(|s| s.cat == Some(Kind::Weapon)).map(|s| s.text.clone()) {
            set_search(&mut menu, q);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn load(file: &str, kind: Kind, keep: impl Fn(&str, f32) -> bool) -> Vec<Entry> {
    let text = crate::props::data_text(file).unwrap_or_default();
    let mut v: Vec<Entry> = text
        .lines()
        .filter_map(|l| {
            let mut w = l.split(' ');
            let (h, n, s) = (w.next()?, w.next()?, w.next()?);
            let d: Vec<f32> = s.split('x').filter_map(|x| x.parse().ok()).collect();
            let size = d.iter().take(2).cloned().fold(0.0, f32::max);
            if !keep(n, size) {
                return None;
            }
            let path = match kind {
                Kind::Vehicle => vec![n.chars().next()?.to_ascii_uppercase().to_string(), n.to_string()],
                _ => n.split('_').map(str::to_string).collect(),
            };
            Some(Entry { name: n.to_string(), hash: u64::from_str_radix(h, 16).ok()?, size, path })
        })
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v.dedup_by(|a, b| a.hash == b.hash);
    v
}

/// Vehicles come from the in-game scan, or from the local cache that scan wrote.
/// A file of model names is never a source.
fn vehicle_catalog(kept: Option<Vec<Entry>>) -> (Vec<Entry>, bool) {
    if let Some(kept) = kept.filter(|v| !v.is_empty()) {
        return (kept, true);
    }
    crate::vehicles::load_cache().map(|c| (vehicle_entries(c), true)).unwrap_or((Vec::new(), false))
}

fn load_catalogs() -> [Vec<Entry>; CATALOG_COUNT] {
    let no_parts = |n: &str| !["_lod", "slod", "proxy", "_shad", "decal", "gi_"].iter().any(|k| n.contains(k));
    let mut props = load("names.txt", Kind::Prop, |n, s| no_parts(n) && s > 0.05);
    let mut buildings = load("names2.txt", Kind::Building, |n, s| no_parts(n) && s > 0.5);
    if props.is_empty() || buildings.is_empty() {
        let (cached_p, cached_b) = crate::props::load_world_caches();
        if props.is_empty() && !cached_p.is_empty() {
            props = world_entries(cached_p, false);
        }
        if buildings.is_empty() && !cached_b.is_empty() {
            buildings = world_entries(cached_b, true);
        }
    }
    let cats = [
        props,
        buildings,
        Vec::new(),
        people(),
        song_entries(),
        place_entries(),
        weapon_entries(),
    ];
    log!(
        "menu: {} props, {} buildings, {} vehicles, {} people, {} songs, {} locations",
        cats[0].len(),
        cats[1].len(),
        cats[2].len(),
        cats[3].len(),
        cats[4].len(),
        cats[5].len()
    );
    cats
}

fn weapon_entries() -> Vec<Entry> {
    let mut names = std::collections::HashMap::new();
    crate::loadouts::WEAPONS.iter().enumerate().map(|(i, w)| {
        let mut path = match w.group {
            Some(group) => vec![tr("Unique Weapons").into(), tr(group).into()],
            None => Vec::new(),
        };
        if w.group.is_none() || w.group == Some("Named Weapons") {
            path.push(tr(w.category).into());
        }
        let mut name = crate::catalog_labels::weapon(w);
        let count = names.entry(name.to_lowercase()).or_insert(0);
        *count += 1;
        if *count > 1 { name.push_str(&format!(" #{count}")); }
        path.push(name.clone());
        Entry { name, hash: i as u64, size: 0.0, path }
    }).collect()
}

fn place_entries() -> Vec<Entry> {
    crate::places::entries()
        .into_iter()
        .map(|p| Entry { path: vec![p.region, p.name.clone()], name: p.name, hash: p.index as u64, size: 0.0 })
        .collect()
}

/// The Find Song list: local radio_songs.txt plus captured tracks, grouped by station.
fn song_entries() -> Vec<Entry> {
    crate::radio::songs()
        .into_iter()
        .map(|(hash, name, group)| Entry { path: vec![group, name.clone()], name, hash, size: 0.0 })
        .collect()
}

fn people() -> Vec<Entry> {
    const GROUPS: [(&str, &str); 6] = [("cs_", "Story characters"), ("s_", "Service"), ("a_", "Ambient"), ("g_", "Gangs"), ("cr", "Animals"), ("", "Other")];
    let mut v: Vec<(usize, Entry)> = crate::people::models()
        .iter()
        .map(|(k, n)| {
            let (gi, rest, name) = if n == "?" {
                (GROUPS.len(), format!("{k:016x}"), format!("{k:016x}"))
            } else {
                let gi = GROUPS.iter().position(|g| n.starts_with(g.0)).unwrap_or(GROUPS.len() - 1);
                (gi, n[GROUPS[gi].0.len()..].to_string(), n.clone())
            };
            let group = GROUPS.get(gi).map_or("Unnamed", |g| g.1);
            let letter = rest.split('_').find(|t| t.len() > 1).and_then(|t| t.chars().next()).unwrap_or('?').to_ascii_uppercase().to_string();
            (gi, Entry { path: vec![group.into(), letter, name.clone()], name, hash: *k, size: 0.0 })
        })
        .collect();
    v.sort_by(|a, b| (a.0, &a.1.path).cmp(&(b.0, &b.1.path)));
    v.into_iter().map(|x| x.1).collect()
}

const MONEY: usize = 5;
static MONEY_DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

use crate::collection::{self, CARS, OUTFITS};
const UNDO: usize = 231;
const HISTORY: usize = 232;
const FAVOURITES: usize = 233;
const EXTRA: usize = 500;
const ACTIVE_EFFECTS: usize = EXTRA;
const TURN_OFF_ALL_CHEATS: usize = EXTRA + 1;
const UPDATE: usize = EXTRA + 2;
const FIRST_TIME_HELP: usize = EXTRA + 3;
const COMPLETE_MISSION: usize = EXTRA + 4;
const CHAMS: usize = EXTRA + 5;
const CHAMS_VISIBLE_COLOUR: usize = EXTRA + 6;
const CHAMS_VISIBLE_BRIGHTNESS: usize = EXTRA + 7;
const CHAMS_WALL_COLOUR: usize = EXTRA + 8;
const CHAMS_WALL_BRIGHTNESS: usize = EXTRA + 9;
const CHAMS_TARGETS: usize = EXTRA + 10;
const CHAMS_EMISSION: usize = EXTRA + 11;
const CHAMS_EMISSION_STRENGTH: usize = EXTRA + 12;
const ROW_DESCRIPTIONS_ACT: usize = EXTRA + 13;
const COPY_VEH_CODE: usize = EXTRA + 14;
const IMPORT_VEH_CODE: usize = EXTRA + 15;
const COPY_OUTFIT_CODE: usize = EXTRA + 16;
const IMPORT_OUTFIT_CODE: usize = EXTRA + 17;
const COPY_SCENE_CODE: usize = EXTRA + 18;
const IMPORT_SCENE_CODE: usize = EXTRA + 19;
const COPY_THEME_CODE: usize = EXTRA + 20;
const IMPORT_THEME_CODE: usize = EXTRA + 21;
const LIVE_PREVIEW: usize = EXTRA + 22;
const RESTORE_ORIGINAL_PAINT: usize = EXTRA + 23;
const UNDO_LAST_LOADOUT: usize = EXTRA + 24;
const PAUSE_SAFE_TELEPORT: usize = EXTRA + 25;
const SAVE_GUARD_MORPHED: usize = EXTRA + 26;
const CLOCK_HOUR: usize = EXTRA + 27;
const CLOCK_MINUTE: usize = EXTRA + 28;
const SYNC_PC_CLOCK: usize = EXTRA + 29;
const MISSION_SAFE_WEATHER: usize = EXTRA + 30;
const VISUAL_MOOD: usize = EXTRA + 31;
const MOOD_STRENGTH: usize = EXTRA + 32;
const DISTANT_LIGHTS_BLACKOUT: usize = EXTRA + 33;
const UNLOCK_NEARBY_DOORS: usize = EXTRA + 34;
const HEADPHONES_MODE: usize = EXTRA + 35;
const SPOTIFY_ALT_TAB_PAUSE: usize = EXTRA + 36;
const EQ_PRESET: usize = EXTRA + 37;
const EQ_BAND_0: usize = EXTRA + 38;
const EQ_BAND_LAST: usize = EQ_BAND_0 + 9;
const EQ_RESET: usize = EXTRA + 48;

fn extra_name(i: usize) -> Option<&'static str> {
    Some(match i {
        ROW_DESCRIPTIONS_ACT => "Row Descriptions",
        COPY_VEH_CODE | COPY_OUTFIT_CODE => "Copy Code",
        IMPORT_VEH_CODE | IMPORT_OUTFIT_CODE => "Import Code",
        COPY_SCENE_CODE => "Copy Scene Code",
        IMPORT_SCENE_CODE => "Import Scene Code",
        COPY_THEME_CODE => "Copy Theme Code",
        IMPORT_THEME_CODE => "Import Theme Code",
        LIVE_PREVIEW => "Live Preview",
        RESTORE_ORIGINAL_PAINT => "Restore Original Paint",
        UNDO_LAST_LOADOUT => "Undo Last Loadout",
        PAUSE_SAFE_TELEPORT => "Pause-Safe Teleport",
        SAVE_GUARD_MORPHED => "Save Guard While Morphed",
        CLOCK_HOUR => "Hour",
        CLOCK_MINUTE => "Minute",
        SYNC_PC_CLOCK => "Sync to PC Clock",
        MISSION_SAFE_WEATHER => "Mission-Safe Weather",
        VISUAL_MOOD => "Visual Mood",
        MOOD_STRENGTH => "Mood Strength",
        DISTANT_LIGHTS_BLACKOUT => "Distant Lights Blackout",
        UNLOCK_NEARBY_DOORS => "Unlock Nearby Doors",
        HEADPHONES_MODE => "Headphones Mode",
        SPOTIFY_ALT_TAB_PAUSE => "Spotify Alt-Tab Pause",
        EQ_PRESET => "EQ Preset",
        EQ_RESET => "Reset Equalizer",
        _ => return None,
    })
}

pub fn pad_pin() {
    if !CAPTURING.load(Ordering::Relaxed)
        && let Ok(mut q) = KEYS.try_lock() && q.len() < 32 {
        let key = if TYPING.load(Ordering::Relaxed) { Key::PadAdd } else { Key::Pin };
        q.push_back(QueuedKey::new(key));
    }
}

pub fn pad_top() {
    if !CAPTURING.load(Ordering::Relaxed)
        && let Ok(mut q) = KEYS.try_lock() && q.len() < 32 {
        let key = if TYPING.load(Ordering::Relaxed) { Key::PadDel } else { Key::Tab };
        q.push_back(QueuedKey::new(key));
    }
}

pub fn pad_page(fwd: bool) {
    if !CAPTURING.load(Ordering::Relaxed)
        && let Ok(mut q) = KEYS.try_lock() && q.len() < 32 {
        q.push_back(QueuedKey::new(Key::Jump(if fwd { 10 } else { -10 })));
    }
}

pub fn pad_dismiss_welcome() {
    if welcome_open() {
        dismiss_welcome();
        log!("menu: first-time help closed");
    }
}

// Stable slot identifiers, never translated labels or visible row offsets.
fn pin_id(row: &Row) -> Option<usize> {
    match *row {
        Row::Action(i) if !matches!(i, FAVOURITES | ACTIVE_EFFECTS | 235 | UPDATE | COPY_VEH_CODE | IMPORT_VEH_CODE | COPY_OUTFIT_CODE | IMPORT_OUTFIT_CODE) => Some(i),
        Row::Section(i) => Some(SUB + i),
        Row::Slot(k) => Some(1000 + k),
        Row::Build(CARS, k) => Some(1010 + k),
        Row::Build(OUTFITS, k) => Some(1020 + k),
        Row::Saved(k) => Some(1030 + k),
        Row::Track(k) => Some(1100 + k),
        _ => None,
    }
}

pub(crate) fn valid_pin(id: usize) -> bool {
    match id {
        1000..=1029 => true,
        1030..=1099 => id - 1030 < crate::people::SAVED_COUNT,
        1100.. => id - 1100 < crate::radio::SAVED_PAGES * crate::radio::SAVED_PAGE_SIZE,
        SUB.. => SECTIONS.get(id - SUB).is_some_and(|s| !s.2.is_empty()),
        _ => SECTIONS.iter().any(|s| s.2.contains(&id)),
    }
}

fn pinned_row(id: usize) -> Row {
    match id {
        1000..=1009 => Row::Slot(id - 1000),
        1010..=1019 => Row::Build(CARS, id - 1010),
        1020..=1029 => Row::Build(OUTFITS, id - 1020),
        1030..=1099 => Row::Saved(id - 1030),
        1100.. => Row::Track(id - 1100),
        _ => item_row(id),
    }
}

fn refresh_history(m: &mut Menu) {
    if !m.slots || m.book != HISTORY { return; }
    let count = crate::positions::history_len();
    let shown = if matches!(m.rows.first(), Some(Row::Empty)) { 0 } else { m.rows.len() };
    if count != shown {
        rebuild(m);
        if let Some(i) = m.sel.last_mut() { *i = 0; }
    }
}

fn refresh_active(m: &mut Menu) {
    if !m.slots || m.book != ACTIVE_EFFECTS { return; }
    let current = crate::active_effects::collect();
    let shown: Vec<_> = m.rows.iter().filter_map(|r| match *r { Row::Active(e) => Some(e), _ => None }).collect();
    if current != shown {
        if m.search.is_none() { cancel_action_confirmation(m); }
        rebuild(m);
        if let Some(i) = m.sel.last_mut() {
            *i = (*i).min(m.rows.len().saturating_sub(1));
        }
    }
}

fn open_quick(m: &mut Menu) {
    go_to(m, None, Row::Action(FAVOURITES));
    m.slots = true;
    m.book = FAVOURITES;
    m.sel.push(0);
    rebuild(m);
}

fn opens_page(row: &Row) -> bool {
    matches!(row, Row::Section(_) | Row::Action(0..=2 | 236 | 237 | 7 | 45 | 125 | 127 | 212 | WEAPON_LIST | 20 | 21 | 34 | 50 | 65 | 79 | 89 | 289..=291 | CARS | OUTFITS | HISTORY | FAVOURITES | ACTIVE_EFFECTS))
}

fn rebuild(m: &mut Menu) {
    if m.section == Some(MONEY) {
        MONEY_DIRTY.store(true, Ordering::Relaxed);
    }
    if let Some(w) = m.pick {
        m.rows = if w == 0 {
            (0..=crate::character::STATES.len()).map(Row::Bond).collect()
        } else if w >= 3 {
            m.training.rows()
        } else {
            profile_menu::ROWS.into_iter().map(|item| Row::Profile(w - 1, item)).collect()
        };
        return;
    }
    if m.slots {
        m.rows = match m.book {
            CARS => (0..collection::COUNT).map(|k| Row::Build(CARS, k))
                .chain([Row::Action(COPY_VEH_CODE), Row::Action(IMPORT_VEH_CODE)]).collect(),
            OUTFITS => (0..collection::COUNT).map(|k| Row::Build(OUTFITS, k))
                .chain([Row::Action(235), Row::Action(COPY_OUTFIT_CODE), Row::Action(IMPORT_OUTFIT_CODE)]).collect(),
            HISTORY => (0..crate::positions::history_len()).map(Row::History).collect(),
            FAVOURITES => collection::pins().into_iter().map(pinned_row).collect(),
            ACTIVE_EFFECTS => {
                let active = crate::active_effects::collect();
                if active.is_empty() {
                    Vec::new()
                } else {
                    let has_cheats = active.iter().any(|&e| !crate::active_effects::is_qol(e));
                    has_cheats
                        .then_some(Row::Action(TURN_OFF_ALL_CHEATS))
                        .into_iter()
                        .chain(active.into_iter().map(Row::Active))
                        .collect()
                }
            }
            _ => (0..crate::positions::COUNT).map(Row::Slot).collect(),
        };
        if m.rows.is_empty() { m.rows.push(Row::Empty); }
        return;
    }
    if m.saved {
        m.rows = (0..crate::people::SAVED_COUNT).map(Row::Saved).collect();
        return;
    }
    if m.tracks {
        let pages = crate::radio::SAVED_PAGES.max(1);
        m.track_page %= pages;
        let start = m.track_page * crate::radio::SAVED_PAGE_SIZE;
        m.rows = std::iter::once(Row::TrackPage)
            .chain((start..start + crate::radio::SAVED_PAGE_SIZE).map(Row::Track))
            .collect();
        return;
    }
    if let Some((_, l)) = &m.cars {
        m.rows = (0..l.len()).map(Row::Car).collect();
        return;
    }
    if let Some((i, l)) = &m.var {
        let police = m.cats[Kind::Vehicle as usize].get(*i).is_some_and(|e| crate::vehicles::is_police_name(&e.name));
        m.rows = if police {
            (1..=l.len()).map(Row::Var).collect()
        } else {
            match m.var_group {
                Some(g) => (1..=l.len()).filter(|&k| var_group(&l[k - 1]) == g).map(Row::Var).collect(),
                None => std::iter::once(Row::Var(0))
                    .chain(VAR_GROUPS.iter().map(|&g| Row::VarGroup(g, l.iter().filter(|v| var_group(v) == g).count())).filter(|r| matches!(r, Row::VarGroup(_, n) if *n > 0)))
                    .collect(),
            }
        };
        return;
    }
    let Some(kind) = m.at else {
        m.rows = match m.section {
            Some(k) => {
                let h = *HERE.lock().unwrap_or_else(|p| p.into_inner());
                SECTIONS[k].2.iter().filter(|&&i| applies(i, &h)).map(|&i| item_row(i)).collect()
            }
            None => std::iter::once(Row::Search)
                .chain([Row::Action(FAVOURITES), Row::Action(ACTIVE_EFFECTS)])
                .chain(TRACKED.load(Ordering::Relaxed).then_some(Row::Action(32)))
                .chain(MAIN_ORDER.into_iter().map(Row::Section))
                .collect(),
        };
        return;
    };
    if m.in_recent {
        m.rows = m.recent[kind as usize].iter().copied().map(Row::Leaf).collect();
        return;
    }
    let entries = &m.cats[kind as usize];
    let d = m.path.len();
    let mut groups: Vec<(String, usize, usize)> = Vec::new();
    let mut leaves = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if e.path.len() <= d || e.path[..d] != m.path[..] {
            continue;
        }
        if e.path.len() == d + 1 {
            leaves.push(i);
            continue;
        }
        match groups.last_mut() {
            Some(g) if g.0 == e.path[d] => {
                g.1 += 1;
                g.2 = i;
            }
            _ => groups.push((e.path[d].clone(), 1, i)),
        }
    }
    let search_row = (d == 0).then_some(Row::Search);
    let recent_row = (d == 0 && matches!(kind, Kind::Vehicle | Kind::Person | Kind::Place) && !m.recent[kind as usize].is_empty()).then(|| Row::RecentGroup(m.recent[kind as usize].len()));
    m.rows = search_row
        .into_iter()
        .chain(recent_row)
        .chain(groups.into_iter().map(|(t, n, i)| if n == 1 { Row::Leaf(i) } else { Row::Group(t, n) }))
        .chain(leaves.into_iter().map(Row::Leaf))
        .collect();
}

fn push_recent(m: &mut Menu, kind: Kind, idx: usize) {
    let list = &mut m.recent[kind as usize];
    list.retain(|&x| x != idx);
    list.insert(0, idx);
    list.truncate(8);
}

fn row_label(m: &Menu, r: &Row) -> String {
    match r {
        Row::Group(t, n) => format!("{t}  \u{25b8}  ({n})"),
        Row::RecentGroup(n) => format!("{}  \u{25b8}  ({n})", tr("Recent")),
        Row::Leaf(i) => m.at.and_then(|k| m.cats[k as usize].get(*i)).map_or(String::new(), |e| {
            if m.at == Some(Kind::Vehicle) && vehicle_plus(e) { format!("{}  +", e.name) } else { e.name.clone() }
        }),
        Row::Var(0) if m.variant_pending.is_some() => format!("{}  ({}...)", tr("Default (traffic look)"), tr("scanning")),
        Row::Var(0) => tr("Default (traffic look)").into(),
        Row::Var(k) => m.var.as_ref().and_then(|v| v.1.get(k - 1)).map_or(String::new(), |v| v.0.trim_start_matches("decal: ").trim_start_matches("paint: ").replace('_', " ")),
        Row::VarGroup(g, n) => format!("{}  \u{25b8}  ({n})", tr(g)),
        Row::Section(k) => SECTIONS.get(*k).map_or_else(String::new, |s| format!("{}  \u{25b8}", tr(s.0))),
        Row::Search => tr("Search").into(),
        Row::Build(page, k) if m.slots && m.book == FAVOURITES =>
            format!("{} / {}", tr(ROOT[*page]), collection::label(*page, *k)),
        Row::Build(page, k) => collection::label(*page, *k),
        Row::History(k) => crate::positions::history_label(*k),
        Row::Empty if m.book == FAVOURITES => tr("Press Q or X / Square on a row to pin it").into(),
        Row::Empty if m.book == ACTIVE_EFFECTS => tr("No active effects").into(),
        Row::Empty => tr("No teleport history").into(),
        Row::Active(e) => match crate::active_effects::view(*e) {
            (name, crate::active_effects::DisplayTail::ToggleOn) => format!("{name}: {}", tr("on")),
            (name, crate::active_effects::DisplayTail::Aside(val)) => format!("{name}: {val}"),
        },
        Row::Slot(k) if m.slots && m.book == FAVOURITES =>
            format!("{} / {}", tr(ROOT[7]), crate::positions::label(*k)),
        Row::Slot(k) => crate::positions::label(*k),
        Row::Saved(k) => crate::people::saved_label(*k),
        Row::Track(k) => crate::radio::track_label(*k),
        Row::TrackPage => {
            let pages = crate::radio::SAVED_PAGES.max(1);
            format!("{}: {} / {pages}", tr("Page"), m.track_page % pages + 1)
        }
        Row::Car(k) => m.cars.as_ref().and_then(|c| c.1.get(*k)).map_or(String::new(), |c| c.1.clone()),
        Row::Profile(_, item) => item.name().into(),
        Row::Training(item) => item.name().into(),
        Row::Bond(k) => {
            let h = *HERE.lock().unwrap_or_else(|p| p.into_inner());
            let active = crate::character::BOND.load(Ordering::Relaxed) == *k;
            let name = match k.checked_sub(1) {
                None => tr("Natural (game decides)"),
                Some(1) if h.partners => "Partners in Crime",
                Some(s) => crate::character::STATES[s],
            };
            if active { format!("{name}: on") } else { name.into() }
        }
        Row::Action(i) => match *i {
            292 => format!("{}: {} m", tr(ROOT[*i]), clothing_metres()),
            283 | 284 => format!("{}: {} m", tr(ROOT[*i]), ignite_metres()),
            5 | 279 => format!("{}: {} m", tr(ROOT[*i]), forward_metres()),
            280 => pause_label(),
            281 => format!("{}: {}", tr(ROOT[281]), crate::wallet::dollars(bank_pick())),
            267..=269 | 272 | 274 | 276 => crate::workshop::label(*i, tr(ROOT[*i])),
            236..=265 => crate::scene::label(*i, tr(ROOT[*i])),
            2 => {
                if !m.cats[2].is_empty() {
                    format!("{}  \u{25b8}  ({})", tr(ROOT[*i]), m.cats[2].len())
                } else if VEH_SCANNING.load(Ordering::Relaxed) {
                    format!("{}  \u{25b8}  (scanning...)", tr(ROOT[*i]))
                } else {
                    format!("{}  \u{25b8}", tr(ROOT[*i]))
                }
            }
            0..=1 => if !m.cats[*i].is_empty() {
                format!("{}  \u{25b8}  ({})", tr(ROOT[*i]), m.cats[*i].len())
            } else if WORLD_SCANNING.load(Ordering::Relaxed) {
                format!("{}  \u{25b8}  (scanning...)", tr(ROOT[*i]))
            } else {
                format!("{}  \u{25b8}", tr(ROOT[*i]))
            },
            125 => format!("{}  \u{25b8}  ({})", tr(ROOT[125]), m.cats[Kind::Song as usize].len()),
            212 => format!("{}  \u{25b8}  ({})", tr(ROOT[212]), m.cats[Kind::Place as usize].len()),
            WEAPON_LIST => format!("{}  \u{25b8}  ({})", tr(ROOT[WEAPON_LIST]), m.cats[Kind::Weapon as usize].len()),
            ACTIVE_EFFECTS => format!("{}  \u{25b8}  ({})", tr("Active Effects"), crate::active_effects::count()),
            TURN_OFF_ALL_CHEATS => tr("Turn Off All Cheats").into(),
            UPDATE => match crate::updater::available_version() {
                Some(ver) => format!("{}: {ver}", tr("Update")),
                None => tr("Update").into(),
            },
            FIRST_TIME_HELP => tr("First-Time Help").into(),
            COMPLETE_MISSION => tr("Complete Mission").into(),
            CARS | OUTFITS | HISTORY | FAVOURITES | 7 | 20 | 21 | 34 | 89 | 127 => format!("{}  \u{25b8}", tr(ROOT[*i])),
            50 => format!("{}: {}  \u{25b8}", tr(ROOT[50]), HERE.lock().unwrap_or_else(|p| p.into_inner()).bond),
            65 | 79 => {
                let live = HERE.lock().unwrap_or_else(|p| p.into_inner()).tempers[usize::from(*i == 79)];
                format!("{}: {}  \u{25b8}", tr(ROOT[*i]), live.map_or(tr("Unavailable"), crate::profile::Live::label))
            }
            25 => format!("{}: {}", tr(ROOT[25]), if crate::wanted::NEVER.load(std::sync::atomic::Ordering::Relaxed) { tr("on") } else { tr("off") }),
            26..=28 => {
                let f = [&crate::player::GOD, &crate::player::AMMO, &crate::player::STAMINA][*i - 26];
                format!("{}: {}", tr(ROOT[*i]), if f.load(std::sync::atomic::Ordering::Relaxed) { tr("on") } else { tr("off") })
            }
            t if t == TOGGLE + 5 || t == TOGGLE + 6 => crate::toggles::level_label(t - TOGGLE - 5),
            t if t == TOGGLE + 43 => crate::toggles::vignette_label(),
            k @ TOGGLE..EXTRA => crate::toggles::NAMES.get(k - TOGGLE).map_or_else(String::new, |&name| format!("{}: {}", tr(name), if crate::toggles::is_on(k - TOGGLE) { tr("on") } else { tr("off") })),
            40 => if HERE.lock().unwrap_or_else(|p| p.into_inner()).locked { tr("Unlock Car") } else { tr("Lock Car") }.into(),
            41 => format!("{}: {}", tr(ROOT[41]), tr(crate::toggles::WEATHERS[crate::toggles::WEATHER.load(Ordering::Relaxed) as usize % crate::toggles::WEATHERS.len()].0)),
            43 => crate::toggles::fly_label(),
            31 => format!("{}: {}", tr(ROOT[31]), tr(TIMES[TIME.load(Ordering::Relaxed) % TIMES.len()].1)),
            12 => format!("{}: {}", tr(ROOT[12]), tr(DIRTS.get(DIRT.load(Ordering::Relaxed).wrapping_sub(1)).map_or("game", |d| d.0))),
            90 => tr("Restore All Clothes").into(),
            83 => crate::jiggle::label(0),
            84 => crate::jiggle::label(1),
            289 | 290 => format!("{}: {}  ▸", tr(ROOT[*i]), training_menu::lead_label(*i - 289)),
            291 => format!("{}  ▸", tr(ROOT[*i])),
            i if key_bind(i).is_some() => {
                let val = if m.capturing == Some(i) {
                    tr("Press key...").to_string()
                } else if let Some((key, _)) = key_bind(i) {
                    key_name(key.load(Ordering::Relaxed))
                } else {
                    String::new()
                };
                format!("{}: {val}", tr(ROOT[i]))
            }
            85 => match crate::wallet::BALANCES.lock().unwrap_or_else(|p| p.into_inner()).as_str() {
                "" => format!("{}: {}", tr(ROOT[85]), tr("reading...")),
                b => format!("{}: {b}", tr(ROOT[85])),
            },
            68 => crate::car::lights_label(),
            72 => format!("{}: {}", tr(ROOT[72]), if crate::car::AUTOPILOT.load(Ordering::Relaxed) { tr("on") } else { tr("off") }),
            70 => format!("{}: {}", tr(ROOT[70]), if crate::car::hazards_on() { tr("on") } else { tr("off") }),
            52 => match HERE.lock().unwrap_or_else(|p| p.into_inner()).crime {
                0 => format!("{}: {}", tr(ROOT[52]), tr("none")),
                n => format!("{}: {n} / 6", tr(ROOT[52])),
            },
            64 => format!("{}: {}", tr(ROOT[64]), QUICK_PICKS.get(QUICK.load(Ordering::Relaxed).wrapping_sub(1)).map_or(tr("none"), |q| q.0)),
            45 => format!("{}: {}  \u{25b8}  ({})", tr(ROOT[45]), crate::people::model_name(), m.cats[3].len()),
            46 => crate::people::count_label(),
            54 => crate::people::near_label(),
            47 => crate::people::squad_label(),
            66 => crate::people::guard_count_label(),
            55 => crate::esp::label(),
            60 => format!("{}: {}", tr(ROOT[60]), if crate::outfit::active() { tr("on") } else { tr("off") }),
            61 => format!("{}: {}", tr(ROOT[61]), if crate::outfit::guards_bare() { tr("on") } else { tr("off") }),
            56 => crate::esp::range_label(),
            105 => crate::esp::box_label(),
            106 => crate::esp::loot_style_label(),
            107 => crate::esp::theme_label(),
            108 => crate::esp::shape_label(),
            109 => crate::esp::labels_label(),
            CHAMS => crate::esp::chams::label(),
            CHAMS_TARGETS => crate::esp::chams::target_label(),
            CHAMS_VISIBLE_COLOUR..=CHAMS_WALL_BRIGHTNESS => crate::esp::chams::option_label(*i - CHAMS_VISIBLE_COLOUR),
            CHAMS_EMISSION => crate::esp::chams::emission_label(),
            CHAMS_EMISSION_STRENGTH => crate::esp::chams::strength_label(),
            114 => format!("{}: {}", tr(ROOT[114]), if crate::padmenu::enabled() { tr("on") } else { tr("off") }),
            211 => if crate::padmenu::driving() { format!("{}: {}", tr(ROOT[211]), tr("on")) } else { tr(ROOT[211]).into() },
            115 => format!("{}: {}", tr(ROOT[115]), if prompts_on() { tr("on") } else { tr("off") }),
            183 => format!("{}: {}", tr(ROOT[183]), if alt_mouse_on() { tr("on") } else { tr("off") }),
            116 => format!("{}: {}", tr(ROOT[116]), if streamer_on() { tr("on") } else { tr("off") }),
            162 => crate::director::label_ghost(),
            163 => crate::director::label_clean(),
            164 => crate::runspeed::label(),
            165 => crate::loadouts::label(),
            167 => crate::loadouts::saved_label(),
            168 => crate::inspector::select_label(),
            169 => crate::inspector::action_label(),
            170 => crate::scenarios::group_label(),
            171 => crate::scenarios::anim_label(),
            172 => crate::scenarios::target_label(),
            174 => crate::places::region_label(),
            175 => crate::places::place_label(),
            176 => crate::clothes::look_label(),
            177 => crate::clothes::cat_label(),
            178 => crate::clothes::item_label(),
            179 => crate::clothes::gender_label(),
            117 => format!("{}: {}", tr(ROOT[117]), crate::radio::station_line()),
            120 => format!("{}: {}", tr(ROOT[120]), crate::radio::now_line()),
            151 => format!("{}: {}", tr(ROOT[151]), crate::radio::duration_line()),
            286 => format!("{}: {}", tr(ROOT[286]), crate::radio::parked_line()),
            287 => format!("{}: {}", tr(ROOT[287]), tr(prompt_style())),
            128 => format!("{}: {}", tr(ROOT[128]), crate::radio::on_line()),
            129 => format!("{}: {}", tr(ROOT[129]), crate::radio::frozen_line()),
            131 => format!("{}: {}", tr(ROOT[131]), crate::radio::repeat_line()),
            132 => format!("{}: {}", tr(ROOT[132]), crate::radio::entity_line()),
            135 => format!("{}: {}", tr(ROOT[135]), tr(crate::law::DIFFS[crate::law::DIFFICULTY.load(Ordering::Relaxed) % crate::law::DIFFS.len()].0)),
            136 => format!("{}: {}", tr(ROOT[136]), if crate::law::COPS.load(Ordering::Relaxed) { tr("on") } else { tr("off") }),
            137 => format!("{}: {}", tr(ROOT[137]), crate::law::heat_label()),
            138 => format!("{}: {}", tr(ROOT[138]), crate::worldtime::date_line()),
            139 => format!("{}: {}", tr(ROOT[139]), tr(crate::worldtime::FLOWS[crate::worldtime::FLOW.load(Ordering::Relaxed) % crate::worldtime::FLOWS.len()].0)),
            141 => format!("{}: {}", tr(ROOT[141]), tr(crate::worldtime::RAINS[crate::worldtime::rain_index()].0)),
            143 => format!("{}: {}", tr(ROOT[143]), tr(crate::worldtime::SEAS[crate::worldtime::SEA.load(Ordering::Relaxed) % crate::worldtime::SEAS.len()].0)),
            145 => format!("{}: {}", tr(ROOT[145]), tr(crate::condition::SWEATS[crate::condition::SWEAT.load(Ordering::Relaxed) % crate::condition::SWEATS.len()].0)),
            146 => format!("{}: {}", tr(ROOT[146]), tr(crate::condition::SOAKS[crate::condition::SOAK.load(Ordering::Relaxed) % crate::condition::SOAKS.len()].0)),
            147 => format!("{}: {}", tr(ROOT[147]), tr(crate::condition::MOODS[crate::condition::MOOD.load(Ordering::Relaxed) % crate::condition::MOODS.len()].0)),
            148 => format!("{}: {}", tr(ROOT[148]), if crate::condition::BREATH.load(Ordering::Relaxed) { tr("on") } else { tr("off") }),
            42 => format!("{}: {}", tr(ROOT[42]), tr(CORNERS[CORNER.load(Ordering::Relaxed) % 4])),
            181 => format!("{}: {}%", tr(ROOT[181]), menu_scale_pct()),
            182 => format!("{}: {}%", tr(ROOT[182]), menu_opacity_pct()),
            187 => format!("{}: {}", tr(ROOT[187]), tr(theme().name)),
            ROW_DESCRIPTIONS_ACT => format!("{}: {}", tr("Row Descriptions"), if row_descriptions_on() { tr("on") } else { tr("off") }),
            COPY_VEH_CODE | COPY_OUTFIT_CODE => tr("Copy Code").into(),
            IMPORT_VEH_CODE | IMPORT_OUTFIT_CODE => tr("Import Code").into(),
            COPY_SCENE_CODE => tr("Copy Scene Code").into(),
            IMPORT_SCENE_CODE => tr("Import Scene Code").into(),
            COPY_THEME_CODE => tr("Copy Theme Code").into(),
            IMPORT_THEME_CODE => tr("Import Theme Code").into(),
            LIVE_PREVIEW => crate::workshop::live_preview_label(),
            RESTORE_ORIGINAL_PAINT => tr("Restore Original Paint").into(),
            UNDO_LAST_LOADOUT => tr("Undo Last Loadout").into(),
            PAUSE_SAFE_TELEPORT => format!("{}: {}", tr("Pause-Safe Teleport"), if crate::positions::pause_safe_teleport() { tr("on") } else { tr("off") }),
            SAVE_GUARD_MORPHED => format!("{}: {}", tr("Save Guard While Morphed"), if crate::swap::hold_saves_while_morphed() { tr("on") } else { tr("off") }),
            CLOCK_HOUR => format!("{}: {}", tr("Hour"), crate::worldtime::hour_line()),
            CLOCK_MINUTE => format!("{}: {}", tr("Minute"), crate::worldtime::minute_line()),
            SYNC_PC_CLOCK => format!("{}: {}", tr("Sync to PC Clock"), if crate::worldtime::sync_pc_clock() { tr("on") } else { tr("off") }),
            MISSION_SAFE_WEATHER => format!("{}: {}", tr("Mission-Safe Weather"), crate::worldtime::mission_safe_weather_line()),
            VISUAL_MOOD => format!("{}: {}", tr("Visual Mood"), crate::worldtime::mood_line()),
            MOOD_STRENGTH => format!("{}: {}", tr("Mood Strength"), crate::worldtime::mood_strength_line()),
            DISTANT_LIGHTS_BLACKOUT => format!("{}: {}", tr("Distant Lights Blackout"), if crate::worldtime::blackout() { tr("on") } else { tr("off") }),
            UNLOCK_NEARBY_DOORS => tr("Unlock Nearby Doors").into(),
            HEADPHONES_MODE => crate::custom_radio::headphones_line(),
            SPOTIFY_ALT_TAB_PAUSE => crate::custom_radio::spotify_alt_tab_pause_line(),
            EQ_PRESET => crate::custom_radio::eq_preset_line(),
            EQ_BAND_0..=EQ_BAND_LAST => crate::custom_radio::eq_band_line(*i - EQ_BAND_0),
            EQ_RESET => tr("Reset Equalizer").into(),
            98 => format!("{}: {}", tr(ROOT[98]), crate::lang::name()),
            213 => format!("{}: {}", tr(ROOT[213]), about_version()),
            214 => format!("{}: mikakod", tr(ROOT[214])),
            215 => format!("{}: GPL-3.0-or-later", tr(ROOT[215])),
            216 => format!("{}: {}", tr(ROOT[216]), about_default_keys()),
            217 => format!("{}: {}", tr(ROOT[217]), tr(about_build())),
            218 => format!("{}: worldsmith by worldsmithh, Kerosene, openrage, gtadb.org", tr(ROOT[218])),
            219 => format!("{}: github.com/mikakod/MKTrainerVI", tr(ROOT[219])),
            221 => crate::custom_radio::mode_line(),
            297 => crate::custom_radio::status_line(),
            222 => crate::custom_radio::volume_line(),
            223 => crate::custom_radio::shuffle_line(),
            224 => crate::custom_radio::subfolders_line(),
            225 => crate::custom_radio::spatial_line(),
            227 => tr(ROOT[227]).to_string(),
        228 => crate::custom_radio::jam_line(),
            32 if TRACKED.load(Ordering::Relaxed) => format!("{}  \u{25cf}  {}", tr(ROOT[32]), tr("advanced tracker in this car")),
            _ => ROOT.get(*i).map_or_else(String::new, |&s| tr(s).to_string()),
        },
    }
}

fn owned_cars(g: &Game, stored_only: bool) -> Vec<(crate::garage::ItemSelection, String)> {
    let Ok(ped) = crate::game::player_ped(g) else { return Vec::new() };
    let all = crate::garage::items(g, ped);
    let text = |f: &str| crate::props::data_text(f).unwrap_or_default();
    let places: std::collections::HashMap<u32, String> =
        text("property-names.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).filter_map(|(h, n)| Some((u32::from_str_radix(h, 16).ok()?, n.to_string()))).collect();
    let garages = crate::garage::garages(&all);
    crate::garage::cars(&all)
        .into_iter()
        .filter(|c| !stored_only || garages.iter().any(|gr| gr.item == c.parent))
        .filter_map(|c| {
            let selected = crate::garage::ItemSelection::capture(c)?;
            let model = format!("{:08x}", c.hash);
            let place = garages.iter().find(|gr| gr.item == c.parent).map_or("active car".to_string(), |gr| places.get(&gr.property).cloned().unwrap_or_else(|| format!("garage {:08x}", gr.property)));
            Some((selected, format!("{model}  @ {place}")))
        })
        .collect()
}

pub(crate) fn me(g: &Game) -> Option<(u64, [f32; 3], [f32; 2])> {
    let ped = player_ped(g).ok()?;
    let (p, rot) = (world_position(ped)?, read::<[[f32; 4]; 3]>(ped + 0x40)?);
    Some((ped, p, [rot[1][0], rot[1][1]]))
}

// Only a successfully placed car may receive follow-up customizations.
// Static fallbacks and errors have no target, even if an older car is live.
enum SpawnOutcome {
    Drivable(crate::spawn::VehicleId),
    Message(String),
}

impl SpawnOutcome {
    fn variant(self, apply: impl FnOnce(crate::spawn::VehicleId) -> bool) -> Result<bool, String> {
        match self {
            Self::Drivable(car) => Ok(apply(car)),
            Self::Message(msg) => Err(msg),
        }
    }
}

fn spawn_variant(g: &Game, name: &str, hash: u64, size: f32, item: u32, preset: bool) -> Result<bool, String> {
    spawn_target(g, Kind::Vehicle, name, hash, size, Some(Default::default())).variant(|car| {
        if !car.live(g) || crate::spawn::vehicle_model_hash(car.ptr) != Some(hash) { return false; }
        let ok = if preset {
            crate::spawn::apply_vehicle_preset(g, car, item) > 0
        } else {
            crate::spawn::install_item_checked(g, car.ptr, car.generation, item)
        };
        if ok {
            crate::car::allow_spawned_start(g, car);
        }
        ok
    })
}

pub(crate) fn spawn_unique(g: &Game, name: &str, hash: u64, size: f32, set: &str, item: u32, preset: bool) -> String {
    match spawn_variant(g, name, hash, size, item, preset) {
        Ok(true) => format!("spawned {name} (drivable), {set}"),
        Ok(false) => format!("spawned {name} (drivable) ({set} not {})", if preset { "applied" } else { "installed" }),
        Err(msg) => msg,
    }
}

fn saved_paint_matches(colour: Option<u32>, finish: Option<u32>, fitted: impl Fn(u64) -> Option<u32>) -> bool {
    colour.is_none_or(|c| fitted(0x38) == Some(c))
        && finish.is_none_or(|f| fitted(0x20) == Some(f))
}

#[test]
fn saved_paint_checks_both_final_values_only_when_requested() {
    let fitted = |stride| if stride == 0x38 { Some(12) } else { Some(14) };
    assert!(saved_paint_matches(Some(12), Some(14), fitted));
    assert!(!saved_paint_matches(Some(12), Some(15), fitted));
    assert!(!saved_paint_matches(Some(11), Some(14), fitted));
    assert!(!saved_paint_matches(None, Some(14), |_| None));
    assert!(saved_paint_matches(Some(12), None, fitted));
    assert!(saved_paint_matches(None, None, |_| panic!("unexpected paint lookup")));
}

pub(crate) fn spawn_saved(
    g: &Game,
    hash: u64,
    parts: &[u32],
    colour: Option<u32>,
    finish: Option<u32>,
) -> String {
    let entry = MENU.lock().unwrap_or_else(|p| p.into_inner()).cats[Kind::Vehicle as usize]
        .iter().find(|e| e.hash == hash).map(|e| (e.name.clone(), e.size));
    let Some((name, size)) = entry else { return tr("Vehicle unavailable in current catalog").into() };
    if !crate::spawn::appearance_ready() {
        start_variants(g, &mut MENU.lock().unwrap_or_else(|p| p.into_inner()));
        return tr("Scanning parts, try again shortly").into();
    }
    let catalog = crate::spawn::appearance(g).get(&hash).map_or(&[][..], Vec::as_slice);
    let approved = crate::spawn::saved_vehicle_parts(parts, catalog);
    let car = match spawn_target(g, Kind::Vehicle, &name, hash, size, None) {
        SpawnOutcome::Drivable(car) => car,
        SpawnOutcome::Message(msg) => return msg,
    };
    if !car.live(g) || crate::spawn::vehicle_model_hash(car.ptr) != Some(hash) {
        return tr("Vehicle unavailable").into();
    }
    if !approved.is_empty() {
        crate::spawn::install_items_checked(g, car, &approved);
    }
    let paint_wanted = colour.is_some() || finish.is_some();
    if paint_wanted {
        if !crate::nap(std::time::Duration::from_millis(300))
            || !car.live(g)
            || crate::spawn::vehicle_model_hash(car.ptr) != Some(hash)
        {
            return tr("Vehicle unavailable").into();
        }
        for (stride, wanted) in [(0x38, colour), (0x20, finish)] {
            if wanted.is_some() {
                let _ = crate::spawn::respray_checked(g, car.ptr, car.generation, stride, wanted, true);
            }
        }
    }
    if !car.live(g) { return tr("Vehicle unavailable").into(); }
    let actual = crate::garage::look_of(g, car.ptr);
    let matched = approved.iter().filter(|h| actual.contains(h)).count();
    // Applying a finish can rebuild the colour panels. Compare the final
    // fitted values after both edits, including mixed or unreadable panels.
    let paint_matches = saved_paint_matches(colour, finish, |stride| {
        crate::spawn::workshop_palette(g, car.ptr, car.generation, stride).fitted
    });
    if !car.live(g) || crate::spawn::vehicle_model_hash(car.ptr) != Some(hash) {
        return tr("Vehicle unavailable").into();
    }
    crate::car::allow_spawned_start(g, car);
    let mut summary = format!("{name}: {matched}/{} {}", approved.len(), tr("saved parts matched"));
    if approved.len() < parts.len() {
        summary.push_str(&format!(", {} {}", parts.len() - approved.len(), tr("parts skipped")));
    }
    if paint_wanted {
        summary.push_str(", ");
        summary.push_str(if paint_matches { tr("paint matched") } else { tr("paint differed") });
    }
    summary
}

pub(crate) fn spawn_entry(g: &Game, kind: Kind, name: &str, hash: u64, size: f32) -> String {
    spawn_configured(g, kind, name, hash, size, Default::default())
}

fn spawn_configured(g: &Game, kind: Kind, name: &str, hash: u64, size: f32, options: crate::spawn::VehicleOptions) -> String {
    let mut options = options;
    if kind == Kind::Vehicle
        && let Some(looks) = crate::vehicles::police_looks(name)
        && (options.preset == 0 || !looks.contains(&options.preset))
    {
        options.preset = looks[0];
    }
    let preset = options.preset;
    match spawn_target(g, kind, name, hash, size, Some(options)) {
        SpawnOutcome::Drivable(car) => {
            if crate::vehicles::is_police_name(name) {
                crate::spawn::apply_police_preset(g, car, preset);
            }
            format!("spawned {name} (drivable)")
        }
        SpawnOutcome::Message(msg) => msg,
    }
}

// Saved vehicles require a working car. Catalog entries may fall back to a static model.
fn spawn_target(g: &Game, kind: Kind, name: &str, hash: u64, size: f32, options: Option<crate::spawn::VehicleOptions>) -> SpawnOutcome {
    use SpawnOutcome::{Drivable, Message};
    let Some((_, p, f)) = me(g) else { return Message("no player".into()) };
    let model = match kind {
        Kind::Prop | Kind::Building => crate::props::world_model(g, hash),
        _ => crate::spawn::model_by_hash(g, hash),
    };
    let Some(model) = model else {
        return Message(if matches!(kind, Kind::Prop | Kind::Building) {
            format!("{name}: model unavailable")
        } else {
            format!("{name}: not in this build")
        });
    };
    let ahead = match kind {
        Kind::Prop => 1.5 + size / 2.0,
        Kind::Building => 6.0 + size / 2.0,
        Kind::Vehicle | Kind::Person => 2.5 + size / 2.0,
        Kind::Song | Kind::Place | Kind::Weapon => 0.0,
    };
    let centre = [p[0] + f[0] * ahead, p[1] + f[1] * ahead];
    if kind == Kind::Vehicle {
        let bottom = crate::spawn::model_info(g, model).and_then(|mi| crate::mem::read::<f32>(mi + 0x38)).unwrap_or(-0.5);
        let at = [centre[0], centre[1], p[2] - 1.0 - bottom + 0.05];
        let dir = [-f[1], f[0]];
        if let Some(pending) = crate::spawn::spawn_vehicle_real(g, model, at, dir, options.unwrap_or_default()) {
            if !crate::nap(std::time::Duration::from_millis(1500)) {
                return Message(tr("Vehicle unavailable").into());
            }
            return match crate::spawn::vehicle_to_world(g, pending, at, dir) {
                Some(car) => {
                    crate::car::allow_spawned_start(g, car);
                    Drivable(car)
                }
                None => Message(tr("Vehicle unavailable").into()),
            };
        }
        if options.is_none() || crate::stopping() { return Message(tr("Vehicle unavailable").into()); }
    }
    let dir = if kind == Kind::Vehicle { [-f[1], f[0]] } else { [-f[0], -f[1]] };
    Message(match crate::spawn::spawn_centered(g, model, centre, p[2] - 1.0, dir) {
        Some(o) => {
            crate::props::remember(o);
            if kind == Kind::Vehicle { format!("spawned {name} (static: the real spawn failed)") } else { format!("spawned {name}") }
        }
        None => format!("{name}: spawn failed"),
    })
}

fn bring_nearest_vehicle(g: &Game, ped: u64, p: [f32; 3], f: [f32; 2]) -> String {
    let ptr = |a: u64| read::<u64>(a).filter(|&v| crate::mem::ptr_ok(v)).unwrap_or(0);
    let pool = ptr(g.base + g.build.offsets.entity_pools + 2 * 8);
    if pool == 0 {
        return "no vehicle within 400 m".into();
    }
    let (storage, elem, n, flags, occ) = (ptr(pool), u64::from(read::<u32>(pool + 8).unwrap_or(0)), read::<u32>(pool + 0xc).unwrap_or(0).min(4096), ptr(pool + 0x28), read::<u32>(pool + 0x30).unwrap_or(0));
    if storage == 0 || flags == 0 || occ == 0 || elem == 0 {
        return "no vehicle within 400 m".into();
    }
    let mut best: Option<(f32, u64)> = None;
    for i in 0..u64::from(n) {
        if read::<u32>(flags + i * 4).unwrap_or(0) & occ != occ { continue }
        let v = storage + i * elem;
        let Some(q) = world_position(v) else { continue };
        let d = (q[0] - p[0]).hypot(q[1] - p[1]);
        if (3.0..400.0).contains(&d) && best.is_none_or(|b| d < b.0) { best = Some((d, v)) }
    }
    let Some((d, v)) = best else { return "no vehicle within 400 m".into() };
    let name = read::<u64>(ptr(v + 0x20) + 0x60).unwrap_or(0);
    let to = [p[0] + f[0] * 4.0, p[1] + f[1] * 4.0, p[2] + 0.3];
    let ok = crate::spawn::teleport(g, v, to);
    let _ = ped;
    log!("menu: brought vehicle {v:#x} (model {name:016x}) from {d:.0} m: {ok}");
    if ok { format!("brought a vehicle from {d:.0} m (F to enter)") } else { "teleport failed".into() }
}

struct ClothesJob {
    busy: bool,
    done: Option<String>,
}

static CLOTHES_JOB: Mutex<ClothesJob> = Mutex::new(ClothesJob { busy: false, done: None });

fn publish_status(s: String) {
    let restart = s == "working...";
    MENU.lock().unwrap_or_else(|p| p.into_inner()).status = s;
    if restart {
        *TOAST.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

fn drain_clothes() {
    let Some(s) = CLOTHES_JOB.lock().unwrap_or_else(|p| p.into_inner()).done.take() else { return };
    let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
    if m.status == "working..." {
        m.status = s;
    }
}

/// Publish a finished async radio play (Find Song / Saved Tracks) to the
/// status line. Same shape as the clothes job.
fn drain_radio() {
    let Some(s) = crate::radio::play_done() else { return };
    let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
    if m.status == "working..." {
        m.status = s;
    }
}

fn start_clothes(g: &Game, restore_only: bool) -> String {
    let request = crate::outfit::clothes_request(restore_only);
    {
        let mut j = CLOTHES_JOB.lock().unwrap_or_else(|p| p.into_inner());
        if j.busy {
            return "already changing clothes".into();
        }
        j.busy = true;
        j.done = None;
    }
    let g = *g;
    let t = std::thread::spawn(move || {
        let s = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::outfit::change_clothes(&g, request))).unwrap_or_else(|_| "clothes change failed".into());
        log!("menu: {s}");
        let mut j = CLOTHES_JOB.lock().unwrap_or_else(|p| p.into_inner());
        j.busy = false;
        j.done = Some(s);
    });
    store_bg_thread(&CLOTHES_THREAD, t);
    "working...".into()
}

// Keep game actions on their original thread. Only the menu's status readback
// is deferred. Direct callers still receive a synchronous result.
enum Feedback {
    Wanted(u64),
    Fuel([u64; 2], String),
}

impl Feedback {
    fn delay(&self) -> std::time::Duration {
        std::time::Duration::from_millis(match self {
            Self::Wanted(_) => 500,
            Self::Fuel(..) => 300,
        })
    }

    fn read(self, g: &Game) -> Option<String> {
        match self {
            Self::Wanted(ped) if player_ped(g).ok() == Some(ped) => {
                Some(match crate::wanted::level(g, ped)? {
                    0 => "wanted level stays 0 (never wanted or police ignore me is on)".into(),
                    now => format!("wanted level {now}"),
                })
            }
            Self::Wanted(_) => None,
            Self::Fuel(vehicle, before) => {
                let (current, after) = crate::toggles::fuel()?;
                (current == vehicle).then(|| format!("tank {} -> {after}", before.split(" /").next().unwrap_or("")))
            }
        }
    }
}

struct PendingFeedback {
    due: std::time::Instant,
    marker: String,
    check: Feedback,
}

thread_local! {
    static FEEDBACK: std::cell::RefCell<Option<PendingFeedback>> = const { std::cell::RefCell::new(None) };
}

fn defer_feedback(i: usize, check: Feedback) -> String {
    let marker = format!("{}...", tr(ROOT[i]));
    FEEDBACK.set(Some(PendingFeedback {
        due: std::time::Instant::now() + check.delay(),
        marker: marker.clone(),
        check,
    }));
    marker
}

fn drain_feedback(g: &Game) {
    let pending = FEEDBACK.with_borrow_mut(|slot| {
        slot.take_if(|p| !is_open() || std::time::Instant::now() >= p.due)
    });
    let Some(p) = pending else { return };
    // Never hold the menu lock across a script call. Ignore superseded results.
    {
        let mut m = MENU.lock().unwrap_or_else(|e| e.into_inner());
        if m.status != p.marker { return; }
        if !m.open {
            m.status.clear();
            return;
        }
    }
    let result = p.check.read(g).unwrap_or_default();
    let mut m = MENU.lock().unwrap_or_else(|e| e.into_inner());
    if m.open && m.status == p.marker {
        m.status = result;
    }
}

#[test]
fn menu_feedback_is_delayed_and_replaced_by_newer_actions() {
    let start = std::time::Instant::now();
    let first = defer_feedback(24, Feedback::Wanted(1));
    let second = defer_feedback(38, Feedback::Fuel([2, 3], String::new()));
    let p = FEEDBACK.take().unwrap();
    assert_ne!(first, second);
    assert_eq!(p.marker, second);
    assert!(p.due >= start + std::time::Duration::from_millis(300));
    assert_eq!(Feedback::Wanted(1).delay().as_millis(), 500);
    assert!(FEEDBACK.take().is_none());
}

pub(crate) fn run_action(g: &Game, i: usize) -> String {
    run_action_inner(g, i, false, None)
}

pub(crate) fn skip_hotkey(g: &Game, pressed: std::time::Instant) {
    let result = skip_checkpoint(g, pressed);
    *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((result, std::time::Instant::now()));
}

fn skip_checkpoint(g: &Game, pressed: std::time::Instant) -> String {
    if me(g).is_none() { return "no player".into(); }
    crate::mission::skip(pressed)
}

fn run_action_inner(g: &Game, i: usize, defer: bool, section: Option<usize>) -> String {
    // Only activate() can dispatch these after two presses on the same row.
    if matches!(i, 80 | 86 | 91 | 161 | TURN_OFF_ALL_CHEATS | COMPLETE_MISSION) {
        return String::new();
    }
    if i == CHAMS {
        return crate::esp::chams::toggle();
    }
    if i == CHAMS_TARGETS {
        return crate::esp::chams::step_targets(true);
    }
    if (CHAMS_VISIBLE_COLOUR..=CHAMS_WALL_BRIGHTNESS).contains(&i) {
        return crate::esp::chams::step(i - CHAMS_VISIBLE_COLOUR, true);
    }
    if i == CHAMS_EMISSION {
        return crate::esp::chams::toggle_emission();
    }
    if i == CHAMS_EMISSION_STRENGTH {
        return crate::esp::chams::step_strength(true);
    }
    if i == 287 {
        return step_prompt_style(true);
    }
    if i == 292 {
        return step_clothing_range(true);
    }
    if (293..=295).contains(&i) {
        use crate::outfit::CrowdAction::*;
        let action = match i { 293 => All, 294 => Next, _ => Restore };
        return crate::outfit::crowd(g, clothing_metres() as f32, action);
    }
    if i == 284 {
        return step_ignite(true);
    }
    if i == 279 {
        return step_distance(true);
    }
    if i == 280 {
        PAUSED_KEYS.fetch_xor(true, Ordering::Relaxed);
        return pause_label();
    }
    if (267..=278).contains(&i) {
        if matches!(i, 267..=271) && section != Some(48) && !crate::spawn::appearance_ready() {
            start_variants(g, &mut MENU.lock().unwrap_or_else(|p| p.into_inner()));
            if i == 267 {
                return tr("Scanning parts, try again shortly").into();
            }
        }
        return crate::workshop::run(g, i, section == Some(48));
    }
    if i == 98 {
        return crate::lang::step(true);
    }
    if i == 187 {
        return step_theme(true);
    }
    if i == 181 {
        return step_menu_scale(true);
    }
    if i == 182 {
        return step_menu_opacity(true);
    }
    if i == ROW_DESCRIPTIONS_ACT {
        let on = !row_descriptions_on();
        set_row_descriptions(on);
        return format!("{} {}", tr("Row Descriptions"), if on { tr("on") } else { tr("off") });
    }
    if i == COPY_VEH_CODE {
        return collection::copy_code(g, CARS);
    }
    if i == IMPORT_VEH_CODE {
        return collection::import_code(CARS);
    }
    if i == COPY_OUTFIT_CODE {
        return collection::copy_code(g, OUTFITS);
    }
    if i == IMPORT_OUTFIT_CODE {
        return collection::import_code(OUTFITS);
    }
    if i == COPY_THEME_CODE {
        return copy_theme_code();
    }
    if i == IMPORT_THEME_CODE {
        return import_theme_code();
    }
    if i == LIVE_PREVIEW {
        return crate::workshop::toggle_live_preview();
    }
    if i == RESTORE_ORIGINAL_PAINT {
        return crate::workshop::restore_original_paint();
    }
    if i == UNDO_LAST_LOADOUT {
        return crate::loadouts::undo_last_loadout(g);
    }
    if i == PAUSE_SAFE_TELEPORT {
        return crate::positions::toggle_pause_safe_teleport();
    }
    if i == SAVE_GUARD_MORPHED {
        return crate::swap::toggle_hold_saves_while_morphed();
    }
    if i == CLOCK_HOUR {
        return crate::worldtime::step_hour(g, true);
    }
    if i == CLOCK_MINUTE {
        return crate::worldtime::step_minute(g, true);
    }
    if i == SYNC_PC_CLOCK {
        return crate::worldtime::toggle_sync_pc_clock();
    }
    if i == MISSION_SAFE_WEATHER {
        return crate::worldtime::toggle_mission_safe_weather();
    }
    if i == VISUAL_MOOD {
        return crate::worldtime::step_mood(true);
    }
    if i == MOOD_STRENGTH {
        return crate::worldtime::step_mood_strength(true);
    }
    if i == DISTANT_LIGHTS_BLACKOUT {
        return crate::worldtime::toggle_blackout();
    }
    if i == UNLOCK_NEARBY_DOORS {
        return crate::worldtime::unlock_nearby_doors(g);
    }
    if i == HEADPHONES_MODE {
        return crate::custom_radio::toggle_headphones();
    }
    if i == SPOTIFY_ALT_TAB_PAUSE {
        return crate::custom_radio::toggle_spotify_alt_tab_pause();
    }
    if i == EQ_PRESET {
        return crate::custom_radio::step_eq_preset(true);
    }
    if (EQ_BAND_0..=EQ_BAND_LAST).contains(&i) {
        return crate::custom_radio::step_eq_band(i - EQ_BAND_0, 1);
    }
    if i == EQ_RESET {
        return crate::custom_radio::reset_eq();
    }
    if i == 222 {
        return crate::custom_radio::step_volume(true);
    }
    if i == 114 {
        let on = !crate::padmenu::enabled();
        crate::padmenu::set_enabled(on);
        return format!("{} {}", tr(ROOT[114]), if on { tr("on") } else { tr("off") });
    }
    if i == 211 {
        return if crate::padmenu::engage() {
            "Controller engaged — pad now drives the menu".into()
        } else {
            "Controller is already driving the menu".into()
        };
    }
    if i == 115 {
        let on = !prompts_on();
        set_prompts(on);
        return format!("{} {}", tr(ROOT[115]), if on { tr("on") } else { tr("off") });
    }
    if i == 183 {
        let on = !alt_mouse_on();
        set_alt_mouse(on);
        return format!("{} {}", tr(ROOT[183]), if on { tr("on") } else { tr("off") });
    }
    if i == 116 {
        let on = !streamer_on();
        set_streamer(on);
        return format!("{} {}", tr(ROOT[116]), if on { tr("on") } else { tr("off") });
    }
    if i == 162 {
        return crate::director::toggle_ghost();
    }
    if i == 163 {
        return crate::director::toggle_clean();
    }
    if i == 164 {
        return crate::runspeed::step(true);
    }
    if i == 165 {
        return crate::loadouts::apply(g);
    }
    if i == 166 {
        return crate::loadouts::save_current();
    }
    if i == 167 {
        return crate::loadouts::apply_saved(g);
    }
    if i == 168 {
        return crate::inspector::select_next(g);
    }
    if i == 169 {
        return crate::inspector::act(g);
    }
    if i == 170 {
        return crate::scenarios::step_group(true);
    }
    if i == 171 {
        return crate::scenarios::play(g);
    }
    if i == 172 {
        return crate::scenarios::toggle_target();
    }
    if i == 173 {
        return crate::scenarios::stop(g);
    }
    if i == 174 {
        return crate::places::step_region(true);
    }
    if i == 175 {
        return crate::places::go(g);
    }
    if i == 176 {
        return crate::clothes::apply_look(g);
    }
    if i == 177 {
        return crate::clothes::step_cat(true);
    }
    if i == 178 {
        return crate::clothes::wear_on_npc(g);
    }
    if i == 179 {
        return crate::clothes::step_gender(true);
    }
    let Some((ped, p, f)) = me(g) else { return "no player".into() };
    match i {
        t if t == TOGGLE + 5 || t == TOGGLE + 6 => crate::toggles::cycle_level(t - TOGGLE - 5),
        t if t == TOGGLE + 43 => crate::toggles::step_vignette(true),
        t if t == TOGGLE + crate::toggles::JETPACK && !crate::toggles::is_on(crate::toggles::JETPACK) && crate::toggles::in_vehicle() => "get out of the car first".into(),
        k @ TOGGLE..EXTRA => crate::toggles::NAMES.get(k - TOGGLE).map_or_else(String::new, |&name| format!("{} {}", tr(name), if crate::toggles::toggle(k - TOGGLE) { tr("on") } else { tr("off") })),
        22 => crate::car::no_key_needed(g),
        40 => match crate::spawn::nearest_vehicle(g, 3.0) {
            Some(v) => {
                let game = *g;
                let car = crate::spawn::VehicleId::capture(&game, v);
                let r = crate::scriptthread::call_if_pending(move || {
                    use crate::scriptthread::native;
                    if !car?.live(&game) { return None; }
                    let h = crate::scriptthread::handle_of(game.base, v);
                    if h[0] == 0 { return None; }
                    let locked = native(0xB0DB_962C_3798_02EB, &h)?[0] as u32 > 1;
                    native(0xF8A2_AA26_6908_7595, &[h[0], h[1], if locked { 1 } else { 2 }])?;
                    native(0xB0DB_962C_3798_02EB, &h).map(|r| r[0] as u32)
                })
                .flatten();
                match r {
                    Some(s) => {
                        HERE.lock().unwrap_or_else(|p| p.into_inner()).locked = s > 1;
                        if s > 1 { format!("car locked ({s})") } else { format!("car unlocked ({s})") }
                    }
                    None => "could not lock".into(),
                }
            }
            None => "get in or next to a car first".into(),
        },
        41 => crate::toggles::next_weather(),
        43 => crate::toggles::cycle_fly(),
        83 => crate::jiggle::cycle(g, 0),
        84 => crate::jiggle::cycle(g, 1),
        94..=97 | 289..=291 => tr("Open the editor to review changes.").into(),
        85 => {
            crate::wallet::refresh(g);
            crate::wallet::BALANCES.lock().unwrap_or_else(|p| p.into_inner()).clone()
        }
        87 => crate::wanted::max_out(g, ped),
        88 => crate::people::copy_nearest(g),
        i if key_bind(i).is_some() => retarget(i, true),
        99 => crate::people::remove_spawned(g),
        100 => crate::toggles::return_fly_start(g),
        89 => (0..crate::people::SAVED_COUNT).map(crate::people::saved_label).collect::<Vec<_>>().join(" | "),
        67 => crate::car::engine(),
        68 => crate::car::lights(),
        69 => crate::car::doors(),
        70 => crate::car::hazards(g),
        71 => crate::car::bring_mine(g),
        72 => crate::car::autopilot(g),
        117 | 120 | 151 => crate::radio::report(),
        118 => crate::radio::retune(true),
        119 => crate::radio::retune(false),
        121 => crate::radio::restart(),
        122 => crate::radio::nudge(-15.0),
        123 => crate::radio::nudge(15.0),
        124 => crate::radio::skip_song(),
        150 => crate::radio::skip_song_back(),
        126 => crate::radio::capture_free(),
        286 => crate::radio::toggle_parked(),
        128 => crate::radio::toggle_power(),
        129 => crate::radio::toggle_freeze(),
        130 => crate::radio::skip_station_30(),
        131 => crate::radio::toggle_repeat(),
        132 => crate::radio::toggle_entity_radio(g),
        133 => crate::law::escape(),
        134 => crate::law::frame_nearest(g),
        135 => crate::law::step_difficulty(true),
        136 => crate::law::toggle_cops(),
        216 => format!("{}: {}", tr(ROOT[216]), about_default_keys()),
        213..=215 | 217 => format!("MKTrainerVI {} ({})", about_version(), tr(about_build())),
        218 => "worldsmith by worldsmithh, Kerosene, openrage, gtadb.org (CC BY 4.0)".into(),
        219 => open_url(GITHUB_URL, "GitHub"),
        UPDATE => {
            dismiss_update_toast();
            open_url(crate::updater::RELEASES_URL, "Releases")
        }
        FIRST_TIME_HELP => show_welcome(),
        221 => crate::custom_radio::step_mode(true),
        223 => crate::custom_radio::toggle_shuffle(),
        224 => crate::custom_radio::toggle_subfolders(),
        225 => crate::custom_radio::toggle_spatial(),
        227 => crate::custom_radio::rescan_folder(),
        228 => crate::custom_radio::step_jam(true),
        297 => crate::custom_radio::status_line(),
        298 => crate::custom_radio::open_music_folder(),
        299 => crate::custom_radio::choose_music_folder(),
        137 => crate::law::report(),
        138 => crate::worldtime::step_date(true),
        139 => crate::worldtime::step_flow(true),
        141 => crate::worldtime::step_rain(true),
        143 => crate::worldtime::step_sea(true),
        144 => crate::worldtime::lightning(g),
        145 => crate::condition::step_sweat(true),
        146 => crate::condition::step_soak(true),
        147 => crate::condition::step_mood(true),
        148 => crate::condition::toggle_breath(),
        149 => crate::condition::cleanup(),
        73 => crate::world::kill_near(g),
        283 => crate::world::ignite_near(g),
        74 => crate::world::nuke(g),
        75 => crate::world::clear_area(g),
        76 => crate::swap::switch_lead(),
        77 => crate::swap::play_nearest(g),
        78 => crate::swap::back_to_me(),
        81 => crate::swap::play_as(g, QUICK_PICKS[1].1, "Vicki"),
        82 => crate::swap::play_as(g, QUICK_PICKS[0].1, "Mandy"),
        44 => crate::people::spawn(g),
        63 => crate::people::spawn_enemies(g),
        57 => crate::outfit::next_outfit(g),
        58 => crate::outfit::remove_piece(g),
        59 => crate::outfit::put_back(g),
        60 => start_clothes(g, false),
        61 => crate::outfit::toggle_guards(g),
        46 => crate::people::cycle_count(),
        47 => crate::people::bodyguards(g),
        66 => crate::people::cycle_guard_count(),
        48 => crate::people::dismiss(g),
        49 => crate::people::give_weapons(g),
        51 => crate::character::armour(g),
        52 => crate::wanted::next_crime_tier(),
        53 => match crate::positions::to_objective(g) {
            Ok(car) => if car { tr("Teleported with your vehicle").into() } else { tr("Teleported").into() },
            Err(msg) => {
                if !is_open() {
                    *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((msg.into(), std::time::Instant::now()));
                }
                msg.into()
            }
        },
        54 => crate::people::act_on_nearby(g),
        55 => crate::esp::cycle(),
        56 => crate::esp::cycle_range(),
        105 => crate::esp::step_box(true),
        106 => crate::esp::step_loot_style(true),
        107 => crate::esp::step_theme(true),
        108 => crate::esp::step_shape(true),
        109 => crate::esp::step_labels(true),
        42 => {
            let c = (CORNER.load(Ordering::Relaxed) + 1) % 4;
            CORNER.store(c, Ordering::Relaxed);
            format!("{}: {}", tr("Menu"), tr(CORNERS[c]))
        }
        3 => bring_nearest_vehicle(g, ped, p, f),
        23 => crate::wanted::clear_all(),
        24 => {
            let n = crate::wanted::level(g, ped).unwrap_or(0) + 1;
            if !crate::wanted::set_level(g, ped, n) {
                return "could not set the wanted level".into();
            }
            if defer {
                return defer_feedback(i, Feedback::Wanted(ped));
            }
            crate::nap(std::time::Duration::from_millis(500));
            match crate::wanted::level(g, ped).unwrap_or(0) {
                0 => "wanted level stays 0 (never wanted or police ignore me is on)".into(),
                now => format!("wanted level {now}"),
            }
        }
        25 => {
            let on = !crate::wanted::NEVER.load(std::sync::atomic::Ordering::Relaxed);
            crate::wanted::set_never(g, ped, on);
            format!("{} {}", tr(ROOT[25]), if on { tr("on") } else { tr("off") })
        }
        26..=28 => {
            let f = [&crate::player::GOD, &crate::player::AMMO, &crate::player::STAMINA][i - 26];
            let on = !f.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
            match i {
                26 => crate::player::set_player_god(g, on),
                27 => crate::player::set_ammo(g, ped, on),
                _ => crate::player::set_stamina(g, ped, on),
            }
            format!("{} {}", tr(ROOT[i]), if on { tr("on") } else { tr("off") })
        }
        29 => if crate::player::heal_player(g) { "healed".into() } else { "could not heal".into() },
        30 => match crate::spawn::nearest_vehicle(g, 3.0) {
            Some(v) if crate::player::fix_car(g, v) => "car repaired".into(),
            _ => "get in or next to a car first".into(),
        },
        31 => time_of_day(g, true),
        32 => match crate::spawn::nearest_vehicle(g, 3.0) {
            Some(v) => match crate::spawn::clear_slot(g, v, crate::spawn::TRACKER_SLOT) {
                0 => "this car has no tracker".into(),
                _ => "tracker removed".into(),
            },
            None => "get in or next to a car first".into(),
        },
        4 => if crate::spawn::delete_last_vehicle(g) { "removed last spawned vehicle".into() } else { "no spawned vehicle to remove".into() },
        5 | 6 => {
            let metres = forward_metres() as f32;
            let forward = (i == 5).then_some([f[0] * metres, f[1] * metres]);
            match crate::positions::relative_checked(forward) {
                Ok(car) => format!("{}{}", if i == 5 { format!("{}: {metres} m", tr(ROOT[i])) } else { tr(ROOT[i]).to_string() }, if car { ", with your car" } else { "" }),
                Err(msg) => {
                    if !is_open() {
                        *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((msg.into(), std::time::Instant::now()));
                    }
                    msg.into()
                }
            }
        }
        ACTIVE_EFFECTS => String::new(),
        7 => (0..crate::positions::COUNT).map(crate::positions::label).collect::<Vec<_>>().join(" | "),
        9 => match crate::positions::to_waypoint(g) {
            Ok(car) => if car { tr("Teleported with your vehicle").into() } else { tr("Teleported").into() },
            Err(msg) => {
                if !is_open() {
                    *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((msg.into(), std::time::Instant::now()));
                }
                msg.into()
            }
        },
        10 => match crate::spawn::last_vehicle(g) {
            None => "no vehicle spawned yet".into(),
            Some(car) if crate::spawn::seat_driver_checked(g, ped, car) => "in the driver's seat".into(),
            _ => "could not seat the player".into(),
        },
        11 => format!("removed {} spawned vehicles", crate::spawn::delete_spawned_vehicles(g)),
        12 => dirt_colour(g, true),
        13 => {
            let n = crate::wallet::fill_amount();
            if crate::spawn::give_cash(g, ped, n) { format!("wallet: +${n}") } else { "the wallet is already full".into() }
        }
        64 => quick_pick(true),
        90 => start_clothes(g, true),
        36..=39 => {
            if !crate::toggles::in_vehicle() {
                return "get in a car first".into();
            }
            let before = if i == 38 { crate::toggles::fuel() } else { None };
            crate::toggles::once([crate::toggles::FLIP, crate::toggles::BOOST, crate::toggles::REFUEL, crate::toggles::FILTHY][i - 36]);
            if let Some((vehicle, before)) = before {
                if defer {
                    return defer_feedback(i, Feedback::Fuel(vehicle, before));
                }
                crate::nap(std::time::Duration::from_millis(300));
                return crate::toggles::fuel().map_or("tank full".into(), |(_, f)| format!("tank {} -> {f}", before.split(" /").next().unwrap_or("")));
            }
            ["flipped", "boost!", "tank full", "as filthy as it gets"][i - 36].into()
        }
        35 => crate::wallet::change_bank(g, crate::wallet::Deposit::Fill),
        281 => crate::wallet::change_bank(g, crate::wallet::Deposit::Add(bank_pick())),
        14 | 15 => {
            let car = match crate::spawn::nearest_vehicle(g, 3.0) {
                Some(ptr) => crate::spawn::VehicleId::capture(g, ptr),
                None => crate::spawn::last_vehicle(g),
            };
            let Some(car) = car else { return "no vehicle".into() };
            let (slot, label, error) = if i == 14 { (0x38, "paint", "could not paint") } else { (0x20, "finish", "could not change finish") };
            crate::spawn::respray_checked(g, car.ptr, car.generation, slot, None, false)
                .map_or_else(|| error.into(), |h| format!("{label} {h:#x}"))
        }
        16 => {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let Some(car) = crate::spawn::last_vehicle(g) else { return "no vehicle spawned yet".into() };
            let Some(hash) = crate::spawn::vehicle_model_hash(car.ptr) else {
                return "no vehicle spawned yet".into();
            };
            let presets = crate::spawn::presets_of(g, hash);
            if presets.is_empty() {
                return "this model has no variation presets".into();
            }
            let i = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % presets.len();
            let options = crate::spawn::VehicleOptions { preset: presets[i], part: None };
            crate::spawn::delete_vehicle(g, car);
            format!("variant {}/{} ({:#x}): {}", i + 1, presets.len(), presets[i], spawn_configured(g, Kind::Vehicle, "variant", hash, 5.0, options))
        }
        17 => {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let Some(car) = crate::spawn::last_vehicle(g) else { return "no vehicle spawned yet".into() };
            let Some(hash) = crate::spawn::vehicle_model_hash(car.ptr) else {
                return "no vehicle spawned yet".into();
            };
            let parts = crate::spawn::parts_of(g, hash);
            if parts.is_empty() {
                return "this model has no part presets".into();
            }
            let i = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % parts.len();
            let whole = crate::spawn::LAST_PRESET.load(std::sync::atomic::Ordering::Relaxed);
            let options = crate::spawn::VehicleOptions { preset: whole, part: Some(parts[i]) };
            crate::spawn::delete_vehicle(g, car);
            format!("upgrade {}/{} ({:#x}): {}", i + 1, parts.len(), parts[i], spawn_configured(g, Kind::Vehicle, "upgrade", hash, 5.0, options))
        }
        18 => {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let Some(car) = crate::spawn::last_vehicle(g) else { return "no vehicle spawned yet".into() };
            let Some(hash) = crate::spawn::vehicle_model_hash(car.ptr) else {
                return "no vehicle spawned yet".into();
            };
            let list = crate::spawn::unique_variants(g, hash);
            if list.is_empty() {
                return "no unique variants listed for this model".into();
            }
            let i = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % list.len();
            let (name, item, preset) = &list[i];
            crate::spawn::delete_vehicle(g, car);
            match spawn_variant(g, "variant", hash, 5.0, *item, *preset) {
                Ok(true) => format!("{name} ({}/{}): spawned variant (drivable)", i + 1, list.len()),
                Ok(false) => format!("{name}: could not install"),
                Err(msg) => msg,
            }
        }
        19 | 33 => match crate::spawn::nearest_vehicle(g, 6.0) {
            Some(v) => crate::spawn::randomize(g, v, i == 33),
            None => "no vehicle within 6 m".into(),
        },
        _ => String::new(),
    }
}

fn step1(v: usize, n: usize, fwd: bool) -> usize {
    if fwd { v % n + 1 } else if v <= 1 { n } else { v - 1 }
}

const TIMES: [(Option<i32>, &str); 5] = [
    (None, "Game"),
    (Some(7), "morning"),
    (Some(12), "noon"),
    (Some(19), "evening"),
    (Some(0), "midnight"),
];
static TIME: AtomicUsize = AtomicUsize::new(0);
static TIME_ORIG: Mutex<Option<(i32, i32, i32)>> = Mutex::new(None);

fn time_of_day(g: &Game, fwd: bool) -> String {
    let n = TIMES.len();
    let prev = TIME.load(Ordering::Relaxed) % n;
    let k = if fwd { (prev + 1) % n } else { (prev + n - 1) % n };
    if prev == 0 && k != 0 {
        if let Some(hms) = crate::player::read_time() {
            *TIME_ORIG.lock().unwrap_or_else(|e| e.into_inner()) = Some(hms);
        }
    }
    TIME.store(k, Ordering::Relaxed);
    match TIMES[k] {
        (None, name) => {
            if let Some((h, m, s)) = TIME_ORIG.lock().unwrap_or_else(|e| e.into_inner()).take() {
                crate::player::set_time_hms(g, h, m, s);
            }
            format!("{}: {}", tr(ROOT[31]), tr(name))
        }
        (Some(h), name) => {
            crate::worldtime::set_sync_pc_clock(false);
            crate::player::set_time(g, h);
            format!("time: {name} ({h}:00)")
        }
    }
}

pub(crate) fn reset_time(g: &Game) {
    TIME.store(0, Ordering::Relaxed);
    if let Some((h, m, s)) = TIME_ORIG.lock().unwrap_or_else(|e| e.into_inner()).take() {
        crate::player::set_time_hms(g, h, m, s);
    }
}

const DIRTS: [(&str, [f32; 3]); 6] = [("red", [0.8, 0.02, 0.02]), ("blue", [0.02, 0.1, 0.8]), ("green", [0.05, 0.6, 0.08]), ("gold", [0.8, 0.55, 0.1]), ("white", [0.9, 0.9, 0.9]), ("black", [0.02, 0.02, 0.02])];
static DIRT: AtomicUsize = AtomicUsize::new(0);

fn dirt_colour(g: &Game, fwd: bool) -> String {
    let Some(car) = crate::spawn::last_vehicle(g) else { return "no vehicle spawned yet".into() };
    let k = step1(DIRT.load(Ordering::Relaxed), DIRTS.len(), fwd);
    DIRT.store(k, Ordering::Relaxed);
    let (name, rgb) = DIRTS[k - 1];
    if crate::spawn::set_dirt_checked(g, car, rgb) { format!("dirt colour {name}") } else { "could not recolour".into() }
}

fn quick_pick(fwd: bool) -> String {
    let k = step1(QUICK.load(Ordering::Relaxed), QUICK_PICKS.len(), fwd);
    QUICK.store(k, Ordering::Relaxed);
    let (name, key) = QUICK_PICKS[k - 1];
    crate::people::choose(key, name)
}

fn is_pick_run(i: usize) -> bool {
    matches!(i, 47 | 54 | 165 | 167 | 169 | 171 | 175 | 176 | 178 | 269 | 272 | 274 | 281)
}

fn slider(i: usize) -> Option<(Option<usize>, usize)> {
    use crate::{esp, jiggle, people, toggles};
    let at = |v: usize, n: usize| Some((Some(v % n), n));
    let at1 = |v: usize, n: usize| Some((v.checked_sub(1), n));
    match i {
        281 => at(BANK_PICK.load(Ordering::Relaxed), BANK_AMOUNTS.len()),
        292 => at(CLOTHING_RANGE.load(Ordering::Relaxed), CLOTHING_STEPS),
        284 => at(IGNITE_PICK.load(Ordering::Relaxed), IGNITE_RANGES.len()),
        287 => at(PROMPT_STYLE.load(Ordering::Relaxed), PROMPT_STYLES.len()),
        279 => at(DISTANCE.load(Ordering::Relaxed), DISTANCES.len()),
        268 | 269 | 272 | 274 | 276 => crate::workshop::slider(i),
        236..=265 => crate::scene::slider(i),
        43 => at(toggles::FLY_SPEED.load(Ordering::Relaxed) as usize, toggles::FLY.len()),
        47 => at(people::SQUAD_MIX.load(Ordering::Relaxed), 2),
        54 => at(people::NEAR_ACT.load(Ordering::Relaxed), people::NEAR_ACTIONS.len()),
        164 => at(crate::runspeed::STEP.load(Ordering::Relaxed) as usize, crate::runspeed::STEPS.len()),
        165 => at(crate::loadouts::PRESET.load(Ordering::Relaxed), 4),
        167 => at(crate::loadouts::SAVED_SEL.load(Ordering::Relaxed), 8),
        168 => Some(crate::inspector::sel_slider()),
        169 => at(crate::inspector::ACT.load(Ordering::Relaxed), crate::inspector::ACTIONS.len()),
        170 => at(crate::scenarios::GROUP.load(Ordering::Relaxed), crate::scenarios::GROUPS.len()),
        171 => at(crate::scenarios::anim_index(), crate::scenarios::anim_count().max(1)),
        174 => Some(crate::places::region_slider()),
        175 => at(crate::places::place_index(), crate::places::place_count().max(1)),
        176 => {
            let (i, n) = crate::clothes::look_slider();
            at(i, n)
        }
        177 => Some(crate::clothes::cat_slider()),
        178 => at(crate::clothes::item_index(), crate::clothes::item_count().max(1)),
        179 => at(crate::clothes::GENDER.load(Ordering::Relaxed), crate::clothes::GENDERS.len()),
        222 => at(crate::custom_radio::VOLUME.load(Ordering::Relaxed) as usize, 101),
        228 => at(crate::custom_radio::JAM_STYLE.load(Ordering::Relaxed) as usize, crate::custom_radio::headbang::JamStyle::COUNT),
        EQ_PRESET => at(crate::custom_radio::eq_preset_idx(), crate::custom_radio::EqPreset::COUNT),
        EQ_BAND_0..=EQ_BAND_LAST => {
            let (pos, total) = crate::custom_radio::eq_band_slider(i - EQ_BAND_0);
            at(pos, total)
        }
        t if t == TOGGLE + 5 || t == TOGGLE + 6 => at(toggles::LEVEL[t - TOGGLE - 5].load(Ordering::Relaxed) as usize, toggles::LEVELS.len()),
        t if t == TOGGLE + 43 => at(toggles::VIGNETTE.load(Ordering::Relaxed) as usize, toggles::VIGNETTES.len()),
        41 => at(toggles::WEATHER.load(Ordering::Relaxed) as usize, toggles::WEATHERS.len()),
        55 => at(esp::MODE.load(Ordering::Relaxed), esp::MODES.len()),
        56 => at(esp::RANGE.load(Ordering::Relaxed), 4),
        105 => at(esp::BOX_STYLE.load(Ordering::Relaxed), esp::BOX_STYLES.len()),
        106 => at(esp::LOOT_STYLE.load(Ordering::Relaxed), esp::LOOT_STYLES.len()),
        107 => at(esp::THEME.load(Ordering::Relaxed), esp::THEMES.len()),
        108 => at(esp::SHAPE.load(Ordering::Relaxed), esp::SHAPES.len()),
        109 => at(esp::LABELS.load(Ordering::Relaxed), esp::LABEL_MODES.len()),
        CHAMS_TARGETS => at(esp::chams::target_mode(), esp::chams::TARGETS.len()),
        CHAMS_EMISSION_STRENGTH => at(esp::chams::emission_strength(), 11),
        CHAMS_VISIBLE_COLOUR..=CHAMS_WALL_BRIGHTNESS => {
            let (value, count) = esp::chams::slider(i - CHAMS_VISIBLE_COLOUR);
            at(value, count)
        }
        46 => at(people::COUNT.load(Ordering::Relaxed), people::COUNTS.len()),
        66 => at(people::GUARD_COUNT.load(Ordering::Relaxed), people::GUARD_SIZES.len()),
        83 | 84 => at(jiggle::LEVEL[i - 83].load(Ordering::Relaxed), jiggle::LEVELS[i - 83]),
        42 => at(CORNER.load(Ordering::Relaxed), CORNERS.len()),
        181 => at(MENU_SCALE.load(Ordering::Relaxed), MENU_SCALES.len()),
        182 => at(MENU_OPACITY.load(Ordering::Relaxed), MENU_OPACITIES.len()),
        187 => at(THEME.load(Ordering::Relaxed), THEMES.len()),
        98 => Some((Some(crate::lang::slider().0), crate::lang::slider().1)),
        52 => at(HERE.lock().unwrap_or_else(|p| p.into_inner()).crime, 7),
        31 => at(TIME.load(Ordering::Relaxed), TIMES.len()),
        12 => at1(DIRT.load(Ordering::Relaxed), DIRTS.len()),
        64 => at1(QUICK.load(Ordering::Relaxed), QUICK_PICKS.len()),
        135 => at(crate::law::DIFFICULTY.load(Ordering::Relaxed), crate::law::DIFFS.len()),
        138 => Some((None, 0)),
        139 => at(crate::worldtime::FLOW.load(Ordering::Relaxed), crate::worldtime::FLOWS.len()),
        CLOCK_HOUR => at(crate::worldtime::hour_index(), 24),
        CLOCK_MINUTE => at(crate::worldtime::minute_index(), 12),
        141 => at(crate::worldtime::rain_index(), crate::worldtime::RAINS.len()),
        VISUAL_MOOD => at(crate::worldtime::mood_index(), crate::worldtime::MOODS.len()),
        MOOD_STRENGTH => at(crate::worldtime::mood_strength_index(), crate::worldtime::MOOD_STRENGTHS.len()),
        143 => at(crate::worldtime::SEA.load(Ordering::Relaxed), crate::worldtime::SEAS.len()),
        145 => at(crate::condition::SWEAT.load(Ordering::Relaxed), crate::condition::SWEATS.len()),
        146 => at(crate::condition::SOAK.load(Ordering::Relaxed), crate::condition::SOAKS.len()),
        147 => at(crate::condition::MOOD.load(Ordering::Relaxed), crate::condition::MOODS.len()),
        _ => None,
    }
}

fn catalog_jump(g: &Game, i: usize, d: i32) -> String {
    match i {
        171 => crate::scenarios::step_anim_by(d),
        175 => crate::places::step_place_by(d),
        176 => {
            let _ = crate::clothes::sync_look(g);
            crate::clothes::step_look_by(d)
        }
        178 => crate::clothes::step_item_by(d),
        _ => String::new(),
    }
}

fn slide_back(g: &Game, i: usize) -> String {
    use crate::{esp, jiggle, people, toggles};
    match i {
        279 => step_distance(false),
        292 => step_clothing_range(false),
        284 => step_ignite(false),
        287 => step_prompt_style(false),
        268 | 269 | 272 | 274 | 276 => crate::workshop::step(i, false),
        236..=265 => crate::scene::submit(g, crate::scene::Command::Action(i, false)),
        43 => toggles::prev_fly(),
        47 => people::prev_squad(),
        54 => people::prev_near(),
        164 => crate::runspeed::step(false),
        165 => crate::loadouts::step(false),
        167 => crate::loadouts::step_saved(false),
        168 => crate::inspector::select_prev(g),
        169 => crate::inspector::prev_action(),
        170 => crate::scenarios::step_group(false),
        171 => crate::scenarios::step_anim(false),
        174 => crate::places::step_region(false),
        175 => crate::places::step_place(false),
        176 => {
            let _ = crate::clothes::sync_look(g);
            crate::clothes::step_look(false)
        }
        177 => crate::clothes::step_cat(false),
        178 => crate::clothes::step_item(false),
        179 => crate::clothes::step_gender(false),
        222 => crate::custom_radio::step_volume(false),
        228 => crate::custom_radio::step_jam(false),
        EQ_PRESET => crate::custom_radio::step_eq_preset(false),
        EQ_BAND_0..=EQ_BAND_LAST => crate::custom_radio::step_eq_band(i - EQ_BAND_0, -1),
        t if t == TOGGLE + 5 || t == TOGGLE + 6 => toggles::prev_level(t - TOGGLE - 5),
        t if t == TOGGLE + 43 => toggles::step_vignette(false),
        41 => toggles::prev_weather(),
        55 => esp::prev(),
        56 => esp::prev_range(),
        105 => esp::step_box(false),
        106 => esp::step_loot_style(false),
        107 => esp::step_theme(false),
        108 => esp::step_shape(false),
        109 => esp::step_labels(false),
        CHAMS_TARGETS => esp::chams::step_targets(false),
        CHAMS_EMISSION_STRENGTH => esp::chams::step_strength(false),
        CHAMS_VISIBLE_COLOUR..=CHAMS_WALL_BRIGHTNESS => esp::chams::step(i - CHAMS_VISIBLE_COLOUR, false),
        46 => people::prev_count(),
        66 => people::prev_guard_count(),
        83 | 84 => jiggle::prev(g, i - 83),
        42 => {
            let c = (CORNER.load(Ordering::Relaxed) + CORNERS.len() - 1) % CORNERS.len();
            CORNER.store(c, Ordering::Relaxed);
            format!("{}: {}", tr("Menu"), tr(CORNERS[c]))
        }
        181 => step_menu_scale(false),
        182 => step_menu_opacity(false),
        187 => step_theme(false),
        98 => crate::lang::step(false),
        52 => crate::wanted::prev_crime_tier(),
        31 => time_of_day(g, false),
        12 => dirt_colour(g, false),
        64 => quick_pick(false),
        135 => crate::law::step_difficulty(false),
        138 => crate::worldtime::step_date(false),
        139 => crate::worldtime::step_flow(false),
        CLOCK_HOUR => crate::worldtime::step_hour(g, false),
        CLOCK_MINUTE => crate::worldtime::step_minute(g, false),
        141 => crate::worldtime::step_rain(false),
        VISUAL_MOOD => crate::worldtime::step_mood(false),
        MOOD_STRENGTH => crate::worldtime::step_mood_strength(false),
        143 => crate::worldtime::step_sea(false),
        145 => crate::condition::step_sweat(false),
        146 => crate::condition::step_soak(false),
        147 => crate::condition::step_mood(false),
        _ => String::new(),
    }
}

fn teleport_xy(g: &Game, x: f32, y: f32, hint: f32, what: &str) -> String {
    let car = match crate::positions::to_ground(g, x, y, hint) {
        Ok(car) => car,
        Err(message) => {
            if !is_open() {
                *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((message.into(), std::time::Instant::now()));
            }
            return message.into();
        }
    };
    log!("menu: teleport to {what} {x:.0}, {y:.0} (car {car})");
    if car { format!("at {what} {x:.0}, {y:.0}, with your car") } else { format!("at {what} {x:.0}, {y:.0}") }
}

static TRACKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Clone, Copy, Default, PartialEq)]
struct Here {
    car: bool,
    damaged: bool,
    flipped: bool,
    wanted: bool,
    hurt: bool,
    locked: bool,
    inside: bool,
    bond: &'static str,
    partners: bool,
    tempers: [Option<crate::profile::Live>; 2],
    crime: usize,
    waypoint: bool,
    route: bool,
}
static HERE: Mutex<Here> = Mutex::new(Here { car: false, damaged: false, flipped: false, wanted: false, hurt: false, locked: false, inside: false, bond: "", partners: false, tempers: [None; 2], crime: 0, waypoint: false, route: false });

fn sense(g: &Game) -> Here {
    let near = crate::spawn::nearest_vehicle(g, 3.0);
    TRACKED.store(near.is_some_and(|v| crate::spawn::has_item(g, v, crate::spawn::ADVANCED_TRACKER)), Ordering::Relaxed);
    let g2 = *g;
    crate::scriptthread::call(move || {
        use crate::scriptthread::{PLAYER_PED_ID, native};
        let lo = |r: Option<[u64; 4]>| r.map_or(0.0, |r| f32::from_bits(r[0] as u32));
        let Some(r) = native(PLAYER_PED_ID, &[]) else { return Here::default() };
        let p = [r[0], r[1]];
        let inside = native(0xE5D1_5782_9F6B_52FE, &[p[0], p[1], 0]).map(|r| [r[0], r[1]]).filter(|v| v[0] != 0);
        let car = inside.or_else(|| {
            let v = near?;
            if !crate::spawn::is_live_vehicle(&g2, v) {
                return None;
            }
            let h = crate::scriptthread::handle_of(g2.base, v);
            (h[0] != 0).then_some(h)
        });
        let int = |r: Option<[u64; 4]>| r.map_or(0, |r| r[0] as u32 as i32);
        let health = int(native(0x158C_3F08_7DC9_7878, &p));
        let max = int(native(0x17CD_B10C_B8FF_5BE9, &p));
        Here {
            car: car.is_some(),
            damaged: car.is_some_and(|v| lo(native(0x81CC_3E91_BDEE_C47A, &v)) < 0.99),
            flipped: car.is_some_and(|v| lo(native(0xAE9F_3C41_A9C6_7419, &v)) < 0.5),
            wanted: int(native(0xF674_0262_543A_CD06, &p)) > 0 || crate::wanted::heat_left(p),
            hurt: max > 0 && health < max,
            locked: car.is_some_and(|v| native(0xB0DB_962C_3798_02EB, &v).is_some_and(|r| r[0] as u32 > 1)),
            inside: inside.is_some(),
            bond: crate::character::bond_label(),
            partners: crate::character::partners(),
            tempers: std::array::from_fn(|c| crate::profile::read(c, p)),
            crime: crate::wanted::crime_tier(p),
            waypoint: native(crate::scriptthread::IS_WAYPOINT_ACTIVE, &[]).is_some_and(|r| r[0] & 0xff != 0),
            route: crate::spawn::MISSION_GPS_SLOTS.iter().any(|&s| native(0xA622_71C0_366E_CBA9, &[s]).is_some_and(|r| r[0] & 0xff != 0)),
        }
    })
    .unwrap_or_default()
}

fn applies(i: usize, _h: &Here) -> bool {
    match i {
        78 => crate::swap::is_borrowed(),
        90 => crate::outfit::active(),
        99 => crate::people::spawned_count() > 0,
        100 => crate::toggles::has_fly_start(),
        UPDATE => crate::updater::has_update(),
        _ => true,
    }
}

fn dim_reason(i: usize, h: &Here) -> Option<&'static str> {
    match i {
        268..=275 => crate::workshop::unavailable(i),
        RESTORE_ORIGINAL_PAINT => crate::workshop::restore_original_paint_unavailable(),
        UNDO_LAST_LOADOUT if !crate::loadouts::can_undo() => Some("none"),
        32 if !TRACKED.load(Ordering::Relaxed) => Some("none"),
        30 if !h.car => Some("no car"),
        30 if !h.damaged => Some("fine"),
        36 if !h.car => Some("no car"),
        36 if !h.flipped => Some("upright"),
        22 | 37 | 38 | 39 | 40 | 14 | 15 | 19 | 33 if !h.car => Some("no car"),
        12 | 16 | 17 | 18 if !crate::spawn::has_last_vehicle() => Some("spawned car"),
        267 if !h.inside && !crate::workshop::loaded() => Some("in car"),
        70 if crate::car::hazards_on() => None,
        67..=70 | 72 | 277 | 278 if !h.inside => Some("in car"),
        23 if !h.wanted => Some("none"),
        29 if !h.hurt => Some("full"),
        9 | 74 if !h.waypoint => Some("no waypoint"),
        53 if !h.route => Some("no route"),
        48 if !crate::people::has_guards() => Some("none"),
        _ => None,
    }
}

fn refresh_here(g: &Game) {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    if !MENU.lock().unwrap_or_else(|p| p.into_inner()).open {
        return;
    }
    {
        let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
        if last.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1)) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    static LAST_UPDATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let was_tracked = TRACKED.load(Ordering::Relaxed);
    let has_update = crate::updater::has_update();
    let update_changed = LAST_UPDATE.swap(has_update, Ordering::Relaxed) != has_update;
    let h = sense(g);
    crate::radio::refresh();
    crate::law::refresh();
    crate::worldtime::refresh();
    let changed = std::mem::replace(&mut *HERE.lock().unwrap_or_else(|p| p.into_inner()), h) != h
        || was_tracked != TRACKED.load(Ordering::Relaxed)
        || update_changed;
    let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
    refresh_history(&mut m);
    refresh_active(&mut m);
    if changed && m.at.is_none() && m.var.is_none() && m.cars.is_none() && m.pick.is_none() && !m.slots && !m.saved && !m.tracks {
        if m.sel.is_empty() {
            m.sel.push(0);
        }
        let level = m.sel.len() - 1;
        let was = m.rows.get(m.sel[level]).cloned();
        rebuild(&mut m);
        let at = was.and_then(|w| m.rows.iter().position(|r| std::mem::discriminant(r) == std::mem::discriminant(&w) && row_key(r) == row_key(&w)));
        m.sel[level] = at.unwrap_or(m.sel[level].min(m.rows.len().saturating_sub(1)));
    }
}

static PROMPT: Mutex<Option<(&'static str, Option<usize>, usize, std::time::Instant)>> = Mutex::new(None);
static TOAST_CLOSED: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);
static PROMPTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
const PROMPT_FOR: std::time::Duration = std::time::Duration::from_secs(6);

/// False from overlay install until the worker finishes the in-world settle + settings load.
static SESSION_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Set once the worker sees a live player position — toast only then (not during launcher / boot).
static WORLD_LOADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WELCOME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WELCOME_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FORCE_LOADING_UNTIL: Mutex<Option<std::time::Instant>> = Mutex::new(None);
static UPDATE_TOAST_UNTIL: Mutex<Option<std::time::Instant>> = Mutex::new(None);
static UPDATE_TOAST_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const UPDATE_TOAST_AFTER_LOAD: std::time::Duration = std::time::Duration::from_secs(8);

fn dismiss_update_toast() {
    UPDATE_TOAST_DONE.store(true, Ordering::Relaxed);
    *UPDATE_TOAST_UNTIL.lock().unwrap_or_else(|p| p.into_inner()) = None;
}

fn active_update_toast() -> Option<String> {
    if welcome_open() {
        return None;
    }
    let ver = crate::updater::available_version()?;
    if loading_active() {
        return Some(ver);
    }
    if !SESSION_READY.load(Ordering::Relaxed) || UPDATE_TOAST_DONE.load(Ordering::Relaxed) {
        return None;
    }
    let mut until = UPDATE_TOAST_UNTIL.lock().unwrap_or_else(|p| p.into_inner());
    let now = std::time::Instant::now();
    match *until {
        None => {
            *until = Some(now + UPDATE_TOAST_AFTER_LOAD);
            Some(ver)
        }
        Some(t) if now < t => Some(ver),
        Some(_) => {
            *until = None;
            UPDATE_TOAST_DONE.store(true, Ordering::Relaxed);
            None
        }
    }
}

pub(crate) fn prompts_on() -> bool {
    PROMPTS.load(Ordering::Relaxed)
}

pub fn welcome_seen() -> bool {
    WELCOME_SEEN.load(Ordering::Relaxed)
}

pub fn set_welcome_seen(seen: bool) {
    WELCOME_SEEN.store(seen, Ordering::Relaxed);
}

pub fn welcome_open() -> bool {
    WELCOME.load(Ordering::Relaxed)
}

fn loading_active() -> bool {
    let mut until = FORCE_LOADING_UNTIL.lock().unwrap_or_else(|p| p.into_inner());
    if until.is_some_and(|t| std::time::Instant::now() < t) {
        return true;
    }
    *until = None;
    // Only while settling in-world. A topmost toast at DLL attach can block startup.
    WORLD_LOADING.load(Ordering::Relaxed) && !SESSION_READY.load(Ordering::Relaxed)
}

/// Worker saw a live player position; safe to show the loading toast until session ready.
pub fn note_world_loading() {
    WORLD_LOADING.store(true, Ordering::Relaxed);
}

/// Worker finished the post-attach settle and settings restore — hide the loading toast
/// and offer First-Time Help when this install has not seen it yet.
pub fn on_session_ready() {
    WORLD_LOADING.store(false, Ordering::Relaxed);
    SESSION_READY.store(true, Ordering::Relaxed);
    *FORCE_LOADING_UNTIL.lock().unwrap_or_else(|p| p.into_inner()) = None;
    if !WELCOME_SEEN.load(Ordering::Relaxed) {
        show_welcome();
    }
}

pub fn show_welcome() -> String {
    {
        let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
        m.open = false;
        OPEN.store(false, Ordering::Relaxed);
        end_search(&mut m);
    }
    WELCOME.store(true, Ordering::Relaxed);
    tr("First-Time Help").into()
}

pub fn show_loading_toast() -> String {
    *FORCE_LOADING_UNTIL.lock().unwrap_or_else(|p| p.into_inner()) =
        Some(std::time::Instant::now() + std::time::Duration::from_secs(5));
    {
        let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
        m.open = false;
        OPEN.store(false, Ordering::Relaxed);
        end_search(&mut m);
    }
    tr("MKTrainerVI is loading…").into()
}

fn dismiss_welcome() {
    WELCOME.store(false, Ordering::Relaxed);
    WELCOME_SEEN.store(true, Ordering::Relaxed);
    crate::settings::save();
}

pub(crate) fn set_prompts(on: bool) {
    PROMPTS.store(on, Ordering::Relaxed);
    if !on {
        *PROMPT.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

static ALT_MOUSE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub(crate) fn alt_mouse_on() -> bool {
    ALT_MOUSE.load(Ordering::Relaxed)
}

pub(crate) fn set_alt_mouse(on: bool) {
    ALT_MOUSE.store(on, Ordering::Relaxed);
}

static STREAMER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn streamer_on() -> bool {
    STREAMER.load(Ordering::Relaxed)
}

static ROW_DESCRIPTIONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub(crate) fn row_descriptions_on() -> bool {
    ROW_DESCRIPTIONS.load(Ordering::Relaxed)
}

pub(crate) fn set_row_descriptions(on: bool) {
    ROW_DESCRIPTIONS.store(on, Ordering::Relaxed);
}

fn copy_theme_code() -> String {
    let shared = crate::share::SharedTheme {
        theme: (THEME.load(Ordering::Relaxed) % THEMES.len()) as u8,
        corner: (CORNER.load(Ordering::Relaxed) % CORNERS.len()) as u8,
        scale_pct: menu_scale_pct() as u8,
        opacity_pct: menu_opacity_pct() as u8,
        button_icons: crate::share::button_icons_from_name(prompt_style()),
    };
    match crate::share::encode_theme(&shared).and_then(|c| crate::share::copy_to_clipboard(&c)) {
        Ok(()) => tr("Share code copied to clipboard").into(),
        Err(e) => e.message().into(),
    }
}

fn import_theme_code() -> String {
    let raw = match crate::share::read_from_clipboard() {
        Ok(s) => s,
        Err(e) => return e.message().into(),
    };
    match crate::share::decode_theme(&raw) {
        Ok(t) => {
            THEME.store((t.theme as usize) % THEMES.len(), Ordering::Relaxed);
            CORNER.store((t.corner as usize) % CORNERS.len(), Ordering::Relaxed);
            set_menu_scale_pct(u32::from(t.scale_pct));
            set_menu_opacity_pct(u32::from(t.opacity_pct));
            set_prompt_style(crate::share::button_icons_name(t.button_icons));
            crate::settings::save();
            tr("Theme code applied").into()
        }
        Err(e) => e.message().into(),
    }
}

pub(crate) fn set_streamer(on: bool) {
    STREAMER.store(on, Ordering::Relaxed);
    hide_overlay(HWND_.load(Ordering::Relaxed) as HWND, on);
    crate::esp::hide_from_capture(on);
}

fn hide_overlay(h: HWND, on: bool) {
    if h.is_null() {
        return;
    }
    let ok = unsafe { SetWindowDisplayAffinity(h, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) };
    if on && ok == 0 {
        log!("menu: streamer mode could not hide the overlay");
    }
}

fn watch(g: &Game) {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    if MENU.lock().unwrap_or_else(|p| p.into_inner()).open || !prompts_on() || crate::director::clean_on() {
        return;
    }
    {
        let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
        if last.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2)) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    let tracked_before = TRACKED.load(Ordering::Relaxed);
    let h = sense(g);
    let before = std::mem::replace(&mut *HERE.lock().unwrap_or_else(|p| p.into_inner()), h);
    let tracked = TRACKED.load(Ordering::Relaxed);
    let new = if tracked && !tracked_before {
        Some(("Advanced tracker in this car", None, 32))
    } else if h.car && h.flipped && !before.flipped {
        Some(("Car on its side", Some(1), 36))
    } else if h.wanted && !before.wanted {
        Some(("Wanted: clear stars and heat", Some(2), 23))
    } else if h.locked && !h.inside && !before.locked {
        Some(("Locked car", Some(1), 40))
    } else {
        None
    };
    if let Some((text, section, action)) = new {
        *PROMPT.lock().unwrap_or_else(|p| p.into_inner()) = Some((text, section, action, std::time::Instant::now()));
    }
}

fn closed_banner() -> Option<(String, bool)> {
    if welcome_open() {
        return None;
    }
    if loading_active() {
        return Some((tr("MKTrainerVI is loading…").into(), false));
    }
    if let Some((t, ..)) = prompt() {
        return Some((t.to_string(), true));
    }
    let mut r = TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner());
    if r.as_ref().is_some_and(|(_, t)| t.elapsed() > std::time::Duration::from_secs(3)) {
        *r = None;
    }
    r.as_ref().map(|(s, _)| (s.clone(), false))
}

fn prompt() -> Option<(&'static str, Option<usize>, usize)> {
    if !prompts_on() {
        return None;
    }
    let mut p = PROMPT.lock().unwrap_or_else(|p| p.into_inner());
    if p.is_some_and(|(.., t)| t.elapsed() > PROMPT_FOR) {
        *p = None;
    }
    p.map(|(text, s, a, _)| (text, s, a))
}

fn row_key(r: &Row) -> usize {
    match r {
        Row::Action(i) | Row::Section(i) => *i,
        _ => usize::MAX,
    }
}

fn activation_key(m: &Menu, press: Option<Key>) -> Option<Key> {
    let Some(Key::RunRepeat(k)) = press else { return press };
    // A held key can cross a page boundary. Opt into continuous adjustments
    // only, so new actions and confirmation prompts always need a fresh press.
    let row = m.sel.last().and_then(|&i| m.rows.get(i));
    if m.search.is_some() || m.renaming.is_some() { return None; }
    match row {
        Some(Row::Profile(_, ProfileItem::Score)) if k == 4 => Some(Key::Move(k)),
        Some(Row::Training(item)) if k == 4 && item.repeats() => Some(Key::Move(k)),
        Some(Row::Action(238 | 246..=254 | 257 | 258)) => Some(Key::Move(k)),
        Some(Row::Action(269 | 272 | 274)) if k == 4 => Some(Key::Move(k)),
        Some(Row::TrackPage) if k == 4 => Some(Key::SlideRepeat(true)),
        Some(Row::Action(i)) if k == 4 && (slider(*i).is_some() || key_bind(*i).is_some()) => Some(Key::SlideRepeat(true)),
        _ => None,
    }
}

pub fn tick(g: &Game) {
    {
        let m = MENU.lock().unwrap_or_else(|p| p.into_inner());
        crate::training::show(m.open && (matches!(m.section, Some(20 | 60))
            || matches!(m.pick, Some(3..=5)) || m.rows.iter().any(|r| matches!(r, Row::Action(94..=97 | 289..=291)))));
    }
    if let Some(msg) = crate::training::warning() {
        publish_status(msg.into());
        *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((msg.into(), std::time::Instant::now()));
    }
    if let Some(msg) = crate::workshop::take_warning() {
        publish_status(msg.into());
        *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((msg.into(), std::time::Instant::now()));
    }
    if let Some(msg) = crate::positions::tick_deferred() {
        publish_status(msg.clone());
        *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((msg, std::time::Instant::now()));
    }
    if let Some(msg) = crate::swap::tick() {
        publish_status(msg.clone());
        *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((msg, std::time::Instant::now()));
    }
    if is_open() {
        let visible = matches!(MENU.lock().unwrap_or_else(|p| p.into_inner()).section, Some(44..=46));
        crate::scene::show(visible);
    } else {
        if crate::scene::VISIBLE.load(Ordering::Relaxed) {
            crate::scene::show(false);
        }
        reset_workshop_sync();
    }
    if crate::scene::pending() && let Some(s) = crate::scene::done() {
        let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
        if m.status == tr("Editing scene...") || m.status == tr("Cancel requested") || m.status == tr("Scene editor busy") {
            m.status = s;
        }
    }
    if !is_open() {
        drain_feedback(g);
    }
    drain_clothes();
    drain_radio();
    if crate::custom_radio::picking_folder() {
        KEYS.lock().unwrap_or_else(|p| p.into_inner()).clear();
        *CLICK.lock().unwrap_or_else(|p| p.into_inner()) = None;
        return;
    }
    let capturing = CAPTURING.load(Ordering::Relaxed);
    let now = [!capturing && crate::hotkey::pressed_bind(KEY_OPEN.load(Ordering::Relaxed)), false, false, false, false, false];
    let queued = KEYS.lock().unwrap_or_else(|p| p.into_inner()).pop_front();
    let pressed = queued.as_ref().and_then(QueuedKey::activation_time);
    let press = queued.and_then(|key| pending_key(key.dequeue(), std::time::Instant::now()));
    let captured = CAPTURED.lock().unwrap_or_else(|p| p.into_inner()).take();
    let mut job: Option<Box<dyn FnOnce() -> String>> = None;
    // Outfit recovery labels and actions only consume the model in the
    // menu. Refresh on each open tick in case the player has switched.
    if is_open() {
        crate::outfit::note_player(g);
    }
    refresh_here(g);
    watch(g);
    if welcome_open() {
        // Enter (hook → Move(5)), Right, or Esc close First-Time Help.
        let dismiss = matches!(press, Some(Key::Move(4) | Key::Move(5) | Key::Esc));
        if dismiss {
            dismiss_welcome();
            log!("menu: first-time help closed");
        }
        return;
    }
    // Menu toggle is ignored until the session settle finishes (loading toast).
    if !SESSION_READY.load(Ordering::Relaxed) {
        return;
    }
    {
        static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let down = !capturing && crate::hotkey::pressed_bind(KEY_ACT.load(Ordering::Relaxed));
        if down && !HELD.swap(true, Ordering::Relaxed) && !PAUSED_KEYS.load(Ordering::Relaxed) {
            if let Some((_, _, action)) = prompt() {
                *PROMPT.lock().unwrap_or_else(|p| p.into_inner()) = None;
                let s = run_action(g, action);
                log!("menu: prompt: {s}");
                publish_status(s);
                let shown = MENU.lock().unwrap_or_else(|p| p.into_inner()).status.clone();
                *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((shown, std::time::Instant::now()));
            }
        } else if !down {
            HELD.store(false, Ordering::Relaxed);
        }
    }
    {
        let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
        let press = activation_key(&m, press);
        if !matches!(press, None | Some(Key::Move(4 | 5))) {
            cancel_action_confirmation(&mut m);
            cancel_car_confirmation(&mut m);
        }
        if !matches!(press, None | Some(Key::Move(4))) {
            m.confirm_weapon = None;
        }
        if !matches!(press, None | Some(Key::Move(5))) {
            cancel_editor_confirmation(&mut m);
        }
        let mut edge: [bool; 6] = std::array::from_fn(|k| now[k] && !m.keys[k]);
        let back_key = matches!(press, Some(Key::Move(6) | Key::Bksp));
        if let Some(Key::Move(k)) = press
            && k < 6
        {
            edge[k] = true;
        }
        m.keys = now;
        let quick = !capturing && !TYPING.load(Ordering::Relaxed) && crate::hotkey::pressed_opt(&KEY_QUICK);
        let shortcut = quick && !m.quick_down;
        m.quick_down = quick;
        if shortcut || edge[0] {
            if !m.open {
                crate::outfit::note_player(g);
            }
            training_menu::clear_preview(&mut m);
            m.open = if shortcut { !(m.open && m.slots && m.book == FAVOURITES) } else { !m.open };
            m.confirm_build = None;
            m.profile = profile_menu::Editor::default();
            OPEN.store(m.open, Ordering::Relaxed);
            if m.open {
                dismiss_update_toast();
            }
            end_search(&mut m);
            KEYS.lock().unwrap_or_else(|p| p.into_inner()).clear();
            if m.open && !m.loaded {
                let kept = m.vehicles_scanned.then(|| std::mem::take(&mut m.cats[Kind::Vehicle as usize]));
                drop(m);
                let mut cats = load_catalogs();
                let (vehicles, from_scan) = vehicle_catalog(kept);
                cats[Kind::Vehicle as usize] = vehicles;
                let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
                if m.vehicles_scanned && !m.cats[Kind::Vehicle as usize].is_empty() {
                    cats[Kind::Vehicle as usize] = std::mem::take(&mut m.cats[Kind::Vehicle as usize]);
                }
                m.vehicles_scanned |= from_scan;
                m.cats = cats;
                m.loaded = true;
                if m.rows.is_empty() {
                    m.sel = vec![0];
                }
                rebuild(&mut m);
                if m.open && shortcut {
                    open_quick(&mut m);
                } else if m.open && let Some((_, section, action)) = prompt() {
                    *PROMPT.lock().unwrap_or_else(|p| p.into_inner()) = None;
                    go_to(&mut m, section, Row::Action(action));
                }
            } else {
                if m.rows.is_empty() {
                    m.sel = vec![0];
                    rebuild(&mut m);
                }
                if m.open && shortcut {
                    open_quick(&mut m);
                } else if m.open && let Some((_, section, action)) = prompt() {
                    *PROMPT.lock().unwrap_or_else(|p| p.into_inner()) = None;
                    go_to(&mut m, section, Row::Action(action));
                }
            }
        } else {
            if !m.open {
                return;
            }
            m.activation_pressed = pressed;
            if let Some(i) = m.capturing {
                if let Some(bind) = captured {
                    let vk = (bind & 0xffff) as u16;
                    let label = ROOT.get(i).copied().unwrap_or("");
                    m.capturing = None;
                    CAPTURING.store(false, Ordering::Relaxed);
                    if vk == 0x1b {
                        m.status = tr("Cancelled").into();
                    } else if vk == 0x08 && (bind & !0xffff) == 0 {
                        if let Some((key, true)) = key_bind(i) {
                            key.store(0, Ordering::Relaxed);
                            let s = format!("{}: {}", tr(label), tr("Off"));
                            log!("menu: {s}");
                            m.status = s;
                        } else {
                            m.status = tr("Menu and prompt keys cannot be Off").into();
                        }
                    } else if let Some((key, _)) = key_bind(i) {
                        if all_keys().iter().all(|o| std::ptr::eq(*o, key) || o.load(Ordering::Relaxed) != bind) {
                            key.store(bind, Ordering::Relaxed);
                            let s = format!("{}: {}", tr(label), crate::hotkey::bind_name(bind));
                            log!("menu: {s}");
                            m.status = s;
                        } else {
                            m.status = format!("{} {}", crate::hotkey::bind_name(bind), tr("is already bound to another action"));
                        }
                    }
                }
            } else if let Some(hit) = pointer_hit() {
                match hit {
                    PointerHit::Back => {
                        if m.search.is_some() || m.renaming.is_some() {
                            end_search(&mut m);
                        } else {
                            back_or_close(&mut m);
                        }
                    }
                    PointerHit::Left(spot, click_x, at) => {
                        m.activation_pressed = Some(at);
                        if let Some(j) = pointer_click(g, &mut m, spot, click_x) {
                            job = j;
                        }
                    }
                    PointerHit::Miss => cancel_action_confirmation(&mut m),
                }
            } else if m.search.is_some() {
                if crate::padmenu::driving() && m.pad_picker.is_none() {
                    m.pad_picker = Some(0);
                }
                if let Some(Key::Char(c)) = press {
                    append_search(&mut m, c, crate::game_focused().then_some(&KEYS));
                } else {
                    job = search_key(g, &mut m, press);
                }
            } else if m.renaming.is_some() {
                if crate::padmenu::driving() && m.pad_picker.is_none() {
                    m.pad_picker = Some(0);
                }
                if m.renaming.as_ref().is_some_and(|(slot, _)| *slot == usize::MAX) {
                    if let Some(amount) = bank_key(&mut m, press) {
                        let game = *g;
                        job = Some(Box::new(move || crate::wallet::change_bank(&game, crate::wallet::Deposit::Add(amount))));
                    }
                } else {
                    rename_key(g, &mut m, press);
                }
            } else {
                if m.sel.is_empty() {
                    m.sel.push(0);
                }
                let n = m.rows.len().max(1);
                let level = m.sel.len() - 1;
                if edge[1] { m.sel[level] = (m.sel[level] + n - 1) % n }
                if edge[2] { m.sel[level] = (m.sel[level] + 1) % n }
                let selected = m.rows.get(m.sel[level]).cloned();
                let quick = m.slots && m.book == FAVOURITES;
                if !matches!(press, None | Some(Key::Delete | Key::Move(4))) { m.confirm_build = None; }
                if press == Some(Key::Pin) {
                    if let Some(id) = selected.as_ref().and_then(pin_id).filter(|&i| valid_pin(i)) {
                        m.status = collection::toggle(id).into();
                        if quick {
                            rebuild(&mut m);
                            m.sel[level] = m.sel[level].min(m.rows.len().saturating_sub(1));
                        }
                    } else { m.status = tr("Select an action, submenu or saved slot").into(); }
                    return;
                }
                if press == Some(Key::Delete) && let Some(Row::Build(page, k)) = selected {
                    if collection::has(page, k) && confirm_build(&mut m, page, k, true) {
                        m.status = collection::delete(page, k);
                    }
                    return;
                }
                if let Some(Key::Jump(d)) = press {
                    if quick && let Some(id) = selected.as_ref().and_then(pin_id) {
                        collection::reorder(id, d.signum());
                        rebuild(&mut m);
                        m.sel[level] = jump(m.sel[level], n, d.signum());
                        return;
                    }
                    // On huge catalog rows, PgUp/PgDn / Home/End step the list, not the menu.
                    let catalog = match m.rows.get(m.sel[level]) {
                        Some(&Row::Action(i @ (171 | 175 | 176 | 178))) if m.at.is_none() => Some(i),
                        _ => None,
                    };
                    if let Some(i) = catalog {
                        let g = *g;
                        job = Some(Box::new(move || catalog_jump(&g, i, d)));
                    } else {
                        m.sel[level] = jump(m.sel[level], n, d);
                    }
                }
                if press == Some(Key::Tab) {
                    if let Some(slot) = rename_target(&m, selected.as_ref()) {
                        m.renaming = Some((slot, String::new()));
                        m.pad_picker = crate::padmenu::driving().then_some(0);
                        TYPING.store(true, Ordering::Relaxed);
                    } else if in_radio_menu(&m) && m.at != Some(Kind::Song) {
                        // Radio section → Find Song search (not the whole-menu index).
                        start_song_search(&mut m);
                    } else if in_locations_menu(&m) && m.at != Some(Kind::Place) {
                        // Teleport > Locations → Find Location search.
                        start_place_search(&mut m);
                    } else {
                        start_search(&mut m);
                    }
                }
                let here_now = *HERE.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(Key::SlideRepeat(fwd)) = press {
                    if let Some(j) = step_adjustable(g, &mut m, selected.as_ref(), &here_now, fwd) {
                        job = j;
                    }
                } else if edge[3] {
                    if let Some(j) = step_adjustable(g, &mut m, selected.as_ref(), &here_now, false) {
                        job = j;
                    } else {
                        go_back(&mut m);
                    }
                } else if back_key {
                    back_or_close(&mut m);
                }
                if (edge[4] || edge[5]) && let Some(r) = m.rows.get(m.sel[level]).cloned() {
                    job = activate(g, &mut m, r, edge[4]);
                }
            }
            m.activation_pressed = None;
        }
    }
    if let Some(job) = job {
        FEEDBACK.set(None);
        publish_status("working...".into());
        let s = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).unwrap_or_else(|_| {
            log!("menu: action panicked");
            "that action failed".into()
        });
        log!("menu: {s}");
        publish_status(s);
        // A search result can teleport without leaving the history page.
        refresh_history(&mut MENU.lock().unwrap_or_else(|p| p.into_inner()));
        drain_clothes();
    }
    drain_feedback(g);
    if MONEY_DIRTY.swap(false, Ordering::Relaxed) {
        crate::wallet::refresh(g);
    }
    sync_workshop(g);
}

static WORKSHOP_LAST_PAGE: AtomicUsize = AtomicUsize::new(0);

fn reset_workshop_sync() {
    if WORKSHOP_LAST_PAGE.swap(0, Ordering::Relaxed) != 0 || crate::workshop::has_pending_preview() {
        crate::workshop::revert_preview_if_pending();
    }
}

fn workshop_page(m: &Menu) -> Option<bool> {
    if !m.open {
        return None;
    }
    if m.section == Some(48) {
        return Some(true);
    }
    if m.section == Some(47) {
        return Some(false);
    }
    if m.rows.iter().any(|r| matches!(r, Row::Action(267..=275 | RESTORE_ORIGINAL_PAINT))) {
        return Some(!m.rows.iter().any(|r| matches!(r, Row::Action(268..=271))));
    }
    None
}

fn sync_workshop(g: &Game) {
    static LAST_CHECK: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let page = {
        let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
        let page = workshop_page(&m);
        if page == Some(false) && !crate::spawn::appearance_ready() {
            start_variants(g, &mut m);
        }
        page
    };
    let Some(paint_studio) = page else {
        reset_workshop_sync();
        return;
    };
    let tag = if paint_studio { 2 } else { 1 };
    let entered = WORKSHOP_LAST_PAGE.swap(tag, Ordering::Relaxed) != tag;
    let parts_ready = !paint_studio
        && crate::spawn::appearance_ready()
        && crate::workshop::parts_pending();
    let elapsed = {
        let last = LAST_CHECK.lock().unwrap_or_else(|p| p.into_inner());
        last.is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(750))
    };
    if !(entered || parts_ready || elapsed) {
        return;
    }
    *LAST_CHECK.lock().unwrap_or_else(|p| p.into_inner()) = Some(std::time::Instant::now());
    if let Some(msg) = crate::workshop::sync(g, paint_studio, entered) {
        publish_status(msg);
    }
}

fn step_adjustable(
    g: &Game,
    m: &mut Menu,
    selected: Option<&Row>,
    here_now: &Here,
    fwd: bool,
) -> Option<Option<Box<dyn FnOnce() -> String>>> {
    let row = selected?;
    cancel_action_confirmation(m);
    m.confirm_build = None;
    if matches!(row, Row::Action(281)) {
        m.status = step_bank(fwd);
        return Some(None);
    }
    if let Row::Training(item) = row && item.adjustable() {
        return Some(training_menu::activate(m, *item, fwd, false, false));
    }
    if let Row::Action(i @ 94..=96) = row {
        return Some(training_menu::activate(m, training_menu::body_item(*i), fwd, false, true));
    }
    if let Row::Profile(who, item @ (ProfileItem::Preset | ProfileItem::Score)) = row {
        return Some(profile_menu::activate(m, *who, *item, fwd));
    }
    if matches!(row, Row::TrackPage) {
        step_track_page(m, fwd);
        return Some(None);
    }
    if let Row::Action(i) = *row && (m.at.is_none() || m.search.as_ref().is_some_and(|s| s.cat.is_none())) {
        if slider(i).is_some() && dim_reason(i, here_now).is_none() {
            if fwd {
                return Some(activate(g, m, Row::Action(i), true));
            }
            let g = *g;
            return Some(Some(Box::new(move || slide_back(&g, i))));
        }
        if key_bind(i).is_some() {
            return Some(Some(Box::new(move || retarget(i, fwd))));
        }
    }
    None
}

fn step_track_page(m: &mut Menu, fwd: bool) {
    let pages = crate::radio::SAVED_PAGES.max(1);
    m.track_page = if fwd {
        (m.track_page + 1) % pages
    } else {
        (m.track_page + pages - 1) % pages
    };
    let keep = *m.sel.last().unwrap_or(&0);
    rebuild(m);
    if let Some(level) = m.sel.len().checked_sub(1) {
        m.sel[level] = keep.min(m.rows.len().saturating_sub(1));
    }
    m.status = format!("{}: {} / {pages}", tr("Page"), m.track_page + 1);
}

fn clear_nested_browse(m: &mut Menu) {
    m.at = None;
    m.variant_pending = None;
    m.var = None;
    m.var_group = None;
    m.cars = None;
    m.pick = None;
    m.slots = false;
    m.saved = false;
    m.tracks = false;
    m.in_recent = false;
    m.track_page = 0;
    m.renaming = None;
    m.pad_picker = None;
    m.path.clear();
}

fn back_or_close(m: &mut Menu) {
    if m.sel.len() <= 1 && m.section.is_none() && m.at.is_none() && !m.in_recent
        && !m.tracks && !m.saved && !m.slots && m.pick.is_none() && m.cars.is_none()
        && m.var.is_none() && m.var_group.is_none() && m.path.is_empty()
    {
        close_menu(m);
    } else {
        go_back(m);
    }
}

fn cancel_editor_confirmation(m: &mut Menu) {
    let profile = m.profile.confirm.take().is_some();
    if (m.training.cancel() || profile) && m.status.starts_with(tr("Press again to confirm")) {
        m.status.clear();
    }
}

fn go_back(m: &mut Menu) {
    cancel_editor_confirmation(m);
    cancel_car_confirmation(m);
    cancel_action_confirmation(m);
    m.confirm_build = None;
    if matches!(m.pick, Some(3..=5)) && let Some(parent) = m.training.back() {
        rebuild(m);
        if let Some(sel) = m.sel.last_mut() { *sel = parent; }
        return;
    }
    m.training = training_menu::Editor::default();
    m.confirm_weapon = None;
    // Search-from-Radio (Tab → Find Song) used to set `m.at = Song` without
    // pushing sel; one Back then left sel.len()==1 with section still Radio,
    // and further Backs no-op'd — stuck in the radio menu.
    if m.sel.len() <= 1 {
        if m.section.is_some() || m.at.is_some() || m.tracks || m.saved || m.slots || m.pick.is_some() || m.cars.is_some() || m.var.is_some() {
            m.section = None;
            clear_nested_browse(m);
            rebuild(m);
        }
        return;
    }
    m.sel.pop();
    if m.pick.take().is_some() || m.cars.take().is_some() || std::mem::take(&mut m.slots) || std::mem::take(&mut m.saved) || std::mem::take(&mut m.tracks) {
        m.renaming = None;
        m.track_page = 0;
    } else if m.var_group.take().is_some() {
    } else if m.var.take().is_some() {
        m.variant_pending = None;
    } else if !std::mem::take(&mut m.in_recent) && m.path.pop().is_none() && m.at.take().is_none() {
        m.section = m.section.and_then(parent);
    }
    // After popping, if we are at the root sel with a section still open
    // (stranded `at` from search play), leave the section too.
    if m.sel.len() <= 1 && (m.section.is_some() || m.at.is_some() || m.tracks || m.saved || m.slots) {
        m.section = None;
        clear_nested_browse(m);
    }
    rebuild(m);
}

fn pointer_hit() -> Option<PointerHit> {
    let click = CLICK.lock().unwrap_or_else(|p| p.into_inner()).take()?;
    match click {
        PointerClick::Right(x, y) => {
            let in_card = CARD_RECT
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .is_some_and(|(l, t, r, b)| x >= l && x < r && y >= t && y < b);
            Some(if in_card { PointerHit::Back } else { PointerHit::Miss })
        }
        PointerClick::Left(x, y, at) => {
            let spots = SPOTS.lock().unwrap_or_else(|p| p.into_inner()).clone();
            match spots.into_iter().find(|s| x >= s.l && x < s.r && y >= s.t && y < s.b) {
                Some(s) if s.back => Some(PointerHit::Back),
                Some(s) => Some(PointerHit::Left(s, x, at)),
                None => Some(PointerHit::Miss),
            }
        }
    }
}

fn pointer_click(g: &Game, m: &mut Menu, spot: Spot, click_x: i32) -> Option<Option<Box<dyn FnOnce() -> String>>> {
    let same_row = match &m.search {
        Some(s) => spot.search && spot.at == s.sel && spot.at < s.hits.len(),
        None => !spot.search && m.sel.last() == Some(&spot.at) && spot.at < m.rows.len(),
    };
    if !same_row || spot.back || m.renaming.is_some() {
        cancel_action_confirmation(m);
        cancel_editor_confirmation(m);
    }
    if spot.back || m.renaming.is_some() {
        return Some(None);
    }
    // The track always adjusts a value, including in global Search. Never
    // fall through to Enter (e.g. a deposit) if a slider became unavailable.
    let step = spot.slider_track.and_then(|(l, r)| {
        (l - 6..=r + 6).contains(&click_x).then_some(click_x >= (l + r) / 2)
    });
    if step.is_some() {
        cancel_action_confirmation(m);
        m.confirm_build = None;
        cancel_car_confirmation(m);
        m.confirm_weapon = None;
    }
    if spot.search {
        if spot.at == usize::MAX {
            return Some(None);
        }
        let s = m.search.as_mut()?;
        if spot.at >= s.hits.len() {
            return Some(None);
        }
        s.sel = spot.at;
        if let Some(fwd) = step {
            if s.cat.is_some() { return Some(None); }
            let row = m.index.get(s.hits[s.sel])?.row.clone();
            let here_now = *HERE.lock().unwrap_or_else(|p| p.into_inner());
            return step_adjustable(g, m, Some(&row), &here_now, fwd);
        }
        return Some(search_key(g, m, Some(Key::Move(5))));
    }
    if spot.at >= m.rows.len() {
        return Some(None);
    }
    if m.sel.is_empty() {
        m.sel.push(0);
    }
    let level = m.sel.len() - 1;
    m.sel[level] = spot.at;
    let row = m.rows[spot.at].clone();
    if let Some(fwd) = step {
        let here_now = *HERE.lock().unwrap_or_else(|p| p.into_inner());
        return step_adjustable(g, m, Some(&row), &here_now, fwd);
    }
    Some(activate(g, m, row, false))
}

fn in_radio_menu(m: &Menu) -> bool {
    m.section.is_some_and(|s| {
        let root = *chain(s).first().unwrap_or(&s);
        SECTIONS.get(root).is_some_and(|(n, _, _)| *n == "Radio")
    })
}

fn in_locations_menu(m: &Menu) -> bool {
    m.section == Some(32)
}

fn start_place_search(m: &mut Menu) {
    cancel_action_confirmation(m);
    if m.cats[Kind::Place as usize].is_empty() {
        m.cats[Kind::Place as usize] = place_entries();
    }
    if m.cats[Kind::Place as usize].is_empty() {
        m.status = tr("no locations loaded").into();
        return;
    }
    let hits = (0..m.cats[Kind::Place as usize].len()).collect();
    m.search = Some(Search { text: String::new(), hits, sel: 0, cat: Some(Kind::Place) });
    m.pad_picker = crate::padmenu::driving().then_some(0);
    TYPING.store(true, Ordering::Relaxed);
}

fn start_song_search(m: &mut Menu) {
    cancel_action_confirmation(m);
    let entries = song_entries();
    if entries.is_empty() {
        m.status = tr("no songs to find yet: capture what is playing, or put radio_songs.txt next to settings.txt").into();
        return;
    }
    m.cats[Kind::Song as usize] = entries;
    let hits = (0..m.cats[Kind::Song as usize].len()).collect();
    m.search = Some(Search { text: String::new(), hits, sel: 0, cat: Some(Kind::Song) });
    m.pad_picker = crate::padmenu::driving().then_some(0);
    TYPING.store(true, Ordering::Relaxed);
}

fn start_search(m: &mut Menu) {
    cancel_action_confirmation(m);
    m.confirm_weapon = None;
    m.pad_weapon_results = false;
    let cat = if m.var.is_none() && m.cars.is_none() && !m.slots && !m.saved && !m.tracks && m.pick.is_none() { m.at } else { None };
    if cat.is_none() {
        m.index = build_index(m);
    }
    let hits = cat.map_or_else(Vec::new, |k| (0..m.cats[k as usize].len()).collect());
    m.search = Some(Search { text: String::new(), hits, sel: 0, cat });
    m.pad_picker = crate::padmenu::driving().then_some(0);
    TYPING.store(true, Ordering::Relaxed);
}

fn end_search(m: &mut Menu) {
    cancel_car_confirmation(m);
    cancel_action_confirmation(m);
    m.confirm_build = None;
    m.confirm_weapon = None;
    m.pad_weapon_results = false;
    m.search = None;
    m.renaming = None;
    m.pad_picker = None;
    m.capturing = None;
    CAPTURING.store(false, Ordering::Relaxed);
    *CAPTURED.lock().unwrap_or_else(|p| p.into_inner()) = None;
    TYPING.store(false, Ordering::Relaxed);
}

fn bank_key(m: &mut Menu, press: Option<Key>) -> Option<i64> {
    let picker = m.pad_picker;
    let (_, text) = m.renaming.as_mut()?;
    match press? {
        Key::Char(c) if c.is_ascii_digit() && text.len() < 10 => text.push(c),
        Key::Move(3) | Key::SlideRepeat(false) if let Some(cur) = picker => m.pad_picker = Some((cur + PAD_DIGITS.len() - 1) % PAD_DIGITS.len()),
        Key::Move(4) | Key::SlideRepeat(true) if let Some(cur) = picker => m.pad_picker = Some((cur + 1) % PAD_DIGITS.len()),
        Key::Move(1) if let Some(cur) = picker => m.pad_picker = Some((cur + PAD_DIGITS.len() - 5) % PAD_DIGITS.len()),
        Key::Move(2) if let Some(cur) = picker => m.pad_picker = Some((cur + 5) % PAD_DIGITS.len()),
        Key::PadAdd if let Some(cur) = picker => {
            if text.len() < 10 {
                text.push(PAD_DIGITS[cur % PAD_DIGITS.len()]);
            }
        }
        Key::PadDel | Key::Bksp | Key::BkspRepeat | Key::Move(6) => { text.pop(); }
        Key::Esc => { end_search(m); m.status.clear(); }
        Key::Move(5) => {
            let Some(amount) = text.parse::<i64>().ok().filter(|n| (1..=999_999_999).contains(n)) else {
                m.status = tr("Enter $1 to $999,999,999").into();
                return None;
            };
            end_search(m);
            return Some(amount);
        }
        _ => {}
    }
    None
}

fn rename_target(m: &Menu, row: Option<&Row>) -> Option<usize> {
    match *row? {
        Row::Training(training_menu::Item::LevelSlot) => {
            let who = m.pick?.checked_sub(3)?;
            crate::training_presets::get(who,m.training.level_slot).map(|_| m.training.level_slot)
        }
        Row::Training(training_menu::Item::Slot) => {
            let who = m.pick?.checked_sub(3)?;
            crate::training::views().get(who)?.slots[m.training.slot].map(|_| m.training.slot)
        }
        Row::Action(258) => crate::scene::rename_slot(),
        Row::Build(page, k) if collection::has(page, k) => Some(k),
        Row::Slot(k) if m.slots && crate::positions::has_slot(k) => Some(k),
        _ => None,
    }
}

fn rename_key(g: &Game, m: &mut Menu, press: Option<Key>) {
    let Some((slot, mut text)) = m.renaming.take() else { return };
    let picker = m.pad_picker;
    match press {
        Some(Key::Char(c)) => {
            if text.chars().count() < 24 {
                text.push(c);
            }
            m.renaming = Some((slot, text));
        }
        Some(Key::Move(3) | Key::SlideRepeat(false)) if let Some(cur) = picker => {
            m.pad_picker = Some((cur + PAD_CHARS.len() - 1) % PAD_CHARS.len());
            m.renaming = Some((slot, text));
        }
        Some(Key::Move(4) | Key::SlideRepeat(true)) if let Some(cur) = picker => {
            m.pad_picker = Some((cur + 1) % PAD_CHARS.len());
            m.renaming = Some((slot, text));
        }
        Some(Key::Move(1)) if let Some(cur) = picker => {
            m.pad_picker = Some((cur + PAD_CHARS.len() - 8) % PAD_CHARS.len());
            m.renaming = Some((slot, text));
        }
        Some(Key::Move(2)) if let Some(cur) = picker => {
            m.pad_picker = Some((cur + 8) % PAD_CHARS.len());
            m.renaming = Some((slot, text));
        }
        Some(Key::PadAdd) if let Some(cur) = picker => {
            if text.chars().count() < 24 {
                text.push(PAD_CHARS[cur % PAD_CHARS.len()]);
            }
            m.renaming = Some((slot, text));
        }
        Some(Key::PadDel | Key::Bksp | Key::BkspRepeat | Key::Move(6)) => {
            text.pop();
            m.renaming = Some((slot, text));
        }
        Some(Key::Esc) => {
            m.pad_picker = None;
            TYPING.store(false, Ordering::Relaxed);
        }
        Some(Key::Move(5)) | Some(Key::Move(4)) if picker.is_none() || press == Some(Key::Move(5)) => {
            m.pad_picker = None;
            TYPING.store(false, Ordering::Relaxed);
            m.status = match m.sel.last().and_then(|&i| m.rows.get(i)) {
                Some(Row::Training(training_menu::Item::LevelSlot)) => match m.pick {
                    Some(w @ 3..=4) => crate::training_presets::rename(w-3,slot,text).into(),
                    _ => tr("Record unavailable").into(),
                },
                Some(Row::Training(training_menu::Item::Slot)) => match m.pick {
                    Some(w @ 3..=4) => crate::training::rename(w - 3, slot, text).into(),
                    _ => tr("Record unavailable").into(),
                },
                Some(Row::Action(258)) => crate::scene::submit(g, crate::scene::Command::Name(slot, text)),
                Some(Row::Build(page, _)) => collection::rename(*page, slot, &text),
                _ => crate::positions::rename(slot, &text),
            };
        }
        _ => {
            m.renaming = Some((slot, text));
        }
    }
}

// Reuse storage across rows of a single query. Keep Rust's full Unicode
// mapping (including contextual final sigma) for non-ASCII labels.
fn search_lowercase(dst: &mut String, src: &str) {
    if src.is_ascii() {
        dst.clear();
        dst.push_str(src);
        dst.make_ascii_lowercase();
    } else {
        *dst = src.to_lowercase();
    }
}

fn set_search(m: &mut Menu, text: String) {
    cancel_action_confirmation(m);
    m.confirm_weapon = None;
    m.pad_weapon_results = false;
    let cat = m.search.as_ref().and_then(|s| s.cat);
    let hits = if let Some(kind) = cat {
        let entries = &m.cats[kind as usize];
        let q = text.to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        if words.is_empty() {
            (0..entries.len()).collect()
        } else {
            let grp_hit = |grp: &str, w: &str| {
                grp.contains(w)
                    || (kind == Kind::Vehicle
                        && match w {
                            "plane" | "heli" | "helicopter" | "jet" | "aircraft" => grp.contains("aircraft"),
                            "car" | "supercar" | "super" => grp.contains("supercar"),
                            "bike" | "motorcycle" => grp.contains("motorcycle"),
                            "cop" | "cops" | "police" | "sheriff" | "vcpd" => grp.contains("police") || grp.contains("emergency"),
                            "coast" | "coastguard" => grp.contains("police"),
                            _ => false,
                        })
            };
            let (mut names, mut groups) = (Vec::new(), Vec::new());
            let (mut name, mut group, mut extra) = (String::new(), String::new(), String::new());
            for (i, e) in entries.iter().enumerate() {
                search_lowercase(&mut name, &e.name);
                if words.iter().all(|w| name.contains(w)) {
                    names.push(i);
                } else if let Some(category) = e.path.first() {
                    search_lowercase(&mut group, category);
                    extra.clear();
                    if kind == Kind::Weapon && let Some(w) = crate::loadouts::WEAPONS.get(e.hash as usize) {
                        let base = crate::loadouts::WEAPONS.iter().position(|b| b.base == w.base && b.preset == 0);
                        let title = base.and_then(|j| entries.get(j)).map_or("", |b| b.name.as_str());
                        let alias = base.map_or("", |j| crate::loadouts::WEAPONS[j].name);
                        extra = format!("{} {} {} {} {}", w.category, w.group.unwrap_or(""), w.name, alias, title).to_lowercase();
                        if w.preset != 0 {
                            extra.push_str(" legendary");
                        }
                    }
                    if kind == Kind::Vehicle && let Some(alias) = crate::vehicles::cached_name(e.hash) {
                        search_lowercase(&mut extra, &alias);
                    }
                    // A generic police label remains searchable by its locally learned base model.
                    if kind == Kind::Vehicle && category == "Police"
                        && let Some(base) = entries.iter().find(|other| other.hash == e.hash
                            && other.path.first().is_some_and(|group| group != "Police"))
                    {
                        search_lowercase(&mut extra, &base.name);
                    }
                    if kind == Kind::Place && let Some((d, c)) = crate::places::search_meta(e.hash as usize) {
                        search_lowercase(&mut extra, d);
                        extra.push(' ');
                        if c.is_ascii() {
                            let start = extra.len();
                            extra.push_str(c);
                            extra[start..].make_ascii_lowercase();
                        } else {
                            extra.push_str(&c.to_lowercase());
                        }
                    }
                    if words.iter().all(|w| {
                        name.contains(w)
                            || grp_hit(&group, w)
                            || extra.contains(w)
                    }) {
                        groups.push(i);
                    }
                }
            }
            names.append(&mut groups);
            names
        }
    } else {
        search_hits(m.index.iter().map(|f| (f.hay.as_str(), f.sec.as_str())), &text)
    };
    m.search = Some(Search { text, hits, sel: 0, cat });
}

fn go_to(m: &mut Menu, section: Option<usize>, row: Row) {
    cancel_action_confirmation(m);
    m.confirm_build = None;
    m.training = training_menu::Editor::default();
    m.scroll.clear();
    m.variant_pending = None;
    (m.at, m.var, m.var_group, m.cars, m.pick, m.slots, m.saved, m.tracks, m.in_recent, m.renaming) = (None, None, None, None, None, false, false, false, false, None);
    m.pad_picker = None;
    m.path.clear();
    m.section = None;
    rebuild(m);
    m.sel = vec![0];
    let select = |m: &mut Menu, row: &Row| {
        let level = m.sel.len() - 1;
        if let Some(i) = m.rows.iter().position(|r| std::mem::discriminant(r) == std::mem::discriminant(row) && row_key(r) == row_key(row)) {
            m.sel[level] = i;
        }
    };
    for k in section.map(chain).unwrap_or_default() {
        select(m, &Row::Section(k));
        m.section = Some(k);
        rebuild(m);
        m.sel.push(0);
    }
    select(m, &row);
}

// Only combine consecutive text already queued for the active search.
// Release the input lock before timing events or scanning the catalog.
fn append_search(m: &mut Menu, first: char, queue: Option<&Mutex<std::collections::VecDeque<QueuedKey>>>) {
    let Some(s) = &mut m.search else { return };
    if s.text.chars().count() >= 40 { return; }
    let mut text = String::with_capacity(44);
    text.push_str(&s.text);
    text.push(first);
    let mut extra = [None, None, None];
    if let Some(queue) = queue && let Ok(mut q) = queue.try_lock() {
        for slot in &mut extra {
            if text.chars().count() >= 40 { break; }
            let Some(Key::Char(c)) = q.front().map(|k| k.0) else { break };
            text.push(c);
            *slot = q.pop_front();
        }
    }
    for key in extra.into_iter().flatten() {
        key.dequeue();
    }
    set_search(m, text);
}

fn search_key(g: &Game, m: &mut Menu, press: Option<Key>) -> Option<Box<dyn FnOnce() -> String>> {
    let picker = m.pad_picker;
    let key = press?;
    // Right edits the controller strip while the picker owns it.
    if !(key == Key::Move(5) || (key == Key::Move(4) && picker.is_none())) {
        cancel_action_confirmation(m);
    }
    let s = m.search.as_mut()?;
    let n = s.hits.len().max(1);
    // Keep the text cursor so Left can resume editing. A held Right must
    // never turn a character step or a single swap prompt into a replacement.
    if picker.is_some() && s.cat == Some(Kind::Weapon) {
        match key {
            Key::Move(1 | 2) | Key::Jump(_) if !s.hits.is_empty() => {
                m.confirm_weapon = None;
                let entering = !m.pad_weapon_results;
                m.pad_weapon_results = true;
                if entering && !matches!(key, Key::Jump(_)) { return None; }
            }
            Key::Move(3) if m.pad_weapon_results => {
                m.confirm_weapon = None;
                m.pad_weapon_results = false;
                return None;
            }
            Key::SlideRepeat(_) if m.pad_weapon_results => return None,
            _ => {}
        }
    }
    match key {
        Key::Char(c) => append_search(m, c, None),
        Key::Move(3) | Key::SlideRepeat(false) if let Some(cur) = picker => m.pad_picker = Some((cur + PAD_CHARS.len() - 1) % PAD_CHARS.len()),
        Key::Move(4) | Key::SlideRepeat(true) if !m.pad_weapon_results && let Some(cur) = picker => m.pad_picker = Some((cur + 1) % PAD_CHARS.len()),
        Key::PadAdd if let Some(cur) = picker => append_search(m, PAD_CHARS[cur % PAD_CHARS.len()], None),
        Key::PadDel => {
            if s.text.pop().is_some() {
                let text = std::mem::take(&mut s.text);
                set_search(m, text);
            }
        }
        Key::Esc => end_search(m),
        Key::Bksp | Key::Move(6) if s.text.is_empty() => end_search(m),
        Key::Bksp | Key::Move(6) | Key::BkspRepeat => {
            if s.text.pop().is_some() {
                let text = std::mem::take(&mut s.text);
                set_search(m, text);
            }
        }
        Key::Move(1) => s.sel = (s.sel + n - 1) % n,
        Key::Move(2) => s.sel = (s.sel + 1) % n,
        Key::Jump(d) => s.sel = jump(s.sel, n, d),
        Key::Move(k @ (4 | 5)) => {
            if let Some(kind) = s.cat {
                let idx = *s.hits.get(s.sel)?;
                // Keep the result selected for a second pick or a confirmed swap.
                if kind == Kind::Weapon && m.at == Some(kind) {
                    return activate(g, m, Row::Leaf(idx), k == 4);
                }
                // Tab-in-Radio opens song search without entering Find Song
                // (`at` was None). Keep that — do not leave `at = Song` after
                // play, or Back burns the only sel level and traps in Radio.
                let was_in_cat = m.at == Some(kind);
                end_search(m);
                m.at = Some(kind);
                let job = activate(g, m, Row::Leaf(idx), k == 4);
                if !was_in_cat {
                    m.at = None;
                }
                return job;
            }
            let f = m.index.get(*s.hits.get(s.sel)?)?;
            let (section, row) = (f.section, f.row.clone());
            let opens = opens_page(&row);
            if !opens {
                return activate(g, m, row, k == 4);
            }
            end_search(m);
            go_to(m, section, row.clone());
            return activate(g, m, row, k == 4);
        }
        _ => {}
    }
    None
}

fn confirm_build(m: &mut Menu, page: usize, k: usize, delete: bool) -> bool {
    if m.confirm_build.take().is_some_and(|(p, i, d, t)| (p, i, d) == (page, k, delete) && t.elapsed().as_secs() < 3) {
        return true;
    }
    m.confirm_build = Some((page, k, delete, std::time::Instant::now()));
    m.status = if delete { tr("Press Delete again to remove this slot") } else { tr("Press Right again to overwrite this slot") }.into();
    false
}

// Only this module can issue a single-use authorization for the permanent map edit.
pub(crate) struct ConfirmedReveal(());

fn confirmation_prompt(id: usize) -> &'static str {
    match id {
        80 => tr("Press again to clear fitness snapshots, edit history, guards and spawned NPCs."),
        86 => "Press again to empty the bank (the money is gone for good)",
        91 => "Press again to unload MKTrainerVI (back after a game restart)",
        161 => "Press Reveal Map again to clear the fog from the whole map. It can't be undone",
        COMPLETE_MISSION => tr("Press Complete Mission again to finish the current story mission. Save first; this cannot be undone"),
        TURN_OFF_ALL_CHEATS => tr("Press again to turn off all cheats"),
        _ => unreachable!(),
    }
}

fn cancel_action_confirmation(m: &mut Menu) {
    if let Some((id, _)) = m.confirm_settings.take() && m.status == confirmation_prompt(id) {
        m.status.clear();
    }
}

fn remove_car_warning() -> &'static str {
    tr("Back up your save. Press again to delete for good.")
}

fn cancel_car_confirmation(m: &mut Menu) {
    if m.confirm_car.take().is_some() && m.status.ends_with(remove_car_warning()) {
        m.status.clear();
    }
}

fn selected_action(m: &Menu) -> Option<usize> {
    let row = if let Some(s) = &m.search {
        if s.cat.is_some() { return None; }
        &m.index.get(*s.hits.get(s.sel)?)?.row
    } else {
        m.rows.get(*m.sel.last()?)?
    };
    if let Row::Action(id) = row { Some(*id) } else { None }
}

fn turn_off_confirmed_cheats(g: &Game) -> String {
    let (_, clothes_note) = crate::active_effects::turn_off_all_cheats(g);
    crate::settings::save();
    let result = if crate::active_effects::cheat_count() == 0 {
        tr("All cheats turned off")
    } else {
        tr("Some cheats are still active")
    };
    match clothes_note {
        Some(note) => format!("{result}. {note}"),
        None => result.into(),
    }
}

fn activate(g: &Game, m: &mut Menu, row: Row, right: bool) -> Option<Box<dyn FnOnce() -> String>> {
    let pressed = m.activation_pressed.take();
    let pending_weapon = m.confirm_weapon.take();
    let pending_settings = m.confirm_settings;
    cancel_action_confirmation(m);
    let pending_car = m.confirm_car;
    cancel_car_confirmation(m);
    if !right || !matches!(row, Row::Build(..)) { m.confirm_build = None; }
    let mut job: Option<Box<dyn FnOnce() -> String>> = None;
    if matches!(row, Row::Build(OUTFITS, _) | Row::Action(235))
        && CLOTHES_JOB.lock().unwrap_or_else(|p| p.into_inner()).busy {
        m.status = tr("Already changing clothes").into();
        return None;
    }
    if m.slots && m.book == FAVOURITES && m.search.is_none() {
        if let Row::Action(i) = row && !applies(i, &HERE.lock().unwrap_or_else(|p| p.into_inner())) {
            m.status = tr("Currently unavailable").into();
            return None;
        }
        if opens_page(&row) {
            let id = pin_id(&row)?;
            let section = SECTIONS.iter().position(|s| s.2.contains(&id));
            go_to(m, section, row.clone());
        }
    }
    match row {
        Row::Empty => {}
        Row::Action(62) => {
            let Some(at) = pressed.filter(|_| m.open && selected_action(m) == Some(62)) else {
                m.status = tr("Skip cancelled. The objective changed or the input expired.").into();
                return None;
            };
            let g = *g;
            job = Some(Box::new(move || skip_checkpoint(&g, at)));
        }
        Row::Action(i @ (80 | 86 | 91 | 161 | TURN_OFF_ALL_CHEATS | COMPLETE_MISSION)) => {
            if matches!(i, 161 | TURN_OFF_ALL_CHEATS | COMPLETE_MISSION) && (!m.open || selected_action(m) != Some(i)) {
                return None;
            }
            if i == 161 && crate::world::revealing_map() {
                m.status = crate::world::REVEAL_BUSY.into();
                return None;
            }
            if i == COMPLETE_MISSION && crate::mission::completing() {
                m.status = tr("complete mission already running").into();
                return None;
            }
            if i == TURN_OFF_ALL_CHEATS && crate::active_effects::cheat_count() == 0 {
                m.status = tr("No active cheats to turn off").into();
                return None;
            }
            let timeout = std::time::Duration::from_secs(if matches!(i, 161 | COMPLETE_MISSION) { 4 } else { 3 });
            if !pending_settings.is_some_and(|(id, t)| id == i && t.elapsed() < timeout) {
                m.confirm_settings = Some((i, std::time::Instant::now()));
                m.status = confirmation_prompt(i).into();
                // Re-arming an expired prompt must show the warning again.
                *TOAST.lock().unwrap_or_else(|p| p.into_inner()) = None;
                return None;
            }
            let g = *g;
            job = Some(Box::new(move || match i {
                161 => crate::world::reveal_map(ConfirmedReveal(())),
                COMPLETE_MISSION => crate::mission::complete(),
                91 => request_unload(),
                _ if me(&g).is_none() => "no player".into(),
                80 => crate::settings::reset_all(&g),
                86 => crate::wallet::empty_bank(&g),
                TURN_OFF_ALL_CHEATS => turn_off_confirmed_cheats(&g),
                _ => unreachable!(),
            }));
        }
        Row::Build(page, k) => {
            if right && collection::has(page, k) && !confirm_build(m, page, k, false) { return None; }
            let g = *g;
            job = Some(Box::new(move || collection::activate(&g, page, k, right)));
        }
        Row::Action(281) if right => m.status = step_bank(true),
        Row::Action(282) => {
            if m.search.is_some() {
                end_search(m);
                go_to(m, SECTIONS.iter().position(|s| s.2.contains(&282)), Row::Action(282));
            }
            m.renaming = Some((usize::MAX, String::new()));
            m.pad_picker = crate::padmenu::driving().then_some(0);
            m.status = tr("Type dollars, Enter to add, Esc to cancel").into();
            TYPING.store(true, Ordering::Relaxed);
        }
        Row::Action(235) => {
            let g = *g;
            job = Some(Box::new(move || crate::outfit::restore_original(&g)));
        }
        Row::History(_) | Row::Action(UNDO) => {
            let k = if let Row::History(k) = row { k } else { 0 };
            job = Some(Box::new(move || crate::positions::undo(k)));
        }
        Row::Search => start_search(m),
        Row::Action(i @ 238..=266) => {
            let g = *g;
            job = Some(Box::new(move || crate::scene::submit(&g, crate::scene::Command::Action(i, true))));
        }
        Row::Action(COPY_SCENE_CODE) => {
            let g = *g;
            job = Some(Box::new(move || crate::scene::submit(&g, crate::scene::Command::CopyCode)));
        }
        Row::Action(IMPORT_SCENE_CODE) => {
            let g = *g;
            job = Some(Box::new(move || crate::scene::submit(&g, crate::scene::Command::ImportCode)));
        }
        Row::Action(i) if i < 3 || matches!(i, 45 | 125 | 212 | 236 | 237 | WEAPON_LIST) => {
            let i = match i { 45 => 3, 236 | 237 => i - 236, _ => i };
            if i == 125 {
                let entries = song_entries();
                if entries.is_empty() {
                    m.status = tr("no songs to find yet: capture what is playing, or put radio_songs.txt next to settings.txt").into();
                    return None;
                }
                m.cats[Kind::Song as usize] = entries;
            }
            if i == 212 {
                if m.cats[Kind::Place as usize].is_empty() {
                    m.cats[Kind::Place as usize] = place_entries();
                }
                if m.cats[Kind::Place as usize].is_empty() {
                    m.status = tr("no locations loaded").into();
                    return None;
                }
            }
            if (i == 0 || i == 1) && m.cats[i].is_empty() {
                let label = if i == 0 { "scanning props..." } else { "scanning buildings..." };
                if WORLD_SCANNING.load(Ordering::Relaxed) {
                    m.status = label.into();
                } else {
                    let g_copy = *g;
                    job = Some(Box::new(move || {
                        preload_world_models(&g_copy);
                        label.into()
                    }));
                }
            }
            if i == 2 && !m.vehicles_scanned {
                if VEH_SCANNING.load(Ordering::Relaxed) {
                    m.status = "scanning vehicles...".into();
                } else {
                    let g_copy = *g;
                    job = Some(Box::new(move || {
                        preload_vehicles(&g_copy);
                        "scanning vehicles...".into()
                    }));
                }
            }
            if i == 3 && !m.people_scanned {
                if PED_SCANNING.load(Ordering::Relaxed) {
                    m.status = "scanning people...".into();
                } else {
                    let g_copy = *g;
                    job = Some(Box::new(move || {
                        preload_people(&g_copy);
                        "scanning people...".into()
                    }));
                }
            }
            m.at = Some(match i {
                125 => Kind::Song,
                212 => Kind::Place,
                WEAPON_LIST => Kind::Weapon,
                _ => [Kind::Prop, Kind::Building, Kind::Vehicle, Kind::Person][i],
            });
            m.in_recent = false;
            m.path.clear();
            m.sel.push(0);
            rebuild(m);
        }
        Row::Section(k) => {
            m.training.clear();
            m.section = Some(k);
            m.sel.push(0);
            rebuild(m);
        }
        Row::RecentGroup(_) => {
            m.in_recent = true;
            m.sel.push(0);
            rebuild(m);
        }
        Row::Group(t, _) => {
            m.path.push(t);
            m.sel.push(0);
            rebuild(m);
        }
        Row::Leaf(i) => {
            let kind = m.at.unwrap_or(Kind::Prop);
            let Some(e) = m.cats[kind as usize].get(i) else { return None };
            let (name, hash, size) = (e.name.clone(), e.hash, e.size);
            if kind == Kind::Weapon {
                let weapon = *crate::loadouts::WEAPONS.get(hash as usize)?;
                if right && !pending_weapon.is_some_and(|(idx, time)| idx == i && time.elapsed().as_secs() < 3) {
                    m.confirm_weapon = Some((i, std::time::Instant::now()));
                    m.status = format!("{name} · {}", tr("Right again to replace a weapon if full"));
                    return None;
                }
                let g = *g;
                return Some(Box::new(move || crate::loadouts::pick(&g, weapon, &name, right)));
            }
            if m.section == Some(44) && matches!(kind, Kind::Prop | Kind::Building) {
                go_to(m, Some(44), Row::Section(45));
                let g = *g;
                return Some(Box::new(move || crate::scene::submit(&g, crate::scene::Command::Add(hash, name))));
            }
            if matches!(kind, Kind::Vehicle | Kind::Person | Kind::Place) {
                push_recent(m, kind, i);
            }
            if kind == Kind::Person {
                m.status = crate::people::choose(hash, &name);
                return None;
            }
            if kind == Kind::Song {
                // A play can take seconds (tune + pending + drains); it runs
                // on the radio job thread so the menu never freezes on it.
                return Some(Box::new(move || crate::radio::play_packed_async(hash, &name)));
            }
            if kind == Kind::Place {
                let g = *g;
                return Some(Box::new(move || crate::places::go_index(&g, hash as usize)));
            }
            let vehicle = kind == Kind::Vehicle;
            if vehicle && let Some(looks) = crate::vehicles::police_looks(&name) {
                if looks.len() <= 1 {
                    let preset = looks[0];
                    let g = *g;
                    job = Some(Box::new(move || {
                        spawn_configured(&g, Kind::Vehicle, &name, hash, size, crate::spawn::VehicleOptions { preset, part: None })
                    }));
                } else if let Some(rows) = police_var_rows(&name) {
                    m.var = Some((i, rows));
                    m.variant_pending = None;
                    m.sel.push(0);
                    rebuild(m);
                }
            } else {
                let cold = vehicle && !crate::spawn::appearance_ready();
                let variants = if vehicle && !cold { crate::spawn::unique_variants(g, hash) } else { vec![] };
                if !cold && variants.is_empty() {
                    let g = *g;
                    job = Some(Box::new(move || spawn_entry(&g, kind, &name, hash, size)));
                } else {
                    m.var = Some((i, variants));
                    m.variant_pending = cold.then_some(hash);
                    if cold { start_variants(g, m); }
                    m.sel.push(0);
                    rebuild(m);
                }
            }
        }
        Row::VarGroup(g, _) => {
            m.var_group = Some(g);
            m.sel.push(0);
            rebuild(m);
        }
        Row::Var(k) => {
            if let Some((i, l)) = m.var.clone()
                && let Some(e) = m.cats[Kind::Vehicle as usize].get(i)
            {
                let (name, hash, size) = (e.name.clone(), e.hash, e.size);
                let item = k.checked_sub(1).and_then(|j| l.get(j).cloned());
                let g = *g;
                job = Some(Box::new(move || {
                    if crate::vehicles::is_police_name(&name) {
                        let preset = item.map(|(_, preset, _)| preset).or_else(|| crate::vehicles::police_looks(&name).and_then(|l| l.first().copied())).unwrap_or(0);
                        spawn_configured(&g, Kind::Vehicle, &name, hash, size, crate::spawn::VehicleOptions { preset, part: None })
                    } else {
                        match item {
                            None => spawn_entry(&g, Kind::Vehicle, &name, hash, size),
                            Some((set, item, preset)) => spawn_unique(&g, &name, hash, size, &set, item, preset),
                        }
                    }
                }));
            }
        }
        Row::Action(i @ (20 | 21 | 34)) => {
            let cars = owned_cars(g, i == 34);
            if cars.is_empty() {
                m.status = tr("No owned cars in garage").into();
            } else {
                m.cars = Some((i, cars));
                m.sel.push(0);
                rebuild(m);
            }
        }
        Row::Action(i @ 289..=291) => {
            m.training.open(i == 291);
            m.pick = Some(i - 289 + 3);
            m.sel.push(0);
            rebuild(m);
        }
        Row::Action(i @ 94..=97) => job = training_menu::activate(m, training_menu::body_item(i), true, right, true),
        Row::Training(item) => job = training_menu::activate(m, item, true, right, false),
        Row::Action(i @ (50 | 65 | 79)) => {
            m.profile = profile_menu::Editor::default();
            m.pick = Some(match i { 50 => 0, 65 => 1, _ => 2 });
            m.sel.push(0);
            rebuild(m);
        }
        Row::Action(page @ (7 | CARS | OUTFITS | FAVOURITES | HISTORY | ACTIVE_EFFECTS)) => {
            m.slots = true;
            m.book = page;
            m.sel.push(0);
            rebuild(m);
        }
        Row::Active(effect) if !right => {
            let g = *g;
            job = Some(Box::new(move || {
                let msg = crate::active_effects::disable(&g, effect);
                crate::settings::save();
                msg
            }));
        }
        Row::Active(_) => {}
        Row::Slot(k) => {
            job = Some(Box::new(move || crate::positions::activate(k, right)));
        }
        Row::Action(127) => {
            m.tracks = true;
            m.track_page = 0;
            m.sel.push(0);
            rebuild(m);
        }
        Row::TrackPage => {
            step_track_page(m, true);
        }
        Row::Track(k) => {
            if crate::radio::track_will_play(k, right) {
                // Playing a saved song is the slow path — job thread.
                job = Some(Box::new(move || crate::radio::track_activate_async(k)));
            } else {
                // Saving over the slot (or an empty slot) captures now: quick.
                job = Some(Box::new(move || crate::radio::track_activate(k, right)));
            }
        }
        Row::Action(89) => {
            m.saved = true;
            m.sel.push(0);
            rebuild(m);
        }
        Row::Saved(k) => {
            let g = *g;
            job = Some(Box::new(move || crate::people::saved_activate(&g, k, right)));
        }
        Row::Bond(k) => job = Some(Box::new(move || crate::character::pick_bond(k))),
        Row::Profile(_, item) if right && !matches!(item, ProfileItem::Score | ProfileItem::Preset) => {
            m.profile.confirm = None;
            m.status = tr("Use Enter or the select button to confirm.").into();
        }
        Row::Profile(who, item) => job = profile_menu::activate(m, who, item, true),
        Row::Car(k) => {
            if let Some((what, l)) = &m.cars
                && let Some((root, label)) = l.get(k).cloned()
            {
                let what = *what;
                if what == 21 && !pending_car.is_some_and(|(car, at)| car == root && at.elapsed().as_secs() < 3) {
                    m.confirm_car = Some((root, std::time::Instant::now()));
                    // Identical models can share a garage. Keep the row number even if the place name is long.
                    let short = if label.chars().count() > 23 { format!("{label:.22}…") } else { label };
                    m.status = format!("#{} {short}  {}", k + 1, remove_car_warning());
                    *TOAST.lock().unwrap_or_else(|p| p.into_inner()) = None;
                    return None;
                }
                m.cars = None;
                let g = *g;
                job = Some(Box::new(move || {
                    let Ok(ped) = crate::game::player_ped(&g) else { return "no player".into() };
                    match what {
                        21 => match crate::garage::remove_selected(&g, ped, root) { Ok(n) => format!("removal submitted for {label} ({n} items)"), Err(e) => format!("remove failed: {e}") },
                        34 => crate::garage::call_car(&g, ped, root).unwrap_or_else(|e| format!("call failed: {e}")),
                        _ => match crate::garage::copy_car(&g, ped, root) { Ok(s) => format!("{label}: {s}"), Err(e) => format!("copy failed: {e}") },
                    }
                }));
                m.sel.pop();
                rebuild(m);
            }
        }
        Row::Action(267 | 270 | 271 | 273 | 275 | 277 | 278 | 283 | 293..=295 | RESTORE_ORIGINAL_PAINT | UNDO_LAST_LOADOUT | UNLOCK_NEARBY_DOORS | EQ_RESET) if right => {}
        Row::Action(i @ (269 | 272 | 274)) if right => {
            job = Some(Box::new(move || crate::workshop::step(i, true)));
        }
        Row::Action(54) if right => job = Some(Box::new(crate::people::cycle_near)),
        Row::Action(165) if right => job = Some(Box::new(|| crate::loadouts::step(true))),
        Row::Action(167) if right => job = Some(Box::new(|| crate::loadouts::step_saved(true))),
        Row::Action(169) if right => job = Some(Box::new(crate::inspector::cycle_action)),
        Row::Action(171) if right => job = Some(Box::new(|| crate::scenarios::step_anim(true))),
        Row::Action(175) if right => job = Some(Box::new(|| crate::places::step_place(true))),
        Row::Action(176) if right => {
            let g = *g;
            job = Some(Box::new(move || {
                let _ = crate::clothes::sync_look(&g);
                crate::clothes::step_look(true)
            }));
        }
        Row::Action(178) if right => job = Some(Box::new(|| crate::clothes::step_item(true))),
        Row::Action(179) if right => job = Some(Box::new(|| crate::clothes::step_gender(true))),
        Row::Action(i) if FLY_KEYS.iter().any(|f| f.0 == i) && !crate::toggles::is_on(i - TOGGLE) => {
            let g = *g;
            job = Some(Box::new(move || {
                let s = run_action(&g, i);
                if crate::toggles::is_on(i - TOGGLE) {
                    close_with(FLY_KEYS.iter().find(|f| f.0 == i).map_or("", |f| f.1));
                }
                s
            }));
        }
        Row::Action(47) if right => job = Some(Box::new(crate::people::cycle_squad)),
        Row::Action(i) if key_bind(i).is_some() => {
            if right {
                let s = retarget(i, true);
                job = Some(Box::new(move || s));
            } else {
                end_search(m);
                m.capturing = Some(i);
                CAPTURING.store(true, Ordering::Relaxed);
                *CAPTURED.lock().unwrap_or_else(|p| p.into_inner()) = None;
                KEYS.lock().unwrap_or_else(|p| p.into_inner()).clear();
                m.status = tr("Press any key (with optional Ctrl/Shift/Alt), Esc to cancel, Bksp to clear").into();
            }
        }
        Row::Action(i) => {
            let g = *g;
            let section = m.section;
            job = Some(Box::new(move || run_action_inner(&g, i, true, section)));
        }
    }
    job
}

const FLY_KEYS: [(usize, &str); 3] = [
    (TOGGLE + 35, "Free camera: WASD move, Space/Ctrl up/down, Shift faster, mouse look"),
    (TOGGLE + 39, "Jetpack: Space/RT climb, Ctrl/LT descend, WASD/L-Stick steer, Shift/RB boost"),
    (TOGGLE + 23, "Noclip: WASD move, Space/Ctrl up/down, Shift faster"),
];

fn close_menu(m: &mut Menu) {
    training_menu::clear_preview(m);
    m.confirm_weapon = None;
    m.open = false;
    m.profile = profile_menu::Editor::default();
    OPEN.store(false, Ordering::Relaxed);
    end_search(m);
    KEYS.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

fn close_with(hint: &'static str) {
    let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
    close_menu(&mut m);
    *TOAST_CLOSED.lock().unwrap_or_else(|p| p.into_inner()) = Some((tr(hint).to_string(), std::time::Instant::now()));
}

/// Close without a toast (Clean Recording Mode).
pub(crate) fn force_close() {
    let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
    close_menu(&mut m);
}

fn help(m: &Menu, r: &Row) -> &'static str {
    tr(help_en(m, r))
}

fn help_en(m: &Menu, r: &Row) -> &'static str {
    match r {
        Row::Leaf(_) if m.at == Some(Kind::Weapon) => "Enter keeps other weapons. Right twice allows replacement if full.",
        Row::Section(k) => SECTIONS[*k].1,
        Row::Action(i) => match *i {
            t if t == TOGGLE + 43 => "Left / Right: the game's own, off, or a black, red, pink, cyan or orange edge (saved)",
            t if t == TOGGLE + crate::toggles::AUTO_FPP => "First person when you get in a vehicle, back to normal when you get out (saved)",
            t @ TOGGLE..EXTRA => ["The clip never runs dry", "Never fall over", "Falls do not hurt", "Focus meter always full", "Explosions do not hurt you", "People walking around: Left / Right", "Moving cars: Left / Right; parked cars stay", "Nitrous never runs out", "Retired", "The police leave you alone", "Bullets explode", "The car you drive takes no damage", "Repairs the car you drive every second", "Keeps the car you drive spotless", "Everything moves in slow motion", "The clock stops", "Health comes back quickly", "Nobody reacts to you", "Hits, bumps and blasts do not knock you over", "Bullets do not hurt you", "Fire does not hurt you", "The tank of the car you drive stays full", "Clear sky, held", "Fly through anything: WASD, Space up, Ctrl down, Shift faster", "Weapons out where the game holsters them", "Retired: Character > Relationship Status", "Keeps the suspect stars you have now", "Holds skip while a cutscene plays", "Presses Skip on the mission failed screen (offered from the third fail)", "First-person camera, on foot and in cars", "Cash on hand has no $20,000 cap", "Your speed in km/h and mph while you drive (menu closed)", "Sprint up to half again as fast", "You turn half see-through", "Drivers around you drive fast and hard", "Fly the camera: mouse turns, WASD, Space up, Ctrl down, Shift faster", "No HUD on screen", "Bullets set people on fire (the game's own cheat)", "Your punches and kicks send people flying", "Physics jetpack: Space/RT take off & climb, Ctrl/LT descend, WASD/L-Stick steer, Shift/RB boost; release to hover", "People within 40 m arm up and fight each other; off calms them", "Story characters around you can be killed (missions may break); off protects them again", "Removes cinematic black letterbox bars"].get(t - TOGGLE).copied().unwrap_or(""),
            0 => "Browse and spawn props",
            1 => "Browse and spawn buildings",
            CARS => "Save your current vehicle and spawn a copy with its parts",
            236 | 237 => "Choose a model to place at the camera target. Tab searches the catalog",
            238 => "Left / Right selects the previous or next editor object",
            239 => "Select the nearest editor object under the crosshair",
            240 => "Place a copy beside the selected object with the current gap",
            241 => "Remove only the selected object. Undo Edit can bring it back",
            242 | 243 => "Step through the last 32 scene changes",
            244 => "Move the selected object to the camera target",
            245 => "Hold the object in place or allow physics to move it",
            246 => "Set the distance from the camera to the placement target",
            247 | 248 => "Left / Right changes the size of each adjustment",
            249..=251 => "Left / Right moves along this axis using Move Step",
            252..=254 => "Left / Right rotates around the object centre using Rotation Step",
            255 => "Rest the rotated object's lowest point on streamed ground",
            256 => "Return all three rotation angles to zero",
            257 => "Choose world axes or the selected object's local axes",
            258 => "Left / Right selects a scene slot. Tab renames a saved scene",
            259 => "Save all editor objects to the selected slot. Confirm before replacing",
            260 => "Add the saved objects at their original coordinates",
            261 => "Place the first saved object at the target and keep relative spacing",
            262 => "Clear only editor objects. Press twice to confirm",
            263 => "Stop adding objects from a scene and roll back the partial load",
            264 => "Permanently remove this scene file. Press twice to confirm",
            265 => "Match the horizontal camera direction",
            267 => "Refresh the current vehicle. Changing cars reloads automatically and resets restore points",
            268 => "Left or right to browse compatible slots. Unnamed slots are numbered",
            269 => "Left or right to browse. A star marks the fitted part. Press Enter or Fit Part to apply",
            270 => "Install only the selected part on the loaded vehicle",
            271 => "Return this slot to its state when you loaded the vehicle",
            272 => "Left or right to browse the palette, Enter to apply. RGB is shown when known",
            273 => "Apply the selected paint colour to the loaded vehicle",
            274 => "Left or right to browse finishes, Enter to apply",
            275 => "Apply the selected finish to the loaded vehicle",
            276 => "Choose a forward speed in steps of 10 km/h",
            277 => "Set speed once. Does not limit acceleration",
            278 => "Set forward speed to zero once",
            266 => "Carry a frozen object. Reopen menu to place, Esc to cancel",
            235 => "Restore the clothes worn before applying saved outfits on this model",
            OUTFITS => "Save and reapply clothing for the same player model",
            FAVOURITES => "Q or X / Square pins actions, pages and slots. PgUp / PgDn reorders favourites",
            UNDO => "Return to the position before your last teleport",
            HISTORY => "Return to one of the last ten departure points this session",
            2 => "Pick any vehicle by name",
            10 => "Sit in the vehicle you spawned last",
            3 => "Brings the closest car to you",
            4 => "Deletes the last vehicle you spawned",
            11 => "Deletes every vehicle spawned with MKTrainerVI",
            34 => "Delivers a temporary copy and keeps your active car",
            20 => "Duplicates an owned car into a free garage spot",
            21 => "Back up your save first. Removal is permanent and can stop partway through.",
            32 if TRACKED.load(Ordering::Relaxed) => "This car has an advanced tracker: remove it",
            32 => "Removes a tracker from the car you are in",
            14 => "Cycles the primary paint colour of your vehicle",
            15 => "Cycles the paint finish of your vehicle",
            16 => "Respawns your vehicle as the next variant",
            17 => "Respawns your vehicle with the next upgrade preset",
            18 => "Cycles unique designed looks for your vehicle",
            19 => "A random look for the car you are in",
            33 => "Every part slot filled (a random part in each), new paint",
            90 => "Puts back the clothes Remove All Clothes took off",
            12 => "Dirt colour of the last spawned vehicle: Left / Right",
            23 => "Clears your wanted stars and heat",
            24 => "Adds one wanted star",
            25 => "Keeps your wanted level at zero",
            26 => "Nothing can hurt you or your partner",
            27 => "Ammo never runs out",
            28 => "Stamina never runs out",
            7 => "10 slots: Enter saves an empty one or takes you to a saved one; Right saves over it",
            5 => "Move the selected distance in the direction you face",
            279 => "Set the distance for Teleport Forward and its hotkey",
            280 => "Pause prompts and gameplay shortcuts for this session. Menu and Favourites stay available",
            6 => "Straight up 20 m",
            9 => "Jump to the waypoint you set on the map (your car comes along)",
            53 => "Jump to the end of the mission's GPS route",
            62 => "Wait for a stable mission objective. Skip cancels if the objective changes.",
            COMPLETE_MISSION => "Experimental. Save first: finishes the story mission running now, as if you completed it. Your story save changes. Press twice to confirm; this cannot be undone",
            54 => "Left / Right: next action; Enter: everyone within 30 m",
            55 => "Left / Right: Off, People, Vehicles, People & vehicles, Loot (guns, ammo, cash, drugs), or Everything",
            56 => "How far ESP looks: Left / Right",
            105 => "Left / Right: Corners, Glow corners, Full box, or Minimal",
            106 => "Left / Right: Gold emission through walls, Category glow, Beacon, or Minimal",
            107 => "Left / Right: Tactical, Soft pastel, or High contrast palette",
            108 => "Left / Right: Tall, Slim, or Natural model bounds for people",
            109 => "Left / Right: Full tags and vehicle names, Compact tags, or Off",
            CHAMS => "Experimental. Highlight up to six living human NPCs with or without ESP boxes. Poses and cover are approximate.",
            CHAMS_TARGETS => "Choose All NPCs, Partner Only or Partner & Enemies to see Lucia in magenta or Jason in teal. You stay unmarked.",
            CHAMS_VISIBLE_COLOUR => "Choose the Chams colour for body parts the camera can see.",
            CHAMS_VISIBLE_BRIGHTNESS => "Adjust the brightness of visible silhouettes.",
            CHAMS_WALL_COLOUR => "Choose the Chams colour for body parts hidden behind cover.",
            CHAMS_WALL_BRIGHTNESS => "Adjust the brightness of silhouettes behind cover.",
            CHAMS_EMISSION => "Add a glow to Chams silhouettes.",
            CHAMS_EMISSION_STRENGTH => "Adjust the glow from 0% to 100% in 10% steps.",
            30 => "Repairs the car you are in or next to",
            36 => "Puts the car back on its wheels",
            37 => "A big push forward",
            38 => "Fills the tank",
            39 => "Every dirt layer maxed: dirt, mud, inside, wet",
            22 => "Unlocks the car you are in or next to and lets the engine start without cloning a key or hotwiring",
            40 => "Locks or unlocks the car you are in or next to",
            41 => "Left / Right: weather; Game hands it back",
            42 => "Where the menu sits on screen: Left / Right",
            80 => "Resets cheats and menu size. Keeps saved cars, positions, key bindings and theme",
            43 => "Noclip and Fly (Jetpack) speed: Left / Right",
            83 => "Chest soft-body motion of adult bodies (everyone): Left / Right",
            84 => "Butt soft-body motion of adult bodies (everyone); above Game also more side to side: Left / Right",
            67 => "Starts or stops the engine of the car you are in",
            68 => "Headlights: game, always on, always off",
            69 => "Opens every door, hood and trunk, or shuts them",
            70 => "Both indicators blinking",
            71 => "Your active car, parked in front of you",
            292 => "Set the radius around you for both crowd removal actions.",
            293 => "Remove all clothing from each eligible NPC in range.",
            294 => "Remove one more piece from each eligible NPC in range.",
            295 => "Restore clothing removed by Crowd Outfits, even outside the range. NPCs must still be loaded.",
            284 => "Set the range for Ignite Nearby NPCs and its hotkey",
            285 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Ignite Nearby NPCs",
            283 => "Set pedestrians within the selected range on fire once. Fire can spread.",
            73 => "Everyone within 50 m dies; not you, your bodyguards or story characters",
            74 => "Explosions at the map waypoint (at least 150 m away)",
            75 => "Removes cars and people around you (not yours); again for more",
            161 => "Clears fog from the whole pause map (saved permanently). Press twice to confirm; cannot be undone without re-fogging everything",
            162 => "Freecam + see-through + ignored by everyone and police + freeze. Off restores what you had. Unload restores too",
            163 => "Hides every MKTrainerVI drawing (menu, ESP, prompts) for OBS display capture. Hotkey or this row toggles; distinct from Streamer Mode",
            164 => "On-foot run speed up to 5x (ground only; jumps keep speed, never gain). Left / Right. Off is normal",
            165 => "Left / Right: Assault, Close Quarters, Marksman, Heavy. Enter: clear places then equip (nothing dropped)",
            166 => "Save the weapons you carry now as a named loadout (mods\\mktrainervi\\loadouts.txt)",
            167 => "Left / Right: your saved loadouts. Enter: clear places then equip",
            168 => "Cycle through nearby NPCs with Left, Right or Enter. The closest appears first.",
            169 => "Choose a command with Left / Right. Enter applies it to the selected NPC. Play As excludes story and mission characters.",
            170 => "Left / Right: scenario group (Stand, Sit, Dance…)",
            171 => "Left / Right: animation in the group; Enter: play on you or the selected NPC",
            172 => "Toggle whether scenarios run on you or the Selected NPC",
            173 => "Stop the current scenario and clear tasks.",
            174 => "Left / Right: map region",
            175 => "Left / Right: place in that region; PgUp / PgDn jumps 10; Enter: teleport (approx. positions from gtadb)",
            212 => "Search or browse all named locations by name, region, or district; Enter teleports you there (approx. positions from gtadb)",
            WEAPON_LIST => "Browse stock weapons and experimental unique variants. Tab searches the list.",
            176 => "Left / Right: look for the selected NPC or you; PgUp / PgDn jumps; Enter applies that model look",
            177 => "Left / Right: clothing category from the shipped catalog",
            178 => "Choose an item with Left / Right or jump ten with PgUp / PgDn. Enter dresses the selected NPC or a nearby NPC.",
            179 => "Filter clothing items by gender with Left / Right.",
            76 => "Play the other lead; not in missions, cutscenes or a car",
            77 => "Take over the closest person (10 m); save only as yourself",
            78 => "Back into your own character",
            81 | 82 => "Become her, dressed, beside you; Restore Original Character returns and removes her",
            72 => "The car you are in drives you to the map waypoint; again to take over",
            44 => "Spawn the chosen number of NPCs around you.",
            63 => "Count of the chosen person, armed, attack you from ~50 m (law models won't: a local is used)",
            64 => "Left / Right: who spawns and bodyguards are (chosen at once)",
            45 => "Choose the model for spawned NPCs and bodyguards.",
            46 => "Choose how many NPCs to spawn with Left / Right.",
            66 => "Choose how many bodyguards to spawn.",
            47 => "Left / Right: chosen person / Mandy & Vicki; Enter: spawn armed guards (use Bodyguard Count)",
            57 => "Cycle outfits on the last spawned NPC within 10 m or the closest within 3 m.",
            58 => "Remove one item from the last spawned NPC within 10 m or the closest within 3 m.",
            59 => "Restore one item on the last spawned NPC within 10 m or the closest within 3 m.",
            60 => "All your clothes off, or all back on. A body with no detail of its own gets the game's",
            61 => "All clothes off the bodyguards (also new ones), or back on",
            48 => "Sends the bodyguards away",
            49 => "A full set of guns, ammo full",
            50 => "Jason & Lucia: pick a status, held until Natural",
            65 => "Edit Jason's criminal profile or clear Irredeemable.",
            79 => "Edit Lucia's criminal profile or clear Irredeemable.",
            51 => "Puts a vest on if you have none and fills it",
            52 => "How the law knows you (suspect stars): Left / Right",
            31 => "Game, morning, noon, evening, midnight: Left / Right",
            29 => "Full health for you and your partner",
            13 => "Tops your wallet up to $20,000, or adds $1,000,000 with No Wallet Limit on",
            35 => "Top up to $400,000 without reducing a higher balance",
            281 => "Left / Right selects the amount. Enter adds it to the bank",
            282 => "Type dollars, Enter to add, Esc to cancel",
            85 => "Cash on hand of the two character slots, and the bank balance (Enter reads again)",
            86 => "Removes every dollar in the bank account; press twice",
            87 => "As many stars as the game allows right now",
            88 => "The closest person (10 m) again, same model and outfit, 3 m in front of you",
            91 => "Stops MKTrainerVI and unloads it from the game; press twice",
            234 => "Bind a shortcut to open or close Favourites directly",
            92 => "Enter: bind any key/combo; Left / Right: F1-F12 to open and close the menu (saved)",
            94 => "Body fat level of the character you play: Left / Right, then Apply Body Shape",
            95 => "Muscle changes Strength, progress and maximum health. Review before applying.",
            96 => "Preview a body type with its strength and weight. Only Lucia has type 16.",
            97 => "Confirm twice. Body changes can persist in saves. Appearance may update after sleep.",
            289 | 290 => "Strength / Cardio / Focus. Preview levels here, then select Apply Changes twice. Keep a separate save.",
            291 => "Compare levels, points, workouts, physical attributes and active controls.",
            93 => "Enter: bind any key/combo; Left / Right: F1-F12 for doing what a prompt offers (saved)",
            98 => "Menu language: Left / Right (saved). Translations are made by players: see the project page",
            89 => "Enter spawns a saved NPC or saves the closest NPC in an empty slot. Right overwrites a slot.",
            99 => "Delete all spawned NPCs except bodyguards.",
            100 => "Teleports back to where Noclip started and turns Noclip off",
            101 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle Noclip",
            102 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to trigger Heal",
            113 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to repair the car you are in or next to",
            103 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Teleport to Waypoint",
            104 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Clear Wanted",
            111 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle Autopilot",
            112 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle First Person",
            153 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to skip to the next radio song",
            154 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to play the previous radio song",
            155 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle God Mode",
            156 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle Never Wanted",
            157 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Instant Escape",
            158 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to Give Weapons",
            159 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to Summon Personal Vehicle",
            160 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to cycle ESP",
            188 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Boost Forward",
            189 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle Free Camera",
            190 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle Hide HUD",
            191 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle Slow Motion",
            192 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Teleport to Objective",
            193 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Teleport Forward",
            194 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Flip Upright",
            195 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Bring Nearest Vehicle",
            196 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Warp Into Last Spawn",
            197 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Next Station",
            198 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Previous Station",
            199 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle Radio On / Off",
            200 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Save Current Track",
            201 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to refill Armor",
            202 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle Infinite Ammo",
            203 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle No Reload",
            204 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Kill Nearby NPCs",
            205 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Clear Area",
            206 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Nuke Waypoint",
            207 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle Fly (Jetpack)",
            208 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 to toggle Ghost Observer",
            209 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Switch Jason / Lucia",
            210 => "Enter: bind any key/combo (Bksp: Off); Left / Right: F1-F12 for Skip Checkpoint",
            114 => "Open the menu with R1 / RB + D-pad Left. Turn this off to leave the controller entirely to the game.",
            211 => "Switch this open menu to controller input until you close it.",
            115 => "Show quick actions for flipped or locked cars, vehicle trackers and wanted levels.",
            183 => "On: hold Alt while the menu is open to point, click, scroll with the wheel, and right-click to go back. Off: the mouse stays with the game (saved)",
            116 => "On: the menu and ESP stay on your screen but are left out of screenshots, recordings, and screen shares. Off: they show in captures too (saved)",
            117 => "The station the radio is on; Enter reads it again",
            118 => "Retunes up the wheel, through the game's own radio control",
            119 => "Retunes down the wheel, through the game's own radio control",
            120 => "Artist and song on the radio (Intermission when it is ads/talk); long titles scroll; Enter reads it again",
            151 => "Where the song is; Enter reads the position again",
            121 => "The song from the top",
            122 => "Fifteen seconds back in the song",
            123 => "Fifteen seconds forward in the song",
            124 => "Skips past the end of this track into the next, then starts that from the top (steps over DJ/ads when named)",
            150 => "Plays the previous song heard on this station (the radio clock cannot step back a track on its own)",
            125 => "Search a local radio_songs.txt list and captured tracks; Enter tunes to the song's station and plays it",
            126 => "Saves what is playing into the first empty slot",
            127 => "50 slots on 5 pages: Left / Right on Page flips; Enter plays a saved song (empty: saves what is playing); Right saves over it",
            286 => "Keep the car radio playing inside and outside after engine shutdown. Radio Off still takes priority.",
            287 => "Auto follows your controller. Choose PC for keyboard hints, PlayStation for symbols or Xbox for letters. Only the labels change.",
            128 => "The player's radio on or off",
            129 => "The radio goes quiet and the song holds where it is; unfreeze resumes it from the same spot",
            130 => "The station's clock jumps half a minute: past the DJ, into whatever the schedule holds next",
            131 => "On: the current song keeps looping until you turn this off. Off by default; this session only (not saved)",
            181 => "Menu size from 80% to 140%: Left / Right (saved)",
            182 => "Menu background opacity from 60% to 100%: Left / Right (saved)",
            187 => "Menu colour theme: Left / Right (saved)",
            ROW_DESCRIPTIONS_ACT => "Show the bottom-bar description for the selected row (saved)",
            COPY_VEH_CODE => "Copy your current vehicle (or first saved slot) as a share code to the clipboard",
            IMPORT_VEH_CODE => "Import a vehicle share code from the clipboard into the first empty slot",
            COPY_OUTFIT_CODE => "Copy your current outfit (or first saved slot) as a share code to the clipboard",
            IMPORT_OUTFIT_CODE => "Import an outfit share code from the clipboard into the first empty slot",
            COPY_SCENE_CODE => "Copy the selected saved scene slot as a share code to the clipboard",
            IMPORT_SCENE_CODE => "Import a scene share code from the clipboard into the selected scene slot",
            COPY_THEME_CODE => "Copy your current theme, position, scale, opacity and button icons as a share code",
            IMPORT_THEME_CODE => "Apply a theme share code from the clipboard",
            LIVE_PREVIEW => "Preview parts, colours and finishes on your vehicle as you scroll; press Enter to keep or Back to revert",
            RESTORE_ORIGINAL_PAINT => "Return this vehicle's paint colour and finish to the state captured when loaded",
            UNDO_LAST_LOADOUT => "Restore weapons and ammo on the character who changed loadouts. Retry if the game cannot confirm the restore",
            PAUSE_SAFE_TELEPORT => "Delay teleports triggered while paused or on the map until gameplay resumes",
            SAVE_GUARD_MORPHED => "Block morphing during saves and try to return on foot before a queued autosave starts. Return manually before saving",
            CLOCK_HOUR => "Adjust the in-game clock hour (00 to 23) with Left / Right",
            CLOCK_MINUTE => "Adjust the in-game clock minutes in 5-minute steps with Left / Right",
            SYNC_PC_CLOCK => "Match the in-game clock to your PC's local time (turns off Freeze Time of Day)",
            MISSION_SAFE_WEATHER => "Temporarily hand forced weather, rain, visual mood and sea state back to the game during missions and cutscenes, then restore in free roam",
            VISUAL_MOOD => "Apply a verified atmospheric timecycle or vision overlay; cleared automatically on mission yield and unload",
            MOOD_STRENGTH => "Intensity for Timecycle and Focus Tint visual moods (25% to 100%)",
            DISTANT_LIGHTS_BLACKOUT => "Turn off distant skyline LOD lights and distant vehicle lights (nearby street and interior lights stay on)",
            UNLOCK_NEARBY_DOORS => "Try to unlock and open doors within 20 m for this session. Scripted locks may stay in place",
            HEADPHONES_MODE => "Listen to Custom Radio in direct stereo on foot and seamlessly across vehicles without tuning WKTT",
            SPOTIFY_ALT_TAB_PAUSE => "Pause Spotify when leaving the game and resume on return. If playback status is unknown, mute while checking again",
            EQ_PRESET => "Choose a curated equalizer curve or customize individual frequency bands (-12 to +12 dB)",
            EQ_BAND_0..=EQ_BAND_LAST => "Adjust this frequency band between -12 dB and +12 dB (switches preset to Custom)",
            EQ_RESET => "Reset all 10 equalizer bands back to Flat (0 dB)",
            132 => "The closest car's radio on or off (start its engine if it stays quiet)",
            133 => "Ends the chase timer so law stands down (not Clear Wanted). If they can still see you, they often come right back",
            134 => "Report the nearest eligible person to the police. This does not clear your own wanted level.",
            135 => "Left / Right: the game's own, relaxed, normal or brutal law response (saved)",
            136 => "Off: no random police cars or foot patrols appear (saved)",
            137 => "Score, pursuers and whether the law has eyes on you; Enter reads it again",
            138 => "One calendar day at a time: Left / Right. Shop stock and world events follow the date",
            139 => "How fast a game minute passes: Left / Right (saved). Slow Motion is the world's speed; this is the clock's",
            141 => "Left / Right: rain on top of any weather via the game's rain modules. Game hands it back",
            143 => "The sea, on the Beaufort scale: Left / Right. Calm for diving, hurricane for boats",
            144 => "A flash and a strike on whatever you aim at, or 25 m ahead when nothing is",
            145 => "Sweat on the character you play: Left / Right",
            146 => "How wet the character is, hair and waterline together: Left / Right",
            147 => "The face's mood, held until you put it back to Game: Left / Right. Cutscenes can still take over",
            148 => "The diving breath never runs out (saved)",
            149 => "Blood and environment dirt off the character you play",
            213 => "Installed MKTrainerVI version",
            214 => "Created by mikakod",
            215 => "Open-source software under the GNU General Public License v3.0 or later",
            216 => "Default keys for First Person and Prompt Action. Change them in Settings > Hotkeys.",
            217 => "Offline single-player only",
            218 => "worldsmith by worldsmithh, Kerosene, openrage and gtadb.org (CC BY 4.0)",
            219 => "Enter: open github.com/mikakod/MKTrainerVI in your default browser",
            221 => "Custom Radio source on WKTT: Off, Local Folder (music/ beside DLL), or Spotify Desktop",
            222 => "Custom Radio master volume (0% to 100%)",
            223 => "Shuffle local music folder playlist",
            224 => "Include subfolders when scanning the local music folder",
            225 => "3D exterior muffling and attenuation when outside your vehicle",
            227 => "Rescan the local music folder for audio files (MP3, FLAC, WAV, M4A, AAC, WMA)",
        228 => "In-car jamming while Custom Radio plays: None, Generic, Rap, or Techno",
            297 => "Live Custom Radio status: loaded local tracks or Spotify Desktop detection",
            298 => "Enter: open the active Custom Radio music folder in File Explorer (creates it if needed)",
            299 => "Enter: choose a local music library folder via Windows dialog and save it automatically",
            ACTIVE_EFFECTS => "View every active toggle or override and turn them off individually",
            TURN_OFF_ALL_CHEATS => "Turn off all active cheats and overrides. Keeps themes, hotkeys, preferences and saved items",
            UPDATE => "Enter: open github.com/mikakod/MKTrainerVI/releases in your default browser",
            FIRST_TIME_HELP => "View the quick controls overview card",
            _ => "",
        },
        Row::Search => "Enter, or Tab on any page: type to find any row",
        Row::RecentGroup(_) => "Recently used items from this catalog",
        Row::Empty if m.slots && m.book == ACTIVE_EFFECTS => "No active effects right now",
        Row::Empty => "",
        Row::Active(_) => "Turn off this effect",
        Row::Car(_) => m.cars.as_ref().map_or("", |(mode, _)| help_en(m, &Row::Action(*mode))),
        Row::History(_) => "Return here and discard newer history entries",
        Row::Build(_, _) => "Enter: save or use. Right twice: replace. Tab: rename. Delete twice: remove",
        Row::Slot(_) => "Enter: go there (empty: save here); Right: save over it; Tab: rename",
        Row::Saved(_) => "Enter: spawn this person 3 m ahead (empty: save the closest); Right: save the closest over it",
        Row::Track(_) => "Enter tunes to the song's station and plays it (empty: saves what is playing); Right saves what is playing over it",
        Row::TrackPage => "Left / Right: which page of 10 Saved Tracks slots (50 total)",
        Row::Bond(0) => "The game decides again: what it had is put back",
        Row::Bond(..) => "Forced now and put back whenever it drifts (saved)",
        Row::Profile(_, item) => item.help(),
        Row::Training(item) => training_menu::hint(m, *item),
        _ if m.at.is_some() => "",
        _ => "",
    }
}

#[derive(Hash, PartialEq, Eq)]
enum Tail {
    None,
    Toggle(bool),
    More(Option<usize>),
    Field(bool),
    Slider(String, Option<usize>, usize),
    Aside(String),
}

fn row_view(l: String) -> (String, Tail) {
    let on = format!(": {}", tr("on"));
    if let Some(t) = l.strip_suffix(on.as_str()).or_else(|| l.strip_suffix(": on")) {
        return (t.into(), Tail::Toggle(true));
    }
    let off = format!(": {}", tr("off"));
    if let Some(t) = l.strip_suffix(off.as_str()).or_else(|| l.strip_suffix(": off")) {
        return (t.into(), Tail::Toggle(false));
    }
    if let Some((t, rest)) = l.split_once("  \u{25b8}") {
        let n = rest.trim().trim_start_matches('(').trim_end_matches(')').parse().ok();
        return (t.into(), Tail::More(n));
    }
    (l, Tail::None)
}

static TOAST: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);

include!(concat!(env!("OUT_DIR"), "/logo_meta.rs"));

#[inline]
fn sd_rbox(px: f32, py: f32, l: f32, t: f32, r: f32, b: f32, rad: f32) -> f32 {
    let (cx, cy) = ((l + r) * 0.5, (t + b) * 0.5);
    let (hw, hh) = ((r - l) * 0.5 - rad, (b - t) * 0.5 - rad);
    let (qx, qy) = ((px - cx).abs() - hw, (py - cy).abs() - hh);
    let (mx, my) = (qx.max(0.0), qy.max(0.0));
    let outside = if mx > 0.0 || my > 0.0 { (mx * mx + my * my).sqrt() } else { 0.0 };
    outside + qx.max(qy).min(0.0) - rad
}

#[inline]
fn blend_px(px: &mut [u32], a_map: &mut [u8], idx: usize, col: u32, alpha: f32) {
    let sa = alpha.clamp(0.0, 1.0);
    if sa <= 0.001 {
        return;
    }
    let da_u8 = a_map[idx];
    if da_u8 == 0 {
        px[idx] = col & 0x00ff_ffff;
        a_map[idx] = (sa * 255.0).round().clamp(0.0, 255.0) as u8;
        return;
    }
    let da = da_u8 as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    if oa <= 0.001 {
        return;
    }
    let dc = px[idx];
    let ch = |sh: u32| {
        let s = ((col >> sh) & 0xff) as f32;
        let d = ((dc >> sh) & 0xff) as f32;
        (((s * sa + d * da * (1.0 - sa)) / oa).round().clamp(0.0, 255.0) as u32) << sh
    };
    px[idx] = ch(16) | ch(8) | ch(0);
    a_map[idx] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
}

fn paint_card(px: &mut [u32], a_map: &mut [u8], w: i32, h: i32, r: RECT, rad: f32, bg: u32, bg_a: f32, border: u32, border_a: f32, shadow_r: f32) {
    let pad = shadow_r.ceil() as i32 + 2;
    let (x0, x1) = ((r.left - pad).max(0), (r.right + pad).min(w));
    let (y0, y1) = ((r.top - pad).max(0), (r.bottom + pad).min(h));
    let (l, t, rr, b) = (r.left as f32, r.top as f32, r.right as f32, r.bottom as f32);
    // Skip distance and blending math for the flat interior on a clear surface.
    // Shadows from adjacent cards can overlap, so verify the span first.
    let inset = (rad.ceil() as i32).max(2);
    if x0 >= x1 { return; }
    let start = (r.left + inset).clamp(x0, x1);
    let end = (r.right - inset).clamp(start, x1);
    let opacity = (bg_a * 255.).round() as u8;
    for y in y0..y1 {
        let span = (y * w + start) as usize..(y * w + end) as usize;
        let flat = start < end && y >= r.top + 2 && y < r.bottom - 2
            && a_map[span.clone()].iter().all(|&a| a == 0);
        if flat {
            px[span.clone()].fill(bg);
            a_map[span].fill(opacity);
        }
        let (lo, hi) = if flat { (start, end) } else { (x1, x1) };
        for x in (x0..lo).chain(hi..x1) {
            let d = sd_rbox(x as f32 + 0.5, y as f32 + 0.5, l, t, rr, b, rad);
            let idx = (y * w + x) as usize;
            if d > 0.0 && d < shadow_r {
                let f = 1.0 - d / shadow_r;
                blend_px(px, a_map, idx, 0x000000, f * f * 0.34);
            }
            let fill_cov = (0.5 - d).clamp(0.0, 1.0);
            if fill_cov > 0.0 {
                blend_px(px, a_map, idx, bg, bg_a * fill_cov);
                let brd_cov = ((0.5 - d).min(d + 1.25)).clamp(0.0, 1.0);
                if brd_cov > 0.0 {
                    blend_px(px, a_map, idx, border, border_a * brd_cov);
                }
            }
        }
    }
}

fn paint_rrect(px: &mut [u32], a_map: &mut [u8], w: i32, h: i32, r: RECT, rad: f32, col: u32, alpha: f32) {
    let (x0, x1) = ((r.left - 1).max(0), (r.right + 1).min(w));
    let (y0, y1) = ((r.top - 1).max(0), (r.bottom + 1).min(h));
    let (l, t, rr, b) = (r.left as f32, r.top as f32, r.right as f32, r.bottom as f32);
    for y in y0..y1 {
        for x in x0..x1 {
            let d = sd_rbox(x as f32 + 0.5, y as f32 + 0.5, l, t, rr, b, rad);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_px(px, a_map, (y * w + x) as usize, col, alpha * cov);
            }
        }
    }
}

// The opaque cursor is the final layer. Save only its footprint so motion
// within a vehicle row never has to redraw the menu or copy the preview.
struct CursorPatch {
    key: u64,
    saved: Vec<(usize, u32)>,
}

thread_local! {
    static CURSOR_PATCH: std::cell::RefCell<Option<CursorPatch>> = const { std::cell::RefCell::new(None) };
}

fn paint_cursor(px: &mut [u32], stride: i32, menu_w: i32, offset: i32, x: i32, y: i32, t: &Palette, mut patch: Option<&mut CursorPatch>) {
    let h = px.len() as i32 / stride;
    let mut put = |x: i32, y: i32, col: u32| {
        if (0..menu_w).contains(&x) && (0..h).contains(&y) {
            let at = (y * stride + offset + x) as usize;
            if let Some(p) = patch.as_deref_mut() { p.saved.push((at, px[at])); }
            px[at] = col | 0xff00_0000;
        }
    };
    for dy in 0..16 {
        let wide = if dy < 11 { dy * 2 / 3 } else { 0 };
        for dx in 0..=wide {
            let edge = dx == 0 || dx == wide || dy == 15;
            put(x + dx, y + dy, if edge { t.card_bg } else { t.text_hi });
        }
        if dy >= 11 {
            put(x, y + dy, t.card_bg);
            put(x + 1, y + dy, t.text_hi);
        }
    }
}

fn paint_circle(px: &mut [u32], a_map: &mut [u8], w: i32, h: i32, cx: f32, cy: f32, rad: f32, col: u32, alpha: f32) {
    let pad = rad.ceil() as i32 + 2;
    let (x0, x1) = ((cx as i32 - pad).max(0), (cx as i32 + pad).min(w));
    let (y0, y1) = ((cy as i32 - pad).max(0), (cy as i32 + pad).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let d = (dx * dx + dy * dy).sqrt() - rad;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_px(px, a_map, (y * w + x) as usize, col, alpha * cov);
            }
        }
    }
}

fn sample_logo(u0: f32, u1: f32, v0: f32, v1: f32) -> (u32, f32) {
    let px_at = |sx: usize, sy: usize| -> [f32; 4] {
        let i = (sy.min(LOGO_H - 1) * LOGO_W + sx.min(LOGO_W - 1)) * 4;
        let a = LOGO_BGRA[i + 3] as f32 / 255.0;
        [LOGO_BGRA[i + 2] as f32 * a, LOGO_BGRA[i + 1] as f32 * a, LOGO_BGRA[i] as f32 * a, a]
    };
    let (mut pr, mut pg, mut pb, mut pa, mut wsum) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    if u1 - u0 >= 1.0 || v1 - v0 >= 1.0 {
        let sx0 = (u0.floor() as isize).max(0) as usize;
        let sx1 = ((u1.ceil() as isize) - 1).max(sx0 as isize).min(LOGO_W as isize - 1) as usize;
        let sy0 = (v0.floor() as isize).max(0) as usize;
        let sy1 = ((v1.ceil() as isize) - 1).max(sy0 as isize).min(LOGO_H as isize - 1) as usize;
        for sy in sy0..=sy1 {
            let wy = (v1.min(sy as f32 + 1.0) - v0.max(sy as f32)).max(0.0);
            for sx in sx0..=sx1 {
                let wx = (u1.min(sx as f32 + 1.0) - u0.max(sx as f32)).max(0.0);
                let wt = wx * wy;
                let c = px_at(sx, sy);
                pr += c[0] * wt;
                pg += c[1] * wt;
                pb += c[2] * wt;
                pa += c[3] * wt;
                wsum += wt;
            }
        }
    } else {
        let cx = ((u0 + u1) * 0.5 - 0.5).clamp(0.0, LOGO_W as f32 - 1.0);
        let cy = ((v0 + v1) * 0.5 - 0.5).clamp(0.0, LOGO_H as f32 - 1.0);
        let (x0, y0) = (cx.floor() as usize, cy.floor() as usize);
        let (fx, fy) = (cx - x0 as f32, cy - y0 as f32);
        for (dy, wy) in [(0, 1.0 - fy), (1, fy)] {
            for (dx, wx) in [(0, 1.0 - fx), (1, fx)] {
                let wt = wx * wy;
                let c = px_at(x0 + dx, y0 + dy);
                pr += c[0] * wt;
                pg += c[1] * wt;
                pb += c[2] * wt;
                pa += c[3] * wt;
                wsum += wt;
            }
        }
    }
    if pa <= 0.001 || wsum <= 0.001 {
        return (0, 0.0);
    }
    let a = (pa / wsum).clamp(0.0, 1.0);
    let ch = |v: f32| (v / pa).round().clamp(0.0, 255.0) as u32;
    ((ch(pr) << 16) | (ch(pg) << 8) | ch(pb), a)
}

fn logo_color(rgb: u32, accent: u32) -> u32 {
    if accent == THEMES[0].accent {
        return rgb;
    }
    let (r, g, b) = (rgb >> 16, (rgb >> 8) & 255, rgb & 255);
    // Fade the tint out toward the blue steel bevels and neutral lettering.
    let mint = g.min(b).saturating_sub(r);
    let weight = mint.saturating_sub(b.saturating_sub(g) * 2).min(24);
    if weight == 0 {
        return rgb;
    }
    // Use the accent hue within the original pixel's range to retain shading.
    let (ar, ag, ab) = (accent >> 16, (accent >> 8) & 255, accent & 255);
    let low = ar.min(ag).min(ab);
    let span = (ar.max(ag).max(ab) - low).max(1);
    let channel = |src: u32, target: u32| {
        let tinted = r + ((target - low) * (g.max(b) - r) + span / 2) / span;
        (src * (24 - weight) + tinted * weight + 12) / 24
    };
    (channel(r, ar) << 16) | (channel(g, ag) << 8) | channel(b, ab)
}

struct ScaledLogo {
    w: i32,
    h: i32,
    accent: u32,
    px: Vec<(u32, f32)>,
}

static LOGO_CACHE: Mutex<Option<ScaledLogo>> = Mutex::new(None);

fn paint_logo_left(px: &mut [u32], a_map: &mut [u8], w: i32, h: i32, r_head: RECT, logo_w: i32, rad: f32, pal: &Palette) {
    if LOGO_W == 0 || LOGO_H == 0 || logo_w <= 0 || LOGO_BGRA.len() < LOGO_W * LOGO_H * 4 {
        return;
    }
    let head_h = (r_head.bottom - r_head.top).max(1);
    let mut cache = LOGO_CACHE.lock().unwrap_or_else(|p| p.into_inner());
    if cache.as_ref().is_none_or(|c| c.w != logo_w || c.h != head_h || c.accent != pal.accent) {
        let mut scaled = Vec::with_capacity((logo_w * head_h) as usize);
        for ly in 0..head_h {
            let v0 = ly as f32 * LOGO_H as f32 / head_h as f32;
            let v1 = (ly + 1) as f32 * LOGO_H as f32 / head_h as f32;
            for lx in 0..logo_w {
                let u0 = lx as f32 * LOGO_W as f32 / logo_w as f32;
                let u1 = (lx + 1) as f32 * LOGO_W as f32 / logo_w as f32;
                let (rgb, alpha) = sample_logo(u0, u1, v0, v1);
                scaled.push((logo_color(rgb, pal.accent), alpha));
            }
        }
        *cache = Some(ScaledLogo { w: logo_w, h: head_h, accent: pal.accent, px: scaled });
    }
    let scaled = &cache.as_ref().unwrap().px;
    let (l, t, rr, b) = (r_head.left as f32, r_head.top as f32, r_head.right as f32, r_head.bottom as f32);
    let x_end = (r_head.left + logo_w).min(r_head.right).min(w);
    let feather = (logo_w / 10).max(1) as f32;
    for y in r_head.top.max(0)..r_head.bottom.min(h) {
        let row_off = ((y - r_head.top) * logo_w) as usize;
        for x in r_head.left.max(0)..x_end {
            let d = sd_rbox(x as f32 + 0.5, y as f32 + 0.5, l, t, rr, b, rad);
            let fill_cov = (0.5 - d).clamp(0.0, 1.0);
            if fill_cov <= 0.0 {
                continue;
            }
            let (col, sa) = scaled[row_off + (x - r_head.left) as usize];
            let fade = if LOGO_OPAQUE_RIGHT {
                ((r_head.left + logo_w - x) as f32 / feather).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let idx = (y * w + x) as usize;
            if sa > 0.0 {
                blend_px(px, a_map, idx, col, sa * fill_cov * fade);
            }
            let brd_cov = ((0.5 - d).min(d + 1.25)).clamp(0.0, 1.0);
            if brd_cov > 0.0 {
                blend_px(px, a_map, idx, pal.border, 0.85 * brd_cov);
            }
        }
    }
}

struct MenuFonts {
    client_h: i32,
    scale_pct: u32,
    face: &'static str,
    rtl: bool,
    f_brand: HFONT,
    f_bar: HFONT,
    f_row: HFONT,
    f_small: HFONT,
    f_foot: HFONT,
    f_ver: HFONT,
    f_arrow: HFONT,
    hint_h: i32,
}

impl Drop for MenuFonts {
    fn drop(&mut self) {
        unsafe {
            for f in [self.f_brand, self.f_bar, self.f_row, self.f_small, self.f_foot, self.f_ver, self.f_arrow] {
                if !f.is_null() {
                    DeleteObject(f);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct MenuFontHandles {
    f_brand: HFONT,
    f_bar: HFONT,
    f_row: HFONT,
    f_small: HFONT,
    f_foot: HFONT,
    f_ver: HFONT,
    f_arrow: HFONT,
    hint_h: i32,
}

impl MenuFonts {
    fn handles(&self) -> MenuFontHandles {
        MenuFontHandles {
            f_brand: self.f_brand,
            f_bar: self.f_bar,
            f_row: self.f_row,
            f_small: self.f_small,
            f_foot: self.f_foot,
            f_ver: self.f_ver,
            f_arrow: self.f_arrow,
            hint_h: self.hint_h,
        }
    }
}

thread_local! {
    static MENU_FONTS: std::cell::RefCell<Option<MenuFonts>> = const { std::cell::RefCell::new(None) };
    static A_MAP: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

unsafe fn menu_fonts_for(screen: HDC, client_h: i32, scale_pct: u32, cw: i32, s: &impl Fn(i32) -> i32, face: &'static str, rtl: bool) -> MenuFontHandles {
    if let Some(h) = MENU_FONTS.with(|mf| {
        mf.borrow()
            .as_ref()
            .filter(|f| f.client_h == client_h && f.scale_pct == scale_pct && f.face == face && f.rtl == rtl)
            .map(MenuFonts::handles)
    }) {
        return h;
    }
    unsafe {
        let wface = wide(face);
        let mk = |size: i32, weight: i32| {
            CreateFontW(-s(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, wface.as_ptr())
        };
        let f_brand = mk(13, 800);
        let f_bar = mk(16, 700);
        let f_row = mk(18, 600);
        let f_small = mk(13, 700);
        let f_foot = mk(13, 500);
        let f_ver = mk(9, 400);
        let f_arrow = mk(26, 600);
        let font_px = s(13);
        let line_h = {
            let width = cw - s(44);
            if width < 8 {
                0
            } else {
                let dc = CreateCompatibleDC(screen);
                if dc.is_null() {
                    font_px + font_px / 2
                } else {
                    let old = SelectObject(dc, f_foot);
                    let t = wide("Ag");
                    let mut r = RECT { left: 0, top: 0, right: width, bottom: 0 };
                    let rtl_flag = if rtl { DT_RTLREADING } else { 0 };
                    DrawTextW(dc, t.as_ptr(), (t.len() - 1) as i32, &mut r, DT_WORDBREAK | DT_CALCRECT | DT_NOPREFIX | DT_LEFT | rtl_flag);
                    SelectObject(dc, old);
                    DeleteDC(dc);
                    (r.bottom - r.top).max(font_px)
                }
            }
        };
        let hint_h = line_h * 3 + s(8);
        let fonts = MenuFonts { client_h, scale_pct, face, rtl, f_brand, f_bar, f_row, f_small, f_foot, f_ver, f_arrow, hint_h };
        let handles = fonts.handles();
        MENU_FONTS.with(|mf| *mf.borrow_mut() = Some(fonts));
        handles
    }
}

static MARQUEE: Mutex<(u64, Option<std::time::Instant>)> = Mutex::new((0, None));

#[derive(Clone, Copy, PartialEq, Eq)]
enum MarqueeTrack {
    None,
    Single { key: u64, overflow: i32, offset: i32 },
    Multiple,
}

fn marquee_offset_at(ms: u64, overflow: i32) -> i32 {
    let pause = 1400u64;
    let scroll_ms = ((overflow as u64) * 18).max(2200);
    let cycle = pause + scroll_ms + pause + 400;
    let phase = ms % cycle;
    if phase < pause {
        0
    } else if phase < pause + scroll_ms {
        let t = (phase - pause) as f32 / scroll_ms as f32;
        (t * overflow as f32).round() as i32
    } else if phase < pause + scroll_ms + pause {
        overflow
    } else {
        0
    }
}

fn marquee_offset(key: u64, overflow: i32) -> i32 {
    let ms = {
        let mut g = MARQUEE.lock().unwrap_or_else(|p| p.into_inner());
        if g.0 != key || g.1.is_none() {
            *g = (key, Some(std::time::Instant::now()));
        }
        g.1.map(|t| t.elapsed().as_millis() as u64).unwrap_or(0)
    };
    marquee_offset_at(ms, overflow)
}

fn peek_marquee_offset(key: u64, overflow: i32) -> Option<i32> {
    let g = MARQUEE.lock().unwrap_or_else(|p| p.into_inner());
    if g.0 == key {
        g.1.map(|t| marquee_offset_at(t.elapsed().as_millis() as u64, overflow))
    } else {
        None
    }
}

fn hash_val<T: std::hash::Hash>(v: &T) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

#[derive(Hash)]
struct MenuFrame {
    preview: Option<preview_card::Vehicle>,
    client_h: i32,
    scale_pct: u32,
    opacity_pct: u32,
    theme_idx: usize,
    lang_code: &'static str,
    close_key: u32,
    pointer: Option<(i32, i32)>,
    title: String,
    lines: Vec<(bool, String, Tail, bool, bool)>,
    dividers: u16,
    sel: usize,
    total: usize,
    first: usize,
    win: usize,
    show_descriptions: bool,
    hint: &'static str,
    foot_keys: FooterKeys,
    prompts: Option<pad_footer::Prompts>,
    strip: Option<PadStrip>,
    toast: Option<String>,
}

fn row_index(i: usize, first: usize, search: bool) -> usize {
    if !search { first + i } else if i == 0 { usize::MAX } else { first + i - 1 }
}

// A mouse preview never changes which row Enter or the controller will activate.
fn preview_vehicle(m: &Menu, hover: Option<usize>) -> Option<usize> {
    if let Some(search) = &m.search {
        if search.cat != Some(Kind::Vehicle) { return None; }
        return search.hits.get(hover.unwrap_or(search.sel)).copied();
    }
    if m.at != Some(Kind::Vehicle) { return None; }
    if let Some((idx, _)) = &m.var { return Some(*idx); }
    match m.rows.get(hover.unwrap_or_else(|| m.sel.last().copied().unwrap_or(0)))? {
        Row::Leaf(idx) => Some(*idx),
        _ => None,
    }
}

#[path = "preview_card.rs"]
mod preview_card;
#[path = "pad_footer.rs"]
mod pad_footer;

fn menu_scale_at(client_h: i32, scale_pct: u32) -> impl Fn(i32) -> i32 {
    let relative = client_h as f32 / 1080.0;
    let base = relative.clamp(0.7, 2.5);
    // On small windows the readability floor can grow a full Search page
    // past the client. Keep the same maximum proportion as 140% at 1080p.
    // All painting, preview offsets and hit testing use this same scale.
    let k = (base * (scale_pct as f32 / 100.0)).min(relative * 1.4).clamp(0.45, 3.5);
    move |v| (v as f32 * k).round() as i32
}

fn menu_scale(client_h: i32) -> impl Fn(i32) -> i32 {
    menu_scale_at(client_h, menu_scale_pct())
}

#[derive(Clone, Copy)]
struct MenuAlphas {
    card: f32,
    header: f32,
    toast: f32,
    preview: f32,
    sel: f32,
    field: f32,
    border_scale: f32,
}

fn menu_alphas(opacity_pct: u32) -> MenuAlphas {
    let card = (opacity_pct as f32 / 100.0).clamp(0.60, 1.0);
    MenuAlphas {
        card,
        header: (card + 0.03).min(1.0),
        toast: (card + 0.04).min(1.0),
        preview: (card + 0.06).min(1.0),
        sel: (0.95 * (card / 0.90)).clamp(0.75, 1.0),
        field: (0.98 * (card / 0.90)).clamp(0.78, 1.0),
        border_scale: (0.5 + 0.5 * (card / 0.90)).clamp(0.6, 1.0),
    }
}

fn viewport(m: &mut Menu) -> (usize, usize) {
    if let Some(s) = &m.search {
        let win = ROWS - 1;
        m.search_first = scroll_start(m.search_first, s.sel, s.hits.len(), win);
        return (m.search_first, win);
    }
    let win = list_window(m.rows.len());
    m.scroll.resize(m.sel.len().max(1), 0);
    let first = m.scroll.last_mut().unwrap();
    *first = scroll_start(*first, m.sel.last().copied().unwrap_or(0), m.rows.len(), win);
    (*first, win)
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum FooterKeys {
    Search,
    Capture,
    Rename,
    Deposit,
    PickRun,
    Adjust { rename: bool },
    Select { rename: bool },
}

fn keyboard_footer(m: &Menu, row: Option<&Row>, here: &Here) -> FooterKeys {
    if m.capturing.is_some() { return FooterKeys::Capture; }
    if let Some((slot, _)) = &m.renaming {
        return if *slot == usize::MAX { FooterKeys::Deposit } else { FooterKeys::Rename };
    }
    // Match step_adjustable, including editors that don't use the action slider table.
    let adjust = match row {
        Some(Row::Training(item)) => item.adjustable(),
        Some(Row::TrackPage | Row::Profile(_, ProfileItem::Preset | ProfileItem::Score) | Row::Action(94..=96)) => true,
        Some(&Row::Action(i)) if m.at.is_none() => {
            let sliding = slider(i).is_some() && dim_reason(i, here).is_none();
            if sliding && is_pick_run(i) { return FooterKeys::PickRun; }
            sliding || key_bind(i).is_some()
        }
        _ => false,
    };
    let rename = rename_target(m, row).is_some();
    if adjust { FooterKeys::Adjust { rename } } else { FooterKeys::Select { rename } }
}

impl FooterKeys {
    fn text(self, close: &str, fits: impl Fn(&str) -> bool) -> String {
        let mut keys = match self {
            Self::Search => return format!("{}  ↑↓ {}  Enter {}  Esc {}", tr("Type to search"), tr("Move"), tr("Run"), tr("Cancel")),
            Self::Capture => return format!("{}  Esc {}  Bksp {}", tr("Press any key"), tr("Cancel"), tr("Off")),
            Self::Rename | Self::Deposit => {
                let action = if self == Self::Rename { tr("Rename") } else { tr("Add") };
                return format!("Enter {action}  Bksp {}  Esc {}", tr("Delete"), tr("Cancel"));
            }
            Self::PickRun => format!("←→ {}  Enter {}  Bksp {}", tr("Pick"), tr("Run"), tr("Back")),
            Self::Adjust { rename: true } => format!("←→ {}  Tab {}  Bksp {}", tr("Change"), tr("Rename"), tr("Back")),
            Self::Adjust { rename: false } => format!("←→ {}  Bksp {}", tr("Change"), tr("Back")),
            // Right can overwrite a saved slot or replace a weapon. Enter always selects.
            Self::Select { rename } => format!("Enter {}  Bksp {}  Tab {}", tr("Select"), tr("Back"), if rename { tr("Rename") } else { tr("Search") }),
        };
        // Fit whole shortcuts. Localized labels and custom close bindings vary in width.
        let with_close = format!("{keys}  {close} {}", tr("Close"));
        if fits(&with_close) { keys = with_close; }
        let with_move = format!("↑↓ {}  {keys}", tr("Move"));
        if fits(&with_move) { with_move } else { keys }
    }
}

// Mark the first row of each group by identity so optional rows can come and go.
fn group_dividers(m: &Menu, first: usize, win: usize) -> u16 {
    if m.search.is_some() || m.at.is_some() { return 0; }
    if m.slots {
        if m.book == ACTIVE_EFFECTS && first == 0 && m.rows.len() > 1 && matches!(m.rows[0], Row::Action(TURN_OFF_ALL_CHEATS)) {
            return 1 << 1;
        }
        return 0;
    }
    let mut mask = 0;
    for (i, row) in m.rows.iter().skip(first).take(win).enumerate().skip(1) {
        if matches!((m.section, row),
            (None, Row::Section(0)) |
            (Some(0), Row::Section(11)) |       // Player submenus
            (Some(1), Row::Section(14)) |       // Garage and vehicle tools
            (Some(2), Row::Section(57)) |
            (Some(3), Row::Action(5 | 74)) |    // Manual movement, then waypoint effects
            (Some(5), Row::Action(281)) |       // Bank operations
            (Some(6), Row::Section(44 | 22)) |  // Building tools, then progression
            (Some(7), Row::Section(30)) |
            (Some(7), Row::Action(99)) |
            (Some(8), Row::Section(19)) |
            (_, Row::Training(training_menu::Item::Preset | training_menu::Item::Commit
                | training_menu::Item::Progress | training_menu::Item::Control(crate::training::Mode::Natural)
                | training_menu::Item::Tracking(0) | training_menu::Item::Weight | training_menu::Item::Factor
                | training_menu::Item::Change(3 | 5 | 9))) |
            (Some(9), Row::Action(125 | 128)) |
            (Some(10), Row::Action(98 | TURN_OFF_ALL_CHEATS)) |  // Separate Update and reset/unload groups
            (Some(23), Row::Action(CHAMS)) |
            (Some(26), Row::Action(31 | 141)) |
            (Some(24), Row::Section(36)) |      // Hotkey categories
            (Some(44), Row::Action(238 | 240)) |
            (Some(45), Row::Action(257 | 248))  // Movement and rotation
        ) {
            mask |= 1 << i;
        }
    }
    mask
}

fn prepare_menu_frame(client_h: i32) -> MenuFrame {
    let pointer = *POINTER.lock().unwrap_or_else(|p| p.into_inner());
    let (page, preview, dividers, prompts, strip) = {
        let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
        let (first, win) = viewport(&mut m);
        let pins = if m.search.is_none() { collection::pins() } else { Vec::new() };
        let prompts = crate::padmenu::prompt_family()
            .filter(|_| pointer.is_none() && m.capturing.is_none())
            .and_then(|family| pad_footer::override_family(prompt_style(), family))
            .map(|family| pad_footer::Prompts::new(family, &m, &pins));
            let here_now = *HERE.lock().unwrap_or_else(|p| p.into_inner());
            let glow = |r: &Row| matches!(r, Row::Action(32)) && TRACKED.load(Ordering::Relaxed);
            let line = |r: &Row, is_sel: bool| match r {
                Row::Search => (
                    is_sel,
                    match m.at {
                        Some(Kind::Vehicle) => tr("search by class, e.g. plane, boat, police"),
                        Some(Kind::Song) => tr("type a song name, e.g. night"),
                        Some(Kind::Person) => tr("type a name or group, e.g. swat, bear"),
                        Some(Kind::Prop) => tr("type a prop name, e.g. chair, barrel"),
                        Some(Kind::Building) => tr("type a building name, e.g. house, dock"),
                        Some(Kind::Place) => tr("type a location or region, e.g. beach, airfield"),
                        Some(Kind::Weapon) => tr("type a weapon, variant or category"),
                        None => tr("type to find anything, e.g. wanted"),
                    }
                    .to_string(),
                    Tail::Field(false),
                    false,
                    false,
                ),
                &Row::Slot(k) | &Row::Build(_, k) if m.renaming.as_ref().is_some_and(|(rk, _)| *rk == k) => {
                    let txt = m.renaming.as_ref().map_or(String::new(), |(_, t)| t.clone());
                    (is_sel, txt, Tail::Field(true), false, false)
                }
                &Row::Action(i) if let Some(why) = dim_reason(i, &here_now) => {
                    let name = if i == 40 {
                        if here_now.locked { tr("Unlock Car") } else { tr("Lock Car") }
                    } else if let Some(s) = extra_name(i) {
                        tr(s)
                    } else {
                        ROOT.get(i).map_or("", |&s| tr(s))
                    };
                    (is_sel, name.to_string(), Tail::Aside(tr(why).to_string()), false, true)
                }
                &Row::Action(282) if m.renaming.is_some() => (is_sel, format!("${}", m.renaming.as_ref().unwrap().1), Tail::Field(true), false, false),
                &Row::Action(258) if m.renaming.is_some() => (is_sel, m.renaming.as_ref().unwrap().1.clone(), Tail::Field(true), false, false),
                &Row::Action(i @ (238 | 242 | 243 | 249..=254 | 257 | 258 | 267)) => {
                    let name = tr(ROOT[i]);
                    let line = row_label(&m, r);
                    let value = line.strip_prefix(name).and_then(|s| s.strip_prefix(": ")).unwrap_or("");
                    (is_sel, name.to_string(), Tail::Aside(value.into()), false, false)
                }
                &Row::Training(training_menu::Item::Slot | training_menu::Item::LevelSlot) if m.renaming.is_some() =>
                    (is_sel, m.renaming.as_ref().unwrap().1.clone(), Tail::Field(true), false, false),
                &Row::Training(item) => {
                    let (tail, dim) = training_menu::view(&m, item, false);
                    (is_sel, item.name().into(), tail, false, dim)
                }
                &Row::Action(i @ 94..=97) => {
                    let (tail, dim) = training_menu::view(&m, training_menu::body_item(i), true);
                    (is_sel, tr(ROOT[i]).into(), tail, false, dim)
                }
                &Row::Profile(who, item) => {
                    let (tail, dim) = item.view(&m.profile, who, here_now.tempers[who]);
                    (is_sel, item.name().into(), tail, false, dim)
                }
                &Row::Action(287) => {
                    let value = tr(prompt_style());
                    let choice = if is_sel { format!("‹ {value} ›") } else { value.into() };
                    (is_sel, tr(ROOT[287]).into(), Tail::Aside(choice), false, false)
                }
                &Row::Action(i) if let Some((at, n)) = slider(i) => {
                    let l = row_label(&m, r);
                    let (name, value) = match l.rsplit_once(": ") {
                        Some((a, b)) => (a.to_string(), b.to_string()),
                        None => (l, String::new()),
                    };
                    (is_sel, name, Tail::Slider(value, at, n), false, false)
                }
                // A single shared colour still gets a swatch, without enabling slider input.
                &Row::Action(272) => {
                    let value = crate::workshop::colour_value();
                    let tail = if value.starts_with('#') { Tail::Slider(value, Some(0), 1) } else { Tail::Aside(value) };
                    (is_sel, tr(ROOT[272]).into(), tail, false, false)
                }
                &Row::TrackPage => {
                    let pages = crate::radio::SAVED_PAGES.max(1);
                    let at = m.track_page % pages;
                    (is_sel, tr("Page").to_string(), Tail::Slider(format!("{} / {pages}", at + 1), Some(at), pages), false, false)
                }
                &Row::Action(85) => {
                    let b = crate::wallet::BALANCES.lock().unwrap_or_else(|p| p.into_inner()).clone();
                    let shown = if b.is_empty() { tr("reading...").to_string() } else { b };
                    (is_sel, tr(ROOT[85]).to_string(), Tail::Aside(shown), false, false)
                }
                &Row::Action(117) => (is_sel, tr(ROOT[117]).to_string(), Tail::Aside(crate::radio::station_line()), false, false),
                &Row::Action(120) => {
                    let now = crate::radio::now_line();
                    if now == tr("off") || now == tr("between songs") || now == tr("Intermission") {
                        let off = now == tr("off");
                        (is_sel, tr(ROOT[120]).to_string(), Tail::Aside(now), false, off)
                    } else {
                        (is_sel, format!("{}: {now}", tr(ROOT[120])), Tail::None, false, false)
                    }
                }
                &Row::Action(137) => (is_sel, tr(ROOT[137]).to_string(), Tail::Aside(crate::law::heat_label()), false, false),
                &Row::Action(151) => (is_sel, tr(ROOT[151]).to_string(), Tail::Aside(crate::radio::duration_line()), false, false),
                &Row::Action(SAVE_GUARD_MORPHED) if crate::swap::hold_saves_while_morphed() && !crate::swap::save_detection_available() => {
                    (is_sel, tr("Save Guard While Morphed").into(), Tail::Aside(tr("Save status unavailable").into()), false, false)
                }
                &Row::Action(MISSION_SAFE_WEATHER) if crate::worldtime::weather_yielded() => {
                    (is_sel, tr("Mission-Safe Weather").to_string(), Tail::Aside(crate::worldtime::mission_safe_weather_line()), false, false)
                }
                &Row::Action(297) => (is_sel, tr(ROOT[297]).to_string(), Tail::Aside(crate::custom_radio::status_detail()), false, false),
                &Row::Action(213) => (is_sel, tr(ROOT[213]).to_string(), Tail::Aside(about_version().to_string()), false, false),
                &Row::Active(e) => {
                    let (name, tail) = crate::active_effects::view(e);
                    let tail = match tail {
                        crate::active_effects::DisplayTail::ToggleOn => Tail::Toggle(true),
                        crate::active_effects::DisplayTail::Aside(v) => Tail::Aside(v),
                    };
                    (is_sel, name, tail, false, false)
                }
                &Row::Action(214) => (is_sel, tr(ROOT[214]).to_string(), Tail::Aside("mikakod".to_string()), false, false),
                &Row::Action(215) => (is_sel, tr(ROOT[215]).to_string(), Tail::Aside("GPL-3.0-or-later".to_string()), false, false),
                &Row::Action(216) => (is_sel, tr(ROOT[216]).to_string(), Tail::Aside(about_default_keys()), false, false),
                &Row::Action(217) => (is_sel, tr(ROOT[217]).to_string(), Tail::Aside(tr(about_build()).to_string()), false, false),
                &Row::Action(218) => (is_sel, tr(ROOT[218]).to_string(), Tail::Aside("worldsmith by worldsmithh".to_string()), false, false),
                &Row::Action(219) => (is_sel, tr(ROOT[219]).to_string(), Tail::Aside("github.com/mikakod/MKTrainerVI".to_string()), false, false),
                _ => {
                    let (l, t) = row_view(row_label(&m, r));
                    (is_sel, l, t, glow(r), false)
                }
            };
            let page = if let Some(s) = &m.search {
                let mut lines = Vec::with_capacity(ROWS);
                lines.push((false, s.text.clone(), Tail::Field(true), false, false));
                let (title, empty_msg, default_hint, hint) = if let Some(kind) = s.cat {
                    let entries = &m.cats[kind as usize];
                    lines.extend(s.hits.iter().enumerate().skip(first).take(win).filter_map(|(i, &h)| {
                        let e = entries.get(h)?;
                        let suffix = if kind == Kind::Vehicle && vehicle_plus(e) { "  +" } else { "" };
                        let grp = e.path.first().map(String::as_str).unwrap_or("");
                        Some((i == s.sel, format!("{}{suffix}  \u{00b7} {grp}", e.name), Tail::None, false, false))
                    }));
                    let (t, em, dh) = match kind {
                        Kind::Vehicle => (
                            tr("Search Vehicles"),
                            tr("No vehicles match. Try plane, boat, bike, police"),
                            tr("Type a class (plane, boat, bike, police); Enter to spawn"),
                        ),
                        Kind::Song => (
                            tr("Search Songs"),
                            tr("No songs match"),
                            tr("Type a song or artist name; Enter plays it on the radio"),
                        ),
                        Kind::Weapon => (
                            tr("Search Weapons"),
                            tr("No weapons match"),
                            tr("Enter keeps other weapons. Right twice allows replacement if full."),
                        ),
                        Kind::Person => (
                            tr("Search NPCs"),
                            tr("No people match"),
                            tr("Type a name or group; Enter selects for spawning"),
                        ),
                        Kind::Prop => (
                            tr("Search Props"),
                            tr("No props match"),
                            tr("Type a prop name; Enter to spawn"),
                        ),
                        Kind::Building => (
                            tr("Search Buildings"),
                            tr("No buildings match"),
                            tr("Type a building name; Enter to spawn"),
                        ),
                        Kind::Place => (
                            tr("Search Locations"),
                            tr("No locations match"),
                            tr("Type a location, region, or district; Enter teleports you there"),
                        ),
                    };
                    (t.to_string(), em, dh, dh)
                } else {
                    lines.extend(s.hits.iter().enumerate().skip(first).take(win).filter_map(|(i, &h)| {
                        let f = m.index.get(h)?;
                        let (sel, l, t, g, d) = line(&f.row, i == s.sel);
                        Some((sel, format!("{l}  \u{00b7} {}", section_name(f.section)), t, g, d))
                    }));
                    let h = s.hits.get(s.sel).and_then(|&h| m.index.get(h)).map_or("", |f| help(&m, &f.row));
                    (tr("Search").to_string(), tr("Nothing matches. Try wanted, car, teleport"), tr("Type a few letters: wanted, god, car, teleport, cash"), h)
                };
                if s.hits.is_empty() && !s.text.trim().is_empty() {
                    lines.push((false, empty_msg.into(), Tail::None, false, false));
                }
                let hint = if m.pad_picker.is_some() && s.cat == Some(Kind::Weapon) {
                    if m.pad_weapon_results {
                        tr("Left: edit search · Right twice: replace if full")
                    } else {
                        tr("Left / Right: pick character · Up / Down: focus results")
                    }
                } else if m.pad_picker.is_some() {
                    tr("Left / Right: pick character · Up / Down: results")
                } else if s.text.is_empty() {
                    default_hint
                } else {
                    hint
                };
                (title, lines, s.sel, s.hits.len(), first, win, m.status.clone(), hint, FooterKeys::Search)
            } else {
                let sel = *m.sel.last().unwrap_or(&0);
                let lines: Vec<_> = m.rows.iter().enumerate().skip(first).take(win).map(|(i, r)| {
                    let mut l = line(r, i == sel);
                    if m.renaming.is_none() && pin_id(r).is_some_and(|id| pins.contains(&id)) {
                        l.1.insert_str(0, "\u{2605} ");
                    }
                    l
                }).collect();
                let title = match (m.at, m.section) {
                    _ if m.slots => if m.book == ACTIVE_EFFECTS { tr("Active Effects").to_string() } else { tr(ROOT[m.book]).to_string() },
                    _ if m.saved => tr(ROOT[89]).to_string(),
                    _ if m.tracks => {
                        let pages = crate::radio::SAVED_PAGES.max(1);
                        format!("{}  {} / {pages}", tr(ROOT[127]), m.track_page % pages + 1)
                    }
                    _ if matches!(m.pick, Some(3..=5)) => m.training.title(m.pick.unwrap() - 3),
                    _ if m.pick.is_some() => match m.pick.unwrap_or(0) % 3 { 0 => tr(ROOT[50]).to_string(), w => format!("{}: {}", tr("Criminal status"), ["Jason", "Lucia"][w - 1]) },
                    _ if m.cars.is_some() => {
                        let what = m.cars.as_ref().unwrap().0;
                        format!("{}  /  {}", tr(SECTIONS[14].0), tr(ROOT[what]))
                    }
                    _ if m.var.is_some() => {
                        let (i, _) = m.var.as_ref().unwrap();
                        let name = m.cats[Kind::Vehicle as usize].get(*i).map_or("", |e| e.name.as_str());
                        match m.var_group {
                            Some(g) => format!("{name}  /  {}", tr(g)),
                            None => format!("{}  /  {name}", tr(ROOT[2])),
                        }
                    }
                    (Some(k), _) if m.in_recent => {
                        let root_idx = k.action();
                        format!("{}  /  {}", tr(ROOT[root_idx]), tr("Recent"))
                    }
                    (Some(k), _) => {
                        let root_idx = k.action();
                        let heading = if m.section == Some(44) && root_idx < 2 { 236 + root_idx } else { root_idx };
                        // Keep the category visible beside the count at 1080p.
                        let label = if k == Kind::Vehicle && !m.path.is_empty() { SECTIONS[1].0 } else { ROOT[heading] };
                        let mut title = tr(label).to_string();
                        for segment in &m.path {
                            title.push_str("  /  ");
                            title.push_str(segment);
                        }
                        title
                    }
                    (None, Some(k @ (45 | 46))) => tr(SECTIONS[k].0).to_string(),
                    (None, Some(k)) => chain(k).iter().map(|&j| tr(SECTIONS[j].0)).collect::<Vec<_>>().join("  /  "),
                    _ => tr("Main menu").to_string(),
                };
                let hint = if m.pad_picker.is_some() {
                    tr("Left / Right: pick character · Up / Down: jump")
                } else {
                    m.rows.get(sel).map_or("", |r| help(&m, r))
                };
                let keys = keyboard_footer(&m, m.rows.get(sel), &here_now);
                (title, lines, sel, m.rows.len(), first, win, m.status.clone(), hint, keys)
            };
            let (_, ref lines, _, _, first, win, ..) = page;
            let preview = preview_card::selected(&m, pointer, client_h, first, win, lines.len());
            let strip = m.pad_picker.map(|cursor| PadStrip {
                cursor,
                digits_only: m.renaming.as_ref().is_some_and(|(slot, _)| *slot == usize::MAX),
            });
            (page, preview, group_dividers(&m, first, win), prompts, strip)
        };
    let (title, lines, sel, total, first, win, status, hint, foot_keys) = page;
    let toast = {
        let mut t = TOAST.lock().unwrap_or_else(|p| p.into_inner());
        if t.as_ref().is_none_or(|(s, _)| *s != status) {
            *t = Some((status.clone(), std::time::Instant::now()));
        }
        t.as_ref()
            .filter(|(s, at)| !s.is_empty() && at.elapsed().as_secs() < if *s == "working..." { 12 } else { 4 })
            .map(|(s, _)| s.clone())
    };
    let show_descriptions = row_descriptions_on();
    let hint = if show_descriptions || strip.is_some() { hint } else { "" };
    MenuFrame {
        client_h,
        scale_pct: menu_scale_pct(),
        opacity_pct: menu_opacity_pct(),
        theme_idx: THEME.load(Ordering::Relaxed) % THEMES.len(),
        lang_code: crate::lang::code(),
        close_key: KEY_OPEN.load(Ordering::Relaxed),
        pointer,
        preview,
        title,
        lines,
        dividers,
        sel,
        total,
        first,
        win,
        show_descriptions,
        hint,
        foot_keys,
        prompts,
        strip,
        toast,
    }
}

unsafe fn paint_menu_into(screen: HDC, frame: &MenuFrame, client_w: i32, corner: usize) -> Option<(HDC, *const u32, i32, i32, MarqueeTrack)> {
    unsafe {
        let MenuFrame { client_h, scale_pct, opacity_pct, theme_idx, close_key, pointer, title, lines, dividers, sel, total, first, win, show_descriptions, hint, foot_keys, prompts, strip, toast, preview, lang_code } = frame;
        let (client_h, scale_pct, opacity_pct, sel, total, first, win, show_descriptions, foot_keys) = (*client_h, *scale_pct, *opacity_pct, *sel, *total, *first, *win, *show_descriptions, *foot_keys);
        let s = menu_scale_at(client_h, scale_pct);
        let alpha = menu_alphas(opacity_pct);
        let sh = s(12);
        let cw = s(420);
        let (head, gap, pad_y, foot, toast_h) = (s(46), s(8), s(8), s(30), s(42));
        let rh = row_height(win, s(38));
        let rtl = crate::lang::rtl();
        let face = crate::lang::font("Segoe UI");
        let fonts = menu_fonts_for(screen, client_h, scale_pct, cw, &s, face, rtl);
        let hint_h = if show_descriptions || strip.is_some() { fonts.hint_h } else { 0 };
        let list_h = rh * (lines.len().max(1) as i32);
        let strip_h = if strip.is_some() { s(38) } else { 0 };
        let card_y = sh + head + gap;
        let card_h = pad_y + list_h + pad_y + strip_h + hint_h + foot;
        let panel_h = card_y + card_h;
        let menu_w = cw + sh * 2;
        let hh = panel_h + if toast.is_some() { gap + toast_h } else { 0 } + sh;
        let card = preview_card::layout(frame, client_w, menu_w, hh, corner);
        let w = menu_w + card.map_or(0, |c| c.width);

        let len = (w * hh) as usize;
        let origin = if corner & 1 == 0 { 0 } else { w - menu_w };
        let cursor_key = (card.is_some() && pointer.is_some()).then(|| hash_val(&(
            (client_h, scale_pct, opacity_pct, theme_idx, lang_code, close_key, title, lines, sel, total, show_descriptions),
            (first, win, dividers, hint, foot_keys, prompts, strip, toast, preview, w, hh, corner),
        )));
        let mut patch = CURSOR_PATCH.take();
        if let (Some(key), Some((x,y)), Some(saved)) = (cursor_key, *pointer, patch.as_mut())
            && saved.key == key
            && let Some((dc, bits)) = DIB.with(|d| d.borrow().as_ref().filter(|d| d.w == w && d.h == hh).map(|d| (d.dc, d.bits.cast::<u32>())))
        {
            let px = std::slice::from_raw_parts_mut(bits, len);
            for (at, color) in saved.saved.drain(..).rev() { px[at] = color; }
            paint_cursor(px, w, menu_w, origin, x, y, &THEMES[*theme_idx], Some(saved));
            CURSOR_PATCH.set(patch);
            return Some((dc, bits, w, hh, MarqueeTrack::None));
        }
        let (dc, bits) = dib_for(screen, w, hh)?;
        let rect = |l: i32, t: i32, r: i32, b: i32| RECT { left: l, top: t, right: r, bottom: b };
        let has_scroll = total > win;
        let right = sh + cw - s(20) - if has_scroll { s(6) } else { 0 };
        let pal = &THEMES[*theme_idx];
        let r_head = rect(sh, sh, sh + cw, sh + head);
        const SHOW_LOGO: bool = true;
        let has_logo = SHOW_LOGO && LOGO_W > 0 && LOGO_H > 0 && LOGO_BGRA.len() >= LOGO_W * LOGO_H * 4;
        let logo_w = if has_logo { ((head as usize * LOGO_W + LOGO_H / 2) / LOGO_H) as i32 } else { 0 };
        let strip_y = card_y + pad_y + list_h + pad_y;
        let div_y = strip_y + strip_h;
        let back_r = rect(sh + s(10), div_y + hint_h + s(4), sh + s(62), card_y + card_h - s(4));
        let search_badge = |right: i32, y: i32| rect(right - s(37), y, right - s(17), y + rh);

        A_MAP.with(|am| {
            let mut a_map = am.borrow_mut();
            a_map.resize(len, 0);
            a_map.fill(0);
            let mut spots = Vec::with_capacity(lines.len() + 1);
            {
                let px = std::slice::from_raw_parts_mut(bits, len);
                px.fill(0);
                paint_card(px, &mut a_map, w, hh, r_head, s(13) as f32, pal.header_bg, alpha.header, pal.border, 0.85 * alpha.border_scale, sh as f32 * 0.85);
                if has_logo {
                    paint_logo_left(px, &mut a_map, w, hh, r_head, logo_w, s(13) as f32, pal);
                    paint_rrect(px, &mut a_map, w, hh, rect(sh + logo_w + s(4), sh + s(13), sh + logo_w + s(5), sh + head - s(13)), 0.0, pal.border, 0.65);
                } else {
                    paint_circle(px, &mut a_map, w, hh, (sh + s(18)) as f32, (sh + head / 2) as f32, s(4) as f32, pal.accent, 1.0);
                    paint_rrect(px, &mut a_map, w, hh, rect(sh + s(74), sh + s(14), sh + s(75), sh + head - s(14)), 0.0, pal.border, 0.85);
                }

                let r_card = rect(sh, card_y, sh + cw, card_y + card_h);
                paint_card(px, &mut a_map, w, hh, r_card, s(14) as f32, pal.card_bg, alpha.card, pal.border, 0.80 * alpha.border_scale, sh as f32 * 0.9);

                for (i, (is_sel, _, tail, glow, _)) in lines.iter().enumerate() {
                    let y = card_y + pad_y + rh * i as i32;
                    if *dividers & (1 << i) != 0 {
                        paint_rrect(px, &mut a_map, w, hh, rect(sh + s(20), y, right, y + s(1)), 0.0, pal.border, 0.55);
                    }
                    let search = foot_keys == FooterKeys::Search;
                    let at = row_index(i, first, search);
                    let slider_track = match tail {
                        Tail::Slider(_, _, n) if *n > 1 => {
                            let track_w = s(SLIDER_BAR);
                            let bx = right - s(SLIDER_VALUE) - s(10) - track_w;
                            Some((bx, bx + track_w))
                        }
                        _ => None,
                    };
                    if !search || i == 0 || at < total {
                        spots.push(Spot { l: sh, t: y, r: sh + cw, b: y + rh, at, search, back: false, slider_track });
                    }
                    if let Tail::Field(typing) = tail {
                        let active = *typing || *is_sel;
                        let bx0 = sh + s(12);
                        let bx1 = sh + cw - s(12) - if has_scroll { s(6) } else { 0 };
                        let r_fld = rect(bx0, y + s(4), bx1, y + rh - s(4));
                        paint_rrect(px, &mut a_map, w, hh, r_fld, s(10) as f32, pal.surface, alpha.field);
                        let bcol = if active { pal.accent } else { pal.border };
                        for yy in r_fld.top.max(0)..r_fld.bottom.min(hh) {
                            for xx in r_fld.left.max(0)..r_fld.right.min(w) {
                                let d = sd_rbox(xx as f32 + 0.5, yy as f32 + 0.5, r_fld.left as f32, r_fld.top as f32, r_fld.right as f32, r_fld.bottom as f32, s(10) as f32);
                                let cov = ((0.5 - d).min(d + if active { 1.4 } else { 1.1 })).clamp(0.0, 1.0);
                                if cov > 0.0 {
                                    blend_px(px, &mut a_map, (yy * w + xx) as usize, bcol, cov);
                                }
                            }
                        }
                        if !*typing && let Some(p) = prompts {
                            if p.labels[3] == "Search" {
                                let shape = p.letters()[3].is_empty().then_some(3);
                                pad_footer::badge(px, &mut a_map, w, search_badge(bx1, y), shape, pal);
                            }
                        } else if !*typing {
                            paint_rrect(px, &mut a_map, w, hh, rect(bx1 - s(44), y + s(9), bx1 - s(10), y + rh - s(9)), s(6) as f32, pal.card_bg, 0.85);
                        }
                    } else if frame.preview.as_ref().is_some_and(|p| p.hover == Some(i)) && !*is_sel {
                        let rx1 = sh + cw - s(8) - if has_scroll { s(6) } else { 0 };
                        paint_rrect(px, &mut a_map, w, hh, rect(sh + s(8), y + s(2), rx1, y + rh - s(2)), s(8) as f32, pal.accent, 0.12);
                    } else if *is_sel {
                        let rx1 = sh + cw - s(8) - if has_scroll { s(6) } else { 0 };
                        paint_rrect(px, &mut a_map, w, hh, rect(sh + s(8), y + s(2), rx1, y + rh - s(2)), s(8) as f32, pal.accent_dim, alpha.sel);
                        paint_rrect(px, &mut a_map, w, hh, rect(sh + s(11), y + s(9), sh + s(14), y + rh - s(9)), s(2) as f32, pal.accent, 1.0);
                    } else if *glow {
                        let rx1 = sh + cw - s(8) - if has_scroll { s(6) } else { 0 };
                        paint_rrect(px, &mut a_map, w, hh, rect(sh + s(8), y + s(2), rx1, y + rh - s(2)), s(8) as f32, pal.warn_dim, 0.90);
                        paint_rrect(px, &mut a_map, w, hh, rect(sh + s(11), y + s(9), sh + s(14), y + rh - s(9)), s(2) as f32, pal.warn, 1.0);
                    }

                    match tail {
                        Tail::Toggle(on) => {
                            let (pw_, ph) = (s(38), s(20));
                            let (tl, tt) = (right - pw_, y + (rh - ph) / 2);
                            let tr_ = rect(tl, tt, tl + pw_, tt + ph);
                            if *on {
                                paint_rrect(px, &mut a_map, w, hh, tr_, ph as f32 * 0.5, pal.accent, 1.0);
                                paint_circle(px, &mut a_map, w, hh, (tl + pw_ - ph / 2) as f32, (y + rh / 2) as f32, s(7) as f32, pal.card_bg, 1.0);
                            } else {
                                paint_rrect(px, &mut a_map, w, hh, tr_, ph as f32 * 0.5, pal.surface, 1.0);
                                paint_circle(px, &mut a_map, w, hh, (tl + ph / 2) as f32, (y + rh / 2) as f32, s(6) as f32, pal.text_mid, 0.85);
                            }
                        }
                        Tail::Slider(value, ..) if value.starts_with('#') && value.len() == 7 => {
                            if let Ok(rgb) = u32::from_str_radix(&value[1..], 16) {
                                let x = right - s(SLIDER_VALUE) - s(10);
                                let cy = y + rh / 2;
                                paint_rrect(px, &mut a_map, w, hh, rect(x - s(SLIDER_BAR), cy - s(8), x, cy + s(8)), s(5) as f32, pal.text_mid, 1.0);
                                paint_rrect(px, &mut a_map, w, hh, rect(x - s(SLIDER_BAR) + 1, cy - s(8) + 1, x - 1, cy + s(8) - 1), s(4) as f32, rgb, 1.0);
                            }
                        }
                        Tail::Slider(_, at, n) => {
                            let track_w = s(SLIDER_BAR);
                            let track_h = s(5);
                            let bx = right - s(SLIDER_VALUE) - s(10) - track_w;
                            let by = y + (rh - track_h) / 2;
                            paint_rrect(px, &mut a_map, w, hh, rect(bx, by, bx + track_w, by + track_h), track_h as f32 * 0.5, pal.surface, 1.0);
                            let denom = (*n).saturating_sub(1).max(1) as f32;
                            let frac = at.map_or(0.0, |idx| if *n <= 1 { 1.0 } else { (idx as f32 / denom).clamp(0.0, 1.0) });
                            let kx = bx as f32 + track_w as f32 * frac;
                            let fill_end = (kx.round() as i32).max(bx + track_h);
                            if at.is_some() {
                                paint_rrect(px, &mut a_map, w, hh, rect(bx, by, fill_end, by + track_h), track_h as f32 * 0.5, pal.accent, 0.95);
                                paint_circle(px, &mut a_map, w, hh, kx, (y + rh / 2) as f32, s(5) as f32, if *is_sel { pal.text_hi } else { pal.accent }, 1.0);
                            }
                        }
                        _ => {}
                    }
                }

                if has_scroll {
                    let sx = sh + cw - s(8);
                    let sy0 = card_y + pad_y + s(4);
                    let sy_len = list_h - s(8);
                    paint_rrect(px, &mut a_map, w, hh, rect(sx, sy0, sx + s(3), sy0 + sy_len), 1.5, pal.surface, 0.90);
                    let th = (sy_len as usize * win / total).max(s(18) as usize).min(sy_len.max(0) as usize) as i32;
                    let ty = sy0 + (sy_len.saturating_sub(th) as usize * first / (total - win).max(1)) as i32;
                    paint_rrect(px, &mut a_map, w, hh, rect(sx, ty, sx + s(3), ty + th), 1.5, pal.accent, 0.80);
                }

                if let Some(st) = strip {
                    let bx0 = sh + s(12);
                    let bx1 = sh + cw - s(12);
                    let r_strip = rect(bx0, strip_y + s(3), bx1, strip_y + strip_h - s(5));
                    paint_rrect(px, &mut a_map, w, hh, r_strip, s(8) as f32, pal.surface, alpha.field);
                    if st.digits_only {
                        let count = PAD_DIGITS.len() as i32;
                        let inner_l = bx0 + s(6);
                        let inner_w = (bx1 - bx0 - s(12)).max(count);
                        let cur = (st.cursor % PAD_DIGITS.len()) as i32;
                        let sl = inner_l + inner_w * cur / count;
                        let sr = inner_l + inner_w * (cur + 1) / count;
                        paint_rrect(px, &mut a_map, w, hh, rect(sl + s(2), r_strip.top + s(3), sr - s(2), r_strip.bottom - s(3)), s(6) as f32, pal.accent, 1.0);
                    } else {
                        let arrow_w = s(14);
                        let inner_l = bx0 + arrow_w;
                        let inner_w = (bx1 - bx0 - arrow_w * 2).max(11);
                        let sl = inner_l + inner_w * 5 / 11;
                        let sr = inner_l + inner_w * 6 / 11;
                        paint_rrect(px, &mut a_map, w, hh, rect(sl + s(1), r_strip.top + s(3), sr - s(1), r_strip.bottom - s(3)), s(6) as f32, pal.accent, 1.0);
                    }
                }

                paint_rrect(px, &mut a_map, w, hh, rect(sh + s(16), div_y, sh + cw - s(16), div_y + 1), 0.0, pal.border, 0.65);
                if hint_h > 0 && !hint.is_empty() {
                    let desc_r = rect(sh + s(12), div_y + s(4), sh + cw - s(12), div_y + hint_h - s(2));
                    paint_rrect(px, &mut a_map, w, hh, desc_r, s(7) as f32, pal.surface, 0.55 * alpha.card);
                    let bar_w = s(2).max(2);
                    let bar_r = if rtl {
                        rect(desc_r.right - s(5) - bar_w, desc_r.top + s(6), desc_r.right - s(5), desc_r.bottom - s(6))
                    } else {
                        rect(desc_r.left + s(5), desc_r.top + s(6), desc_r.left + s(5) + bar_w, desc_r.bottom - s(6))
                    };
                    paint_rrect(px, &mut a_map, w, hh, bar_r, 1.5, pal.accent, 0.72);
                }
                if prompts.is_none() {
                    paint_rrect(px, &mut a_map, w, hh, back_r, s(6) as f32, pal.surface, alpha.field);
                }

                if toast.is_some() {
                    let ty = panel_h + gap;
                    paint_card(px, &mut a_map, w, hh, rect(sh, ty, sh + cw, ty + toast_h), s(12) as f32, pal.header_bg, alpha.toast, pal.border, 0.85 * alpha.border_scale, sh as f32 * 0.75);
                    paint_rrect(px, &mut a_map, w, hh, rect(sh + s(10), ty + s(10), sh + s(13), ty + toast_h - s(10)), 1.5, pal.accent, 1.0);
                }
            }
            if prompts.is_none() {
                spots.push(Spot { l: back_r.left, t: back_r.top, r: back_r.right, b: back_r.bottom, at: 0, search: false, back: true, slider_track: None });
            }
            *SPOTS.lock().unwrap_or_else(|p| p.into_inner()) = spots;
            *CARD_RECT.lock().unwrap_or_else(|p| p.into_inner()) = Some((sh, sh, sh + cw, card_y + card_h));

            let bgr = |c: u32| ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff);
            let (f_brand, f_bar, f_row, f_small, f_foot, f_ver, f_arrow) =
                (fonts.f_brand, fonts.f_bar, fonts.f_row, fonts.f_small, fonts.f_foot, fonts.f_ver, fonts.f_arrow);
            SetBkMode(dc, TRANSPARENT as i32);
            let old_font = SelectObject(dc, f_brand);
            let rtl_flag = if rtl { DT_RTLREADING } else { 0 };
            let paint_text_raw = |s_: &str, mut r: RECT, col: u32, f: HFONT, fmt: u32| {
                let t = wide(s_);
                SelectObject(dc, f);
                SetTextColor(dc, bgr(col));
                DrawTextW(dc, t.as_ptr(), (t.len() - 1) as i32, &mut r, fmt);
            };
            let paint_text = |s_: &str, r: RECT, col: u32, f: HFONT, fmt: u32| {
                paint_text_raw(s_, r, col, f, fmt | rtl_flag);
            };
            let text = |s_: &str, r: RECT, col: u32, f: HFONT, fmt: u32| {
                paint_text(s_, r, col, f, fmt | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
            };
            let text_ltr = |s_: &str, r: RECT, col: u32, f: HFONT, fmt: u32| {
                paint_text_raw(s_, r, col, f, fmt | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
            };
            let pad = s(22);
            let title_x = if has_logo { sh + logo_w + s(14) } else { sh + s(84) };
            if !has_logo {
                text_ltr("MKVI", rect(sh + s(27), sh, sh + s(70), sh + head), pal.accent, f_brand, DT_LEFT);
            }
            let fits = |label: &str, area: RECT, font: HFONT| {
                let t = wide(label);
                let mut size = SIZE { cx: 0, cy: 0 };
                SelectObject(dc, font);
                GetTextExtentPoint32W(dc, t.as_ptr(), (t.len() - 1) as i32, &mut size);
                size.cx <= area.right - area.left
            };
            // Drop leading breadcrumbs first. Long localized page names can
            // still fit in the same bold font used for the row count.
            let title_rect = rect(title_x, sh, sh + cw - s(66), sh + head);
            let mut heading = title.as_str();
            let mut heading_font = f_bar;
            while !fits(heading, title_rect, f_bar) {
                let Some((_, rest)) = heading.split_once("  /  ") else {
                    if fits(heading, title_rect, f_small) { heading_font = f_small; }
                    break;
                };
                heading = rest;
            }
            text(heading, title_rect, pal.text_hi, heading_font, DT_LEFT);
            text_ltr(&format!("{} / {}", (sel + 1).min(total), total), rect(title_x, sh, sh + cw - s(18), sh + head), pal.text_mid, f_small, DT_RIGHT);

            let mut marquee = MarqueeTrack::None;
            for (i, (is_sel, l, tail, glow, dimmed)) in lines.iter().enumerate() {
                let y = card_y + pad_y + rh * i as i32;
                let (fg, dim) = if *dimmed {
                    if *is_sel { (pal.text_mid, pal.text_mid) } else { (pal.text_dim, pal.text_dim) }
                } else if *is_sel {
                    (pal.text_hi, pal.text_hi)
                } else if *glow {
                    (pal.warn, pal.warn)
                } else {
                    (pal.text_row, pal.text_mid)
                };
                let mut label_end = right;
                match tail {
                    Tail::Toggle(_) => {
                        label_end = right - s(50);
                    }
                    Tail::More(n) => {
                        text("\u{203a}", rect(right - s(14), y - s(2), right, y + rh - s(2)), if *is_sel { pal.accent } else { pal.text_dim }, f_arrow, DT_RIGHT);
                        if let Some(n) = n {
                            text(&n.to_string(), rect(right - s(86), y, right - s(20), y + rh), dim, f_small, DT_RIGHT);
                        }
                        label_end = right - if n.is_some() { s(92) } else { s(22) };
                    }
                    Tail::Field(typing) => {
                        let active = *typing || *is_sel;
                        let bx0 = sh + s(12);
                        let bx1 = sh + cw - s(12) - if has_scroll { s(6) } else { 0 };
                        let (cx, cy, rr) = (bx0 + s(18), y + rh / 2 - s(1), s(5));
                        let ring = CreatePen(PS_SOLID, s(2), bgr(if active { pal.accent } else { pal.text_dim }));
                        let (op, ob) = (SelectObject(dc, ring), SelectObject(dc, GetStockObject(NULL_BRUSH)));
                        Ellipse(dc, cx - rr, cy - rr, cx + rr, cy + rr);
                        MoveToEx(dc, cx + rr * 7 / 10, cy + rr * 7 / 10, std::ptr::null_mut());
                        LineTo(dc, cx + rr * 7 / 10 + s(4), cy + rr * 7 / 10 + s(4));
                        SelectObject(dc, op);
                        SelectObject(dc, ob);
                        DeleteObject(ring);
                        let tx = bx0 + s(34);
                        if *typing {
                            text(&format!("{l}|"), rect(tx, y, bx1 - s(12), y + rh), pal.text_hi, f_row, DT_LEFT);
                        } else {
                            text(l, rect(tx, y, bx1 - s(52), y + rh), pal.text_dim, f_foot, DT_LEFT);
                            if let Some(p) = prompts {
                                if p.labels[3] == "Search" && !p.letters()[3].is_empty() {
                                    text_ltr(p.letters()[3], search_badge(bx1, y), pal.accent, f_small, DT_CENTER);
                                }
                            } else {
                                text("Tab", rect(bx1 - s(44), y, bx1 - s(10), y + rh), if active { pal.accent } else { pal.text_mid }, f_small, DT_CENTER);
                            }
                        }
                        continue;
                    }
                    Tail::Slider(v, _, n) => {
                        let vr = rect(right - s(SLIDER_VALUE), y, right, y + rh);
                        if *is_sel && *n > 1 {
                            text(&format!("\u{2039} {v} \u{203a}"), vr, pal.text_hi, f_small, DT_RIGHT);
                        } else {
                            text(v, vr, pal.accent, f_small, DT_RIGHT);
                        }
                        label_end = right - s(SLIDER_VALUE) - s(20) - s(SLIDER_BAR);
                    }
                    Tail::Aside(v) => {
                        let wt = wide(v);
                        let mut sz = SIZE { cx: 0, cy: 0 };
                        SelectObject(dc, f_small);
                        GetTextExtentPoint32W(dc, wt.as_ptr(), (wt.len() - 1) as i32, &mut sz);
                        let room = (right - (sh + pad)).max(1);
                        let max_vw = (room * 68 / 100).max(s(90)).min(room);
                        let vw = (sz.cx + s(4)).min(max_vw);
                        let col = if *dimmed {
                            if *is_sel { pal.text_mid } else { pal.text_dim }
                        } else if *is_sel {
                            pal.text_hi
                        } else {
                            pal.accent
                        };
                        paint_text(v, rect(right - vw, y, right, y + rh), col, f_small, DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
                        label_end = right - vw - s(12);
                    }
                    Tail::None => {}
                }
                let label_left = sh + pad;
                let avail = (label_end - label_left).max(1);
                let wt = wide(l);
                let mut sz = SIZE { cx: 0, cy: 0 };
                SelectObject(dc, f_row);
                GetTextExtentPoint32W(dc, wt.as_ptr(), (wt.len() - 1) as i32, &mut sz);
                // Long Now Playing titles (and any selected overflow) scroll instead of ellipsis.
                let want_marquee = sz.cx > avail && (*is_sel || l.starts_with(tr("Now Playing")));
                if want_marquee {
                    let overflow = sz.cx - avail;
                    let key = {
                        let mut h = 0xcbf2_9ce4_8422_2325u64;
                        for b in l.as_bytes() {
                            h ^= u64::from(*b);
                            h = h.wrapping_mul(0x100_0000_01b3);
                        }
                        h ^ ((*is_sel as u64) << 1)
                    };
                    let offset = marquee_offset(key, overflow);
                    marquee = match marquee {
                        MarqueeTrack::None => MarqueeTrack::Single { key, overflow, offset },
                        _ => MarqueeTrack::Multiple,
                    };
                    let saved = SaveDC(dc);
                    IntersectClipRect(dc, label_left, y, label_end, y + rh);
                    paint_text(
                        l,
                        rect(label_left - offset, y, label_left - offset + sz.cx + s(8), y + rh),
                        fg,
                        f_row,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                    );
                    RestoreDC(dc, saved);
                } else {
                    text(l, rect(label_left, y, label_end, y + rh), fg, f_row, DT_LEFT);
                }
            }
            if let Some(st) = strip {
                let bx0 = sh + s(12);
                let bx1 = sh + cw - s(12);
                let st_top = strip_y + s(3);
                let st_bot = strip_y + strip_h - s(5);
                if st.digits_only {
                    let count = PAD_DIGITS.len();
                    let inner_l = bx0 + s(6);
                    let inner_w = (bx1 - bx0 - s(12)).max(count as i32);
                    let cur = st.cursor % count;
                    for (j, &ch) in PAD_DIGITS.iter().enumerate() {
                        let sl = inner_l + inner_w * j as i32 / count as i32;
                        let sr = inner_l + inner_w * (j + 1) as i32 / count as i32;
                        let mut buf = [0u8; 4];
                        let s_ch = ch.encode_utf8(&mut buf);
                        let (col, font) = if j == cur { (pal.card_bg, f_bar) } else { (pal.text_row, f_row) };
                        text_ltr(s_ch, rect(sl, st_top, sr, st_bot), col, font, DT_CENTER);
                    }
                } else {
                    let arrow_w = s(14);
                    let inner_l = bx0 + arrow_w;
                    let inner_w = (bx1 - bx0 - arrow_w * 2).max(11);
                    text_ltr("\u{2039}", rect(bx0, st_top, inner_l, st_bot), pal.text_mid, f_small, DT_CENTER);
                    text_ltr("\u{203a}", rect(bx1 - arrow_w, st_top, bx1, st_bot), pal.text_mid, f_small, DT_CENTER);
                    let len = PAD_CHARS.len();
                    let cur = st.cursor % len;
                    for j in 0..11usize {
                        let idx = (cur + len - 5 + j) % len;
                        let ch = PAD_CHARS[idx];
                        let sl = inner_l + inner_w * j as i32 / 11;
                        let sr = inner_l + inner_w * (j + 1) as i32 / 11;
                        let mut buf = [0u8; 4];
                        let label = if ch == ' ' { "SP" } else { ch.encode_utf8(&mut buf) };
                        let (col, font) = if j == 5 {
                            (pal.card_bg, if ch == ' ' { f_small } else { f_bar })
                        } else if j.abs_diff(5) <= 2 {
                            (pal.text_row, if ch == ' ' { f_small } else { f_row })
                        } else {
                            (pal.text_mid, f_small)
                        };
                        text_ltr(label, rect(sl, st_top, sr, st_bot), col, font, DT_CENTER);
                    }
                }
            }
            if hint_h > 0 && !hint.is_empty() {
                let text_l = if rtl { sh + pad } else { sh + s(24) };
                let text_r = if rtl { sh + cw - s(24) } else { sh + cw - pad };
                let box_t = div_y + s(5);
                let box_b = div_y + hint_h - s(3);
                let box_h = (box_b - box_t).max(1);
                let hint_align = if rtl { DT_RIGHT } else { DT_LEFT };
                let calc_flags = hint_align | rtl_flag | DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL;
                let wide_hint = wide(hint);
                SelectObject(dc, f_foot);
                let mut bounds = rect(text_l, box_t, text_r, box_b);
                DrawTextW(dc, wide_hint.as_ptr(), (wide_hint.len() - 1) as i32, &mut bounds, calc_flags | DT_CALCRECT);
                let measured_h = (bounds.bottom - bounds.top).min(box_h);
                let top = box_t + ((box_h - measured_h) / 2).max(0);
                let saved = SaveDC(dc);
                IntersectClipRect(dc, text_l, box_t, text_r, box_b);
                paint_text(
                    hint,
                    rect(text_l, top, text_r, box_b),
                    pal.text_mid,
                    f_foot,
                    hint_align | DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS | DT_EDITCONTROL,
                );
                RestoreDC(dc, saved);
            }
            let ver = concat!("v", env!("CARGO_PKG_VERSION"));
            let ver_w = {
                let wt = wide(ver);
                let mut sz = SIZE { cx: 0, cy: 0 };
                SelectObject(dc, f_ver);
                GetTextExtentPoint32W(dc, wt.as_ptr(), (wt.len() - 1) as i32, &mut sz);
                sz.cx + s(14)
            };
            if let Some(prompts) = prompts {
                let area = rect(sh + s(12), div_y + hint_h, sh + cw - ver_w, panel_h - s(2));
                SelectObject(dc, f_foot);
                let items = prompts.layout(area, s(20), |label| {
                    let t = wide(label);
                    let mut sz = SIZE { cx: 0, cy: 0 };
                    GetTextExtentPoint32W(dc, t.as_ptr(), (t.len() - 1) as i32, &mut sz);
                    sz.cx + s(2)
                });
                let letters = prompts.letters();
                GdiFlush();
                let px = std::slice::from_raw_parts_mut(bits, len);
                for &(i, icon, _) in &items {
                    pad_footer::badge(px, &mut a_map, w, icon, letters[i].is_empty().then_some(i), pal);
                }
                for (i, icon, label) in items {
                    if !letters[i].is_empty() {
                        text_ltr(letters[i], icon, pal.accent, f_small, DT_CENTER);
                    }
                    text(tr(prompts.labels[i]), label, pal.text_mid, f_foot, DT_CENTER);
                }
            } else {
                let area = rect(back_r.right + s(4), div_y + hint_h, sh + cw - ver_w, card_y + card_h - s(2));
                let keys = foot_keys.text(&key_name(*close_key), |label| fits(label, area, f_foot));
                text(&tr("Back"), back_r, pal.text_mid, f_foot, DT_CENTER);
                text(&keys, area, pal.text_dim, f_foot, DT_CENTER);
            }
            text_ltr(ver, rect(sh + cw - ver_w, card_y + card_h - s(16), sh + cw - s(8), card_y + card_h - s(1)), pal.text_dim, f_ver, DT_RIGHT);
            if let Some(t) = toast {
                let ty = panel_h + gap;
                let area = rect(sh + s(22), ty, sh + cw - s(14), ty + toast_h);
                let align = if rtl { DT_RIGHT } else { DT_LEFT };
                if fits(t, area, f_row) {
                    text(t, area, pal.text_hi, f_row, align);
                } else {
                    // Keep long warnings and confirmation targets legible in the same toast.
                    let label = wide(t);
                    SelectObject(dc, f_foot);
                    let flags = align | rtl_flag | DT_WORDBREAK | DT_NOPREFIX;
                    let mut bounds = area;
                    DrawTextW(dc, label.as_ptr(), (label.len() - 1) as i32, &mut bounds, flags | DT_CALCRECT);
                    let top = ty + (toast_h - (bounds.bottom - bounds.top)).max(0) / 2;
                    paint_text(t, RECT { top, ..area }, pal.text_hi, f_foot, flags | DT_END_ELLIPSIS);
                }
            }
            GdiFlush();
            SelectObject(dc, old_font);

            {
                let px = std::slice::from_raw_parts_mut(bits, len);
                // The preview is cached with premultiplied alpha already.
                for (row, alpha) in px.chunks_exact_mut(w as usize).zip(a_map.chunks_exact(w as usize)) {
                    for (p, &a) in row[..menu_w as usize].iter_mut().zip(alpha) {
                        let m = |sh: u32| (((*p >> sh) & 0xff) * a as u32 / 255) << sh;
                        *p = ((a as u32) << 24) | m(16) | m(8) | m(0);
                    }
                }
                if let Some(card) = card {
                    preview_card::attach(screen, frame, card, px, w, fonts);
                }
                if let Some((cx, cy)) = *pointer {
                    let mut saved = cursor_key.filter(|_| marquee == MarqueeTrack::None).map(|key| {
                        let mut saved = patch.unwrap_or_else(|| CursorPatch { key, saved: Vec::with_capacity(80) });
                        saved.key = key;
                        saved.saved.clear();
                        saved
                    });
                    paint_cursor(px, w, menu_w, origin, cx, cy, pal, saved.as_mut());
                    CURSOR_PATCH.set(saved);
                }
            }

            Some((dc, bits as *const u32, w, hh, marquee))
        })
    }
}

fn render(client_h: i32) -> Option<(i32, i32, Vec<u32>)> {
    let frame = prepare_menu_frame(client_h);
    render_frame(&frame)
}

fn render_frame(frame: &MenuFrame) -> Option<(i32, i32, Vec<u32>)> {
    let client_h = frame.client_h;
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let res = paint_menu_into(screen, frame, client_h * 16 / 9, CORNER.load(Ordering::Relaxed)).map(|(_, bits, w, hh, _)| {
            let out = std::slice::from_raw_parts(bits, (w * hh) as usize).to_vec();
            (w, hh, out)
        });
        ReleaseDC(std::ptr::null_mut(), screen);
        res
    }
}

const SLIDER_VALUE: i32 = 132;
const SLIDER_BAR: i32 = 64;

fn render_prompt(client_h: i32, text: &str, keys: bool) -> Option<(i32, i32, Vec<u32>)> {
    unsafe {
        let s = menu_scale(client_h);
        let sh = s(10);
        let cw = s(if keys { 470 } else { 380 });
        let ch = s(48);
        let (w, h) = (cw + sh * 2, ch + sh * 2);
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        if dc.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let old = SelectObject(dc, bmp);
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
        px.fill(0);
        let mut a_map = vec![0u8; (w * h) as usize];
        let pal = theme();
        let alpha = menu_alphas(menu_opacity_pct());
        paint_card(px, &mut a_map, w, h, RECT { left: sh, top: sh, right: sh + cw, bottom: sh + ch }, s(12) as f32, pal.header_bg, alpha.toast, pal.border, 0.85 * alpha.border_scale, sh as f32 * 0.8);
        paint_rrect(px, &mut a_map, w, h, RECT { left: sh + s(10), top: sh + s(11), right: sh + s(13), bottom: sh + ch - s(11) }, 1.5, pal.accent, 1.0);
        let badges = [
            (RECT { left: sh + cw - s(206), top: sh + s(12), right: sh + cw - s(170), bottom: sh + ch - s(12) }, key_name(KEY_ACT.load(Ordering::Relaxed)), tr("do it")),
            (RECT { left: sh + cw - s(104), top: sh + s(12), right: sh + cw - s(68), bottom: sh + ch - s(12) }, key_name(KEY_OPEN.load(Ordering::Relaxed)), tr("menu")),
        ];
        if keys {
            for (b, ..) in &badges {
                paint_rrect(px, &mut a_map, w, h, *b, s(7) as f32, pal.surface, 1.0);
            }
        }
        let bgr = |c: u32| ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff);
        SetBkMode(dc, TRANSPARENT as i32);
        let font = |size: i32, weight: i32| CreateFontW(-s(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, wide(crate::lang::font("Segoe UI")).as_ptr());
        let (fk, ft, fs) = (font(14, 800), font(17, 600), font(13, 600));
        let old_font = SelectObject(dc, fk);
        let rtl = crate::lang::rtl();
        let rtl_flag = if rtl { DT_RTLREADING } else { 0 };
        let draw_text = |t: &str, mut r: RECT, col: u32, f: HFONT, fmt: u32| {
            let t = wide(t);
            SelectObject(dc, f);
            SetTextColor(dc, bgr(col));
            DrawTextW(dc, t.as_ptr(), (t.len() - 1) as i32, &mut r, fmt | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        };
        if keys {
            for (b, key, what) in &badges {
                draw_text(key, *b, pal.accent, fk, DT_CENTER);
                draw_text(what, RECT { left: b.right + s(6), top: sh, right: b.right + s(64), bottom: sh + ch }, pal.text_mid, fs, DT_LEFT | rtl_flag);
            }
        }
        draw_text(text, RECT { left: sh + s(22), top: sh, right: sh + if keys { cw - s(214) } else { cw - s(14) }, bottom: sh + ch }, pal.text_hi, ft, (if rtl { DT_RIGHT } else { DT_LEFT }) | rtl_flag);
        GdiFlush();
        SelectObject(dc, old_font);
        DeleteObject(fk);
        DeleteObject(ft);
        DeleteObject(fs);
        for (p, &a) in px.iter_mut().zip(&a_map) {
            let m = |sh: u32| (((*p >> sh) & 0xff) * a as u32 / 255) << sh;
            *p = ((a as u32) << 24) | m(16) | m(8) | m(0);
        }
        let out = px.to_vec();
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        Some((w, h, out))
    }
}

fn render_update_toast(client_h: i32, ver: &str, below: Option<(&str, bool)>) -> Option<(i32, i32, Vec<u32>)> {
    unsafe {
        let s = menu_scale(client_h);
        let sh = s(10);
        let cw_up = s(380);
        let ch_up = s(62);
        let gap = s(8);
        let (cw_bot, ch_bot) = match below {
            Some((_, keys)) => (s(if keys { 470 } else { 380 }), s(48)),
            None => (0, 0),
        };
        let cw = cw_up.max(cw_bot);
        let ch = if below.is_some() { ch_up + gap + ch_bot } else { ch_up };
        let (w, h) = (cw + sh * 2, ch + sh * 2);
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        if dc.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let old = SelectObject(dc, bmp);
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
        px.fill(0);
        let mut a_map = vec![0u8; (w * h) as usize];
        let pal = theme();
        let alpha = menu_alphas(menu_opacity_pct());

        // Top card: Update available toast
        paint_card(px, &mut a_map, w, h, RECT { left: sh, top: sh, right: sh + cw_up, bottom: sh + ch_up }, s(12) as f32, pal.header_bg, alpha.toast, pal.border, 0.85 * alpha.border_scale, sh as f32 * 0.8);
        paint_rrect(px, &mut a_map, w, h, RECT { left: sh + s(10), top: sh + s(11), right: sh + s(13), bottom: sh + ch_up - s(11) }, 1.5, pal.accent, 1.0);

        // Bottom card: Loading toast (when active)
        let bot_top = sh + ch_up + gap;
        if below.is_some() {
            paint_card(px, &mut a_map, w, h, RECT { left: sh, top: bot_top, right: sh + cw_bot, bottom: bot_top + ch_bot }, s(12) as f32, pal.header_bg, alpha.toast, pal.border, 0.85 * alpha.border_scale, sh as f32 * 0.8);
            paint_rrect(px, &mut a_map, w, h, RECT { left: sh + s(10), top: bot_top + s(11), right: sh + s(13), bottom: bot_top + ch_bot - s(11) }, 1.5, pal.accent, 1.0);
        }

        let bgr = |c: u32| ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff);
        SetBkMode(dc, TRANSPARENT as i32);
        let font = |size: i32, weight: i32| CreateFontW(-s(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, wide(crate::lang::font("Segoe UI")).as_ptr());
        let (f_title, f_sub, f_bot) = (font(16, 700), font(13, 600), font(17, 600));
        let old_font = SelectObject(dc, f_title);
        let rtl = crate::lang::rtl();
        let rtl_flag = if rtl { DT_RTLREADING } else { 0 };
        let align = (if rtl { DT_RIGHT } else { DT_LEFT }) | rtl_flag;
        let draw_text = |t: &str, mut r: RECT, col: u32, f: HFONT, fmt: u32| {
            let t = wide(t);
            SelectObject(dc, f);
            SetTextColor(dc, bgr(col));
            DrawTextW(dc, t.as_ptr(), (t.len() - 1) as i32, &mut r, fmt | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        };

        let title = format!("{} ({ver})", tr("Update available"));
        let sub = tr("Check Settings -> Update");
        draw_text(&title, RECT { left: sh + s(22), top: sh + s(8), right: sh + cw_up - s(14), bottom: sh + s(32) }, pal.text_hi, f_title, align);
        draw_text(sub, RECT { left: sh + s(22), top: sh + s(32), right: sh + cw_up - s(14), bottom: sh + ch_up - s(8) }, pal.text_mid, f_sub, align);

        if let Some((text, _)) = below {
            draw_text(text, RECT { left: sh + s(22), top: bot_top, right: sh + cw_bot - s(14), bottom: bot_top + ch_bot }, pal.text_hi, f_bot, align);
        }

        GdiFlush();
        SelectObject(dc, old_font);
        DeleteObject(f_title);
        DeleteObject(f_sub);
        DeleteObject(f_bot);
        for (p, &a) in px.iter_mut().zip(&a_map) {
            let m = |sh: u32| (((*p >> sh) & 0xff) * a as u32 / 255) << sh;
            *p = ((a as u32) << 24) | m(16) | m(8) | m(0);
        }
        let out = px.to_vec();
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        Some((w, h, out))
    }
}

fn dial_colour(f: f32, pal: &Palette) -> u32 {
    let stops = [(0.0, pal.accent), (0.55, 0x4cc9f0), (0.8, 0xf5b041), (1.0, pal.warn)];
    let k = stops.windows(2).position(|w| f <= w[1].0).unwrap_or(2);
    let ((f0, a), (f1, b)) = (stops[k], stops[k + 1]);
    let t = ((f - f0) / (f1 - f0)).clamp(0.0, 1.0);
    let ch = |sh: u32| (((a >> sh) & 0xff) as f32 + (((b >> sh) & 0xff) as f32 - ((a >> sh) & 0xff) as f32) * t) as u32 & 0xff;
    ch(16) << 16 | ch(8) << 8 | ch(0)
}

// Keep the text mask separate from the presentation bitmap. Both are UI-thread owned.
struct GaugeBuffers {
    height: i32,
    mask: Dib,
    big: HFONT,
    small: HFONT,
    pixels: Vec<u32>,
}

impl Drop for GaugeBuffers {
    fn drop(&mut self) {
        unsafe {
            if !self.big.is_null() { DeleteObject(self.big); }
            if !self.small.is_null() { DeleteObject(self.small); }
        }
    }
}

thread_local! {
    static GAUGE_BUFFERS: std::cell::RefCell<Option<GaugeBuffers>> = const { std::cell::RefCell::new(None) };
}

fn render_gauge(cache: &mut Option<GaugeBuffers>, client_h: i32, speed: f32, top: f32) -> Option<(i32, i32, &[u32])> {
    static NEEDLE: Mutex<f32> = Mutex::new(0.0);
    let top = if top.is_finite() { top.clamp(40.0, 1000.0) } else { 200.0 };
    let speed = if speed.is_finite() { speed.max(0.0) } else { 0.0 };
    let shown = {
        let mut n = NEEDLE.lock().unwrap_or_else(|p| p.into_inner());
        *n += (speed.clamp(0.0, top) - *n) * 0.3;
        *n
    };
    let k = (client_h as f32 / 1080.0).clamp(0.7, 2.5);
    let s = |v: f32| v * k;
    let w = s(230.0).round() as i32;
    let (cx, cy, r0) = (w as f32 / 2.0, w as f32 / 2.0, w as f32 / 2.0 - 1.0);
    let step = if top <= 260.0 { 20.0 } else { 40.0 };
    let ang = |f: f32| (225.0 - 270.0 * f).to_radians();
    let at = |f: f32, r: f32| (cx + r * ang(f).cos(), cy - r * ang(f).sin());
    let n = (w * w) as usize;
    if cache.as_ref().is_none_or(|buf| buf.height != client_h) {
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() { return None; }
            let mask = new_dib(screen, w, w);
            ReleaseDC(std::ptr::null_mut(), screen);
            let mask = mask?;
            let font = |size: f32, weight: i32| CreateFontW(-(s(size).round() as i32), 0, 0, 0, weight, 0, 0, 0, 0, 0, 0, ANTIALIASED_QUALITY as u32, 0, wide("Segoe UI").as_ptr());
            let (big, small) = (font(46.0, 800), font(13.0, 600));
            let buf = GaugeBuffers { height: client_h, mask, big, small, pixels: vec![0; n] };
            if big.is_null() || small.is_null() { return None; }
            *cache = Some(buf);
        }
    }
    let buf = cache.as_mut()?;
    let (dc, big, small) = (buf.mask.dc, buf.big, buf.small);
    let cover = unsafe {
        // Transparent text and pixels outside the dial must start blank every frame.
        std::ptr::write_bytes(buf.mask.bits.cast::<u32>(), 0, n);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00ff_ffff);
        let old_font = SelectObject(dc, big);
        if old_font.is_null() { return None; }
        let put = |t: &str, x: f32, y: f32, f: HFONT| {
            let t = wide(t);
            SelectObject(dc, f);
            let mut r = RECT { left: (x - s(60.0)) as i32, top: (y - s(30.0)) as i32, right: (x + s(60.0)) as i32, bottom: (y + s(30.0)) as i32 };
            DrawTextW(dc, t.as_ptr(), (t.len() - 1) as i32, &mut r, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
        };
        let mut v = 0.0;
        while v <= top + 0.1 {
            let (x, y) = at(v / top, r0 * 0.62);
            put(&format!("{v:.0}"), x, y, small);
            v += step * if top >= 320.0 { 2.0 } else { 1.0 };
        }
        put(&format!("{speed:.0}"), cx, cy + r0 * 0.30, big);
        put("km/h", cx, cy + r0 * 0.56, small);
        put(&format!("{:.0} mph", speed / 1.609), cx, cy + r0 * 0.74, small);
        SelectObject(dc, old_font);
        if GdiFlush() == 0 { return None; }
        std::slice::from_raw_parts(buf.mask.bits.cast::<u32>(), n)
    };
    let pal = theme();
    let needle = shown / top;
    let (nx, ny) = at(needle, r0 * 0.80);
    let px = &mut buf.pixels;
    px.fill(0);
    for y in 0..w {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - cx, cy - (y as f32 + 0.5));
            let r = (dx * dx + dy * dy).sqrt();
            if r > r0 + 1.0 {
                continue;
            }
            let mut u = 225.0 - dy.atan2(dx).to_degrees();
            if u < 0.0 {
                u += 360.0;
            }
            let f = u / 270.0;
            let on_dial = f <= 1.0;
            let edge = (r0 - r + 0.5).clamp(0.0, 1.0);
            let (mut c, mut a) = (pal.card_bg, 0.88 * edge);
            let mut over = |col: u32, cov: f32| {
                if cov > 0.0 {
                    let mix = |sh: u32| ((((c >> sh) & 0xff) as f32 * (1.0 - cov) + ((col >> sh) & 0xff) as f32 * cov) as u32) << sh;
                    c = mix(16) | mix(8) | mix(0);
                    a = a + (1.0 - a) * cov;
                }
            };
            let band = |lo: f32, hi: f32| ((r - lo + 0.5).min(hi - r + 0.5)).clamp(0.0, 1.0);
            over(if on_dial { dial_colour(f, pal) } else { pal.border }, band(r0 - s(4.0), r0 - s(1.5)) * edge);
            if on_dial {
                over(if f <= needle { dial_colour(f, pal) } else { pal.surface }, band(r0 * 0.83, r0 * 0.88));
                let along = |stp: f32| {
                    let t = f * top / stp;
                    (t - t.round()).abs() * stp / top * 270f32.to_radians() * r
                };
                let tick = |stp: f32, inner: f32, half: f32| (half + 0.5 - along(stp)).clamp(0.0, 1.0) * band(r0 * inner, r0 * 0.88);
                over(pal.text_hi, tick(step, 0.74, s(1.4)));
                over(pal.text_mid, tick(step / 2.0, 0.79, s(0.8)));
            }
            let tc = (cover[(y * w + x) as usize] >> 8 & 0xff) as f32 / 255.0;
            over(if dx.abs() < r0 * 0.38 && dy < -r0 * 0.05 { pal.text_hi } else { pal.text_mid }, tc);
            let (vx, vy) = (nx - cx, -(ny - cy));
            let len2 = (vx * vx + vy * vy).max(1.0);
            let t = ((dx * vx + dy * vy) / len2).clamp(-0.12, 1.0);
            let (ex, ey) = (dx - vx * t, dy - vy * t);
            let d = (ex * ex + ey * ey).sqrt();
            over(pal.warn, (s(2.2) + 0.5 - d).clamp(0.0, 1.0));
            over(pal.accent, (s(7.0) + 0.5 - r).clamp(0.0, 1.0));
            let a8 = (a.clamp(0.0, 1.0) * 255.0) as u32;
            let pm = |sh: u32| (((c >> sh) & 0xff) * a8 / 255) << sh;
            px[(y * w + x) as usize] = a8 << 24 | pm(16) | pm(8) | pm(0);
        }
    }
    Some((w, w, px))
}

fn render_welcome(client_w: i32, client_h: i32) -> Option<(i32, i32, Vec<u32>)> {
    unsafe {
        // Floor scale a bit higher so 720p stays readable; cap for 4K.
        let k = (client_h as f32 / 1080.0).clamp(0.85, 2.2);
        let s = |v: i32| (v as f32 * k).round() as i32;
        let sh = s(14);
        let cw = ((client_w as f32 * 0.46).round() as i32).clamp(s(480), s(720));
        let pad = s(28);
        let title_h = s(44);
        let row_h = s(34);
        let foot_h = s(40);
        let gap = s(10);
        let lines: [(String, String); 8] = [
            ("MKTrainerVI".into(), tr("Offline single-player only").into()),
            (key_name(KEY_OPEN.load(Ordering::Relaxed)), tr("Open / close the menu").into()),
            (key_name(KEY_ACT.load(Ordering::Relaxed)), tr("Do what a prompt offers").into()),
            (key_name(crate::hotkey::KEY_FP.load(Ordering::Relaxed)), tr("First person").into()),
            (tr("Controller").into(), tr("R1 / RB + D-pad Left opens the menu").into()),
            (tr("Alt + Mouse").into(), tr("Hold Alt in the menu to move and click").into()),
            (tr("Tab").into(), tr("Search every section").into()),
            (tr("Arrows").into(), tr("Move · Enter runs · Backspace goes back").into()),
        ];
        let body = title_h + gap + row_h * lines.len() as i32 + gap + foot_h;
        let ch = pad * 2 + body;
        let (w, h) = (cw + sh * 2, ch + sh * 2);
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        if dc.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let old = SelectObject(dc, bmp);
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
        px.fill(0);
        let mut a_map = vec![0u8; (w * h) as usize];
        let pal = theme();
        let card = RECT { left: sh, top: sh, right: sh + cw, bottom: sh + ch };
        paint_card(px, &mut a_map, w, h, card, s(16) as f32, pal.card_bg, 0.94, pal.border, 0.88, sh as f32 * 0.9);
        paint_rrect(
            px,
            &mut a_map,
            w,
            h,
            RECT { left: sh + s(14), top: sh + pad, right: sh + s(18), bottom: sh + pad + title_h - s(8) },
            2.0,
            pal.accent,
            1.0,
        );
        let bgr = |c: u32| ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff);
        SetBkMode(dc, TRANSPARENT as i32);
        let font = |size: i32, weight: i32| {
            CreateFontW(-s(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, wide(crate::lang::font("Segoe UI")).as_ptr())
        };
        let (f_title, f_key, f_body, f_foot) = (font(22, 700), font(16, 700), font(16, 550), font(15, 600));
        let old_font = SelectObject(dc, f_title);
        let rtl = crate::lang::rtl();
        let rtl_flag = if rtl { DT_RTLREADING } else { 0 };
        let draw_text = |t: &str, mut r: RECT, col: u32, f: HFONT, fmt: u32| {
            let t = wide(t);
            SelectObject(dc, f);
            SetTextColor(dc, bgr(col));
            DrawTextW(dc, t.as_ptr(), (t.len() - 1) as i32, &mut r, fmt | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        };
        let left = sh + pad;
        let right = sh + cw - pad;
        let mut y = sh + pad;
        draw_text(tr("First-Time Help"), RECT { left: left + s(14), top: y, right, bottom: y + title_h }, pal.text_hi, f_title, (if rtl { DT_RIGHT } else { DT_LEFT }) | rtl_flag);
        y += title_h + gap;
        let key_w = s(150);
        for (key, tip) in &lines {
            let key_label = if key.is_empty() || key == "Off" { "—" } else { key.as_str() };
            draw_text(key_label, RECT { left, top: y, right: left + key_w, bottom: y + row_h }, pal.accent, f_key, DT_LEFT);
            draw_text(tip, RECT { left: left + key_w + s(12), top: y, right, bottom: y + row_h }, pal.text_hi, f_body, (if rtl { DT_RIGHT } else { DT_LEFT }) | rtl_flag);
            y += row_h;
        }
        y += gap;
        draw_text(tr("Press Enter or A / Cross to close"), RECT { left, top: y, right, bottom: y + foot_h }, pal.text_mid, f_foot, DT_CENTER | rtl_flag);
        GdiFlush();
        SelectObject(dc, old_font);
        DeleteObject(f_title);
        DeleteObject(f_key);
        DeleteObject(f_body);
        DeleteObject(f_foot);
        for (p, &a) in px.iter_mut().zip(&a_map) {
            let m = |sh: u32| (((*p >> sh) & 0xff) * a as u32 / 255) << sh;
            *p = ((a as u32) << 24) | m(16) | m(8) | m(0);
        }
        let out = px.to_vec();
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        Some((w, h, out))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LastFrame {
    Blanked { x: i32, y: i32 },
    Menu { hash: u64, origin_x: i32, origin_y: i32, client_w: i32, corner: usize, marquee: MarqueeTrack },
    Prompt { hash: u64, origin_x: i32, origin_y: i32, client_w: i32, corner: usize },
    Welcome { hash: u64, origin_x: i32, origin_y: i32, client_w: i32, client_h: i32 },
    Gauge,
}

thread_local! {
    static LAST_FRAME: std::cell::RefCell<Option<LastFrame>> = const { std::cell::RefCell::new(None) };
}

fn invalidate_frame_cache() {
    CURSOR_PATCH.set(None);
    preview_card::reset();
    LAST_FRAME.with(|f| *f.borrow_mut() = None);
}

unsafe fn present_pixels(h: HWND, screen: HDC, w: i32, hh: i32, pixels: &[u32], dst: POINT) -> bool {
    unsafe {
        let Some((dc, bits)) = dib_for(screen, w, hh) else {
            return false;
        };
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits, pixels.len());
        let size = SIZE { cx: w, cy: hh };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let ok = UpdateLayeredWindow(h, screen, &dst, &size, dc, &src, 0, &blend, ULW_ALPHA) != 0;
        if !ok { invalidate_frame_cache(); }
        ok
    }
}

unsafe fn draw(h: HWND, origin: POINT, client_w: i32, client_h: i32) {
    unsafe {
        let open = MENU.lock().unwrap_or_else(|p| p.into_inner()).open;
        let welcome = welcome_open();
        if !open || welcome { preview_card::reset(); }
        // Clean Recording blanks trainer chrome while the menu is closed. Opening
        // the menu (F11) still works so you can turn Clean Recording off.
        // First-Time Help and the loading toast still show (onboarding / ready signal).
        if crate::director::clean_on() && !open && !welcome && !loading_active() {
            let key = LastFrame::Blanked { x: origin.x, y: origin.y };
            if LAST_FRAME.with(|f| *f.borrow() == Some(key)) {
                return;
            }
            let screen = GetDC(std::ptr::null_mut());
            if present_pixels(h, screen, 1, 1, &[0], origin) {
                LAST_FRAME.with(|f| *f.borrow_mut() = Some(key));
            }
            ReleaseDC(std::ptr::null_mut(), screen);
            return;
        }
        let m = (client_h as f32 / 1080.0 * 28.0) as i32;
        if welcome {
            let hash = hash_val(&(
                client_w,
                client_h,
                THEME.load(Ordering::Relaxed) % THEMES.len(),
                crate::lang::code(),
                KEY_OPEN.load(Ordering::Relaxed),
                KEY_ACT.load(Ordering::Relaxed),
                crate::hotkey::KEY_FP.load(Ordering::Relaxed),
            ));
            let key = LastFrame::Welcome { hash, origin_x: origin.x, origin_y: origin.y, client_w, client_h };
            if LAST_FRAME.with(|f| *f.borrow() == Some(key)) {
                return;
            }
            let Some((w, hh, pixels)) = render_welcome(client_w, client_h) else { return };
            let dst = POINT { x: origin.x + (client_w - w) / 2, y: origin.y + (client_h - hh) / 2 };
            let screen = GetDC(std::ptr::null_mut());
            if present_pixels(h, screen, w, hh, &pixels, dst) {
                LAST_FRAME.with(|f| *f.borrow_mut() = Some(key));
            }
            ReleaseDC(std::ptr::null_mut(), screen);
            return;
        }
        if open {
            let frame = prepare_menu_frame(client_h);
            let hash = hash_val(&frame);
            let corner = CORNER.load(Ordering::Relaxed) % 4;
            let same = LAST_FRAME.with(|lf| match *lf.borrow() {
                Some(LastFrame::Menu { hash: lh, origin_x, origin_y, client_w: lw, corner: lc, marquee })
                    if lh == hash && origin_x == origin.x && origin_y == origin.y && lw == client_w && lc == corner =>
                {
                    match marquee {
                        MarqueeTrack::None => true,
                        MarqueeTrack::Single { key, overflow, offset } => peek_marquee_offset(key, overflow) == Some(offset),
                        MarqueeTrack::Multiple => false,
                    }
                }
                _ => false,
            });
            if same {
                return;
            }
            let screen = GetDC(std::ptr::null_mut());
            let Some((dc, _, w, hh, marquee)) = paint_menu_into(screen, &frame, client_w, corner) else {
                ReleaseDC(std::ptr::null_mut(), screen);
                return;
            };
            let dst = POINT {
                x: if corner & 1 == 1 { (origin.x + client_w - w - m).max(origin.x) } else { origin.x + m },
                y: if corner & 2 == 2 { (origin.y + client_h - hh - m).max(origin.y) } else { origin.y + m },
            };
            let size = SIZE { cx: w, cy: hh };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let ok = UpdateLayeredWindow(h, screen, &dst, &size, dc, &src, 0, &blend, ULW_ALPHA) != 0;
            ReleaseDC(std::ptr::null_mut(), screen);
            if !ok {
                invalidate_frame_cache();
                return;
            }
            if frame.preview.is_none() { preview_card::reset(); }
            preview_card::set_input_origin(w, client_h, frame.scale_pct, corner);
            LAST_FRAME.with(|lf| {
                *lf.borrow_mut() = Some(LastFrame::Menu { hash, origin_x: origin.x, origin_y: origin.y, client_w, corner, marquee });
            });
            return;
        }
        let banner = closed_banner();
        let loading = loading_active();
        let update_ver = if loading || banner.is_none() { active_update_toast() } else { None };
        let show_stacked = loading && update_ver.is_some();
        let show_update_only = banner.is_none() && update_ver.is_some();
        if show_stacked || show_update_only || banner.is_some() {
            // Loading and update toasts always bottom-left (like prompts).
            let corner = if loading || show_update_only { 2 } else { CORNER.load(Ordering::Relaxed) % 4 };
            let (banner_text, banner_keys) = match &banner {
                Some((t, k)) => (Some(t.as_str()), *k),
                None => (None, false),
            };
            let shown_update = if show_stacked || show_update_only { update_ver.as_deref() } else { None };
            let hash = hash_val(&(
                client_h,
                menu_scale_pct(),
                menu_opacity_pct(),
                THEME.load(Ordering::Relaxed) % THEMES.len(),
                crate::lang::code(),
                banner_text,
                banner_keys,
                shown_update,
                KEY_ACT.load(Ordering::Relaxed),
                KEY_OPEN.load(Ordering::Relaxed),
            ));
            let key = LastFrame::Prompt { hash, origin_x: origin.x, origin_y: origin.y, client_w, corner };
            if LAST_FRAME.with(|f| *f.borrow() == Some(key)) {
                return;
            }
            let rendered = match (shown_update, banner_text) {
                (Some(ver), Some(t)) => render_update_toast(client_h, ver, Some((t, banner_keys))),
                (Some(ver), None) => render_update_toast(client_h, ver, None),
                (None, Some(t)) => render_prompt(client_h, t, banner_keys),
                (None, None) => None,
            };
            let Some((w, hh, pixels)) = rendered else { return };
            let dst = POINT {
                x: if corner & 1 == 1 { origin.x + client_w - w - m } else { origin.x + m },
                y: if corner & 2 == 2 { origin.y + client_h - hh - m } else { origin.y + m },
            };
            let screen = GetDC(std::ptr::null_mut());
            if present_pixels(h, screen, w, hh, &pixels, dst) {
                LAST_FRAME.with(|f| *f.borrow_mut() = Some(key));
            }
            ReleaseDC(std::ptr::null_mut(), screen);
            return;
        }
        if let Some((v, top)) = crate::toggles::gauge() {
            GAUGE_BUFFERS.with(|cache| {
                let mut cache = cache.borrow_mut();
                let Some((w, hh, pixels)) = render_gauge(&mut cache, client_h, v, top) else { return };
                // Gauge stays bottom-right (corner 3).
                let dst = POINT { x: origin.x + client_w - w - m, y: origin.y + client_h - hh - m };
                let screen = GetDC(std::ptr::null_mut());
                if present_pixels(h, screen, w, hh, pixels, dst) {
                    LAST_FRAME.with(|f| *f.borrow_mut() = Some(LastFrame::Gauge));
                }
                ReleaseDC(std::ptr::null_mut(), screen);
            });
        }
    }
}

/// The card's back buffer, kept between frames while its size does not
/// change: one DIB section instead of one per frame.
struct Dib {
    dc: HDC,
    bmp: HGDIOBJ,
    old: HGDIOBJ,
    bits: *mut std::ffi::c_void,
    w: i32,
    h: i32,
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

thread_local! {
    static DIB: std::cell::RefCell<Option<Dib>> = const { std::cell::RefCell::new(None) };
}

unsafe fn dib_for(screen: HDC, w: i32, h: i32) -> Option<(HDC, *mut u32)> {
    CURSOR_PATCH.set(None);
    unsafe {
        if w <= 0 || h <= 0 {
            return None;
        }
        if let Some((dc, bits)) = DIB.with(|d| d.borrow().as_ref().filter(|d| d.w == w && d.h == h).map(|d| (d.dc, d.bits as *mut u32))) {
            return Some((dc, bits));
        }
        dib_release();
        let dib = new_dib(screen, w, h)?;
        let result = (dib.dc, dib.bits.cast());
        DIB.with(|d| *d.borrow_mut() = Some(dib));
        Some(result)
    }
}

unsafe fn new_dib(screen: HDC, w: i32, h: i32) -> Option<Dib> {
    unsafe {
        let dc = CreateCompatibleDC(screen);
        if dc.is_null() {
            return None;
        }
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bmp);
        if old.is_null() {
            DeleteObject(bmp);
            DeleteDC(dc);
            return None;
        }
        Some(Dib { dc, bmp, old, bits, w, h })
    }
}

fn dib_release() {
    DIB.with(|d| *d.borrow_mut() = None);
}

fn ui_cache_release() {
    GAUGE_BUFFERS.with(|cache| *cache.borrow_mut() = None);
    dib_release();
    MENU_FONTS.with(|mf| *mf.borrow_mut() = None);
    A_MAP.with(|am| {
        let mut v = am.borrow_mut();
        v.clear();
        v.shrink_to_fit();
    });
    invalidate_frame_cache();
}



fn remote_results(m: &mut Menu, text: &str) -> String {
    if m.sel.is_empty() {
        m.sel = vec![0];
    }
    if m.open {
        start_search(m);
    } else {
        m.index = build_index(m);
    }
    set_search(m, text.to_string());
    let s = m.search.as_ref().unwrap();
    let out: Vec<String> = s
        .hits
        .iter()
        .enumerate()
        .filter_map(|(i, &h)| {
            let label = if let Some(k) = s.cat {
                m.cats[k as usize].get(h)?.name.clone()
            } else {
                let f = m.index.get(h)?;
                format!("{}  \u{00b7} {}", row_label(m, &f.row), section_name(f.section))
            };
            Some(format!("{}{label}", if i == s.sel { "> " } else { "" }))
        })
        .collect();
    if !m.open {
        m.search = None;
    }
    if out.is_empty() { tr("Nothing matches. Try wanted, car, teleport").into() } else { out.join(" | ") }
}

pub fn pad_back() {
    let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
    if !m.open {
        return;
    }
    if m.capturing.is_some() || m.search.is_some() || m.renaming.is_some() {
        drop(m);
        remote("esc");
        return;
    }
    let root = m.sel.len() <= 1 && m.section.is_none() && m.at.is_none() && m.var.is_none() && m.var_group.is_none() && m.cars.is_none() && !m.slots && !m.saved && !m.tracks && m.pick.is_none() && !m.in_recent;
    if root {
        m.open = false;
        OPEN.store(false, Ordering::Relaxed);
        end_search(&mut m);
    } else {
        drop(m);
        remote("back");
    }
}

pub fn remote(what: &str) -> String {
    let key = match what {
        "open" | "close" => {
            let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
            m.open = what == "open";
            training_menu::clear_preview(&mut m);
            m.profile = profile_menu::Editor::default();
            OPEN.store(m.open, Ordering::Relaxed);
            end_search(&mut m);
            if m.open && !m.loaded {
                let kept = m.vehicles_scanned.then(|| std::mem::take(&mut m.cats[Kind::Vehicle as usize]));
                drop(m);
                let mut cats = load_catalogs();
                let (vehicles, from_scan) = vehicle_catalog(kept);
                cats[Kind::Vehicle as usize] = vehicles;
                let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
                if m.vehicles_scanned && !m.cats[Kind::Vehicle as usize].is_empty() {
                    cats[Kind::Vehicle as usize] = std::mem::take(&mut m.cats[Kind::Vehicle as usize]);
                }
                m.vehicles_scanned |= from_scan;
                m.cats = cats;
                m.loaded = true;
                if m.rows.is_empty() {
                    m.sel = vec![0];
                }
                rebuild(&mut m);
                return what.into();
            }
            if m.rows.is_empty() {
                m.sel = vec![0];
                rebuild(&mut m);
            }
            return what.into();
        }
        "prompt" => {
            *PROMPT.lock().unwrap_or_else(|p| p.into_inner()) = Some(("Car on its side", Some(1), 36, std::time::Instant::now()));
            return "prompt shown".into();
        }
        "rows" => {
            let m = MENU.lock().unwrap_or_else(|p| p.into_inner());
            let sel = *m.sel.last().unwrap_or(&0);
            return m.rows.iter().enumerate().map(|(i, r)| format!("{}{}", if i == sel { "> " } else { "" }, row_label(&m, r))).collect::<Vec<_>>().join(" | ");
        }
        "up" => Key::Move(1),
        "down" => Key::Move(2),
        "back" => Key::Move(6),
        "left" => Key::Move(3),
        "pad-up-repeat" | "pad-down-repeat" | "pad-left-repeat" | "pad-right-repeat" => {
            let dir = match what { "pad-up-repeat" => 1, "pad-down-repeat" => 2, "pad-left-repeat" => 3, _ => 4 };
            if let Ok(mut q) = KEYS.try_lock() {
                queue_pad_repeat(&mut q, dir, std::time::Instant::now());
            }
            return what.into();
        }
        "right-repeat" => Key::RunRepeat(4),
        "right" => Key::Move(4),
        "enter" => Key::Move(4),
        "run" => Key::Move(5),
        "tab" => Key::Tab,
        "esc" => Key::Esc,
        "bksp" => Key::Bksp,
        "pgup" => Key::Jump(-10),
        "pgdn" => Key::Jump(10),
        "home" => Key::Jump(i32::MIN),
        "end" => Key::Jump(i32::MAX),
        _ => return "menu open|close|up|down|left|right|back|enter|run|tab|esc|bksp|pgup|pgdn|home|end|rows|prompt|search <text>|shot [name] [height]".into(),
    };
    let queued = QueuedKey::new(key);
    KEYS.lock().unwrap_or_else(|p| p.into_inner()).push_back(queued);
    what.into()
}

fn aim_cursor(h: HWND, on: bool) {
    unsafe {
        let cur = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let passes = cur & WS_EX_TRANSPARENT != 0;
        if on == passes {
            let next = if on { cur & !WS_EX_TRANSPARENT } else { cur | WS_EX_TRANSPARENT };
            SetWindowLongPtrW(h, GWL_EXSTYLE, next as isize);
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
        static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if on {
            while ShowCursor(1) < 0 {}
            SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW));
            SHOWN.store(true, Ordering::Relaxed);
        } else if SHOWN.swap(false, Ordering::Relaxed) {
            *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = None;
            while ShowCursor(0) >= 0 {}
        }
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    crate::guard("menu window", || unsafe { wndproc_inner(h, msg, wp, lp) })
}

/// Alt + Mouse clicks are polled, not taken from the overlay's hit-testing. A
/// per-pixel-alpha layered window does not reliably receive WM_LBUTTONDOWN
/// under every presenter, so while Alt is held we read the physical
/// button and the cursor directly and map them onto the card. aim_cursor still
/// makes the overlay non-transparent so the click is eaten here and does not
/// also reach the game.
static LBUTTON_WAS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RBUTTON_WAS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn poll_aim_click(h: HWND) {
    let mut pt = POINT { x: 0, y: 0 };
    let mut r: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetCursorPos(&mut pt) } == 0 || unsafe { GetWindowRect(h, &mut r) } == 0 {
        return;
    }
    let local = preview_card::menu_point(pt.x - r.left, pt.y - r.top);
    *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = Some(local);
    let ldown = (unsafe { GetAsyncKeyState(0x01) } as u16) & 0x8000 != 0;
    let lwas = LBUTTON_WAS.swap(ldown, Ordering::Relaxed);
    if ldown && !lwas {
        let at = std::time::Instant::now();
        *CLICK.lock().unwrap_or_else(|e| e.into_inner()) = Some(PointerClick::Left(local.0, local.1, at));
        log!("host: alt+mouse click at ({}, {})", local.0, local.1);
    }
    let rdown = (unsafe { GetAsyncKeyState(0x02) } as u16) & 0x8000 != 0;
    let rwas = RBUTTON_WAS.swap(rdown, Ordering::Relaxed);
    if rdown && !rwas {
        *CLICK.lock().unwrap_or_else(|e| e.into_inner()) = Some(PointerClick::Right(local.0, local.1));
        log!("host: alt+mouse right-click at ({}, {})", local.0, local.1);
    }
}

unsafe fn wndproc_inner(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEMOVE => {
                let p = preview_card::menu_point(lp as i16 as i32, (lp >> 16) as i16 as i32);
                *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
                0
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_RBUTTONUP => {
                let p = preview_card::menu_point(lp as i16 as i32, (lp >> 16) as i16 as i32);
                *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
                // Clicks themselves are taken by poll_aim_click (physical button +
                // cursor), which works under every presenter; eating the message
                // here keeps it from also reaching the game.
                0
            }
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW));
                1
            }
            WM_TIMER => {
                if STOP_UI.load(Ordering::SeqCst) {
                    DestroyWindow(h);
                    return 0;
                }
                let focused = crate::game_focused();
                let menu_open = focused && OPEN.load(Ordering::Relaxed);
                let welcome = focused && welcome_open();
                let aiming = menu_open && alt_mouse_on() && (GetAsyncKeyState(0x12) as u16) & 0x8000 != 0;
                AIMING.store(aiming, Ordering::Relaxed);
                aim_cursor(h, aiming);
                crate::host::alt_mouse_assist(aiming);
                // The card redraws at 60 fps; the closed overlays (a prompt,
                // the speed gauge) keep the quiet 50 ms tick.
                let fast = menu_open || welcome;
                if fast != FAST_UI.load(Ordering::Relaxed) {
                    FAST_UI.store(fast, Ordering::Relaxed);
                    SetTimer(h, 1, if fast { 16 } else { 50 }, None);
                }
                let open = focused && (menu_open || welcome || closed_banner().is_some() || active_update_toast().is_some() || crate::toggles::gauge().is_some());
                if open && let Some(gw) = crate::shot::game_window() {
                    let mut r: RECT = std::mem::zeroed();
                    GetClientRect(gw, &mut r);
                    if IsIconic(gw) == 0 && r.right > 0 && r.bottom > 0 {
                        let mut o = POINT { x: 0, y: 0 };
                        ClientToScreen(gw, &mut o);
                        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
                        draw(h, o, r.right, r.bottom);
                        ShowWindow(h, SW_SHOWNOACTIVATE);
                    } else {
                        invalidate_frame_cache();
                        ShowWindow(h, SW_HIDE);
                    }
                } else {
                    invalidate_frame_cache();
                    ShowWindow(h, SW_HIDE);
                }
                // Alt + Mouse: read the click and cursor directly so it works even
                // where the layered overlay does not receive mouse messages.
                if aiming {
                    poll_aim_click(h);
                } else {
                    LBUTTON_WAS.store(false, Ordering::Relaxed);
                    RBUTTON_WAS.store(false, Ordering::Relaxed);
                    WHEEL_ACCUM.store(0, Ordering::Relaxed);
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(h);
                0
            }
            WM_DESTROY => {
                AIMING.store(false, Ordering::Relaxed);
                WHEEL_ACCUM.store(0, Ordering::Relaxed);
                KillTimer(h, 1);
                ui_cache_release();
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }
}

pub fn install() {
    STOP_UI.store(false, Ordering::SeqCst);
    UI_DONE.store(false, Ordering::SeqCst);
    HWND_.store(0, Ordering::SeqCst);
    HOOK_TID.store(0, Ordering::SeqCst);
    SESSION_READY.store(false, Ordering::Relaxed);
    WORLD_LOADING.store(false, Ordering::Relaxed);
    WELCOME.store(false, Ordering::Relaxed);
    *FORCE_LOADING_UNTIL.lock().unwrap_or_else(|p| p.into_inner()) = None;

    let ht = std::thread::spawn(|| {
        crate::guard("menu keyboard hook", || unsafe {
            let mut msg: MSG = std::mem::zeroed();
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
            let inst = GetModuleHandleW(std::ptr::null());
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), inst, 0);
            if hook.is_null() {
                log!("menu: keyboard hook not set: menu keys also reach the game");
                HOOK_TID.store(u32::MAX, Ordering::SeqCst);
                return;
            }
            let mhook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), inst, 0);
            if mhook.is_null() {
                log!("menu: mouse wheel hook not set: wheel scroll unavailable in Alt + Mouse");
            }
            HOOK_TID.store(windows_sys::Win32::System::Threading::GetCurrentThreadId(), Ordering::SeqCst);
            while !STOP_UI.load(Ordering::SeqCst) && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
            if !mhook.is_null() {
                UnhookWindowsHookEx(mhook);
            }
            UnhookWindowsHookEx(hook);
            HOOK_TID.store(u32::MAX, Ordering::SeqCst);
        });
    });
    *HOOK_THREAD.lock().unwrap_or_else(|p| p.into_inner()) = Some(ht);

    let t = std::thread::spawn(|| {
        crate::guard("menu overlay", || unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let class = wide(CLASS);
            let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&wc);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            let h = CreateWindowExW(ex, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 640, 480, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
            if h.is_null() {
                UnregisterClassW(class.as_ptr(), inst);
                UI_DONE.store(true, Ordering::SeqCst);
                return log!("menu: overlay window not created");
            }
            SetTimer(h, 1, 50, None);
            HWND_.store(h as usize, Ordering::SeqCst);
            hide_overlay(h, streamer_on());
            if STOP_UI.load(Ordering::SeqCst) {
                DestroyWindow(h);
            } else {
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&msg);
                }
            }
            HWND_.store(0, Ordering::SeqCst);
            UI_DONE.store(true, Ordering::SeqCst);
            OPEN.store(false, Ordering::Relaxed);
            TYPING.store(false, Ordering::Relaxed);
            UnregisterClassW(class.as_ptr(), inst);
        });
    });
    *THREAD.lock().unwrap_or_else(|p| p.into_inner()) = Some(t);
    log!("menu ready (F11 opens, Arrows/Numpad navigate, Tab searches)");
}

pub fn remove() {
    STOP_UI.store(true, Ordering::SeqCst);
    AIMING.store(false, Ordering::Relaxed);
    WHEEL_ACCUM.store(0, Ordering::Relaxed);
    if let Some(t) = THREAD.lock().unwrap_or_else(|p| p.into_inner()).take() {
        for _ in 0..200 {
            if UI_DONE.load(Ordering::SeqCst) {
                break;
            }
            let h = HWND_.load(Ordering::SeqCst);
            if h != 0 {
                if HWND_.compare_exchange(h, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                    unsafe { PostMessageW(h as HWND, WM_CLOSE, 0, 0) };
                }
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = t.join();
    }
    if let Some(ht) = HOOK_THREAD.lock().unwrap_or_else(|p| p.into_inner()).take() {
        for _ in 0..200 {
            let tid = HOOK_TID.load(Ordering::SeqCst);
            if tid == u32::MAX {
                break;
            }
            if tid != 0 {
                unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = ht.join();
    }
    for slot in [&VARIANT_THREAD, &VEH_SCAN_THREAD, &PED_SCAN_THREAD, &WORLD_SCAN_THREAD, &CLOTHES_THREAD] {
        if let Some(t) = slot.lock().unwrap_or_else(|p| p.into_inner()).take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_follows_accent_hue_and_preserves_neutrals() {
        for pal in THEMES {
            for rgb in [0xffffff, 0x1b2538, 0x32445b, 0x000000] {
                assert_eq!(logo_color(rgb, pal.accent), rgb);
            }
            if !LOGO_BGRA.is_empty() {
                let changed = LOGO_BGRA.chunks_exact(4).any(|p| {
                    let rgb = u32::from_le_bytes([p[0], p[1], p[2], 0]);
                    p[3] > 128 && logo_color(rgb, pal.accent) != rgb
                });
                assert_eq!(changed, pal.accent != THEMES[0].accent, "{}", pal.name);
            }
        }
        assert_eq!(logo_color(0x20e8cc, THEMES[0].accent), 0x20e8cc);
        assert_eq!(logo_color(0x00ffdf, 0xff0000), 0xff0000);
    }

    #[test]
    fn adaptive_row_spacing_preserves_list_budget() {
        assert_eq!(row_height(ROWS - 1, 38), 38); // Search has a fixed input row.
        assert_eq!(row_height(ROWS, 38), 38);
        assert_eq!(row_height(13, 38), 35);
        assert_eq!(row_height(14, 38), 32);
        assert_eq!(row_height(MAX_ROWS, 38), 30);
        assert_eq!(list_window(16), ROWS);
        for h in [720, 768, 900, 1080, 1440, 2160] {
            let s = menu_scale(h);
            let rh = row_height(MAX_ROWS, s(38));
            assert!(rh >= s(18) + 2 * s(5));
            assert!(rh >= s(20) + 2 * s(4));
        }
        for height in 27..=95 {
            for win in ROWS..=MAX_ROWS {
                assert_eq!(list_window(win), win);
                assert!(row_height(win, height) * win as i32 <= height * ROWS as i32);
            }
        }
    }

    #[test]
    fn keyboard_footer_distinguishes_editing_from_selection() {
        let mut m = Menu::default();
        let here = Here::default();
        for row in [
            Row::Training(training_menu::Item::Points),
            Row::Action(94), Row::Action(96), Row::TrackPage,
            Row::Profile(0, ProfileItem::Preset), Row::Profile(1, ProfileItem::Score),
        ] {
            assert_eq!(keyboard_footer(&m, Some(&row), &here), FooterKeys::Adjust { rename: false });
        }
        for row in [Row::Action(97), Row::Profile(0, ProfileItem::Apply), Row::Track(0), Row::Saved(0)] {
            assert_eq!(keyboard_footer(&m, Some(&row), &here), FooterKeys::Select { rename: false });
        }
        assert_eq!(keyboard_footer(&m, Some(&Row::Action(281)), &here), FooterKeys::PickRun);
        m.renaming = Some((0, String::new()));
        assert_eq!(keyboard_footer(&m, None, &here), FooterKeys::Rename);
        m.renaming = Some((usize::MAX, String::new()));
        assert_eq!(keyboard_footer(&m, None, &here), FooterKeys::Deposit);
    }

    #[test]
    fn keyboard_footer_prioritizes_the_selected_rows_shortcuts() {
        crate::lang::english(|| {
            let select = FooterKeys::Select { rename: true };
            let small = select.text("Ctrl+Shift+F11", |_| false);
            assert_eq!(small, "Enter Select  Bksp Back  Tab Rename");
            let adjust = FooterKeys::Adjust { rename: true }.text("F11", |_| false);
            assert_eq!(adjust, "←→ Change  Tab Rename  Bksp Back");
            let wide = FooterKeys::Select { rename: false }.text("F11", |_| true);
            assert!(wide.contains("Tab Search") && wide.contains("F11 Close"));
            assert_eq!(FooterKeys::Capture.text("F11", |_| true), "Press any key  Esc Cancel  Bksp Off");
            assert_eq!(FooterKeys::Rename.text("F11", |_| true), "Enter Rename  Bksp Delete  Esc Cancel");
        });
    }

    #[test]
    fn scroll_only_near_edges_and_preserve_parent() {
        let mut m = Menu { rows: (0..50).map(Row::Leaf).collect(), sel: vec![9], ..Default::default() };
        for (sel, first) in [(9, 0), (10, 1), (20, 11), (13, 11), (12, 10), (49, 38), (0, 0), (30, 21)] {
            m.sel[0] = sel;
            assert_eq!(viewport(&mut m), (first, ROWS));
        }
        m.sel.push(40);
        assert_eq!(viewport(&mut m), (31, ROWS));
        m.sel.pop();
        m.search = Some(Search { text: String::new(), hits: (0..50).collect(), sel: 9, cat: None });
        assert_eq!(viewport(&mut m), (1, ROWS - 1));
        m.search = None;
        assert_eq!(viewport(&mut m), (21, ROWS));
        m.rows.truncate(14);
        assert_eq!(viewport(&mut m), (0, 14));
    }

    #[test]
    fn compact_sections_keep_group_boundaries() {
        for (k, mask) in [(1, 1 << 8), (45, (1 << 4) | (1 << 9))] {
            let rows = SECTIONS[k].2.iter().copied().map(item_row).collect();
            let mut m = Menu { section: Some(k), rows, ..Default::default() };
            let (first, win) = viewport(&mut m);
            assert_eq!((first, win), (0, m.rows.len()));
            assert_eq!(group_dividers(&m, first, win), mask);
        }
    }

    /// Tests that mutate shared menu state (THEME / MENU / TOAST) hold this so they
    /// never interleave with the frame-hash checks in `renderer_cache_and_sdf_math`.
    pub(super) use crate::active_effects::TEST_LOCK as STATE;

    #[test]
    fn custom_radio_volume_slides_both_ways_and_stops_at_limits() {
        use crate::custom_radio::VOLUME;
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let original = VOLUME.swap(100, Ordering::Relaxed);
        for percent in (0..=100).rev().step_by(5) {
            assert_eq!(slider(222), Some((Some(percent), 101)));
            slide_back(&g, 222);
        }
        for percent in (0..=100).step_by(5) {
            assert_eq!(slider(222), Some((Some(percent), 101)));
            run_action(&g, 222);
        }
        assert_eq!(VOLUME.swap(original, Ordering::Relaxed), 100);
    }

    #[test]
    fn controller_prompt_settings_cycle_and_override_detection() {
        use crate::padmenu::Family::*;
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let original = prompt_style();
        assert_eq!(SECTIONS[54].2, [187, 42, 181, 182, 287, ROW_DESCRIPTIONS_ACT, COPY_THEME_CODE, IMPORT_THEME_CODE]);
        assert_eq!(SECTIONS[55].2, [114, 211, 183, 115, FIRST_TIME_HELP]);
        set_prompt_style("unknown");
        for (index, (name, expected)) in [
            ("Auto", Some(Nintendo)), ("PC", None), ("PlayStation", Some(Ps)), ("Xbox", Some(XInput)),
        ].into_iter().enumerate() {
            assert_eq!(prompt_style(), name);
            assert_eq!(slider(287), Some((Some(index), 4)));
            assert_eq!(pad_footer::override_family(prompt_style(), Nintendo), expected);
            step_prompt_style(true);
        }
        assert_eq!(prompt_style(), "Auto");
        step_prompt_style(false);
        assert_eq!(prompt_style(), "Xbox");
        set_prompt_style("playstation");
        assert_eq!(pad_footer::override_family(prompt_style(), XInput), Some(Ps));
        set_prompt_style(original);
    }

    #[test]
    fn preview_tracks_catalog_search_and_variants() {
        let mut m = Menu { at: Some(Kind::Vehicle), rows: vec![Row::Search, Row::Leaf(8)], sel: vec![0], ..Default::default() };
        assert_eq!(preview_vehicle(&m, None), None);
        assert_eq!(preview_vehicle(&m, Some(1)), Some(8));
        m.search = Some(Search { text: String::new(), hits: vec![4, 9], sel: 0, cat: m.at });
        assert_eq!(preview_vehicle(&m, None), Some(4));
        assert_eq!(preview_vehicle(&m, Some(1)), Some(9));
        assert_eq!(preview_vehicle(&m, Some(usize::MAX)), None);
        m.search.as_mut().unwrap().cat = Some(Kind::Person);
        assert_eq!(preview_vehicle(&m, None), None);
        m.search = None;
        m.var = Some((3, vec![]));
        assert_eq!(preview_vehicle(&m, None), Some(3));
    }

    #[test]
    fn pending_variants_follow_current_vehicle_and_back_to_recent() {
        let mut m = Menu { at: Some(Kind::Vehicle), in_recent: true, sel: vec![0; 4], ..Default::default() };
        for hash in [1, 2] {
            m.cats[Kind::Vehicle as usize].push(Entry { name: hash.to_string(), hash, path: vec![], size: 1.0 });
        }
        m.var = Some((0, vec![]));
        m.variant_pending = Some(1);
        rebuild(&mut m);
        assert!(matches!(m.rows.as_slice(), [Row::Var(0)]));
        go_back(&mut m);
        assert!(m.in_recent && m.var.is_none() && m.variant_pending.is_none());
        m.var = Some((1, vec![]));
        m.variant_pending = Some(2);
        finish_variants(&mut m, 1, vec![("old".into(), 1, true)]);
        assert_eq!(m.variant_pending, Some(2));
        finish_variants(&mut m, 2, vec![("new".into(), 2, true)]);
        assert_eq!(m.var.unwrap().1[0].1, 2);
        assert!(matches!(m.rows.as_slice(), [Row::Var(0), Row::VarGroup(_, 1)]));
    }

    #[test]
    fn gauge_reuses_buffers_and_clears_text_on_scale_change() {
        let _g = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let mut cache = None;
        let (_, _, pixels) = render_gauge(&mut cache, 1080, 0.0, 200.0).unwrap();
        let original = pixels.to_vec();
        let ptr = pixels.as_ptr();
        let bitmap = cache.as_ref().unwrap().mask.bmp;
        render_gauge(&mut cache, 1080, 0.0, 420.0).unwrap();
        let (_, _, pixels) = render_gauge(&mut cache, 1080, 0.0, 200.0).unwrap();
        assert_eq!(pixels.as_ptr(), ptr);
        assert!(pixels == original);
        assert_eq!(cache.as_ref().unwrap().mask.bmp, bitmap);
        let (w, h, pixels) = render_gauge(&mut cache, 2160, 0.0, 200.0).unwrap();
        assert_eq!((w, h, pixels.len()), (460, 460, 460 * 460));
    }

    /// Render menu pages offscreen to PNGs (no game needed):
    /// `MK_SHOT_DIR=docs/screenshots cargo test --release --features shipped menu_pngs -- --ignored`
    #[test]
    #[ignore]
    fn menu_pngs() {
        let _g = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let dir = std::path::PathBuf::from(std::env::var("MK_SHOT_DIR").unwrap_or(".".into()));
        let themes_dir = dir.join("themes");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&themes_dir).unwrap();
        crate::lang::set_code(&std::env::var("MK_SHOT_LANG").unwrap_or_default());

        // Load shipped catalogs so counts (Vehicles, Props, Buildings, People, Songs) and search results are real.
        if let Some(cached_peds) = crate::people::load_cache() {
            crate::people::remember(cached_peds);
        }
        let mut cats = load_catalogs();
        let (vehicles, scanned) = vehicle_catalog(None);
        cats[Kind::Vehicle as usize] = vehicles;
        {
            let mut m = MENU.lock().unwrap();
            m.cats = cats;
            m.vehicles_scanned = scanned;
            m.people_scanned = !m.cats[Kind::Person as usize].is_empty();
            m.loaded = true;
        }

        // Seed realistic in-game preview state so toggles, sliders, readouts, and dimmed hints all make sense.
        let prev_theme = THEME.load(Ordering::Relaxed);
        *HERE.lock().unwrap() = Here {
            car: true,
            damaged: true,
            flipped: false,
            wanted: true,
            hurt: false,
            locked: false,
            inside: true,
            bond: "Partners in Crime",
            partners: true,
            tempers: [None; 2],
            crime: 2,
            waypoint: true,
            route: false,
        };
        crate::player::GOD.store(true, Ordering::Relaxed);
        crate::player::STAMINA.store(true, Ordering::Relaxed);
        crate::player::AMMO.store(true, Ordering::Relaxed);
        crate::runspeed::STEP.store(2, Ordering::Relaxed); // 2.0x
        crate::toggles::WEATHER.store(2, Ordering::Relaxed); // Clear
        TIME.store(3, Ordering::Relaxed); // evening
        crate::worldtime::set_preview_date(14, 7, 2026);
        crate::worldtime::SEA.store(2, Ordering::Relaxed);
        crate::esp::MODE.store(3, Ordering::Relaxed); // People & vehicles
        crate::esp::RANGE.store(2, Ordering::Relaxed); // 200 m
        crate::esp::BOX_STYLE.store(1, Ordering::Relaxed); // Glow corners
        *crate::wallet::BALANCES.lock().unwrap() = "$20,000 | $400,000".into();
        crate::law::set_preview_heat(420, 3, true);
        crate::law::DIFFICULTY.store(2, Ordering::Relaxed);
        // Set realistic optional hotkeys for the Hotkeys showcase
        crate::hotkey::KEY_GOD.store(0x76, Ordering::Relaxed); // F7
        crate::hotkey::KEY_NOCLIP.store(0x77, Ordering::Relaxed); // F8
        crate::hotkey::KEY_WAYPOINT.store(0x78, Ordering::Relaxed); // F9
        crate::hotkey::KEY_WANTED.store(0x79, Ordering::Relaxed); // F10
        // Pick a real song from the shipped catalog so Station, Now Playing, and Duration render authentically.
        {
            let songs = crate::radio::songs();
            if let Some(&(packed, ref _title, ref station)) = songs.iter().find(|(_, t, s)| !s.is_empty() && t.contains(" - ") && t.len() <= 34) {
                let st_hash = (packed >> 32) as u32;
                let tr_hash = (packed & 0xffff_ffff) as u32;
                let st_label = if station.len() == 8 && station.chars().all(|c| c.is_ascii_hexdigit()) {
                    "Vice FM"
                } else {
                    station.as_str()
                };
                crate::radio::set_preview_now(Some((st_label, st_hash)), Some((tr_hash, 102.0, 238.0)));
            } else {
                crate::radio::set_preview_now(Some(("Vice FM", 1)), None);
            }
        }
        // Enable a few clean showcase toggles (No Reload, Speedometer, Invincible Vehicle, Auto-Clean, Explosive Ammo)
        for &bit in &[0usize, 31, 11, 13, 10] {
            if !crate::toggles::is_on(bit) {
                crate::toggles::toggle(bit);
            }
        }

        let save_frame = |out_dir: &std::path::Path, name: &str, frame: &MenuFrame| {
            let (w, h, px) = render_frame(frame).unwrap();
            let rgb: Vec<u8> = px.iter().flat_map(|p| {
                let a = p >> 24;
                let c = |sh: u32| (((p >> sh) & 0xff) + 0x48 * (255 - a) / 255) as u8;
                [c(16), c(8), c(0)]
            }).collect();
            assert!(crate::shot::save(&out_dir.join(format!("{name}.png")), w as usize, h as usize, &rgb));
        };

        let shot_to = |out_dir: &std::path::Path, name: &str| save_frame(out_dir, name, &prepare_menu_frame(1080));

        // 1) Core menu & submenu gallery in signature Obsidian & Mint
        THEME.store(0, Ordering::Relaxed);
        {
            use training_menu::Item::*;
            use crate::training::{self, Check, View};
            let stats = crate::body::Stats::sample();
            let old = training::views()[0];
            training::set_test_view(0, View {
                live: Some(crate::physique::fixture(0, stats)), base: stats.base_caps(),
                meters: [Some(100), Some(90)], checks: [Check::Match; 14], ..View::default()
            });
            let select = |item, press| {
                let mut m = MENU.lock().unwrap();
                let row = m.rows.iter().position(|r| matches!(r, Row::Training(i) if *i == item)).unwrap();
                *m.sel.last_mut().unwrap() = row;
                if press { assert!(training_menu::activate(&mut m, item, true, false, false).is_none()); }
            };
            {
                let mut m = MENU.lock().unwrap();
                go_to(&mut m, Some(60), Row::Action(289));
                m.pick = Some(3);
                m.sel.push(0);
                rebuild(&mut m);
            }
            select(Level(1), true);
            shot_to(&dir, "menu-fitness");
            select(Review, true);
            select(Commit, true);
            shot_to(&dir, "menu-fitness-review");
            go_back(&mut MENU.lock().unwrap());
            select(Discard, true);
            select(Progress, true);
            shot_to(&dir, "menu-fitness-progress");
            select(Skill(0), true);
            select(Control(training::Mode::LockLevel), false);
            let mut frame = prepare_menu_frame(1080);
            frame.prompts = Some(pad_footer::Prompts::new(crate::padmenu::Family::XInput, &MENU.lock().unwrap(), &[]));
            save_frame(&dir, "menu-fitness-controls", &frame);
            go_back(&mut MENU.lock().unwrap());
            select(Tracking(1), true);
            let mut view = training::views()[0];
            view.effort = training::Effort::begin(view.live.unwrap(), 1, 2);
            view.live.as_mut().unwrap().stats.tracks[1].points += 4;
            training::set_test_view(0, view);
            select(Bonus, false);
            shot_to(&dir, "menu-fitness-tracking");
            go_back(&mut MENU.lock().unwrap());
            go_back(&mut MENU.lock().unwrap());
            select(Attributes, true);
            shot_to(&dir, "menu-fitness-attributes");
            training::set_test_view(0, old);
        }
        {
            use crate::padmenu::Family;
            go_to(&mut MENU.lock().unwrap(), None, Row::Section(0));
            let mut frame = prepare_menu_frame(1080);
            for (name, family) in [("ps", Family::Ps), ("xbox", Family::XInput), ("switch", Family::Nintendo)] {
                frame.prompts = Some(pad_footer::Prompts::new(family, &MENU.lock().unwrap(), &[]));
                save_frame(&dir, &format!("menu-pad-{name}"), &frame);
            }
            go_to(&mut MENU.lock().unwrap(), Some(54), Row::Action(287));
            let mut frame = prepare_menu_frame(1080);
            frame.prompts = Some(pad_footer::Prompts::new(Family::Ps, &MENU.lock().unwrap(), &[]));
            save_frame(&dir, "menu-pad-settings", &frame);
        }
        crate::scene::tests::preview();
        let pages: &[(&str, Option<usize>, Row)] = &[
            ("scene-editor", Some(44), Row::Section(45)),
            ("scene-transform", Some(45), Row::Action(249)),
            ("scene-library", Some(46), Row::Action(258)),
            ("menu-root", None, Row::Section(0)),
            ("menu-player", Some(0), Row::Action(26)),
            ("menu-vehicles", Some(1), Row::Section(14)),
            ("menu-controls", Some(17), Row::Action(72)),
            ("menu-garage", Some(14), Row::Action(71)),
            ("menu-police", Some(2), Row::Action(23)),
            ("menu-teleport", Some(3), Row::Action(9)),
            ("menu-locations", Some(32), Row::Action(212)),
            ("menu-weapons", Some(4), Row::Section(29)),
            ("menu-loadouts", Some(29), Row::Action(165)),
            ("menu-money", Some(5), Row::Action(13)),
            ("menu-world", Some(6), Row::Section(23)),
            ("menu-atmosphere", Some(26), Row::Action(41)),
            ("menu-esp", Some(23), Row::Action(55)),
            ("menu-population", Some(21), Row::Action(TOGGLE + 5)),
            ("menu-chaos", Some(53), Row::Action(73)),
            ("menu-profiles", Some(51), Row::Action(65)),
            ("menu-spawned", Some(52), Row::Action(4)),
            ("menu-input", Some(55), Row::Action(211)),
            ("menu-recording", Some(56), Row::Action(116)),
            ("menu-police-behaviour", Some(57), Row::Action(135)),
            ("menu-suspects", Some(58), Row::Action(52)),
            ("menu-nearby-outfits", Some(59), Row::Action(57)),
            ("menu-npc-clothes", Some(33), Row::Action(179)),
            ("menu-people", Some(7), Row::Section(35)),
            ("menu-bodyguards", Some(35), Row::Action(47)),
            ("menu-npc-inspector", Some(30), Row::Action(169)),
            ("menu-character", Some(8), Row::Action(76)),
            ("menu-clothes", Some(19), Row::Action(176)),
            ("menu-radio", Some(9), Row::Action(125)),
            ("menu-settings", Some(10), Row::Section(54)),
            ("menu-appearance", Some(54), Row::Action(187)),
            ("menu-about", Some(42), Row::Action(213)),
            ("menu-hotkeys", Some(24), Row::Action(92)),
            ("menu-hotkeys-player", Some(36), Row::Action(155)),
            ("menu-protections", Some(11), Row::Action(TOGGLE + 19)),
            ("menu-movement", Some(12), Row::Action(43)),
            ("menu-camera-hud", Some(13), Row::Action(TOGGLE + 44)),
            ("menu-tuning", Some(15), Row::Action(33)),
            ("menu-library", Some(28), Row::Action(127)),
        ];
        for &(name, section, ref row) in pages {
            go_to(&mut MENU.lock().unwrap(), section, row.clone());
            shot_to(&dir, name);
        }

        // Global search preview
        {
            let mut m = MENU.lock().unwrap();
            go_to(&mut m, Some(0), Row::Action(26));
            start_search(&mut m);
            set_search(&mut m, "heal".into());
        }
        shot_to(&dir, "menu-search");
        let mut frame = prepare_menu_frame(1080);
        frame.prompts = Some(pad_footer::Prompts::new(crate::padmenu::Family::Ps, &MENU.lock().unwrap(), &[]));
        save_frame(&dir, "menu-pad-search", &frame);
        end_search(&mut MENU.lock().unwrap());

        // Location search preview (Teleport > Locations > Find Location)
        {
            let mut m = MENU.lock().unwrap();
            go_to(&mut m, Some(32), Row::Action(212));
            m.at = Some(Kind::Place);
            m.path.clear();
            m.in_recent = false;
            m.sel.push(0);
            rebuild(&mut m);
            start_search(&mut m);
            set_search(&mut m, "vice".into());
        }
        shot_to(&dir, "menu-locations-search");
        end_search(&mut MENU.lock().unwrap());

        // Catalog search preview (Spawn Vehicle with real shipped models)
        {
            let mut m = MENU.lock().unwrap();
            go_to(&mut m, Some(1), Row::Action(2));
            m.at = Some(Kind::Vehicle);
            m.path.clear();
            m.in_recent = false;
            m.sel.push(0);
            rebuild(&mut m);
        }
        shot_to(&dir, "menu-vehicles-catalog");
        {
            let mut m = MENU.lock().unwrap();
            m.path.push("Supercars".into());
            m.sel.push(0);
            rebuild(&mut m);
            if let Some(at) = m.rows.iter().position(|r| matches!(r, Row::Leaf(_))) {
                *m.sel.last_mut().unwrap() = at;
            }
        }
        shot_to(&dir, "menu-vehicle-preview");
        let corner = CORNER.swap(1, Ordering::Relaxed);
        THEME.store(4, Ordering::Relaxed);
        *POINTER.lock().unwrap() = Some((270, 74 + 6 * 38 + 16));
        shot_to(&dir, "menu-vehicle-hover");
        *POINTER.lock().unwrap() = None;
        CORNER.store(corner, Ordering::Relaxed);
        THEME.store(0, Ordering::Relaxed);

        // People catalog preview (with inline Search bar + real shipped ped groups)
        {
            let mut m = MENU.lock().unwrap();
            go_to(&mut m, Some(7), Row::Action(45));
            m.at = Some(Kind::Person);
            m.path.clear();
            m.in_recent = false;
            m.sel.push(0);
            rebuild(&mut m);
        }
        shot_to(&dir, "menu-people-catalog");

        // 2) Theme showcase: all 7 palettes on Settings > Appearance > Theme + 7 thematic submenu pairings
        for (idx, pal) in THEMES.iter().enumerate() {
            THEME.store(idx, Ordering::Relaxed);
            go_to(&mut MENU.lock().unwrap(), Some(54), Row::Action(187));
            let slug = pal.name.to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-").replace("--", "-");
            shot_to(&themes_dir, &format!("theme-{idx}-{slug}"));
        }

        let themed_submenus: &[(usize, &str, Option<usize>, Row)] = &[
            (0, "showcase-obsidian-mint-root", None, Row::Section(0)),
            (1, "showcase-abyssal-teal-atmosphere", Some(26), Row::Action(41)),
            (2, "showcase-emerald-carbon-esp", Some(23), Row::Action(55)),
            (3, "showcase-arctic-slate-controls", Some(17), Row::Action(72)),
            (4, "showcase-vice-neon-radio", Some(9), Row::Action(125)),
            (5, "showcase-gilded-noir-money", Some(5), Row::Action(13)),
            (6, "showcase-crimson-steel-police", Some(2), Row::Action(23)),
        ];
        for &(theme_idx, name, section, ref row) in themed_submenus {
            THEME.store(theme_idx, Ordering::Relaxed);
            go_to(&mut MENU.lock().unwrap(), section, row.clone());
            shot_to(&themes_dir, name);
        }

        THEME.store(prev_theme, Ordering::Relaxed);
    }

    fn veh(name: &str, hash: u64) -> Entry {
        Entry { name: name.into(), hash, size: 4.0, path: vec!["Supercars & Exotics".into(), name.into()] }
    }

    #[test]
    fn police_rows_sit_after_emergency_and_search_as_police() {
        let found = vec![
            crate::vehicles::Discovered { name: "Rescue Truck".into(), hash: 0x0bb9_fdef_c4bd_e3db, size: 7.4, category: "Emergency", class: 6, joaat: 0 },
            crate::vehicles::Discovered { name: "Local Saloon".into(), hash: 0xe72c_8698_3fef_4c16, size: 5.33, category: "Other", class: 10, joaat: 0 },
        ];
        let entries = vehicle_entries(found);
        let police: Vec<_> = entries.iter().filter(|e| e.path.first().map(String::as_str) == Some("Police")).collect();
        let patrol = police.iter().find(|e| e.hash == 0xe72c_8698_3fef_4c16).unwrap();
        assert!((patrol.size - 5.33).abs() < 0.01);
        let label = patrol.name.clone();
        let other = police.iter().find(|e| e.hash == 0xbf0a_70c5_2349_c98f).unwrap().name.clone();
        let emergency_at = entries.iter().rposition(|e| e.path.first().map(String::as_str) == Some("Emergency")).unwrap();
        let police_at = entries.iter().position(|e| e.path.first().map(String::as_str) == Some("Police")).unwrap();
        assert_eq!(police_at, emergency_at + 1);
        let riot: Vec<_> = entries.iter().filter(|e| e.hash == 0x0bb9_fdef_c4bd_e3db).collect();
        assert_eq!(riot.len(), 2);
        assert_ne!(riot[0].path[0], riot[1].path[0]);

        let mut m = Menu { open: true, at: Some(Kind::Vehicle), ..Menu::default() };
        m.cats[Kind::Vehicle as usize] = entries;
        let hits = remote_results(&mut m, "police");
        assert!(hits.contains(&label), "{hits}");
        assert!(hits.contains(&other), "{hits}");
        let cop = remote_results(&mut m, "cop");
        assert!(cop.contains(&label), "{cop}");
        let by_name = remote_results(&mut m, "police saloon");
        assert!(by_name.contains(&label), "{by_name}");
        assert!(!by_name.contains(&other), "{by_name}");
        let by_label = remote_results(&mut m, &label);
        assert!(by_label.contains(&label), "{by_label}");
    }

    #[test]
    fn search_buffers_preserve_unicode_and_reset_between_rows() {
        let mut buf = String::new();
        for text in ["LONG NAME", "X", "ΟΣ", "İ", "", "Beach"] {
            search_lowercase(&mut buf, text);
            assert_eq!(buf, text.to_lowercase());
        }
        let mut m = Menu { open: true, at: Some(Kind::Vehicle), ..Menu::default() };
        let mut jet = veh("Blue One", 1);
        jet.path[0] = "Aircraft".into();
        m.cats[Kind::Vehicle as usize] = vec![jet, veh("Blue", 2), veh("Blue Jet", 3)];
        assert_eq!(remote_results(&mut m, "blue jet"), "> Blue Jet | Blue One");
    }

    #[test]
    fn catalog_search_returns_catalog_names_in_rank_order() {
        let mut m = Menu { open: true, at: Some(Kind::Vehicle), ..Menu::default() };
        let mut by_group = veh("Test A", 1);
        by_group.path[0] = "Élite".into();
        m.cats[Kind::Vehicle as usize] = vec![by_group, veh("Élite B", 2)];
        assert_eq!(remote_results(&mut m, "élite"), "> Élite B | Test A");
        assert!(m.index.is_empty());
        end_search(&mut m);
        m.at = None;
        m.open = false;
        assert!(remote_results(&mut m, "No Rain").contains("Rain"));
        assert!(m.search.is_none());
    }

    #[test]
    fn weapon_list_browses_and_searches_unique_presets() {
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let mut m = Menu { open: true, ..Default::default() };
        m.cats[Kind::Weapon as usize] = weapon_entries();
        go_to(&mut m, Some(4), Row::Action(WEAPON_LIST));
        assert!(opens_page(&m.rows[*m.sel.last().unwrap()]));
        assert!(activate(&g, &mut m, Row::Action(WEAPON_LIST), false).is_none());
        assert!(matches!(m.rows.get(1), Some(Row::Group(label, 130)) if label == "Unique Weapons"));
        let unique = m.rows[1].clone();
        assert!(activate(&g, &mut m, unique, false).is_none());
        assert!(matches!(m.rows.as_slice(), [Row::Group(_, 28), Row::Group(_, 2), Row::Group(_, 100)]));
        #[cfg(bundled_lists)]
        {
            assert_eq!(remote_results(&mut m, "legendary bushcraft cursed"), "> Cursed Knife");
            assert_eq!(remote_results(&mut m, "shop duke 1922"), "> The Silver 1922");
        }
        #[cfg(not(bundled_lists))]
        {
            assert_eq!(remote_results(&mut m, "legendary outdoor custom 1"), "> Outdoor knife / custom 1");
            assert_eq!(remote_results(&mut m, "shop pistol 1922"), "> 1922 pistol / shop 1");
        }
        assert!(search_key(&g, &mut m, Some(Key::Move(4))).is_none());
        assert_eq!(activation_key(&m, Some(Key::RunRepeat(4))), None);
        assert!(search_key(&g, &mut m, Some(Key::Move(4))).is_some());
        assert!(m.confirm_weapon.is_none());
        assert!(search_key(&g, &mut m, Some(Key::Move(5))).is_some());
        end_search(&mut m);
        go_back(&mut m);
        go_back(&mut m);
        assert!(m.at.is_none() && m.section == Some(4));
    }

    #[test]
    fn place_search_matches_name_and_region() {
        let mut m = Menu { open: true, at: Some(Kind::Place), ..Menu::default() };
        m.cats[Kind::Place as usize] = vec![
            Entry { name: "Airfield".into(), hash: 0, size: 0.0, path: vec!["Counties & Wilderness".into(), "Airfield".into()] },
            Entry { name: "Vice Beach Pier".into(), hash: 1, size: 0.0, path: vec!["Vice City".into(), "Vice Beach Pier".into()] },
            Entry { name: "Beach Club".into(), hash: 2, size: 0.0, path: vec!["Vice Beach".into(), "Beach Club".into()] },
        ];
        assert_eq!(remote_results(&mut m, "airfield"), "> Airfield");
        assert_eq!(remote_results(&mut m, "wilderness"), "> Airfield");
        assert_eq!(remote_results(&mut m, "vice"), "> Vice Beach Pier | Beach Club");
        end_search(&mut m);
    }

    #[test]
    fn search_batch_preserves_order_limits_and_controls() {
        let mut m = Menu::default();
        for stop in [Key::Move(5), Key::Bksp, Key::Esc, Key::Tab, Key::Jump(1)] {
            let queue = Mutex::new([Key::Char('猫'), stop, Key::Char('z')].map(QueuedKey::new).into());
            m.search = None;
            set_search(&mut m, String::new());
            append_search(&mut m, 'a', Some(&queue));
            assert_eq!(m.search.as_ref().unwrap().text, "a猫");
            assert_eq!(queue.into_inner().unwrap().into_iter().map(|k| k.0).collect::<Vec<_>>(), [stop, Key::Char('z')]);
        }
        let queue = Mutex::new("bcdef".chars().map(|c| QueuedKey::new(Key::Char(c))).collect());
        set_search(&mut m, String::new());
        append_search(&mut m, 'a', Some(&queue));
        assert_eq!(m.search.as_ref().unwrap().text, "abcd");
        set_search(&mut m, "x".repeat(39));
        append_search(&mut m, 'y', Some(&queue));
        assert_eq!(m.search.unwrap().text.len(), 40);
        assert_eq!(queue.into_inner().unwrap().len(), 2);
    }

    #[test]
    fn controller_weapon_search_separates_editing_from_confirmed_swaps() {
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let mut m = Menu { at: Some(Kind::Weapon), pad_picker: Some(0), ..Menu::default() };
        m.cats[Kind::Weapon as usize] = weapon_entries();
        m.search = Some(Search { text: String::new(), hits: vec![0, 1], sel: 0, cat: m.at });
        for key in [Key::Move(4), Key::SlideRepeat(true)] {
            assert!(search_key(&g, &mut m, Some(key)).is_none());
            assert!(m.confirm_weapon.is_none());
        }
        assert_eq!(m.pad_picker, Some(2));
        assert!(search_key(&g, &mut m, Some(Key::Move(2))).is_none());
        assert!(m.pad_weapon_results);
        assert_eq!(m.search.as_ref().unwrap().sel, 0);
        assert!(search_key(&g, &mut m, Some(Key::Move(4))).is_none());
        assert_eq!(m.confirm_weapon.unwrap().0, 0);
        assert!(search_key(&g, &mut m, Some(Key::SlideRepeat(true))).is_none());
        assert!(search_key(&g, &mut m, Some(Key::Move(2))).is_none());
        assert!(m.confirm_weapon.is_none());
        assert!(search_key(&g, &mut m, Some(Key::Move(4))).is_none());
        assert_eq!(m.confirm_weapon.unwrap().0, 1);
        // Inspect jobs without running any inventory operations.
        assert!(search_key(&g, &mut m, Some(Key::Move(4))).is_some());
        assert!(m.confirm_weapon.is_none());
        assert!(search_key(&g, &mut m, Some(Key::Move(3))).is_none());
        assert!(!m.pad_weapon_results);
        assert_eq!(m.pad_picker, Some(2));
        assert!(search_key(&g, &mut m, Some(Key::Move(4))).is_none());
        assert_eq!(m.pad_picker, Some(3));
    }

    #[test]
    fn bank_entry_requires_explicit_submit() {
        let mut m = Menu { rows: vec![Row::Action(281)], sel: vec![0], ..Menu::default() };
        assert_eq!(activation_key(&m, Some(Key::RunRepeat(5))), None);
        m.renaming = Some((usize::MAX, String::new()));
        for vk in [0x31, 0x62, 0x33, 0x34, 0x08, 0x35] {
            assert_eq!(bank_key(&mut m, key_of(vk, true)), None);
        }
        assert_eq!(bank_key(&mut m, Some(Key::Move(4))), None);
        assert_eq!(bank_key(&mut m, Some(Key::Move(5))), Some(1235));
        assert_eq!(bank_key(&mut m, Some(Key::Move(5))), None);
        for bad in ["0", "1000000000", ""] {
            m.renaming = Some((usize::MAX, bad.into()));
            assert_eq!(bank_key(&mut m, Some(Key::Move(5))), None);
            assert!(m.renaming.is_some());
            assert_eq!(bank_key(&mut m, Some(Key::Esc)), None);
            assert!(m.renaming.is_none());
        }
    }

    #[test]
    fn backspace_repeats_stop_at_empty_and_fresh_presses_back_out() {
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let mut m = Menu { open: true, sel: vec![0], ..Menu::default() };
        start_search(&mut m);
        set_search(&mut m, "ab".into());
        search_key(&g, &mut m, Some(Key::Bksp));
        assert_eq!(m.search.as_ref().unwrap().text, "a");
        for _ in 0..100 {
            search_key(&g, &mut m, Some(Key::BkspRepeat));
        }
        assert!(m.search.as_ref().unwrap().text.is_empty());
        search_key(&g, &mut m, Some(Key::Bksp));
        assert!(m.search.is_none() && m.open);
        back_or_close(&mut m);
        assert!(!m.open);
    }

    #[test]
    fn vehicle_catalog_uses_the_scan_not_a_file() {
        let scanned = vec![veh("Plane aabbccdd", 0x9132)];
        let (list, ready) = vehicle_catalog(Some(scanned));
        assert!(ready);
        assert_eq!(list[0].name, "Plane aabbccdd");
        let (list, ready) = vehicle_catalog(None);
        // Only the full workspace starts with a pre-populated vehicle list.
        #[cfg(all(bundled_lists, feature = "shipped"))]
        {
            assert!(ready);
            assert!(!list.is_empty());
        }
        #[cfg(not(all(bundled_lists, feature = "shipped")))]
        {
            assert!(!ready);
            assert!(list.is_empty());
        }
    }

    #[test]
    fn variant_only_targets_the_successfully_placed_car() {
        for msg in ["spawn failed", "static", "unavailable"] {
            let result = SpawnOutcome::Message(msg.into()).variant(|_| panic!("no drivable car"));
            assert_eq!(result, Err(msg.into()));
        }
        let car = crate::spawn::VehicleId { ptr: 123, generation: 456 };
        assert_eq!(SpawnOutcome::Drivable(car).variant(|v| v == car), Ok(true));
    }

    #[test]
    fn favourite_ids_are_stable_and_checked() {
        for row in [Row::Section(1), Row::Action(26), Row::Action(TOGGLE + 3), Row::Build(CARS, 9),
            Row::Build(OUTFITS, 3), Row::Slot(2), Row::Saved(1), Row::Track(0)] {
            let id = pin_id(&row).unwrap();
            assert!(valid_pin(id));
            assert_eq!(pin_id(&pinned_row(id)), Some(id));
        }
        assert!(!valid_pin(usize::MAX));
        assert!(!valid_pin(SUB + SECTIONS.len()));
        assert!(!valid_pin(FAVOURITES));
        for id in [152, 180, 184, 185, 186, 226, 296] {
            assert_eq!(valid_pin(id), !ROOT[id].starts_with("(retired"));
        }
        assert!(pin_id(&Row::Action(FAVOURITES)).is_none());
        assert!(matches!(key_of(0x51, true), Some(Key::Char('q'))));
        assert!(matches!(key_of(0x51, false), Some(Key::Pin)));
    }

    #[test]
    fn profile_controls_need_fresh_presses_for_each_character() {
        let mut m = Menu { sel: vec![0], ..Menu::default() };
        for who in 0..2 {
            m.pick = Some(who + 1);
            rebuild(&mut m);
            assert_eq!(m.rows.len(), profile_menu::ROWS.len());
            for (i, item) in profile_menu::ROWS.into_iter().enumerate() {
                m.sel[0] = i;
                assert!(matches!(m.rows[i], Row::Profile(c, it) if c == who && it == item));
                assert_eq!(activation_key(&m, Some(Key::RunRepeat(5))), None);
                assert_eq!(activation_key(&m, Some(Key::RunRepeat(4))).is_some(), item == ProfileItem::Score);
            }
        }
        m.pick = Some(0);
        rebuild(&mut m);
        assert_eq!(m.rows.len(), 5);
        assert!(m.rows.iter().all(|r| matches!(r, Row::Bond(_))));
    }

    #[test]
    fn held_activation_keys_and_delete_cannot_confirm_actions() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let previous = crate::player::GOD.swap(true, Ordering::Relaxed);
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let held = std::sync::atomic::AtomicU32::new(0);
        for vk in [0x0d, 0x27, 0x65, 0x66, 0x2e] {
            for id in [80, 86, 91, 161, TURN_OFF_ALL_CHEATS, COMPLETE_MISSION] {
                let mut m = Menu { open: true, sel: vec![0], rows: vec![Row::Action(id)], ..Menu::default() };
                let mut confirmed = 0;
                for (i, down) in [true, true, true, false, true, true, false].into_iter().enumerate() {
                    let repeat = activation_repeat(&held, vk, down);
                    if down {
                        let key = keyboard_action(key_of(vk as u16, false).unwrap(), repeat);
                        match activation_key(&m, key) {
                            Some(Key::Delete) => confirmed += usize::from(confirm_build(&mut m, CARS, 0, true)),
                            Some(Key::Move(k)) => {
                                // Count jobs without executing any of them.
                                confirmed += usize::from(activate(&g, &mut m, Row::Action(id), k == 4).is_some());
                            }
                            None => {}
                            other => panic!("unexpected key {other:?}"),
                        }
                    }
                    assert_eq!(confirmed, usize::from(i >= 4), "vk={vk} row={id} event={i}");
                }
            }
        }
        crate::player::GOD.store(previous, Ordering::Relaxed);
        let mut m = Menu { sel: vec![0], ..Menu::default() };
        for row in [Row::Car(0), Row::Build(CARS, 0), Row::Build(OUTFITS, 0), Row::Action(86), Row::Action(161), Row::Action(COMPLETE_MISSION)] {
            m.rows = vec![row];
            for k in [4, 5] {
                assert_eq!(activation_key(&m, Some(Key::RunRepeat(k))), None);
            }
        }
        assert!(activate(&g, &mut m, Row::Action(80), false).is_none());
        assert!(activate(&g, &mut m, Row::Action(91), false).is_none());
        go_back(&mut m);
        assert!(activate(&g, &mut m, Row::Action(91), false).is_none());
    }

    #[test]
    fn skip_checkpoint_consumes_one_timed_tap_in_favourites() {
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let mut m = Menu { open: true, slots: true, book: FAVOURITES,
            rows: vec![Row::Action(62)], sel: vec![0], ..Menu::default() };
        let pressed = std::time::Instant::now();
        let tap = QueuedKey(Key::Move(5), pressed);
        m.activation_pressed = tap.activation_time();
        assert_eq!(m.activation_pressed, Some(pressed));
        assert!(activate(&g, &mut m, Row::Action(62), false).is_some());
        assert!(m.activation_pressed.is_none());
        assert!(activate(&g, &mut m, Row::Action(62), false).is_none());
        for held in [Key::RunRepeat(5), Key::PadRepeat(4, pressed)] {
            assert_eq!(QueuedKey::new(held).activation_time(), None);
        }
    }

    #[test]
    fn skip_checkpoint_search_click_needs_a_fresh_timestamp() {
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let mut m = Menu { open: true, ..Menu::default() };
        m.index.push(Found { section: Some(22), row: Row::Action(62), hay: "skip".into(), sec: String::new() });
        m.search = Some(Search { text: "skip".into(), hits: vec![0], sel: 0, cat: None });
        let spot = Spot { l: 0, t: 0, r: 400, b: 36, at: 0, search: true, back: false, slider_track: None };
        m.activation_pressed = Some(std::time::Instant::now());
        assert!(matches!(pointer_click(&g, &mut m, spot.clone(), 40), Some(Some(_))));
        assert!(matches!(pointer_click(&g, &mut m, spot, 40), Some(None)));
    }

    #[test]
    fn reveal_and_bulk_disable_require_uninterrupted_selection() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let previous = crate::player::GOD.swap(true, Ordering::Relaxed);
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        for (id, section, seconds) in [(161, 6, 4), (TURN_OFF_ALL_CHEATS, 10, 3), (COMPLETE_MISSION, 22, 4)] {
            let mut m = Menu { open: true, ..Menu::default() };
            let arm = |m: &mut Menu| {
                assert!(activate(&g, m, Row::Action(id), false).is_none());
                assert_eq!(m.status, confirmation_prompt(id));
                assert_eq!(m.confirm_settings.unwrap().0, id);
            };
            go_to(&mut m, Some(section), Row::Action(id));
            arm(&mut m);
            m.confirm_settings.as_mut().unwrap().1 -= std::time::Duration::from_secs(seconds);
            arm(&mut m);
            go_back(&mut m);
            assert!(m.confirm_settings.is_none());
            go_to(&mut m, Some(section), Row::Action(id));
            arm(&mut m);
            start_search(&mut m);
            assert!(m.confirm_settings.is_none());
            m.index = [id, 181].into_iter().map(|action| Found {
                section: Some(section), row: Row::Action(action), hay: "test".into(), sec: String::new(),
            }).collect();
            set_search(&mut m, "test".into());
            let spot = Spot { l: 0, t: 0, r: 400, b: 36, at: 0, search: true, back: false, slider_track: None };
            arm(&mut m);
            search_key(&g, &mut m, Some(Key::Move(2)));
            search_key(&g, &mut m, Some(Key::Move(1)));
            arm(&mut m);
            let field = Spot { at: usize::MAX, ..spot.clone() };
            assert!(matches!(pointer_click(&g, &mut m, field, 40), Some(None)));
            arm(&mut m);
            let slider = Spot { at: 1, slider_track: Some((200, 264)), ..spot.clone() };
            // Drop the adjustment and confirmation jobs. No game calls run.
            assert!(matches!(pointer_click(&g, &mut m, slider, 210), Some(Some(_))));
            assert!(m.confirm_settings.is_none());
            assert!(matches!(pointer_click(&g, &mut m, spot.clone(), 40), Some(None)));
            assert!(matches!(pointer_click(&g, &mut m, spot, 40), Some(Some(_))));
            assert!(m.confirm_settings.is_none());
            arm(&mut m);
            end_search(&mut m);
            assert!(m.confirm_settings.is_none());
            arm(&mut m);
            close_menu(&mut m);
            assert!(m.confirm_settings.is_none());
            assert!(activate(&g, &mut m, Row::Action(id), false).is_none());
            assert!(m.confirm_settings.is_none());
        }
        crate::player::GOD.store(previous, Ordering::Relaxed);
    }

    #[test]
    fn scene_confirmation_requires_a_fresh_press() {
        let mut m = Menu::default();
        m.sel = vec![0];
        for i in [240, 241, 242, 243, 259, 260, 261, 262, 264, 266] {
            m.rows = vec![Row::Action(i)];
            for k in [4, 5] {
                assert!(activation_key(&m, Some(Key::RunRepeat(k))).is_none());
                assert!(matches!(activation_key(&m, Some(Key::Move(k))), Some(Key::Move(_))));
            }
        }
        m.rows = vec![Row::Action(249)];
        assert!(matches!(activation_key(&m, Some(Key::RunRepeat(4))), Some(Key::Move(4))));
    }

    #[test]
    fn unnamed_world_entries_keep_their_full_spawn_id() {
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        for kind in [Kind::Prop, Kind::Building] {
            let mut m = Menu { section: Some(6), at: Some(kind), sel: vec![0], ..Default::default() };
            let hash = 0x1122_3344_5566_7788;
            let model = crate::props::WorldModel { hash, name: String::new(), dims: [1., 2., 3.], named: false };
            m.cats[kind as usize] = world_entries(vec![model], kind == Kind::Building);
            rebuild(&mut m);
            assert!(matches!(m.rows.last(), Some(Row::Leaf(0))));
            assert_eq!(m.cats[kind as usize][0].hash, hash);
            assert!(activate(&g, &mut m, Row::Leaf(0), false).is_some());
        }
    }

    #[test]
    fn editor_navigation_and_search_preserve_catalog_scope() {
        assert_eq!(chain(44), [6,44]);
        assert_eq!(chain(45), [6,44,45]);
        assert_eq!(chain(46), [6,44,46]);
        let mut m=Menu::default();
        go_to(&mut m,Some(44),Row::Section(45));
        assert!(matches!(m.rows[*m.sel.last().unwrap()],Row::Section(45)));
        assert!(opens_page(&Row::Action(236)) && opens_page(&Row::Action(237)));
        assert!(valid_pin(SUB+44));
        assert!(valid_pin(266));
        assert!(SECTIONS[6].2.contains(&0) && SECTIONS[6].2.contains(&1));
        go_back(&mut m);
        assert_eq!(m.section,Some(6));
        go_back(&mut m);
        assert!(m.section.is_none());
    }

    #[test]
    fn fitness_pages_preserve_character_and_back_navigation() {
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let mut m = Menu::default();
        for i in 289..=291 {
            go_to(&mut m, Some(60), Row::Action(i));
            let depth = m.sel.len();
            assert_eq!(chain(60), [8,60]);
            assert!(activate(&g, &mut m, Row::Action(i), false).is_none());
            assert_eq!(m.pick,Some(i-289+3));
            assert_eq!(m.sel.len(),depth+1);
            if i != 291 {
                use training_menu::Item::{Attributes, Library, Progress, Skill, Tools, Tracking};
                for item in [Progress, Attributes, Library, Tools] {
                    let n = m.rows.iter().position(|r| matches!(r, Row::Training(it) if *it == item)).unwrap();
                    *m.sel.last_mut().unwrap() = n;
                    let row = m.rows[n].clone();
                    assert!(activate(&g, &mut m, row, true).is_none());
                    assert_eq!(*m.sel.last().unwrap(),0);
                    if item == Progress {
                        for child in [Skill(0), Skill(1), Skill(2), Tracking(0), Tracking(1)] {
                            let at = m.rows.iter().position(|r| matches!(r, Row::Training(it) if *it == child)).unwrap();
                            *m.sel.last_mut().unwrap() = at;
                            assert!(activate(&g, &mut m, Row::Training(child), true).is_none());
                            assert_eq!(*m.sel.last().unwrap(),0);
                            go_back(&mut m);
                            assert_eq!(*m.sel.last().unwrap(),at);
                        }
                    }
                    go_back(&mut m);
                    assert_eq!(*m.sel.last().unwrap(),n);
                    assert_eq!(m.pick, Some(i-289+3));
                }
            }
            go_back(&mut m);
            assert_eq!(m.sel.len(),depth);
            assert!(m.pick.is_none());
            assert_eq!(pin_id(&m.rows[*m.sel.last().unwrap()]),Some(i));
        }
    }

    #[test]
    fn regrouped_pages_preserve_search_pins_and_back_navigation() {
        let mut m = Menu::default();
        let index = build_index(&m);
        for (query, page, action) in [
            ("settings theme", 54, 187), ("people clothes gender", 33, 179),
            ("fix vehicle", 1, 30), ("player run speed", 12, 164),
            ("world reveal map", 6, 161), ("character relationship", 51, 50),
            ("jason cardio", 60, 289), ("lucia workouts", 60, 290), ("compare characters", 60, 291),
        ] {
            assert!(index.iter().any(|f| f.section == Some(page) && matches!(f.row, Row::Action(i) if i == action)
                && rank(&f.hay, &f.sec, query).is_some()), "{query}");
            go_to(&mut m, Some(page), pinned_row(action));
            assert_eq!(pin_id(&m.rows[*m.sel.last().unwrap()]), Some(action));
            for k in chain(page).into_iter().rev() {
                go_back(&mut m);
                assert_eq!(pin_id(&m.rows[*m.sel.last().unwrap()]), Some(SUB + k));
            }
        }
        for row in [Row::Section(52), Row::Action(4), Row::Action(11), Row::Action(161)] {
            m.rows = vec![row];
            m.sel = vec![0];
            assert_eq!(activation_key(&m, Some(Key::RunRepeat(5))), None);
        }
    }

    #[test]
    fn quick_menu_and_collection_navigation() {
        let mut m = Menu::default();
        open_quick(&mut m);
        assert!(m.slots && m.book == FAVOURITES && m.sel.len() == 2);
        go_back(&mut m);
        assert!(!m.slots && m.sel.len() == 1);
        assert!(matches!(m.rows[m.sel[0]], Row::Action(FAVOURITES)));
        assert!(!confirm_build(&mut m, CARS, 1, true));
        assert!(!confirm_build(&mut m, OUTFITS, 1, true));
        assert!(!confirm_build(&mut m, OUTFITS, 1, false));
        assert!(confirm_build(&mut m, OUTFITS, 1, false));
        assert!(!confirm_build(&mut m, OUTFITS, 1, false));
    }

    #[test]
    fn active_effects_page_navigation_pins_and_repeat_guard() {
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let mut m = Menu::default();
        go_to(&mut m, None, Row::Action(ACTIVE_EFFECTS));
        assert!(activate(&g, &mut m, Row::Action(ACTIVE_EFFECTS), false).is_none());
        assert!(m.slots && m.book == ACTIVE_EFFECTS && m.sel.len() == 2);
        go_back(&mut m);
        assert!(!m.slots && m.sel.len() == 1);
        assert!(matches!(m.rows[m.sel[0]], Row::Action(ACTIVE_EFFECTS)));

        assert!(pin_id(&Row::Action(ACTIVE_EFFECTS)).is_none());
        assert!(!valid_pin(ACTIVE_EFFECTS));
        assert_eq!(pin_id(&Row::Action(TURN_OFF_ALL_CHEATS)), Some(TURN_OFF_ALL_CHEATS));
        assert!(valid_pin(TURN_OFF_ALL_CHEATS));

        for row in [
            Row::Action(ACTIVE_EFFECTS),
            Row::Action(TURN_OFF_ALL_CHEATS),
            Row::Active(crate::active_effects::Effect::GodMode),
        ] {
            m.rows = vec![row];
            m.sel = vec![0];
            assert_eq!(activation_key(&m, Some(Key::RunRepeat(5))), None);
        }
    }

    #[test]
    fn sections_nest_and_keep_every_row() {
        let old = [26, 29, 51, 28, TOGGLE + 3, TOGGLE + 16, 164, TOGGLE + 33, TOGGLE + 29, TOGGLE + 35, TOGGLE + 36, TOGGLE + 23, 43, 83, 84, 76, 77, 78, TOGGLE + 38, TOGGLE + 39, 81, 82, 50, 65, 79, TOGGLE + 19, TOGGLE + 20, TOGGLE + 4, TOGGLE + 1, TOGGLE + 18, TOGGLE + 2, 49, 27, TOGGLE, TOGGLE + 10, TOGGLE + 37, TOGGLE + 24, 23, 24, 25, TOGGLE + 9, TOGGLE + 17, 52, TOGGLE + 26, 64, 45, 46, 44, 63, 47, 66, 48, 61, 57, 58, 59, 54, 2, 10, 3, 40, 67, 68, 69, 70, TOGGLE + 31, 4, 11, 71, 72, 34, 20, 21, 32, 30, 36, 37, 38, TOGGLE + 21, TOGGLE + 11, TOGGLE + 12, TOGGLE + 7, TOGGLE + 13, 39, 19, 33, 14, 15, 18, 16, 17, 12, 55, 56, 41, TOGGLE + 22, 31, TOGGLE + 15, TOGGLE + 14, TOGGLE + 5, TOGGLE + 6, TOGGLE + 34, 75, 73, 74, 0, 1, 53, 62, TOGGLE + 28, TOGGLE + 27, 9, 5, 6, 7, 13, TOGGLE + 30, 35, 60];
        let all: Vec<usize> = SECTIONS.iter().flat_map(|x| x.2.iter().copied()).collect();
        assert!([85, 86, 87, 88, 89, 92, 93, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 111, 112, 113, 114, 115, 116, 183, 187, 161, 162, 163, 164, TOGGLE + 40, TOGGLE + 41].iter().all(|i| all.contains(i)));
        assert!(old.iter().all(|i| *i == TOGGLE + crate::toggles::NO_RAIN || all.contains(i)));
        assert!(!all.contains(&(TOGGLE + crate::toggles::NO_RAIN)));
        assert_eq!(all.iter().filter(|&&i| i == 141).count(), 1);
        assert!((0..TOP).all(|k| parent(k).is_none()));
        let mut order = MAIN_ORDER;
        order.sort_unstable();
        assert_eq!(order, std::array::from_fn(|i| i));
        assert!(MAIN_ORDER.iter().all(|&k| SECTIONS[k].2.len() <= MAX_ROWS));
        for k in TOP..SECTIONS.len() {
            if k == 50 && SECTIONS[k].2.is_empty() {
                assert!(!valid_pin(SUB + k) && parent(k).is_none());
                continue;
            }
            assert_eq!(all.iter().filter(|&&i| i == SUB + k).count(), 1);
            assert!(valid_pin(SUB + k) && chain(k)[0] < TOP);
        }
        assert_eq!(chain(15), [1, 15]);
        assert_eq!(SECTIONS[15].0, "Performance & Repair");
        assert_eq!((SECTIONS[MONEY].0, SECTIONS[24].0, parent(24)), ("Money", "Hotkeys", Some(10)));
        assert_eq!((SECTIONS[1].0, SECTIONS[2].0), ("Vehicles", "Police"));
        assert_eq!((SECTIONS[9].0, SECTIONS[10].0, parent(10)), ("Radio", "Settings", None));
        assert_eq!((SECTIONS[26].0, chain(26)), ("Weather & Time", vec![6, 26]));
        assert_eq!((SECTIONS[27].0, chain(27)), ("Playback", vec![9, 27]));
        assert_eq!((SECTIONS[28].0, chain(28)), ("Music Library", vec![9, 28]));
        assert_eq!((SECTIONS[34].0, chain(34)), ("Stations", vec![9, 34]));
        assert_eq!((SECTIONS[35].0, chain(35)), ("Bodyguards", vec![7, 35]));
        assert_eq!(OLD_SECTIONS.len(), 28);
        assert_eq!(OLD_RADIO.len(), 3);
        // 131 was Music Only (retired); reused for session-only Repeat.
        assert!((117..=132).all(|i| all.contains(&i)));
        assert!([181, 182].iter().all(|i| all.contains(i)));
        assert!(all.contains(&150));
        assert!((133..=137).all(|i| all.contains(&i)));
        assert!([138, 139, 141, 143, 144].iter().all(|i| all.contains(i)));
        assert!(!all.contains(&140) && !all.contains(&142));
        assert!((145..=149).all(|i| all.contains(&i)));
        assert!((153..=160).all(|i| all.contains(&i)));
        assert!((188..=210).all(|i| all.contains(&i)));
        assert!((165..=178).all(|i| all.contains(&i)));
        assert_eq!(chain(25), [8, 25]);
        assert_eq!(SECTIONS[25].0, "Condition");
        assert_eq!((SECTIONS[29].0, chain(29)), ("Loadouts", vec![4, 29]));
        assert_eq!((SECTIONS[30].0, chain(30)), ("NPC Inspector", vec![7, 30]));
        assert_eq!((SECTIONS[31].0, chain(31)), ("Scenarios", vec![7, 31]));
        assert_eq!((SECTIONS[32].0, chain(32)), ("Known Locations", vec![3, 32]));
        assert_eq!((SECTIONS[33].0, chain(33)), ("NPC Clothes Catalog", vec![7, 30, 33]));
        assert_eq!((SECTIONS[42].0, chain(42)), ("About", vec![10, 42]));
        assert!((213..=219).all(|i| all.contains(&i)));
        assert!(!all.contains(&220));
        assert!(SECTIONS[8].2.contains(&78));
        assert!(SECTIONS[17].2.contains(&72) && !SECTIONS[14].2.contains(&72));
        assert!(SECTIONS[4].2.contains(&(TOGGLE + 37)) && SECTIONS[4].2.contains(&(TOGGLE + 10)));
        assert!(SECTIONS[6].2.contains(&0) && SECTIONS[6].2.contains(&1));
        assert!(SECTIONS[12].2.contains(&164) && SECTIONS[0].2.contains(&148));
        assert_eq!(SECTIONS[6].2.last(), Some(&161));
        assert_eq!(SECTIONS[22].2, [62, COMPLETE_MISSION, TOGGLE + 28, TOGGLE + 27]);
        assert!(SECTIONS[23].2.ends_with(&[CHAMS, CHAMS_TARGETS, CHAMS_VISIBLE_COLOUR, CHAMS_VISIBLE_BRIGHTNESS, CHAMS_WALL_COLOUR, CHAMS_WALL_BRIGHTNESS, CHAMS_EMISSION, CHAMS_EMISSION_STRENGTH]));
        assert!(SECTIONS[23].2.len() <= MAX_ROWS);
        assert!(slider(CHAMS).is_none());
        assert!(valid_pin(CHAMS_EMISSION) && slider(CHAMS_EMISSION).is_none());
        assert!(valid_pin(CHAMS_EMISSION_STRENGTH) && matches!(slider(CHAMS_EMISSION_STRENGTH), Some((Some(0..=10), 11))));
        assert!(valid_pin(CHAMS_TARGETS) && matches!(slider(CHAMS_TARGETS), Some((Some(0..=4), 5))));
        assert_eq!(crate::esp::chams::TARGETS[4], "Partner & Enemies");
        assert!((CHAMS_VISIBLE_COLOUR..=CHAMS_WALL_BRIGHTNESS).all(|id| valid_pin(id) && slider(id).is_some()));
        assert_eq!(SECTIONS[59].2, [57, 58, 59]);
        assert_eq!(chain(61), [7, 61]);
        assert_eq!(SECTIONS[61].2, [292, 293, 294, 295]);
        assert_eq!(slider(292).unwrap().1, 20);
        assert!((293..=295).all(|i| slider(i).is_none()));
        assert!([47, 54, 168, 169].iter().all(|&i| slider(i).is_some()));
        assert!([43, TOGGLE + 5, TOGGLE + 6, TOGGLE + 43, 41, 55, 56, 46, 66, 83, 84, 52, 31, 12, 64].iter().all(|i| all.contains(i) || *i == 42));
        assert_eq!(chain(51), [8, 51]);
        assert_eq!(SECTIONS[51].2, [50, 65, 79]);
        assert!([50, 65, 79].iter().all(|i| !SECTIONS[MONEY].2.contains(i)));
        assert_eq!((step1(0, 4, true), step1(0, 4, false), step1(4, 4, true), step1(1, 4, false), step1(3, 4, false)), (1, 4, 1, 4, 2));
        assert!(slider(29).is_none() && slider(31) == Some((Some(0), 5)));
        assert_eq!(dim_reason(29, &Here::default()), Some("full"));
        assert_eq!(dim_reason(9, &Here::default()), Some("no waypoint"));
        assert_eq!(dim_reason(67, &Here::default()), Some("in car"));
    }

    #[test]
    fn themes_cycle_and_render() {
        let _g = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let prev = THEME.load(Ordering::Relaxed);
        THEME.store(0, Ordering::Relaxed);
        assert_eq!(theme().name, "Obsidian & Mint");
        for i in 1..=THEMES.len() {
            let msg = step_theme(true);
            assert!(msg.contains(THEMES[i % THEMES.len()].name));
        }
        assert_eq!(THEME.load(Ordering::Relaxed), 0);
        let msg = step_theme(false);
        assert!(msg.contains(THEMES[THEMES.len() - 1].name));
        THEME.store(0, Ordering::Relaxed);

        if let Ok(dir) = std::env::var("MK_THEME_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            for (idx, pal) in THEMES.iter().enumerate() {
                THEME.store(idx, Ordering::Relaxed);
                go_to(&mut MENU.lock().unwrap(), Some(54), Row::Action(187));
                let (w, h, px) = render(1080).unwrap();
                let rgb: Vec<u8> = px.iter().flat_map(|p| {
                    let a = p >> 24;
                    let c = |sh: u32| (((p >> sh) & 0xff) + 0x48 * (255 - a) / 255) as u8;
                    [c(16), c(8), c(0)]
                }).collect();
                let slug = pal.name.to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-");
                assert!(crate::shot::save(&dir.join(format!("theme-{idx}-{slug}.png")), w as usize, h as usize, &rgb));
            }
        }
        THEME.store(prev, Ordering::Relaxed);
    }

    #[test]
    fn renderer_cache_and_sdf_math() {
        let _g = STATE.lock().unwrap_or_else(|p| p.into_inner());
        // sd_rbox fast sqrt path matches hypot across interior, edge, and corner points.
        for &(px, py) in &[(50.0, 50.0), (10.5, 50.0), (5.0, 5.0), (95.0, 95.0), (0.0, 120.0)] {
            let got = sd_rbox(px, py, 10.0, 10.0, 90.0, 90.0, 12.0);
            let (cx, cy, hw, hh) = (50.0f32, 50.0f32, 28.0f32, 28.0f32);
            let (qx, qy) = ((px - cx).abs() - hw, (py - cy).abs() - hh);
            let want = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - 12.0;
            assert!((got - want).abs() < 1e-4, "sd_rbox mismatch at ({px},{py}): {got} vs {want}");
        }

        // blend_px da==0 fast path sets RGB and alpha directly.
        let mut px_buf = [0u32; 1];
        let mut a_buf = [0u8; 1];
        blend_px(&mut px_buf, &mut a_buf, 0, 0xff4d5e, 0.5);
        assert_eq!(px_buf[0], 0xff4d5e);
        assert_eq!(a_buf[0], 128);

        // MenuFrame hash is stable when unchanged and invalidates on theme change; cached render matches.
        let prev = THEME.load(Ordering::Relaxed);
        THEME.store(0, Ordering::Relaxed);
        let h0a = hash_val(&prepare_menu_frame(1080));
        let h0b = hash_val(&prepare_menu_frame(1080));
        assert_eq!(h0a, h0b);
        let (w0, hh0, frame0a) = render(1080).unwrap();
        let (w0b, hh0b, frame0b) = render(1080).unwrap();
        assert_eq!((w0, hh0), (w0b, hh0b));
        assert_eq!(frame0a, frame0b);

        THEME.store(6, Ordering::Relaxed);
        let h6 = hash_val(&prepare_menu_frame(1080));
        assert_ne!(h0a, h6);
        let (_, _, frame6) = render(1080).unwrap();
        assert_ne!(frame0a, frame6);

        THEME.store(prev, Ordering::Relaxed);
        ui_cache_release();
    }

    #[test]
    fn every_toggle_row_has_help() {
        let m = MENU.lock().unwrap_or_else(|p| p.into_inner());
        for k in 0..crate::toggles::NAMES.len() {
            let text = help_en(&m, &Row::Action(TOGGLE + k));
            assert!(!text.is_empty(), "{} has no help text", crate::toggles::NAMES[k]);
        }
    }

    #[test]
    fn keys_cycle_and_skip_the_other() {
        use std::sync::atomic::AtomicU32;
        let (a, b) = (AtomicU32::new(0x7a), AtomicU32::new(0x7b));
        assert_eq!(super::next_key(&a, &b), 0x70);
        assert_eq!(super::next_key(&b, &a), 0x71);
        assert_eq!(super::key_name(0x7b), "F12");
        let (opt, taken) = (AtomicU32::new(0x7b), AtomicU32::new(0x70));
        assert_eq!(super::step_key(&opt, &[&opt, &taken], true, true), 0);
        assert_eq!(super::step_key(&opt, &[&opt, &taken], true, true), 0x71);
        assert_eq!(super::step_key(&opt, &[&opt, &taken], true, false), 0);
    }

    #[test]
    fn global_search_routes_aliases_and_nested_training_controls() {
        let index = crate::lang::english(|| build_index(&Menu::default()));
        let actions = |query: &str| {
            search_hits(index.iter().map(|f| (f.hay.as_str(), f.sec.as_str())), query)
                .into_iter().filter_map(|i| match index[i].row {
                    Row::Action(id) => Some(id),
                    _ => None,
                }).collect::<Vec<_>>()
        };
        let songs = actions("song");
        for id in [121, 124, 125, 126, 127, 150] {
            assert!(songs.contains(&id), "missing song action {id}");
        }
        for id in [32, 62, 210, TOGGLE + 27, TOGGLE + 28, 289, 290] {
            assert!(!songs.contains(&id), "unrelated song action {id}");
        }
        assert_eq!(actions("jam style"), [228]);
        assert_eq!(actions("chams visible"), [CHAMS_VISIBLE_COLOUR, CHAMS_VISIBLE_BRIGHTNESS]);
        for query in ["chams targets", "chams civilians", "chams police", "chams enemies", "chams partner", "chams partner & enemies"] {
            assert_eq!(actions(query), [CHAMS_TARGETS], "{query}");
        }
        assert_eq!(actions("chams occluded"), [CHAMS_WALL_COLOUR, CHAMS_WALL_BRIGHTNESS]);
        assert_eq!(actions("chams emission"), [CHAMS_EMISSION, CHAMS_EMISSION_STRENGTH]);
        assert_eq!(actions("chams glow"), [CHAMS_EMISSION, CHAMS_EMISSION_STRENGTH]);
        assert_eq!(actions("chams strength"), [CHAMS_EMISSION_STRENGTH]);
        assert_eq!(actions("gamepad"), [114, 211]);
        assert_eq!(actions("settings gamepad"), [114, 211]);
        for query in ["lock level", "prevent decay", "freeze progress", "edit history",
            "snapshots", "training presets", "track new points", "review bonus"] {
            assert_eq!(actions(query), [289, 290], "{query}");
        }
        assert_eq!(actions("lucia lock level"), [290]);
        assert_eq!(actions("jason snapshots"), [289]);
    }

    #[test]
    fn search_matches_words_synonyms_and_sections() {
        let rows = [("clear wanted level and heat", "police"), ("god mode", "player"), ("spawn a vehicle", "vehicles"), ("fix car", "car tuning"), ("to map waypoint", "teleport")];
        let find = |q: &str| search_hits(rows.iter().copied(), q);
        assert_eq!(find("WANTED"), [0]);
        assert_eq!(find("wanted clear"), [0]);
        assert_eq!(find("police"), [0]);
        assert_eq!(find("car"), [2, 3]);
        assert_eq!(find("tp"), [4]);
        assert_eq!(find("teleport"), [4]);
        assert!(find("xyzzy").is_empty());
        assert!(find("  ").is_empty());
        assert_eq!(jump(3, 20, 10), 13);
        assert_eq!(jump(3, 20, -10), 0);
        assert_eq!(jump(3, 20, i32::MAX), 19);
        assert_eq!(jump(3, 20, i32::MIN), 0);
    }

    #[test]
    fn text_input_accepts_unicode_and_basic_punctuation() {
        for c in ['a', 'Z', '0', '9', ' ', '-', '\'', '.', '_', 'ä', 'É', 'ß', 'Ж', 'я', 'Ω', 'ع', '猫', '한'] {
            assert!(allowed_text_char(c), "expected {c:?} to be allowed");
        }
        for c in ['\0', '\n', '\r', '\t', '\x1b', '\x7f', '|', ';', '='] {
            assert!(!allowed_text_char(c), "expected {c:?} to be rejected");
        }
        let sample: Vec<u16> = "É-_\u{0416}\u{732b}|".encode_utf16().collect();
        let (chars, len) = decode_text_units(&sample[..4]);
        assert_eq!(&chars[..len], &['É', '-', '_', 'Ж']);
        let (chars, len) = decode_text_units(&sample[4..]);
        assert_eq!(&chars[..len], &['猫']);

        // Multi-byte UTF-8 character limits (24 for rename, 40 for search).
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let mut m = Menu { open: true, ..Default::default() };
        m.renaming = Some((0, "猫".repeat(23)));
        rename_key(&g, &mut m, Some(Key::Char('猫')));
        assert_eq!(m.renaming.as_ref().unwrap().1.chars().count(), 24);
        rename_key(&g, &mut m, Some(Key::Char('猫')));
        assert_eq!(m.renaming.as_ref().unwrap().1.chars().count(), 24);
        m.renaming = None;

        set_search(&mut m, "猫".repeat(39));
        append_search(&mut m, '猫', None);
        assert_eq!(m.search.as_ref().unwrap().text.chars().count(), 40);
        append_search(&mut m, '猫', None);
        assert_eq!(m.search.as_ref().unwrap().text.chars().count(), 40);
    }

    #[test]
    fn controller_character_strip_drives_search_rename_and_bank() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let mut m = Menu { open: true, ..Default::default() };
        start_search(&mut m);
        m.pad_picker = Some(0); // 'a'
        search_key(&g, &mut m, Some(Key::Move(3))); // wrap left to '_'
        assert_eq!(m.pad_picker, Some(PAD_CHARS.len() - 1));
        search_key(&g, &mut m, Some(Key::Move(4))); // wrap right to 'a'
        assert_eq!(m.pad_picker, Some(0));
        search_key(&g, &mut m, Some(Key::PadAdd));
        assert_eq!(m.search.as_ref().unwrap().text, "a");
        search_key(&g, &mut m, Some(Key::PadDel));
        assert!(m.search.as_ref().unwrap().text.is_empty());
        // PadDel on empty stays in search (B/Esc cancels).
        search_key(&g, &mut m, Some(Key::PadDel));
        assert!(m.search.is_some());
        search_key(&g, &mut m, Some(Key::Esc));
        assert!(m.search.is_none() && m.pad_picker.is_none());

        // Bank exact amount digit strip.
        m.renaming = Some((usize::MAX, String::new()));
        m.pad_picker = Some(0); // '0'
        assert_eq!(bank_key(&mut m, Some(Key::Move(4))), None); // '1'
        assert_eq!(bank_key(&mut m, Some(Key::PadAdd)), None);
        assert_eq!(bank_key(&mut m, Some(Key::Move(2))), None); // +5 -> '6'
        assert_eq!(bank_key(&mut m, Some(Key::PadAdd)), None);
        assert_eq!(bank_key(&mut m, Some(Key::Move(5))), Some(16));
        assert!(m.renaming.is_none() && m.pad_picker.is_none());

        // Strip renders cleanly without panicking.
        let mut frame = prepare_menu_frame(1080);
        frame.strip = Some(PadStrip { cursor: 5, digits_only: false });
        let (w1, h1, _) = render_frame(&frame).unwrap();
        frame.strip = None;
        let (w2, h2, _) = render_frame(&frame).unwrap();
        assert_eq!(w1, w2);
        assert!(h1 > h2);
    }

    #[test]
    fn full_search_with_controller_strip_and_toast_fits_small_windows() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        for h in [480, 600, 720, 768, 1080] {
            let mut frame = prepare_menu_frame(h);
            frame.scale_pct = 140;
            frame.win = ROWS - 1;
            frame.foot_keys = FooterKeys::Search;
            frame.total = 100;
            frame.first = 0;
            frame.sel = 0;
            frame.preview = None;
            frame.strip = Some(PadStrip { cursor: 0, digits_only: false });
            frame.toast = Some("Test".into());
            frame.lines = (0..ROWS).map(|i| {
                let tail = if i == 0 { Tail::Field(true) } else { Tail::None };
                (i == 1, "Test".into(), tail, false, false)
            }).collect();
            let (_, height, _) = render_frame(&frame).unwrap();
            assert!(height + h * 28 / 1080 <= h, "height={height} client={h}");
        }
    }

    #[test]
    fn menu_scale_and_opacity_step_persist_and_affect_render() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let orig_scale = menu_scale_pct();
        let orig_opacity = menu_opacity_pct();

        set_menu_scale_pct(999);
        assert_eq!(menu_scale_pct(), 100);
        for &pct in &MENU_SCALES {
            set_menu_scale_pct(pct);
            assert_eq!(menu_scale_pct(), pct);
        }
        set_menu_scale_pct(80);
        run_action(&g, 181);
        assert_eq!(menu_scale_pct(), 90);
        slide_back(&g, 181);
        assert_eq!(menu_scale_pct(), 80);

        set_menu_opacity_pct(12);
        assert_eq!(menu_opacity_pct(), 90);
        let def_a = menu_alphas(90);
        assert!((def_a.card - 0.90).abs() < 1e-6);
        assert!((def_a.header - 0.93).abs() < 1e-6);
        assert!((def_a.toast - 0.94).abs() < 1e-6);
        assert!((def_a.preview - 0.96).abs() < 1e-6);
        assert!((menu_alphas(100).card - 1.0).abs() < 1e-6);
        assert!((menu_alphas(60).card - 0.60).abs() < 1e-6);

        set_menu_scale_pct(80);
        let (w80, h80, _) = render_frame(&prepare_menu_frame(1080)).unwrap();
        set_menu_scale_pct(140);
        let (w140, h140, _) = render_frame(&prepare_menu_frame(1080)).unwrap();
        assert!(w140 > w80 && h140 > h80);

        set_menu_scale_pct(100);
        set_menu_opacity_pct(60);
        let (w, h, px60) = render_frame(&prepare_menu_frame(1080)).unwrap();
        set_menu_opacity_pct(100);
        let (_, _, px100) = render_frame(&prepare_menu_frame(1080)).unwrap();
        let center = ((h / 2) * w + (w / 2)) as usize;
        assert!((px60[center] >> 24) < (px100[center] >> 24));

        set_menu_scale_pct(orig_scale);
        set_menu_opacity_pct(orig_opacity);
    }

    fn english_keys() -> std::collections::BTreeSet<String> {
        use crate::{esp, inspector, jiggle, people, scenarios, toggles};
        let mut v: Vec<&str> = Vec::new();
        v.extend(SECTIONS.iter().flat_map(|s| [s.0, s.1]));
        v.extend(ROOT.iter().copied().filter(|r| !["Jason", "Lucia"].contains(r)));
        v.extend(PROMPT_STYLES);
        v.extend(toggles::NAMES);
        v.extend(crate::scene::ERRORS);
        v.extend(crate::share::ERRORS);
        v.extend(["Switch back to the character who changed loadouts", "door controls are unavailable on this build",
            "Save in progress. Wait before switching characters."]);
        v.extend(VAR_GROUPS.iter().chain(&CORNERS).chain(&jiggle::NAMES).chain(&jiggle::PART).chain(&people::NEAR_ACTIONS));
        v.extend(THEMES.iter().map(|t| t.name));
        v.extend(inspector::ACTIONS.iter().copied());
        v.extend(["Assault", "Close Quarters", "Marksman", "Heavy"]);
        for w in crate::loadouts::WEAPONS.iter() {
            v.push(w.category);
            v.extend(w.group);
        }
        v.extend(["Add", "no car", "fine", "upright", "spawned car", "in car", "full", "no waypoint", "no route"]);
        v.extend(crate::clothes::GENDERS.iter().copied());
        v.extend(scenarios::GROUPS.iter().copied().filter(|g| !["Jason", "Lucia", "Vehicles"].contains(g)));
        v.extend(TIMES.iter().map(|t| t.1).chain(DIRTS.iter().map(|d| d.0)).chain(FLY_KEYS.iter().map(|f| f.1)));
        v.extend(
            toggles::WEATHERS
                .iter()
                .map(|w| w.0)
                .chain(toggles::VIGNETTES.iter().map(|w| w.0))
                .chain(toggles::FLY.iter().map(|w| w.0))
                .chain(esp::MODES.iter().map(|m| m.0))
                .chain(esp::BOX_STYLES.iter().copied())
                .chain(esp::LOOT_STYLES.iter().copied())
                .chain(esp::THEMES.iter().copied())
                .chain(esp::SHAPES.iter().copied())
                .chain(esp::LABEL_MODES.iter().copied())
                .chain(["Chams Targets", "Chams Emission", "Emission Strength"])
                .chain(esp::chams::TARGETS)
                .chain(esp::chams::LABELS)
                .chain(esp::chams::COLOURS.iter().map(|colour| colour.0))
                .chain(crate::law::DIFFS.iter().map(|d| d.0))
                .chain(crate::worldtime::FLOWS.iter().map(|f| f.0))
                .chain(crate::worldtime::RAINS.iter().map(|r| r.0))
                .chain(crate::worldtime::MOODS.iter().map(|m| m.0))
                .chain(crate::worldtime::MOOD_STRENGTHS.iter().map(|s| s.0))
                .chain(crate::worldtime::SEAS.iter().map(|s| s.0))
                .chain(crate::worldtime::MONTHS.iter().copied())
                .chain(crate::condition::SWEATS.iter().map(|s| s.0))
                .chain(crate::condition::SOAKS.iter().map(|s| s.0))
                .chain(crate::condition::MOODS.iter().map(|m| m.0)),
        );
        {
            let m = MENU.lock().unwrap();
            let rows = (0..SECTIONS.len()).map(Row::Section).chain((0..TOGGLE + toggles::NAMES.len()).map(Row::Action));
            let rows = rows.chain((CHAMS..=CHAMS_EMISSION_STRENGTH).map(Row::Action));
            let rows = rows.chain((ROW_DESCRIPTIONS_ACT..=EQ_RESET).map(Row::Action));
            v.extend(profile_menu::ROWS.map(ProfileItem::help));
            for r in rows.chain([Row::Search, Row::Slot(0), Row::Saved(0), Row::Track(0), Row::TrackPage, Row::Bond(0), Row::Bond(1), Row::Action(ACTIVE_EFFECTS), Row::Action(TURN_OFF_ALL_CHEATS), Row::Action(UPDATE), Row::Action(FIRST_TIME_HELP), Row::Action(COMPLETE_MISSION), Row::Active(crate::active_effects::Effect::GodMode)]) {
                v.push(help_en(&m, &r));
            }
            TRACKED.store(true, Ordering::Relaxed);
            v.push(help_en(&m, &Row::Action(32)));
            TRACKED.store(false, Ordering::Relaxed);
        }
        let retired = |s: &str| s.is_empty() || s.starts_with("Retired") || s.starts_with("(retired");
        let mut keys: std::collections::BTreeSet<String> = v.into_iter().filter(|s| !retired(s)).map(String::from).collect();
        // Style labels are passed to tr dynamically. Radio literals live one level below src.
        for id in 0..crate::custom_radio::headbang::JamStyle::COUNT {
            keys.insert(crate::custom_radio::headbang::JamStyle::from_u8(id as u8).label().into());
        }
        for preset in crate::custom_radio::EqPreset::ALL {
            keys.insert(preset.label().into());
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let files = std::fs::read_dir(&root).unwrap().chain(std::fs::read_dir(root.join("custom_radio")).unwrap());
        for e in files {
            let path = e.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(path).unwrap();
            let src: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(|l| [l, "
"]).collect();
            for (i, _) in src.match_indices("tr(\"") {
                if src[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let (mut s, mut it) = (String::new(), src[i + 4..].chars());
                while let Some(c) = it.next() {
                    match c {
                        '"' => break,
                        '\\' => match it.next() {
                            Some('u') if it.clone().next() == Some('{') => {
                                it.next();
                                let mut hex = String::new();
                                for h in it.by_ref() {
                                    if h == '}' { break; }
                                    hex.push(h);
                                }
                                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                                    s.push(ch);
                                }
                            }
                            Some('n') => s.push('\n'),
                            Some('r') => s.push('\r'),
                            Some('t') => s.push('\t'),
                            Some(other) => s.push(other),
                            None => break,
                        },
                        c => s.push(c),
                    }
                }
                keys.insert(s);
            }
        }
        keys
    }

    #[test]
    fn about_identifies_first_person_and_prompt_defaults() {
        let m = Menu::default();
        let row = Row::Action(216);
        let keys = about_default_keys();
        assert_eq!(ROOT[216], "Default Hotkeys");
        assert!(SECTIONS[42].2.contains(&216));
        assert!(matches!(keys.as_str(), "F3 / F4" | "F5 / F6"));
        assert_eq!(row_label(&m, &row), format!("{}: {keys}", tr(ROOT[216])));
        assert!(help_en(&m, &row).contains("First Person and Prompt Action"));
    }

    #[test]
    fn garage_picker_explains_the_selected_operation() {
        let mut m = Menu::default();
        for (mode, effect) in [(20, "free garage spot"), (21, "permanent"), (34, "temporary copy")] {
            m.cars = Some((mode, Vec::new()));
            let hint = help_en(&m, &Row::Car(0));
            assert_eq!(hint, help_en(&m, &Row::Action(mode)));
            assert!(hint.contains(effect), "{hint}");
        }
    }

    #[test]
    fn garage_deletion_requires_fresh_confirmation_of_the_same_record() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let label = "abcd1234  @ San José Marina Garage";
        let cars = (1..=2).map(|id| (crate::garage::ItemSelection::test_row(id), label.into())).collect();
        let mut m = Menu {
            open: true, section: Some(14), sel: vec![0, 0, 0, 0],
            cars: Some((21, cars)), rows: vec![Row::Car(0), Row::Car(1)], ..Menu::default()
        };
        assert!(activate(&g, &mut m, Row::Car(0), false).is_none());
        assert!(m.status.starts_with("#1 abcd1234"));
        assert!(m.status.ends_with(remove_car_warning()));
        assert!(m.status.chars().count() <= 80);
        for key in [4, 5] {
            assert_eq!(activation_key(&m, Some(Key::RunRepeat(key))), None);
        }
        assert!(activate(&g, &mut m, Row::Car(1), true).is_none());
        assert!(m.status.starts_with("#2 abcd1234"));
        end_search(&mut m);
        assert!(m.status.is_empty());
        assert!(activate(&g, &mut m, Row::Car(1), true).is_none());
        // Inspect only the dispatch decision. Never execute a removal.
        assert!(activate(&g, &mut m, Row::Car(1), true).is_some());
        assert!(m.confirm_car.is_none());
    }

    #[test]
    fn workshop_pages_start_on_browse_rows_and_guard_repeat_apply() {
        assert_eq!(SECTIONS[47].2, &[268, 269, 270, 271, 267]);
        assert_eq!(SECTIONS[48].2, &[272, 273, 274, 275, RESTORE_ORIGINAL_PAINT, 267]);
        let mut m = Menu::default();
        m.sel = vec![0];
        for i in [269, 272, 274] {
            m.rows = vec![Row::Action(i)];
            assert_eq!(activation_key(&m, Some(Key::RunRepeat(4))), Some(Key::Move(4)));
            assert_eq!(activation_key(&m, Some(Key::RunRepeat(5))), None);
        }
        for i in [267, 270, 271, 273, 275, RESTORE_ORIGINAL_PAINT] {
            m.rows = vec![Row::Action(i)];
            assert_eq!(activation_key(&m, Some(Key::RunRepeat(4))), None);
            assert_eq!(activation_key(&m, Some(Key::RunRepeat(5))), None);
        }
        m.open = false;
        m.section = Some(48);
        assert_eq!(workshop_page(&m), None);
        m.open = true;
        assert_eq!(workshop_page(&m), Some(true));
        m.section = Some(47);
        assert_eq!(workshop_page(&m), Some(false));
        m.section = None;
        m.rows = vec![Row::Action(272)];
        assert_eq!(workshop_page(&m), Some(true));
        m.rows = vec![Row::Action(269), Row::Action(272)];
        assert_eq!(workshop_page(&m), Some(false));
        m.rows = vec![Row::Action(26)];
        assert_eq!(workshop_page(&m), None);
    }

    #[test]
    fn en_toml() {
        let keys = english_keys();
        assert!(keys.len() > 300 && keys.contains("God Mode") && keys.contains("Language") && keys.contains("Off"));
        assert!(!keys.contains("Jason") && !keys.contains("Psycho") && !keys.contains("Mandy"), "game names are not ours to translate");
        let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let mut out = String::from(concat!(
            "# MKTrainerVI localization table (generated from code; do not edit keys manually).\n",
            "#\n",
            "# Copy to <lang>.toml (e.g. zh-CN.toml, de.toml), set `language` to the native name,\n",
            "# and translate the right-hand strings while leaving the left-hand keys unchanged.\n",
            "# Missing or empty entries fall back to English. See README.md (Contributing) for details.\n",
            "\n",
            "language = \"English\"\n",
            "# A Windows font for scripts Segoe UI lacks, e.g. \"Microsoft YaHei UI\" (Chinese), \"Yu Gothic UI\" (Japanese),\n",
            "# \"Malgun Gothic\" (Korean). Leave it out for Latin, Cyrillic or Greek.\n",
            "# font = \"\"\n",
            "\n",
            "[strings]\n",
        ));
        for k in &keys {
            out += &format!("{} = {}\n", q(k), q(k));
        }
        let dir = std::env::var_os("MK_TRANSLATIONS")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../translations"));
        let path = dir.join("en.toml");
        if std::fs::read_to_string(&path).ok().as_deref() != Some(out.as_str()) {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &out).unwrap();
            println!("{} written ({} strings): commit it", path.display(), keys.len());
        }
    }

    #[test]
    fn settings_update_row_is_conditional_and_unpinnable() {
        assert_eq!(SECTIONS[10].0, "Settings");
        assert!(SECTIONS[10].2.contains(&UPDATE));
        assert!(!applies(UPDATE, &Here::default()));
        assert_eq!(pin_id(&Row::Action(UPDATE)), None);
    }

    #[test]
    fn first_time_help_in_input_controls_and_controller_dismiss() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        assert_eq!(SECTIONS[55].0, "Input & Controls");
        assert!(SECTIONS[55].2.contains(&FIRST_TIME_HELP));
        assert_ne!(FIRST_TIME_HELP, 185);
        assert_eq!(activation_key(&Menu { rows: vec![Row::Action(FIRST_TIME_HELP)], sel: vec![0], ..Default::default() }, Some(Key::RunRepeat(5))), None);
        let _ = show_welcome();
        assert!(welcome_open());
        pad_dismiss_welcome();
        assert!(!welcome_open());
    }

    #[test]
    fn bank_slider_clicks_never_dispatch_a_deposit() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let original = BANK_PICK.load(Ordering::Relaxed);
        for (search, quick) in [(false, false), (true, false), (false, true)] {
            let mut m = Menu {
                sel: vec![0], rows: vec![Row::Action(281)], section: Some(5),
                slots: quick, book: FAVOURITES, ..Menu::default()
            };
            if search {
                // Exercise both indirections. The displayed row is hit 0,
                // which resolves to entry 1, independent of the menu below.
                m.rows = vec![Row::Action(80)];
                m.index = [80, 281].into_iter().map(|id| Found {
                    section: Some(5), row: Row::Action(id), hay: String::new(), sec: String::new()
                }).collect();
                m.search = Some(Search { text: "bank".into(), hits: vec![1], sel: 0, cat: None });
            }
            let spot = Spot { l: 0, t: 0, r: 400, b: 36, at: 0, search, back: false, slider_track: Some((200, 264)) };
            for (x, expected) in [(210, 5_000), (250, 50_000)] {
                BANK_PICK.store(4, Ordering::Relaxed);
                assert!(activate(&g, &mut m, Row::Action(86), false).is_none());
                assert!(matches!(pointer_click(&g, &mut m, spot.clone(), x), Some(None)));
                assert!(m.confirm_settings.is_none());
                assert_eq!(bank_pick(), expected);
            }
            // Clicking the label still produces the activation job. Drop it.
            assert!(matches!(pointer_click(&g, &mut m, spot, 40), Some(Some(_))));
        }
        BANK_PICK.store(original, Ordering::Relaxed);
    }

    #[test]
    fn slide_repeat_and_slider_click_split_and_wheel_accum() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let mut m = Menu::default();
        // Non-adjustable row: SlideRepeat never calls go_back or activates.
        go_to(&mut m, Some(10), Row::Action(TURN_OFF_ALL_CHEATS));
        assert!(step_adjustable(&g, &mut m, Some(&Row::Action(TURN_OFF_ALL_CHEATS)), &Here::default(), false).is_none());
        assert!(step_adjustable(&g, &mut m, Some(&Row::Action(TURN_OFF_ALL_CHEATS)), &Here::default(), true).is_none());
        assert_eq!(m.section, Some(10));

        // Adjustable slider row: left half of track steps backward, right half steps forward.
        let prev_scale = menu_scale_pct();
        set_menu_scale_pct(100);
        m.section = Some(54);
        m.rows = vec![Row::Action(181)];
        m.sel = vec![0];
        let spot = Spot { l: 0, t: 0, r: 400, b: 36, at: 0, search: false, back: false, slider_track: Some((200, 264)) };
        let job_back = pointer_click(&g, &mut m, spot.clone(), 210).flatten().expect("step back job");
        let _ = job_back();
        assert_eq!(menu_scale_pct(), 90);
        let job_fwd = pointer_click(&g, &mut m, spot, 250).flatten().expect("step fwd job");
        let _ = job_fwd();
        assert_eq!(menu_scale_pct(), 100);
        set_menu_scale_pct(prev_scale);

        // pad_picker responds to SlideRepeat without moving selection.
        m.search = Some(Search { text: String::new(), hits: vec![0, 1], sel: 0, cat: None });
        m.pad_picker = Some(0);
        let _ = search_key(&g, &mut m, Some(Key::SlideRepeat(true)));
        assert_eq!(m.pad_picker, Some(1));
        let _ = search_key(&g, &mut m, Some(Key::SlideRepeat(false)));
        assert_eq!(m.pad_picker, Some(0));

        // Wheel accumulator handles sub-notch deltas and clamps bursts.
        let acc = std::sync::atomic::AtomicI32::new(0);
        assert_eq!(wheel_steps(&acc, 60), 0);
        assert_eq!(wheel_steps(&acc, 60), 1);
        assert_eq!(wheel_steps(&acc, -120), -1);
        assert_eq!(wheel_steps(&acc, 600), 3);
    }

    #[test]
    fn custom_radio_status_renders_as_aside_not_toggle() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let prev_mode = crate::custom_radio::MODE.swap(0, Ordering::Relaxed);
        let saved = {
            let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
            let prev = std::mem::take(&mut *m);
            go_to(&mut m, Some(43), Row::Action(297));
            m.open = true;
            prev
        };
        let frame = prepare_menu_frame(1080);
        {
            let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
            *m = saved;
        }
        crate::custom_radio::MODE.store(prev_mode, Ordering::Relaxed);
        let status_line = frame.lines.iter().find(|(_, label, ..)| label == tr(ROOT[297])).expect("status row");
        assert!(matches!(status_line.2, Tail::Aside(_)), "Status must render as Tail::Aside, not Tail::Toggle");
    }

    #[test]
    fn row_descriptions_toggle_collapses_bar_invalidates_hash_and_preserves_hits() {
        let _guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let g = Game { base: 0, build: &crate::build::BUILDS[0] };
        let prev_desc = row_descriptions_on();
        let prev_lang = crate::lang::code();
        let saved = {
            let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
            let prev = std::mem::take(&mut *m);
            go_to(&mut m, Some(54), Row::Action(ROW_DESCRIPTIONS_ACT));
            m.open = true;
            prev
        };

        set_row_descriptions(true);
        let f_on = prepare_menu_frame(1080);
        assert!(f_on.show_descriptions && !f_on.hint.is_empty());
        let (w_on, h_on, _) = render_frame(&f_on).unwrap();
        let back_on = SPOTS.lock().unwrap().iter().find(|s| s.back).unwrap().t;

        // Toggling via action turns off descriptions, changes MenuFrame hash, and collapses height cleanly.
        run_action(&g, ROW_DESCRIPTIONS_ACT);
        assert!(!row_descriptions_on());
        let f_off = prepare_menu_frame(1080);
        assert!(!f_off.show_descriptions && f_off.hint.is_empty());
        assert_ne!(hash_val(&f_on), hash_val(&f_off));
        let (w_off, h_off, _) = render_frame(&f_off).unwrap();
        let back_off = SPOTS.lock().unwrap().iter().find(|s| s.back).unwrap().t;
        assert_eq!(w_on, w_off);
        assert!(h_off < h_on, "collapsing row descriptions should reduce card height");
        assert!(back_off < back_on, "back button hit target must move up when bar collapses");

        // RTL layout (Arabic) renders cleanly with descriptions on and off.
        crate::lang::set_code("ar");
        set_row_descriptions(true);
        let (_, h_ar_on, _) = render_frame(&prepare_menu_frame(1080)).unwrap();
        set_row_descriptions(false);
        let (_, h_ar_off, _) = render_frame(&prepare_menu_frame(1080)).unwrap();
        assert!(h_ar_off < h_ar_on);

        crate::lang::set_code(prev_lang);
        set_row_descriptions(prev_desc);
        {
            let mut m = MENU.lock().unwrap_or_else(|p| p.into_inner());
            *m = saved;
        }
        ui_cache_release();
    }
}
