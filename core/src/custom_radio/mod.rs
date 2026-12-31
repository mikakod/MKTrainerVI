//! Custom Radio (Local Folder Music + Spotify Desktop) integrated into the in-game radio.
//!
//! When enabled, tuning to WKTT (`0x8aa15692`) on the in-game radio wheel plays
//! either local audio files (decoded via Windows Media Foundation and processed
//! through our 3D spatial DSP) or controls Spotify Desktop (via `WM_APPCOMMAND`
//! + Windows Core Audio session volume).

pub mod eq;
pub mod headbang;
pub mod local_player;
pub mod spatial;
pub mod spotify;
pub mod station_hook;

#[allow(unused_imports)]
pub use eq::{
    BAND_FREQS_HZ, BAND_LABELS, EqPreset, Equalizer, MAX_GAIN_DB, MIN_GAIN_DB, NUM_BANDS,
    eq_band_db, eq_band_line, eq_band_slider, eq_bands, eq_bands_csv, eq_is_active, eq_is_flat,
    eq_preset, eq_preset_idx, eq_preset_line, eq_summary, format_bands_csv, parse_bands_csv,
    reset_eq, set_eq_band_db, set_eq_bands_custom, set_eq_preset, set_eq_preset_idx,
    step_eq_band, step_eq_preset,
};

use crate::custom_radio::local_player::LocalPlayer;
use crate::custom_radio::spatial::SpatialParams;
use crate::lang::tr;
use crate::log;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Instant;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceMode {
    Off = 0,
    Local = 1,
    Spotify = 2,
}

impl SourceMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Local,
            2 => Self::Spotify,
            _ => Self::Off,
        }
    }
}

pub static MODE: AtomicU8 = AtomicU8::new(0);
pub static VOLUME: AtomicU8 = AtomicU8::new(100); // 0..=100
pub static SHUFFLE: AtomicBool = AtomicBool::new(true);
pub static SUBFOLDERS: AtomicBool = AtomicBool::new(false);
pub static SPATIAL_ON: AtomicBool = AtomicBool::new(true);
/// Portable on-foot headphones mode: plays Custom Radio directly in stereo regardless of vehicle/WKTT.
pub static HEADPHONES: AtomicBool = AtomicBool::new(false);
/// In-car jam animation style (`headbang::JamStyle`), default Generic.
pub static JAM_STYLE: AtomicU8 = AtomicU8::new(headbang::JamStyle::Generic as u8);

static TUNED: AtomicBool = AtomicBool::new(false);
static HEADPHONES_DRIVING: AtomicBool = AtomicBool::new(false);
static REPEAT: AtomicBool = AtomicBool::new(false);
static FOLDER: Mutex<String> = Mutex::new(String::new());
static LOCAL: Mutex<Option<LocalPlayer>> = Mutex::new(None);
static EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static WAS_PAUSED: AtomicBool = AtomicBool::new(false);
static PICKER_OPEN: AtomicBool = AtomicBool::new(false);
static PICKER_HWND: AtomicUsize = AtomicUsize::new(0);
static PICKER_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

fn now_ms() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// Returns `true` when the game's pause/main menu or map is open (or script ticks stopped).
pub(crate) fn is_gameplay_paused() -> bool {
    let paused = if station_hook::pause_check_supported() {
        station_hook::is_game_paused()
    } else {
        let last = LAST_TICK_MS.load(Ordering::Relaxed);
        last != 0 && now_ms().saturating_sub(last) > 600
    };
    if paused {
        WAS_PAUSED.store(true, Ordering::Relaxed);
    }
    paused
}

pub fn mode() -> SourceMode {
    SourceMode::from_u8(MODE.load(Ordering::Relaxed))
}

pub fn is_tuned() -> bool {
    mode() != SourceMode::Off && TUNED.load(Ordering::Relaxed)
}

pub fn default_folder() -> PathBuf {
    if let Some(p) = crate::log::beside("music") {
        return p;
    }
    PathBuf::from("music")
}

pub fn folder_path() -> PathBuf {
    let s = FOLDER.lock().map(|g| g.clone()).unwrap_or_default();
    normalize_folder(&s)
}

fn normalize_folder(value: &str) -> PathBuf {
    let path = value.trim();
    let path = path.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(path).trim();
    if path.is_empty() { default_folder() } else { PathBuf::from(path) }
}

#[cfg(test)]
#[test]
fn folder_accepts_windows_copy_as_path() {
    assert_eq!(normalize_folder(r#"  "D:\My Music"  "#), PathBuf::from(r"D:\My Music"));
    assert_eq!(normalize_folder("  DJ's  "), PathBuf::from("DJ's"));
    assert_eq!(normalize_folder("\"\""), default_folder());
}

fn ensure_folder(dir: &std::path::Path) {
    if let Err(e) = std::fs::create_dir_all(dir) {
        log!("custom_radio: cannot create music folder {}: {e}", dir.display());
    }
}

pub fn set_folder(path: String) {
    if let Ok(mut g) = FOLDER.lock() {
        *g = path;
    }
}

pub fn folder_setting() -> String {
    FOLDER.lock().map(|g| g.clone()).unwrap_or_default()
}

fn ensure_local_player() {
    let mut guard = LOCAL.lock().unwrap_or_else(|p| p.into_inner());
    if guard.is_none() {
        let dir = folder_path();
        ensure_folder(&dir);
        let p = LocalPlayer::start(
            dir,
            SHUFFLE.load(Ordering::Relaxed),
            SUBFOLDERS.load(Ordering::Relaxed),
            VOLUME.load(Ordering::Relaxed) as f32 / 100.0,
        );
        p.set_repeat(REPEAT.load(Ordering::Relaxed));
        *guard = Some(p);
    }
}

fn stop_local_player() {
    if let Some(mut p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).take() {
        p.shutdown();
    }
}

/// Cycles SourceMode: Off -> Local -> Spotify -> Off.
pub fn step_mode(fwd: bool) -> String {
    let cur = MODE.load(Ordering::Relaxed);
    let next = if fwd { (cur + 1) % 3 } else { (cur + 2) % 3 };
    set_mode(SourceMode::from_u8(next));
    mode_line()
}

pub fn set_mode(m: SourceMode) {
    MODE.store(m as u8, Ordering::Relaxed);
    HEADPHONES_DRIVING.store(false, Ordering::Relaxed);
    match m {
        SourceMode::Off => {
            TUNED.store(false, Ordering::Relaxed);
            headbang::stop();
            stop_local_player();
            spotify::shutdown();
            station_hook::restore();
        }
        SourceMode::Local => {
            spotify::shutdown();
            station_hook::ensure_installed();
            ensure_local_player();
        }
        SourceMode::Spotify => {
            TUNED.store(false, Ordering::Relaxed);
            stop_local_player();
            station_hook::ensure_installed();
            spotify::ensure_controller();
        }
    }
    crate::settings::save();
}

pub fn step_volume(fwd: bool) -> String {
    let cur = VOLUME.load(Ordering::Relaxed);
    let next = if fwd { cur.saturating_add(5).min(100) } else { cur.saturating_sub(5) };
    VOLUME.store(next, Ordering::Relaxed);
    let f = next as f32 / 100.0;
    if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
        p.set_volume(f);
    }
    crate::settings::save();
    volume_line()
}

pub fn toggle_shuffle() -> String {
    let v = !SHUFFLE.load(Ordering::Relaxed);
    SHUFFLE.store(v, Ordering::Relaxed);
    rescan_folder();
    crate::settings::save();
    shuffle_line()
}

pub fn toggle_subfolders() -> String {
    let v = !SUBFOLDERS.load(Ordering::Relaxed);
    SUBFOLDERS.store(v, Ordering::Relaxed);
    rescan_folder();
    crate::settings::save();
    subfolders_line()
}

pub fn toggle_spatial() -> String {
    let v = !SPATIAL_ON.load(Ordering::Relaxed);
    SPATIAL_ON.store(v, Ordering::Relaxed);
    crate::settings::save();
    spatial_line()
}

pub fn headphones_mode() -> bool {
    HEADPHONES.load(Ordering::Relaxed)
}

/// Enables or disables Portable / On-Foot Headphones Mode.
/// Turning it OFF immediately stops playback if it was only driven by Headphones Mode.
pub fn set_headphones_mode(on: bool) {
    let prev = HEADPHONES.swap(on, Ordering::Relaxed);
    if prev && !on && HEADPHONES_DRIVING.swap(false, Ordering::Relaxed) {
        TUNED.store(false, Ordering::Relaxed);
        headbang::stop();
        let vol = VOLUME.load(Ordering::Relaxed) as f32 / 100.0;
        match mode() {
            SourceMode::Local => {
                if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
                    p.update_spatial(SpatialParams::SILENT);
                    p.set_playing(false);
                }
            }
            SourceMode::Spotify => {
                spotify::stop_playback_if_running(vol);
            }
            SourceMode::Off => {}
        }
    }
}

pub fn toggle_headphones() -> String {
    let next = !headphones_mode();
    set_headphones_mode(next);
    crate::settings::save();
    headphones_line()
}

pub fn spotify_alt_tab_pause() -> bool {
    spotify::spotify_alt_tab_pause()
}

pub fn set_spotify_alt_tab_pause(on: bool) {
    spotify::set_spotify_alt_tab_pause(on);
}

pub fn toggle_spotify_alt_tab_pause() -> String {
    let next = !spotify_alt_tab_pause();
    set_spotify_alt_tab_pause(next);
    crate::settings::save();
    spotify_alt_tab_pause_line()
}


pub fn rescan_folder() -> String {
    let dir = folder_path();
    ensure_folder(&dir);
    if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
        p.rescan(
            dir.clone(),
            SHUFFLE.load(Ordering::Relaxed),
            SUBFOLDERS.load(Ordering::Relaxed),
        );
    }
    format!("{}: {}", tr("Rescan Folder"), dir.display())
}

fn wide_str(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn open_music_folder() -> String {
    let dir = folder_path();
    ensure_folder(&dir);
    let path_str = dir.to_string_lossy();
    let op = wide_str("open");
    let target = wide_str(&path_str);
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
        log!("custom_radio: opened music folder {}", dir.display());
        format!("{}: {}", tr("Opened music folder"), dir.display())
    } else {
        log!("custom_radio: ShellExecuteW({}) failed ({rc})", dir.display());
        format!("{}: {}", tr("Could not open music folder"), dir.display())
    }
}

pub(crate) fn picking_folder() -> bool {
    PICKER_OPEN.load(Ordering::Acquire)
}

#[test]
fn folder_dialog_suspends_game_input_and_window_selection() {
    let previous = PICKER_OPEN.swap(true, Ordering::AcqRel);
    let focused = crate::game_focused();
    let window = crate::shot::game_window();
    PICKER_OPEN.store(previous, Ordering::Release);
    assert!(!focused && window.is_none());
}

pub fn choose_music_folder() -> String {
    if PICKER_OPEN.swap(true, Ordering::AcqRel) {
        return tr("Folder picker already open").into();
    }
    if let Some(old) = PICKER_THREAD.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = old.join();
    }
    let title = tr("Choose Custom Radio music folder").to_string();
    let spawned = std::thread::Builder::new()
        .name("mk-folder-pick".into())
        .spawn(move || {
            let chosen = pick_folder_dialog(&title);
            PICKER_OPEN.store(false, Ordering::Release);
            if !crate::stopping() && let Some(path) = chosen {
                log!("custom_radio: music folder set to {path}");
                set_folder(path);
                crate::settings::save();
                let _ = rescan_folder();
            }
        });
    match spawned {
        Ok(handle) => {
            *PICKER_THREAD.lock().unwrap_or_else(|p| p.into_inner()) = Some(handle);
            tr("Choose a folder in the Windows dialog").into()
        }
        Err(_) => {
            PICKER_OPEN.store(false, Ordering::Release);
            tr("Could not open folder picker").into()
        }
    }
}

unsafe extern "system" fn browse_callback(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    _lp: windows_sys::Win32::Foundation::LPARAM,
    _data: windows_sys::Win32::Foundation::LPARAM,
) -> i32 {
    const BFFM_INITIALIZED: u32 = 1;
    if msg == BFFM_INITIALIZED && !hwnd.is_null() {
        PICKER_HWND.store(hwnd as usize, Ordering::Release);
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                HWND_TOPMOST, PostMessageW, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow,
                SetWindowPos, WM_CLOSE,
            };
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            SetForegroundWindow(hwnd);
            if crate::stopping() {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
    }
    0
}

fn pick_folder_dialog(title: &str) -> Option<String> {
    use std::ffi::c_void;
    use windows_sys::Win32::UI::Shell::{
        BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
        SHGetPathFromIDListW,
    };

    const COINIT_APARTMENTTHREADED: u32 = 0x2;

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoTaskMemFree(pv: *const c_void);
    }

    let title_w = wide_str(title);
    unsafe {
        let hr = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
        let com_init = hr >= 0;
        let mut bi: BROWSEINFOW = std::mem::zeroed();
        bi.lpszTitle = title_w.as_ptr();
        bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
        bi.lpfn = Some(browse_callback);
        let pidl = SHBrowseForFolderW(&mut bi);
        PICKER_HWND.store(0, Ordering::Release);
        let result = if pidl.is_null() {
            None
        } else {
            let mut buf = [0u16; 260];
            let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr()) != 0;
            CoTaskMemFree(pidl as *const c_void);
            if ok {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                let s = String::from_utf16_lossy(&buf[..len]);
                if s.is_empty() { None } else { Some(s) }
            } else {
                None
            }
        };
        if com_init {
            CoUninitialize();
        }
        result
    }
}

pub fn next_track() -> String {
    match mode() {
        SourceMode::Local => {
            if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
                p.next();
            }
            tr("Next Song").into()
        }
        SourceMode::Spotify => {
            spotify::next_track();
            tr("Next Song").into()
        }
        SourceMode::Off => tr("Custom Radio").into(),
    }
}

pub fn prev_track() -> String {
    match mode() {
        SourceMode::Local => {
            if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
                p.prev();
            }
            tr("Previous Song").into()
        }
        SourceMode::Spotify => {
            spotify::prev_track();
            tr("Previous Song").into()
        }
        SourceMode::Off => tr("Custom Radio").into(),
    }
}

pub fn toggle_play_pause() -> String {
    match mode() {
        SourceMode::Local => {
            let cur = TUNED.load(Ordering::Relaxed);
            if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
                p.set_playing(!cur);
            }
            tr("Custom Radio").into()
        }
        SourceMode::Spotify => {
            spotify::toggle_play_pause();
            tr("Custom Radio").into()
        }
        SourceMode::Off => tr("Custom Radio").into(),
    }
}

pub fn set_repeat(on: bool) {
    REPEAT.store(on, Ordering::Relaxed);
    if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
        p.set_repeat(on);
    }
}

pub fn restart() -> String {
    match mode() {
        SourceMode::Local => {
            if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
                p.restart();
            }
            tr("track from the top").into()
        }
        SourceMode::Spotify => {
            spotify::prev_track();
            tr("track from the top").into()
        }
        SourceMode::Off => tr("Custom Radio").into(),
    }
}

pub fn nudge(delta: f32) -> String {
    match mode() {
        SourceMode::Local => {
            if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
                let sec = p.seek_delta(delta);
                let s = sec.max(0.0) as u32;
                return format!("{} {}:{:02}", tr("track at"), s / 60, s % 60);
            }
            tr("Custom Radio").into()
        }
        SourceMode::Spotify => "seek not supported for Spotify".into(),
        SourceMode::Off => tr("Custom Radio").into(),
    }
}

pub fn duration_line() -> String {
    match mode() {
        SourceMode::Local => {
            if let Some((pos, dur)) = LOCAL
                .lock()
                .ok()
                .and_then(|g| g.as_ref().and_then(|p| p.progress()))
            {
                if dur > 0.1 {
                    let ps = pos.max(0.0) as u32;
                    let ds = dur.max(0.0) as u32;
                    return format!("{}:{:02} / {}:{:02}", ps / 60, ps % 60, ds / 60, ds % 60);
                }
            }
            tr("Custom Radio").into()
        }
        SourceMode::Spotify => "Spotify".into(),
        SourceMode::Off => tr("off").into(),
    }
}

/// Returns the current track display string (`Artist - Title`) if tuned.
pub fn now_playing() -> Option<String> {
    match mode() {
        SourceMode::Local => LOCAL
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|p| p.now_playing()))
            .map(|t| t.display()),
        SourceMode::Spotify => spotify::cached_track()
            .filter(|t| !t.title.is_empty())
            .map(|t| t.display()),
        SourceMode::Off => None,
    }
}

fn is_audio_playing(want_play: bool) -> bool {
    if !want_play {
        return false;
    }
    match mode() {
        SourceMode::Local => LOCAL
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|p| p.is_playing()))
            .unwrap_or(false),
        SourceMode::Spotify => spotify::cached_track().is_some_and(|t| t.playing),
        SourceMode::Off => false,
    }
}

fn radio_power_on() -> bool {
    crate::lang::english(|| crate::radio::on_line() == "on")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlaybackResolution {
    pub want_play: bool,
    pub direct_stereo: bool,
    pub spatial_params: SpatialParams,
    pub driven_by_headphones: bool,
}

/// Resolves effective playback and spatial DSP parameters combining native WKTT / world
/// emitter state with Portable Headphones Mode and global Radio On/Off power state.
pub(crate) fn resolve_playback(
    mode: SourceMode,
    headphones: bool,
    radio_power: bool,
    spatial_on: bool,
    native_want_play: bool,
    native_direct_stereo: bool,
    native_spatial: SpatialParams,
) -> PlaybackResolution {
    if mode == SourceMode::Off {
        return PlaybackResolution {
            want_play: false,
            direct_stereo: false,
            spatial_params: SpatialParams::SILENT,
            driven_by_headphones: false,
        };
    }
    if headphones {
        if !radio_power {
            return PlaybackResolution {
                want_play: false,
                direct_stereo: false,
                spatial_params: SpatialParams::SILENT,
                driven_by_headphones: false,
            };
        }
        let mut direct = SpatialParams::DIRECT;
        if native_want_play {
            direct.mode |=
                native_spatial.mode & (spatial::MODE_DIALOGUE | spatial::MODE_CINEMATIC);
        }
        return PlaybackResolution {
            want_play: true,
            direct_stereo: true,
            spatial_params: direct,
            driven_by_headphones: !native_want_play,
        };
    }
    let eff_params = if !native_want_play {
        SpatialParams::SILENT
    } else if !spatial_on || native_direct_stereo {
        SpatialParams::DIRECT
    } else {
        native_spatial
    };
    PlaybackResolution {
        want_play: native_want_play,
        direct_stereo: native_direct_stereo,
        spatial_params: eff_params,
        driven_by_headphones: false,
    }
}

/// Called periodically from `radio::tick()` (~16 Hz) with live playback/spatial state.
/// Must remain non-blocking (zero OS/COM calls) because it runs on the game script thread.
pub fn tick(
    want_play: bool,
    in_vehicle: bool,
    direct_stereo: bool,
    spatial_params: SpatialParams,
    ped: Option<[u64; 2]>,
    veh: Option<[u64; 2]>,
) {
    LAST_TICK_MS.store(now_ms(), Ordering::Relaxed);
    let m = mode();
    if m == SourceMode::Off {
        HEADPHONES_DRIVING.store(false, Ordering::Relaxed);
        headbang::tick(false, ped, None);
        return;
    }

    let paused = is_gameplay_paused();
    let unpaused = WAS_PAUSED.swap(false, Ordering::Relaxed) && !paused;
    station_hook::ensure_installed();

    let res = resolve_playback(
        m,
        headphones_mode(),
        radio_power_on(),
        SPATIAL_ON.load(Ordering::Relaxed),
        want_play,
        direct_stereo,
        spatial_params,
    );
    HEADPHONES_DRIVING.store(res.driven_by_headphones, Ordering::Relaxed);
    TUNED.store(res.want_play, Ordering::Relaxed);

    let vol = VOLUME.load(Ordering::Relaxed) as f32 / 100.0;

    match m {
        SourceMode::Local => {
            ensure_local_player();
            if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
                p.update_spatial(res.spatial_params);
                p.set_volume(vol);
                p.set_playing(res.want_play);
                if unpaused {
                    p.notify_wake();
                }
            }
        }
        SourceMode::Spotify => {
            spotify::push_state(res.want_play, res.direct_stereo, res.spatial_params, vol);
            if unpaused {
                spotify::notify_wake();
            }
        }
        SourceMode::Off => {}
    }


    headbang::tick(in_vehicle && !paused && is_audio_playing(res.want_play), ped, veh);
}

pub fn shutdown() {
    TUNED.store(false, Ordering::Relaxed);
    HEADPHONES_DRIVING.store(false, Ordering::Relaxed);
    let hwnd = PICKER_HWND.swap(0, Ordering::AcqRel);
    if hwnd != 0 {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                hwnd as windows_sys::Win32::Foundation::HWND,
                windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                0,
                0,
            );
        }
    }
    if let Some(t) = PICKER_THREAD.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = t.join();
    }
    PICKER_OPEN.store(false, Ordering::Release);
    headbang::stop();
    stop_local_player();
    spotify::shutdown();
    station_hook::restore();
}

// ---------------------------------------------------------------------------
// Menu label helpers
// ---------------------------------------------------------------------------

pub fn mode_line() -> String {
    let source = mode();
    let val = match source {
        SourceMode::Off => tr("Off"),
        SourceMode::Local => tr("Local Folder"),
        SourceMode::Spotify => "Spotify",
    };
    let mut line = format!("{}: {val}", tr("Source"));
    if source != SourceMode::Off && !TUNED.load(Ordering::Relaxed) && !headphones_mode() {
        line.push_str(" - ");
        line.push_str(tr("WKTT inactive"));
    }
    line
}

pub fn status_detail() -> String {
    match mode() {
        SourceMode::Off => tr("Off").to_string(),
        SourceMode::Local => LOCAL
            .try_lock()
            .ok()
            .and_then(|g| g.as_ref().map(|p| p.live_status()))
            .unwrap_or_else(|| tr("scanning").to_string()),
        SourceMode::Spotify => {
            if spotify::is_detected() {
                tr("Spotify detected").to_string()
            } else {
                tr("Spotify not running").to_string()
            }
        }
    }
}

pub fn status_line() -> String {
    format!("{}: {}", tr("Status"), status_detail())
}

pub fn volume_line() -> String {
    format!("{}: {}%", tr("Volume"), VOLUME.load(Ordering::Relaxed))
}

pub fn shuffle_line() -> String {
    let val = if SHUFFLE.load(Ordering::Relaxed) { tr("On") } else { tr("Off") };
    format!("{}: {val}", tr("Shuffle"))
}

pub fn subfolders_line() -> String {
    let val = if SUBFOLDERS.load(Ordering::Relaxed) { tr("On") } else { tr("Off") };
    format!("{}: {val}", tr("Subfolders"))
}

pub fn spatial_line() -> String {
    let val = if SPATIAL_ON.load(Ordering::Relaxed) { tr("On") } else { tr("Off") };
    format!("{}: {val}", tr("Spatial Audio"))
}

pub fn headphones_line() -> String {
    let val = if headphones_mode() { tr("On") } else { tr("Off") };
    format!("{}: {val}", tr("Headphones Mode"))
}

pub fn spotify_alt_tab_pause_line() -> String {
    let val = if spotify_alt_tab_pause() { tr("On") } else { tr("Off") };
    format!("{}: {val}", tr("Spotify Alt-Tab Pause"))
}


pub fn jam_style() -> headbang::JamStyle {
    headbang::JamStyle::from_u8(JAM_STYLE.load(Ordering::Relaxed))
}

/// Cycles Jam Style: None -> Generic -> Rap -> Techno.
pub fn step_jam(fwd: bool) -> String {
    let n = headbang::JamStyle::COUNT as u8;
    let cur = JAM_STYLE.load(Ordering::Relaxed) % n;
    let next = if fwd { (cur + 1) % n } else { (cur + n - 1) % n };
    JAM_STYLE.store(next, Ordering::Relaxed);
    headbang::stop();
    crate::settings::save();
    jam_line()
}

pub fn jam_line() -> String {
    format!("{}: {}", tr("Jam Style"), tr(jam_style().label()))
}

pub fn to_settings() -> String {
    format!(
        "custom_radio_mode={}\ncustom_radio_volume={}\ncustom_radio_shuffle={}\ncustom_radio_subfolders={}\ncustom_radio_spatial={}\ncustom_radio_jam={}\ncustom_radio_folder={}\ncustom_radio_headphones={}\ncustom_radio_eq_preset={}\ncustom_radio_eq_bands={}\ncustom_radio_spotify_alt_tab_pause={}\n",
        MODE.load(Ordering::Relaxed),
        VOLUME.load(Ordering::Relaxed),
        u8::from(SHUFFLE.load(Ordering::Relaxed)),
        u8::from(SUBFOLDERS.load(Ordering::Relaxed)),
        u8::from(SPATIAL_ON.load(Ordering::Relaxed)),
        JAM_STYLE.load(Ordering::Relaxed),
        folder_setting(),
        u8::from(HEADPHONES.load(Ordering::Relaxed)),
        eq::eq_preset_idx(),
        eq::eq_bands_csv(),
        u8::from(spotify::spotify_alt_tab_pause()),
    )
}

pub fn from_settings(get: &dyn Fn(&str) -> Option<String>) {
    if let Some(v) = get("custom_radio_mode").and_then(|s| s.parse::<u8>().ok()) {
        MODE.store(v.min(2), Ordering::Relaxed);
    }
    if let Some(v) = get("custom_radio_volume").and_then(|s| s.parse::<u8>().ok()) {
        VOLUME.store(v.min(100), Ordering::Relaxed);
    }
    if let Some(v) = get("custom_radio_shuffle").and_then(|s| s.parse::<u8>().ok()) {
        SHUFFLE.store(v != 0, Ordering::Relaxed);
    }
    if let Some(v) = get("custom_radio_subfolders").and_then(|s| s.parse::<u8>().ok()) {
        SUBFOLDERS.store(v != 0, Ordering::Relaxed);
    }
    if let Some(v) = get("custom_radio_spatial").and_then(|s| s.parse::<u8>().ok()) {
        SPATIAL_ON.store(v != 0, Ordering::Relaxed);
    }
    if let Some(v) = get("custom_radio_jam").and_then(|s| s.parse::<u8>().ok()) {
        JAM_STYLE.store(headbang::JamStyle::from_u8(v) as u8, Ordering::Relaxed);
    }
    if let Some(v) = get("custom_radio_folder") {
        set_folder(v);
    }
    HEADPHONES.store(
        get("custom_radio_headphones").and_then(|s| s.parse::<u8>().ok()).is_some_and(|v| v != 0),
        Ordering::Relaxed,
    );
    let preset_raw = get("custom_radio_eq_preset").or_else(|| get("eq_preset"));
    let bands_raw = get("custom_radio_eq_bands").or_else(|| get("eq_bands"));
    eq::apply_eq_settings(preset_raw.as_deref(), bands_raw.as_deref());
    spotify::ALT_TAB_PAUSE.store(
        get("custom_radio_spotify_alt_tab_pause")
            .and_then(|s| s.parse::<u8>().ok())
            .is_some_and(|v| v != 0),
        Ordering::Relaxed,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::custom_radio::spatial::{MODE_DIALOGUE, StereoGain};

    #[test]
    fn headphones_mode_plays_direct_stereo_on_foot_and_across_vehicle_transitions() {
        let exterior = SpatialParams {
            gain: StereoGain { left: 0.35, right: 0.2 },
            mode: 0,
            cutoff_hz: 3200.0,
            stereo_width: 0.1,
            bass_cut: StereoGain::UNITY,
        };

        // Headphones OFF: follows native WKTT / 3D exterior rules unchanged.
        let off_idle = resolve_playback(SourceMode::Local, false, true, true, false, false, SpatialParams::SILENT);
        assert!(!off_idle.want_play);
        assert_eq!(off_idle.spatial_params, SpatialParams::SILENT);
        assert!(!off_idle.driven_by_headphones);

        let off_ext = resolve_playback(SourceMode::Local, false, true, true, true, false, exterior);
        assert!(off_ext.want_play);
        assert!(!off_ext.direct_stereo);
        assert_eq!(off_ext.spatial_params, exterior);

        // Headphones ON + on foot (not tuned to WKTT): plays DIRECT stereo for both Local and Spotify.
        for src in [SourceMode::Local, SourceMode::Spotify] {
            let on_foot = resolve_playback(src, true, true, true, false, false, SpatialParams::SILENT);
            assert!(on_foot.want_play);
            assert!(on_foot.direct_stereo);
            assert_eq!(on_foot.spatial_params, SpatialParams::DIRECT);
            assert!(on_foot.driven_by_headphones);
        }

        // Headphones ON near exterior 3D boombox: keeps DIRECT stereo instead of attenuated 3D.
        let near_boombox = resolve_playback(SourceMode::Local, true, true, true, true, false, exterior);
        assert!(near_boombox.want_play);
        assert!(near_boombox.direct_stereo);
        assert_eq!(near_boombox.spatial_params, SpatialParams::DIRECT);
        assert!(!near_boombox.driven_by_headphones);

        // Headphones ON across vehicle boarding -> seated (non-WKTT) -> seated (WKTT) -> exiting -> on foot:
        let transitions = [
            (false, false, SpatialParams::SILENT), // on foot
            (false, true, SpatialParams::SILENT),  // seated in car with non-WKTT station
            (true, true, SpatialParams::DIRECT),   // seated in car with WKTT
            (false, false, SpatialParams::SILENT), // exited car back to on foot
        ];
        for (nat_play, nat_dir, nat_sp) in transitions {
            let r = resolve_playback(SourceMode::Local, true, true, true, nat_play, nat_dir, nat_sp);
            assert!(r.want_play);
            assert!(r.direct_stereo);
            assert_eq!(r.spatial_params, SpatialParams::DIRECT);
        }

        // Preserves dialogue ducking flag if native WKTT is active.
        let mut ducked = SpatialParams::DIRECT;
        ducked.mode |= MODE_DIALOGUE;
        let r_duck = resolve_playback(SourceMode::Local, true, true, true, true, true, ducked);
        assert_eq!(r_duck.spatial_params.mode & MODE_DIALOGUE, MODE_DIALOGUE);

        // Respects Radio On/Off power OFF and SourceMode::Off even when Headphones is ON.
        let power_off = resolve_playback(SourceMode::Local, true, false, true, false, false, SpatialParams::SILENT);
        assert!(!power_off.want_play);
        assert_eq!(power_off.spatial_params, SpatialParams::SILENT);

        let source_off = resolve_playback(SourceMode::Off, true, true, true, false, false, SpatialParams::SILENT);
        assert!(!source_off.want_play);
        assert_eq!(source_off.spatial_params, SpatialParams::SILENT);
    }

    #[test]
    fn custom_curve_survives_restart_with_a_builtin_preset_selected() {
        let _lock = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let original = to_settings();
        let restore = |settings: &str| {
            from_settings(&|k| {
                settings.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=').map(str::to_string))
            });
        };
        let custom = [2, -3, 5, 0, 0, 1, -2, 4, 0, 6];
        for preset in [EqPreset::Flat, EqPreset::BassBoost] {
            eq::set_eq_bands_custom(custom);
            eq::set_eq_preset(preset);
            let saved = to_settings();
            eq::apply_eq_settings(None, None);
            restore(&saved);
            assert_eq!(eq::eq_preset(), preset);
            assert_eq!(eq::eq_bands(), preset.gains().unwrap());
            eq::set_eq_preset(EqPreset::Custom);
            assert_eq!(eq::eq_bands(), custom);
        }
        restore(&original);
    }

    #[test]
    fn headphones_toggle_off_clears_driven_state_and_settings_roundtrip() {
        let _lock = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let prev_hp = HEADPHONES.load(Ordering::Relaxed);
        let prev_at = spotify::ALT_TAB_PAUSE.load(Ordering::Relaxed);
        let prev_preset = eq::eq_preset();
        let prev_custom = eq::eq_bands_csv();

        // Turning headphones OFF clears TUNED and HEADPHONES_DRIVING cleanly.
        HEADPHONES.store(true, Ordering::Relaxed);
        HEADPHONES_DRIVING.store(true, Ordering::Relaxed);
        TUNED.store(true, Ordering::Relaxed);
        set_headphones_mode(false);
        assert!(!headphones_mode());
        assert!(!HEADPHONES_DRIVING.load(Ordering::Relaxed));
        assert!(!TUNED.load(Ordering::Relaxed));

        // Round-trip settings serialization for headphones, EQ, and Alt-Tab pause.
        HEADPHONES.store(true, Ordering::Relaxed);
        spotify::ALT_TAB_PAUSE.store(true, Ordering::Relaxed);
        let custom = [4, 3, 1, 0, -1, 0, 2, 3, 2, 1];
        eq::set_eq_bands_custom(custom);
        let saved = to_settings();
        assert!(saved.contains("custom_radio_headphones=1\n"));
        assert!(saved.contains("custom_radio_eq_preset=6\n"));
        assert!(saved.contains("custom_radio_eq_bands=4,3,1,0,-1,0,2,3,2,1\n"));
        assert!(saved.contains("custom_radio_spotify_alt_tab_pause=1\n"));

        // Reset in-memory values and restore from serialized text.
        HEADPHONES.store(false, Ordering::Relaxed);
        spotify::ALT_TAB_PAUSE.store(false, Ordering::Relaxed);
        let _ = eq::reset_eq();
        from_settings(&|k| {
            saved
                .lines()
                .find_map(|l| l.strip_prefix(k)?.strip_prefix('=').map(str::to_string))
        });
        assert!(headphones_mode());
        assert!(spotify_alt_tab_pause());
        assert_eq!(eq::eq_preset(), EqPreset::Custom);
        assert_eq!(eq::eq_bands(), custom);

        // Restore original test environment.
        HEADPHONES.store(prev_hp, Ordering::Relaxed);
        spotify::ALT_TAB_PAUSE.store(prev_at, Ordering::Relaxed);
        eq::apply_eq_settings(Some(prev_preset.key()), Some(&prev_custom));
    }
}
