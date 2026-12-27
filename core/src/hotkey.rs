
#![allow(dead_code)]

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

pub const MOD_CTRL: u32 = 1 << 16;
pub const MOD_SHIFT: u32 = 1 << 17;
pub const MOD_ALT: u32 = 1 << 18;
pub const MOD_MASK: u32 = MOD_CTRL | MOD_SHIFT | MOD_ALT;

pub static KEY_FP: AtomicU32 = AtomicU32::new(0x74);
pub(crate) static KEY_NOCLIP: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_HEAL: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_REPAIR: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_WAYPOINT: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_WANTED: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_AUTOPILOT: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_NEXT_SONG: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_PREV_SONG: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_GOD: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_NEVER_WANTED: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_ESCAPE: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_WEAPONS: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_SUMMON: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_ESP: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_BOOST: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_FREECAM: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_HIDE_HUD: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_SLOWMO: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_OBJECTIVE: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_FORWARD_50: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_FLIP: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_BRING_VEH: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_WARP_LAST: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_NEXT_STATION: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_PREV_STATION: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_RADIO_POWER: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_CAPTURE_TRACK: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_ARMOR: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_INF_AMMO: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_NO_RELOAD: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_IGNITE: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_KILL_NEAR: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_CLEAR_AREA: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_NUKE_WP: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_JETPACK: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_GHOST_OBS: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_SWITCH_LEAD: AtomicU32 = AtomicU32::new(0);
pub(crate) static KEY_SKIP_CP: AtomicU32 = AtomicU32::new(0);

pub(crate) fn pack(vk: u16, ctrl: bool, shift: bool, alt: bool) -> u32 {
    if vk == 0 {
        return 0;
    }
    u32::from(vk)
        | if ctrl { MOD_CTRL } else { 0 }
        | if shift { MOD_SHIFT } else { 0 }
        | if alt { MOD_ALT } else { 0 }
}

pub(crate) fn current_mods() -> u32 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let down = |vk: i32| unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 };
    (if down(0x11) { MOD_CTRL } else { 0 })
        | (if down(0x10) { MOD_SHIFT } else { 0 })
        | (if down(0x12) { MOD_ALT } else { 0 })
}

pub(crate) fn is_modifier(vk: u16) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5b | 0x5c | 0xa0..=0xa5)
}

pub(crate) fn bind_name(bind: u32) -> String {
    let vk = (bind & 0xffff) as u16;
    if bind == 0 || vk == 0 {
        return crate::lang::tr("Off").into();
    }
    let mut s = String::new();
    if bind & MOD_CTRL != 0 {
        s.push_str("Ctrl+");
    }
    if bind & MOD_SHIFT != 0 {
        s.push_str("Shift+");
    }
    if bind & MOD_ALT != 0 {
        s.push_str("Alt+");
    }
    match vk {
        0x70..=0x87 => s.push_str(&format!("F{}", vk - 0x6f)),
        0x41..=0x5a | 0x30..=0x39 => s.push(vk as u8 as char),
        0x60..=0x69 => s.push_str(&format!("Num{}", vk - 0x60)),
        0x6a => s.push_str("Num*"),
        0x6b => s.push_str("Num+"),
        0x6c => s.push_str("NumSep"),
        0x6d => s.push_str("Num-"),
        0x6e => s.push_str("Num."),
        0x6f => s.push_str("Num/"),
        0x08 => s.push_str("Bksp"),
        0x09 => s.push_str("Tab"),
        0x0d => s.push_str("Enter"),
        0x13 => s.push_str("Pause"),
        0x14 => s.push_str("Caps"),
        0x1b => s.push_str("Esc"),
        0x20 => s.push_str("Space"),
        0x21 => s.push_str("PgUp"),
        0x22 => s.push_str("PgDn"),
        0x23 => s.push_str("End"),
        0x24 => s.push_str("Home"),
        0x25 => s.push_str("Left"),
        0x26 => s.push_str("Up"),
        0x27 => s.push_str("Right"),
        0x28 => s.push_str("Down"),
        0x2d => s.push_str("Ins"),
        0x2e => s.push_str("Del"),
        0x90 => s.push_str("NumLock"),
        0x91 => s.push_str("Scroll"),
        0xba => s.push(';'),
        0xbb => s.push('='),
        0xbc => s.push(','),
        0xbd => s.push('-'),
        0xbe => s.push('.'),
        0xbf => s.push('/'),
        0xc0 => s.push('`'),
        0xdb => s.push('['),
        0xdc => s.push('\\'),
        0xdd => s.push(']'),
        0xde => s.push('\''),
        _ => s.push_str(&format!("0x{vk:02X}")),
    }
    s
}

pub const PAD_DPAD_UP: u32 = 0x0001;
pub const PAD_DPAD_DOWN: u32 = 0x0002;
pub const PAD_DPAD_LEFT: u32 = 0x0004;
pub const PAD_DPAD_RIGHT: u32 = 0x0008;
pub const PAD_START: u32 = 0x0010;
pub const PAD_BACK: u32 = 0x0020;
pub const PAD_L3: u32 = 0x0040;
pub const PAD_R3: u32 = 0x0080;
pub const PAD_LB: u32 = 0x0100;
pub const PAD_RB: u32 = 0x0200;
pub const PAD_A: u32 = 0x1000;
pub const PAD_B: u32 = 0x2000;
pub const PAD_X: u32 = 0x4000;
pub const PAD_Y: u32 = 0x8000;
pub const PAD_LT: u32 = 0x1_0000;
pub const PAD_RT: u32 = 0x2_0000;

const TRIGGER_ON: u8 = 60;
/// A trigger has to fall below this to read as released. The gap keeps a
/// resting finger (or a worn pot hovering near the threshold) from flickering
/// the bit on and off, which would re-edge anything bound to it.
const TRIGGER_OFF: u8 = 30;

/// Per-slot trigger bits (LT, RT for slots 0-3), held between polls for the
/// hysteresis above.
static TRIG: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Gamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct State {
    packet: u32,
    gamepad: Gamepad,
}

type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;

fn xinput() -> Option<GetState> {
    static FOUND: OnceLock<Option<GetState>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
            let name: Vec<u16> = dll.encode_utf16().chain(std::iter::once(0)).collect();
            let lib = unsafe { LoadLibraryW(name.as_ptr()) };
            if lib.is_null() {
                continue;
            }
            let proc = unsafe { GetProcAddress(lib, c"XInputGetState".as_ptr() as *const u8) };
            if let Some(p) = proc {
                return Some(unsafe { std::mem::transmute::<_, GetState>(p) });
            }
            unsafe { FreeLibrary(lib) };
        }
        None
    })
}

pub(crate) fn pad_mask() -> u32 {
    if !crate::game_focused() {
        return 0;
    }
    // GameInput first: Microsoft's own translation of every pad the OS knows.
    // The descriptor-driven HID scan covers every other gamepad, and XInput
    // below picks up Xbox pads and Steam's virtual ones.
    let mut all = crate::gameinput::gamepad_mask() | crate::padmenu::hid_mask();
    let Some(get) = xinput() else { return all };
    let mut trig = TRIG.load(Ordering::Relaxed);
    for slot in 0..4u32 {
        let (lt, rt) = (1u32 << (slot * 2), 1u32 << (slot * 2 + 1));
        let mut st = State::default();
        if unsafe { get(slot, &mut st) } != 0 {
            trig &= !(lt | rt);
            continue;
        }
        all |= u32::from(st.gamepad.buttons);
        if st.gamepad.left_trigger > TRIGGER_ON {
            trig |= lt;
        } else if st.gamepad.left_trigger < TRIGGER_OFF {
            trig &= !lt;
        }
        if st.gamepad.right_trigger > TRIGGER_ON {
            trig |= rt;
        } else if st.gamepad.right_trigger < TRIGGER_OFF {
            trig &= !rt;
        }
        if trig & lt != 0 {
            all |= PAD_LT;
        }
        if trig & rt != 0 {
            all |= PAD_RT;
        }
    }
    TRIG.store(trig, Ordering::Relaxed);
    all
}

fn pad_held(mask: u32) -> bool {
    mask != 0 && pad_mask() & mask == mask
}

pub(crate) fn pressed_bind(bind: u32) -> bool {
    bind != 0 && crate::pressed((bind & 0xffff) as u16) && current_mods() == (bind & MOD_MASK)
}

pub fn down() -> bool {
    pressed_bind(KEY_FP.load(Ordering::Relaxed))
        || (crate::padmenu::enabled() && !crate::padmenu::driving() && pad_held(PAD_RB | PAD_DPAD_DOWN))
}

pub(crate) fn pressed_opt(key: &AtomicU32) -> bool {
    pressed_bind(key.load(Ordering::Relaxed))
}

pub(crate) fn pressed_opt_focused(key: &AtomicU32) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let bind = key.load(Ordering::Relaxed);
    bind != 0
        && unsafe { GetAsyncKeyState((bind & 0xffff) as i32) as u16 & 0x8000 != 0 }
        && current_mods() == (bind & MOD_MASK)
}

pub(crate) fn pad_axes() -> (f32, f32, f32, f32) {
    if !crate::game_focused() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let stick = |v: f32| {
        if !v.is_finite() || v.abs() < 0.18 {
            0.0
        } else {
            ((v.abs() - 0.18) / 0.82).min(1.0) * v.signum()
        }
    };
    let trig = |v: f32| {
        if !v.is_finite() || v < 0.05 {
            0.0
        } else {
            ((v - 0.05) / 0.95).clamp(0.0, 1.0)
        }
    };
    let (gx, gy, gl, gr) = crate::gameinput::gamepad_axes();
    let (mut lx, mut ly, mut lt, mut rt) = (stick(gx), stick(gy), trig(gl), trig(gr));
    let Some(get) = xinput() else {
        return (lx, ly, lt, rt);
    };
    let pick = |cur: f32, cand: f32| if cand.abs() > cur.abs() { cand } else { cur };
    for slot in 0..4u32 {
        let mut st = State::default();
        if unsafe { get(slot, &mut st) } != 0 {
            continue;
        }
        let g = &st.gamepad;
        lx = pick(lx, stick(f32::from(g.thumb_lx) / 32767.0));
        ly = pick(ly, stick(f32::from(g.thumb_ly) / 32767.0));
        lt = pick(lt, trig(f32::from(g.left_trigger) / 255.0));
        rt = pick(rt, trig(f32::from(g.right_trigger) / 255.0));
    }
    (lx, ly, lt, rt)
}

pub(crate) fn pad_buttons() -> u16 {
    if !crate::game_focused() {
        return 0;
    }
    let Some(get) = xinput() else { return 0 };
    let mut buttons = 0u16;
    for slot in 0..4 {
        let mut st = State::default();
        if unsafe { get(slot, &mut st) } == 0 {
            buttons |= st.gamepad.buttons;
        }
    }
    buttons
}
