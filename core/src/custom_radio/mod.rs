//! Custom Radio (Local Folder Music + Spotify Desktop) integrated into the in-game radio.
//!
//! When enabled, tuning to WKTT (`0x8aa15692`) on the in-game radio wheel plays
//! either local audio files (decoded via Windows Media Foundation and processed
//! through our 3D spatial DSP) or controls Spotify Desktop (via `WM_APPCOMMAND`
//! + Windows Core Audio session volume).

pub mod headbang;
pub mod local_player;
pub mod spatial;
pub mod spotify;
pub mod station_hook;

use crate::custom_radio::local_player::LocalPlayer;
use crate::custom_radio::spatial::SpatialParams;
use crate::lang::tr;
use crate::log;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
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
/// In-car jam animation style (`headbang::JamStyle`), default Generic.
pub static JAM_STYLE: AtomicU8 = AtomicU8::new(headbang::JamStyle::Generic as u8);

static TUNED: AtomicBool = AtomicBool::new(false);
static REPEAT: AtomicBool = AtomicBool::new(false);
static FOLDER: Mutex<String> = Mutex::new(String::new());
static LOCAL: Mutex<Option<LocalPlayer>> = Mutex::new(None);
static EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static WAS_PAUSED: AtomicBool = AtomicBool::new(false);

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
        headbang::tick(false, ped, None);
        return;
    }

    let unpaused = WAS_PAUSED.swap(false, Ordering::Relaxed) && !is_gameplay_paused();
    station_hook::ensure_installed();
    TUNED.store(want_play, Ordering::Relaxed);

    let vol = VOLUME.load(Ordering::Relaxed) as f32 / 100.0;
    let spatial = SPATIAL_ON.load(Ordering::Relaxed);
    let eff_params = if !want_play {
        SpatialParams::SILENT
    } else if !spatial || direct_stereo {
        SpatialParams::DIRECT
    } else {
        spatial_params
    };

    match m {
        SourceMode::Local => {
            ensure_local_player();
            if let Some(p) = LOCAL.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
                p.update_spatial(eff_params);
                p.set_volume(vol);
                p.set_playing(want_play);
                if unpaused {
                    p.notify_wake();
                }
            }
        }
        SourceMode::Spotify => {
            spotify::push_state(want_play, direct_stereo, eff_params, vol);
            if unpaused {
                spotify::notify_wake();
            }
        }
        SourceMode::Off => {}
    }


    headbang::tick(in_vehicle && is_audio_playing(want_play), ped, veh);
}

pub fn shutdown() {
    TUNED.store(false, Ordering::Relaxed);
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
    if source == SourceMode::Local {
        if let Ok(guard) = LOCAL.try_lock() {
            if let Some(player) = guard.as_ref() {
                line.push_str(&format!(" ({})", player.scan_status()));
            }
        }
    }
    if source != SourceMode::Off && !TUNED.load(Ordering::Relaxed) {
        line.push_str(" - ");
        line.push_str(tr("WKTT inactive"));
    }
    line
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
        "custom_radio_mode={}\ncustom_radio_volume={}\ncustom_radio_shuffle={}\ncustom_radio_subfolders={}\ncustom_radio_spatial={}\ncustom_radio_jam={}\ncustom_radio_folder={}\n",
        MODE.load(Ordering::Relaxed),
        VOLUME.load(Ordering::Relaxed),
        u8::from(SHUFFLE.load(Ordering::Relaxed)),
        u8::from(SUBFOLDERS.load(Ordering::Relaxed)),
        u8::from(SPATIAL_ON.load(Ordering::Relaxed)),
        JAM_STYLE.load(Ordering::Relaxed),
        folder_setting(),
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
}
