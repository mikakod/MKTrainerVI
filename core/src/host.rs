// Which compatibility layer is hosting the game. The title runs inside the
// launcher's own process (Vodka, Larp, Darner and forks all map the game image
// in-process), so one DLL serves every layer — but the layers differ in the
// hotkeys they keep for themselves and in how they hold the mouse. Knowing
// the host lets the trainer pick collision-free defaults and cooperate with
// the layer's cursor lock instead of fighting it.
//
// Detection never runs during DllMain: Larp/Darner briefly rename their main
// module while mods load (LARP_HOST_NAME / DARNER_HOST_NAME), so the exe name
// is only trustworthy once the game is up. Window classes, environment and
// the Z-ROX page back the name up, and forks keep their family's behavior.

use crate::log;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClipCursor, ClipCursor, HWND_MESSAGE, PostMessageW, WM_KEYDOWN,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Host {
    Vodka,
    /// Larp proper and the forks that keep its input stack (bandaid, MiniXS…).
    Larp,
    Darner,
    /// VIctory and anything unrecognized: no layer-specific behavior.
    Other,
}

impl Host {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Host::Vodka => "Vodka",
            Host::Larp => "Larp",
            Host::Darner => "Darner",
            Host::Other => "an unrecognized layer",
        }
    }

    pub(crate) fn display_name(self) -> &'static str {
        match self {
            Host::Vodka => "Vodka",
            Host::Larp => "Larp",
            Host::Darner => "Darner",
            Host::Other => "VIctory / Other",
        }
    }
}

pub(crate) fn host() -> Host {
    static FOUND: OnceLock<Host> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let h = detect();
        log!("host: running under {} ({:?})", h.name(), h);
        h
    })
}

/// The larp family shares the MnK layer: Alt is its right-stick-mouse bind,
/// F5/F6/F7/F8/F9/F10 are its own hotkeys, and F6 toggles the cursor lock.
pub(crate) fn larp_family() -> bool {
    matches!(host(), Host::Vodka | Host::Larp)
}

/// All three known layers bind Alt to mouse-look and capture the cursor in
/// MnK mode, so Alt + Mouse needs the layer's cooperation on each of them.
pub(crate) fn mnk_layer() -> bool {
    host() != Host::Other
}

fn exe_stem() -> String {
    let mut buf = [0u16; 1024];
    let n = unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    let path = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    path.rsplit(['\\', '/']).next().unwrap_or("").trim_end_matches(".exe").to_ascii_lowercase()
}

fn class_present(class: &str, message_only: bool) -> bool {
    let wide: Vec<u16> = class.encode_utf16().chain(std::iter::once(0)).collect();
    let parent: HWND = if message_only { HWND_MESSAGE } else { std::ptr::null_mut() };
    !unsafe { FindWindowExW(parent, std::ptr::null_mut(), wide.as_ptr(), std::ptr::null_mut()) }.is_null()
}

fn env(key: &str) -> bool {
    std::env::var_os(key).is_some_and(|v| !v.is_empty())
}

/// The Z-ROX trainer page (LARP_TRAINER=1 / DARNER_TRAINER=1): magic at a
/// fixed address. ReadProcessMemory keeps the probe safe when nothing is
/// mapped there.
pub(crate) fn zrox_page() -> Option<u64> {
    const ADDRESS: u64 = 0x5A52_4F58_0000;
    const MAGIC: u32 = 0x5A52_4F58;
    (crate::mem::read::<u32>(ADDRESS) == Some(MAGIC)).then_some(ADDRESS)
}

fn host_from_exe(stem: &str) -> Option<Host> {
    match stem {
        "vodka" => Some(Host::Vodka),
        "darner" => Some(Host::Darner),
        // Forks that keep Larp's input stack behave like Larp.
        "larp" | "bandaid" | "minixs" | "larpicity" => Some(Host::Larp),
        _ => None,
    }
}

fn detect() -> Host {
    if let Some(h) = host_from_exe(&exe_stem()) {
        return h;
    }
    // Darner's markers are unique to it.
    if env("DARNER_HOME") || env("DARNER_CACHE_DIR") || class_present("darner", false) {
        return Host::Darner;
    }
    // Vodka's raw-mouse thread owns a message-only window of this class.
    if class_present("VodkaRawMouseInput", true) {
        return Host::Vodka;
    }
    // The presentation window class "larp" is shared by Vodka and Larp; the
    // environment tells the forks apart when the exe name was renamed.
    if env("LARP_GAME_DIR") || env("LARP_CACHE_DIR") || env("LARP_DATA_DIR") || class_present("larp", false) || zrox_page().is_some() {
        return if env("DARNER_HOME") { Host::Darner } else { Host::Larp };
    }
    Host::Other
}

/// Default First Person / Prompt Action keys. The known layers keep F5/F6
/// (and F7-F10) for themselves, so fresh installs there start on F3/F4;
/// explicit saved binds are always honored.
pub(crate) fn default_fp() -> u32 {
    defaults(host()).0
}

pub(crate) fn default_act() -> u32 {
    defaults(host()).1
}

fn defaults(h: Host) -> (u32, u32) {
    if h != Host::Other { (0x72, 0x73) } else { (0x74, 0x75) }
}

// --- Alt + Mouse cooperation -------------------------------------------
//
// In MnK mode the layers capture the cursor (Larp/Darner clip it to a 1x1
// center point; Vodka clips to the client rect, or recenters every 8 ms when
// its native aim hook is off) and bind Alt to right-stick mouse-look. Holding
// Alt for the trainer's Alt + Mouse would leave the cursor pinned. Each layer
// ships a sanctioned escape: F6 toggles its cursor lock (a WM_KEYDOWN handler
// on the game window). While Alt + Mouse is active we ask the layer to unlock
// through that same toggle, and ask it to lock again when done — no cursor
// fighting, no injected input the game would see.

static ACTIVE: AtomicBool = AtomicBool::new(false);
static WE_UNLOCKED: AtomicBool = AtomicBool::new(false);

fn clipped() -> bool {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClipCursor(&mut r) != 0 }
}

fn toggle_layer_lock(gw: HWND) {
    unsafe { PostMessageW(gw, WM_KEYDOWN, 0x75 /* VK_F6 */, 0 as LPARAM) };
}

/// Called every UI tick with whether Alt + Mouse is active right now. Acts only
/// on the engage / release edges, so a held Alt costs nothing per tick.
pub(crate) fn alt_mouse_assist(on: bool) {
    if !mnk_layer() {
        return;
    }
    let was = ACTIVE.swap(on, Ordering::Relaxed);
    if on == was {
        return;
    }
    let Some(gw) = crate::shot::game_window() else { return };
    if on {
        // Only when the layer actually holds the cursor; if it is already
        // free (the player unlocked it with F6), leave their state alone.
        if clipped() {
            toggle_layer_lock(gw);
            WE_UNLOCKED.store(true, Ordering::Relaxed);
            unsafe { ClipCursor(std::ptr::null()) };
            log!("host: asked the layer to free the cursor for Alt + Mouse (F6)");
        }
    } else if WE_UNLOCKED.swap(false, Ordering::Relaxed) {
        // Restore the lock only if the cursor is still free; a player who
        // re-locked by hand in the meantime keeps their choice.
        if !clipped() {
            toggle_layer_lock(gw);
            log!("host: asked the layer to take the cursor back (F6)");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_names_map_to_their_layer_and_forks_keep_the_family() {
        assert_eq!(host_from_exe("vodka"), Some(Host::Vodka));
        assert_eq!(host_from_exe("darner"), Some(Host::Darner));
        assert_eq!(host_from_exe("larp"), Some(Host::Larp));
        assert_eq!(host_from_exe("bandaid"), Some(Host::Larp));
        assert_eq!(host_from_exe("minixs"), Some(Host::Larp));
        assert_eq!(host_from_exe("larpicity"), Some(Host::Larp));
        // VIctory and unrecognized hosts get no layer-specific behavior.
        assert_eq!(host_from_exe("victory"), None);
        assert_eq!(host_from_exe("revictory"), None);
        assert_eq!(host_from_exe("game"), None);
    }

    #[test]
    fn names_are_stable_for_the_log() {
        assert_eq!(Host::Vodka.name(), "Vodka");
        assert_eq!(Host::Larp.name(), "Larp");
        assert_eq!(Host::Darner.name(), "Darner");
    }

    #[test]
    fn layer_hosts_start_on_f3_f4_and_others_keep_f5_f6() {
        // The layers keep F5/F6 for themselves; fresh installs avoid them.
        assert_eq!(defaults(Host::Vodka), (0x72, 0x73));
        assert_eq!(defaults(Host::Larp), (0x72, 0x73));
        assert_eq!(defaults(Host::Darner), (0x72, 0x73));
        // Unrecognized hosts keep the shipped F5 / F6 defaults.
        assert_eq!(defaults(Host::Other), (0x74, 0x75));
    }
}
