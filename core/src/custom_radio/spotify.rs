#![allow(unsafe_op_in_unsafe_fn)]
//! Spotify Desktop controller for Custom Radio.
//!
//! - Detects Spotify Desktop (`Spotify.exe`) top-level window to read live
//!   `Artist - Title` metadata and playback state (playing vs paused).
//! - Sends `WM_APPCOMMAND` (`PLAY_PAUSE`, `NEXTTRACK`, `PREVIOUSTRACK`) directly
//!   to Spotify's window handle so it doesn't interfere with other media apps.
//! - Inspects Spotify's Windows audio sessions across **all** active render
//!   endpoints (`IMMDeviceEnumerator::EnumAudioEndpoints`) and unmutes + sets
//!   `ISimpleAudioVolume` on every Spotify session.
//! - If Spotify is routed to a non-default (silent/alternate) output — e.g. from
//!   a virtual audio cable or another radio mod — automatically captures
//!   Spotify's audio tree via Windows 10 20348+ / Win11 WASAPI Process Loopback
//!   and plays it through `SpatialProcessor` -> `WaveOut` on the default speakers.

mod exit_restore;

use crate::custom_radio::local_player::WaveOut;
use crate::custom_radio::spatial::{MODE_INTERIOR, SpatialParams, SpatialProcessor, SpatialSettings};
use crate::log;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_OBJECT_0};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcessId, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, WM_APPCOMMAND,
};

const APPCOMMAND_MEDIA_NEXTTRACK: isize = 11 << 16;
const APPCOMMAND_MEDIA_PREVIOUSTRACK: isize = 12 << 16;
const APPCOMMAND_MEDIA_PLAY_PAUSE: isize = 14 << 16;

const BLOCK_FRAMES: usize = 1024;
const PRIME_BLOCKS: usize = 4;
const PAUSE_GRACE_UNPAUSED: Duration = Duration::from_millis(750);
const PAUSE_GRACE_MENU: Duration = Duration::from_millis(150);
const APPCOMMAND_SETTLE: Duration = Duration::from_millis(600);
const MAX_RESUME_ATTEMPTS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioRoute {
    None,
    DefaultEndpoint,
    AlternateEndpoint,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpotifyTrack {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

impl SpotifyTrack {
    pub fn display(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} - {}", self.artist, self.title)
        }
    }
}

static LAST_TRACK: Mutex<Option<SpotifyTrack>> = Mutex::new(None);
static DETECTED: AtomicBool = AtomicBool::new(false);
/// Optional toggle: auto-pause Spotify when the game window loses foreground focus (Alt-Tab).
pub static ALT_TAB_PAUSE: AtomicBool = AtomicBool::new(false);
static PAUSED_BY_ALT_TAB: AtomicBool = AtomicBool::new(false);
static LAST_ROUTE: Mutex<Option<AudioRoute>> = Mutex::new(None);
static LOOPBACK: Mutex<Option<SpotifyLoopback>> = Mutex::new(None);
static PID_CACHE: Mutex<Option<(Instant, Vec<u32>, u32)>> = Mutex::new(None);

pub fn spotify_alt_tab_pause() -> bool {
    ALT_TAB_PAUSE.load(Ordering::Relaxed)
}

pub fn set_spotify_alt_tab_pause(on: bool) {
    ALT_TAB_PAUSE.store(on, Ordering::Relaxed);
    if !on {
        PAUSED_BY_ALT_TAB.store(false, Ordering::Relaxed);
    }
    notify_wake();
}

pub fn is_paused_by_alt_tab() -> bool {
    PAUSED_BY_ALT_TAB.load(Ordering::Relaxed)
}

fn is_game_window_focused() -> bool {
    if crate::custom_radio::picking_folder() {
        return true;
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() || IsIconic(fg) != 0 {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        pid == GetCurrentProcessId()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AltTabAction {
    None,
    Pause,
    Resume,
}

/// Tracks foreground focus transitions so Spotify auto-pauses only when MKTrainerVI
/// was actively playing it and resumes only what Alt-Tab itself paused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AltTabState {
    focus_lost_handled: bool,
    paused_by_alt_tab: bool,
    resume_attempts: u8,
    missing_since: Option<Instant>,
}

impl AltTabState {
    pub(crate) fn new(initially_focused: bool) -> Self {
        Self {
            focus_lost_handled: !initially_focused,
            paused_by_alt_tab: false,
            resume_attempts: 0,
            missing_since: None,
        }
    }

    pub(crate) fn is_paused_by_alt_tab(&self) -> bool {
        self.paused_by_alt_tab
    }

    pub(crate) fn is_silencing(&self, game_focused: bool) -> bool {
        // While waiting for reliable playback metadata, silence only the
        // Spotify session/loopback. This does not confer permission to resume.
        !game_focused && (self.paused_by_alt_tab || !self.focus_lost_handled)
    }

    pub(crate) fn reset(&mut self, game_focused: bool) {
        *self = Self::new(game_focused);
    }

    pub(crate) fn mark_paused(&mut self) {
        self.paused_by_alt_tab = true;
        self.focus_lost_handled = true;
        self.resume_attempts = 0;
        self.missing_since = None;
    }

    pub(crate) fn mark_resume_attempted(&mut self) {
        self.resume_attempts = self.resume_attempts.saturating_add(1);
    }

    pub(crate) fn update(
        &mut self,
        enabled: bool,
        game_focused: bool,
        want_play: bool,
        gameplay_paused: bool,
        spotify_playing: Option<bool>,
        cmd_settled: bool,
        mod_paused_already: bool,
    ) -> AltTabAction {
        if !enabled {
            self.reset(game_focused);
            return AltTabAction::None;
        }

        if !game_focused || spotify_playing.is_some() {
            self.missing_since = None;
        }
        if !game_focused {
            self.resume_attempts = 0;

            if self.paused_by_alt_tab {
                // If the user manually hit Play in Spotify while Alt-Tabbed, yield cleanly.
                if cmd_settled && spotify_playing == Some(true) {
                    self.paused_by_alt_tab = false;
                }
                return AltTabAction::None;
            }

            if self.focus_lost_handled {
                return AltTabAction::None;
            }

            let mk_actively_playing = want_play && !gameplay_paused && !mod_paused_already;
            if !mk_actively_playing {
                self.focus_lost_handled = true;
                return AltTabAction::None;
            }

            match spotify_playing {
                Some(true) => {
                    if cmd_settled {
                        AltTabAction::Pause
                    } else {
                        AltTabAction::None
                    }
                }
                Some(false) => {
                    self.focus_lost_handled = true;
                    AltTabAction::None
                }
                // A tray window can disappear or lose its title temporarily.
                // Retry on a later tick without sending a blind toggle.
                None => AltTabAction::None,
            }
        } else {
            self.focus_lost_handled = false;

            if !self.paused_by_alt_tab {
                self.resume_attempts = 0;
                return AltTabAction::None;
            }

            if !want_play {
                self.paused_by_alt_tab = false;
                self.resume_attempts = 0;
                return AltTabAction::None;
            }

            if gameplay_paused || !cmd_settled {
                return AltTabAction::None;
            }

            match spotify_playing {
                Some(true) => {
                    self.paused_by_alt_tab = false;
                    self.resume_attempts = 0;
                    AltTabAction::None
                }
                Some(false) => {
                    if self.resume_attempts < MAX_RESUME_ATTEMPTS {
                        AltTabAction::Resume
                    } else {
                        self.paused_by_alt_tab = false;
                        self.resume_attempts = 0;
                        AltTabAction::None
                    }
                }
                None => {
                    // A live audio session can briefly lose its tray title on
                    // focus return. Never toggle without a fresh window match.
                    if self.missing_since.get_or_insert_with(Instant::now).elapsed() >= APPCOMMAND_SETTLE {
                        self.reset(true);
                    }
                    AltTabAction::None
                }
            }
        }
    }
}

fn invalidate_pid_cache() {
    if let Ok(mut g) = PID_CACHE.lock() {
        *g = None;
    }
}

/// Collects all PIDs whose executable name is `Spotify.exe` (case-insensitive)
/// and determines the root Spotify PID (for process-tree loopback capture).
/// Cached for 2 seconds to avoid redundant process snapshots.
fn spotify_processes() -> (Vec<u32>, u32) {
    if let Ok(g) = PID_CACHE.lock() {
        if let Some((at, pids, root)) = g.as_ref() {
            if at.elapsed() < Duration::from_secs(2) {
                return (pids.clone(), *root);
            }
        }
    }

    let mut entries = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return (Vec::new(), 0);
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let len = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                let name = String::from_utf16_lossy(&pe.szExeFile[..len]);
                if name.eq_ignore_ascii_case("spotify.exe") {
                    entries.push((pe.th32ProcessID, pe.th32ParentProcessID));
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    let pids: Vec<u32> = entries.iter().map(|&(pid, _)| pid).collect();
    let root = if pids.is_empty() {
        0
    } else {
        let parents: HashMap<u32, u32> = entries.iter().copied().collect();
        // Pick the ancestor whose parent is not another Spotify.exe process.
        entries
            .iter()
            .find(|&&(_, parent)| !parents.contains_key(&parent))
            .map(|&(pid, _)| pid)
            .unwrap_or(pids[0])
    };
    if let Ok(mut g) = PID_CACHE.lock() {
        *g = Some((Instant::now(), pids.clone(), root));
    }
    (pids, root)
}

fn spotify_pids() -> Vec<u32> {
    spotify_processes().0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SpotifyWindow {
    hwnd: HWND,
    pid: u32,
}

impl SpotifyWindow {
    fn toggle_if_playing_is(self, expected: bool) -> bool {
        let Some(title) = window_title(self.hwnd) else { return false };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(self.hwnd, &mut pid) };
        if pid != self.pid || known_playback(&title) != Some(expected) {
            return false;
        }
        unsafe { PostMessageW(self.hwnd, WM_APPCOMMAND, 0, APPCOMMAND_MEDIA_PLAY_PAUSE) != 0 }
    }
}

struct EnumCtx {
    pids: Vec<u32>,
    include_tray: bool,
    found: Option<(SpotifyWindow, String)>,
    ambiguous_tray: bool,
}

impl EnumCtx {
    fn consider(&mut self, window: SpotifyWindow, visible: bool, title: String) -> bool {
        if visible {
            self.found = Some((window, title));
            return true;
        }
        // Spotify also owns invisible helper windows. Only a single matching
        // playback title is usable, and a visible window always takes priority.
        if self.include_tray && known_playback(&title).is_some() {
            if self.found.is_some() || self.ambiguous_tray {
                self.ambiguous_tray = true;
                self.found = None;
            } else {
                self.found = Some((window, title));
            }
        }
        false
    }
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
    let ctx = unsafe { &mut *(lparam as *mut EnumCtx) };
    let visible = unsafe { IsWindowVisible(hwnd) } != 0;
    if !visible && !ctx.include_tray {
        return 1;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if !ctx.pids.contains(&pid) {
        return 1;
    }
    if let Some(title) = window_title(hwnd)
        && ctx.consider(SpotifyWindow { hwnd, pid }, visible, title)
    {
        return 0;
    }
    1
}

fn window_title(hwnd: HWND) -> Option<String> {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return None;
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    let got = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if got > 0 {
        let title = String::from_utf16_lossy(&buf[..got as usize]);
        if !title.trim().is_empty() {
            return Some(title);
        }
    }
    None
}

fn find_spotify_window(include_tray: bool) -> Option<(SpotifyWindow, String)> {
    let pids = spotify_pids();
    if pids.is_empty() {
        return None;
    }
    let mut ctx = EnumCtx { pids, include_tray, found: None, ambiguous_tray: false };
    unsafe {
        EnumWindows(Some(enum_cb), &mut ctx as *mut EnumCtx as LPARAM);
    }
    // A hidden Spotify window still owns a mixer session. Keep the normal
    // two-second PID cache instead of taking a process snapshot every tick.
    ctx.found
}

/// Metadata without an artist may be useful for display but is too ambiguous
/// to justify a play/pause toggle.
fn known_playback(raw: &str) -> Option<bool> {
    let t = raw.trim();
    if t.eq_ignore_ascii_case("Spotify")
        || t.eq_ignore_ascii_case("Spotify Free")
        || t.eq_ignore_ascii_case("Spotify Premium")
    {
        return Some(false);
    }
    let (artist, title) = t.split_once(" - ")?;
    (!artist.trim().is_empty() && !title.trim().is_empty()).then_some(true)
}

/// Parses Spotify's window title (`"Artist - Track"` when playing, `"Spotify*"` when paused).
pub fn parse_window_title(raw: &str) -> SpotifyTrack {
    let t = raw.trim();
    if t.is_empty() || known_playback(t) == Some(false) {
        return SpotifyTrack {
            title: String::new(),
            artist: String::new(),
            playing: false,
        };
    }
    if let Some((artist, title)) = t.split_once(" - ") {
        SpotifyTrack {
            title: title.trim().to_string(),
            artist: artist.trim().to_string(),
            playing: true,
        }
    } else {
        SpotifyTrack {
            title: t.to_string(),
            artist: String::new(),
            playing: true,
        }
    }
}

/// Polls Spotify's current track and playback state.
pub fn poll() -> Option<SpotifyTrack> {
    poll_window(false).0
}

fn poll_window(include_tray: bool) -> (Option<SpotifyTrack>, Option<(SpotifyWindow, bool)>) {
    let Some((window, raw)) = find_spotify_window(include_tray) else {
        DETECTED.store(false, Ordering::Relaxed);
        if let Ok(mut g) = LAST_TRACK.lock() {
            *g = None;
        }
        return (None, None);
    };
    DETECTED.store(true, Ordering::Relaxed);
    let track = parse_window_title(&raw);
    if let Ok(mut g) = LAST_TRACK.lock() {
        *g = Some(track.clone());
    }
    (Some(track), known_playback(&raw).map(|playing| (window, playing)))
}

pub fn is_detected() -> bool {
    DETECTED.load(Ordering::Relaxed)
}

pub fn cached_track() -> Option<SpotifyTrack> {
    LAST_TRACK.lock().ok().and_then(|g| g.clone())
}

fn send_appcommand(cmd: isize) -> bool {
    let Some((window, _)) = find_spotify_window(false) else {
        return false;
    };
    unsafe { PostMessageW(window.hwnd, WM_APPCOMMAND, 0, cmd) != 0 }
}

pub fn next_track() -> bool {
    send_appcommand(APPCOMMAND_MEDIA_NEXTTRACK)
}

pub fn prev_track() -> bool {
    send_appcommand(APPCOMMAND_MEDIA_PREVIOUSTRACK)
}

pub fn toggle_play_pause() -> bool {
    send_appcommand(APPCOMMAND_MEDIA_PLAY_PAUSE)
}

/// Sets Spotify's Windows audio session volume (`0.0..=1.0`) and mute state across
/// all active render endpoints, returning whether Spotify's active audio session
/// is on the default output or an alternate/silent output.
fn sync_audio_sessions(
    restore: &mut exit_restore::ExitRestore,
    level: f32,
    balance: [f32; 2],
    mute: bool,
) -> AudioRoute {
    let pids = spotify_pids();
    if pids.is_empty() {
        return AudioRoute::None;
    }
    let level = level.clamp(0.0, 1.0);
    let (route, mut sessions) = unsafe { inspect_sessions(&pids) };
    sessions.retain(|session| session.set(level, balance, mute));
    restore.update(sessions);
    if let Ok(mut last) = LAST_ROUTE.lock() {
        if *last != Some(route) {
            *last = Some(route);
            log!("custom_radio: spotify audio route = {:?}", route);
        }
    }
    route
}

/// Updates or stops the WASAPI process loopback capture thread based on playback state.
pub fn update_loopback(active: bool, params: SpatialParams, volume: f32) {
    let mut guard = LOOPBACK.lock().unwrap_or_else(|p| p.into_inner());
    if !active {
        if let Some(lb) = guard.as_ref() {
            lb.set_playing(false);
        }
        return;
    }
    let (_, root_pid) = spotify_processes();
    if root_pid == 0 {
        return;
    }
    let need_restart = guard.as_ref().is_none_or(|lb| lb.root_pid() != root_pid);
    if need_restart {
        if let Some(mut old) = guard.take() {
            old.shutdown();
        }
        *guard = Some(SpotifyLoopback::start(root_pid));
    }
    if let Some(lb) = guard.as_ref() {
        lb.update_spatial(params, volume);
        lb.set_playing(true);
    }
}

pub fn stop_loopback() {
    if let Some(mut lb) = LOOPBACK.lock().unwrap_or_else(|p| p.into_inner()).take() {
        lb.shutdown();
    }
}

pub fn shutdown() {
    stop_controller();
    exit_restore::drain_callbacks();
    stop_loopback();
    PAUSED_BY_ALT_TAB.store(false, Ordering::Relaxed);
    DETECTED.store(false, Ordering::Relaxed);
    invalidate_pid_cache();
}

// ---------------------------------------------------------------------------
// Background Spotify controller thread (keeps all OS/COM calls off game thread)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct SpotifyState {
    want_play: bool,
    direct_stereo: bool,
    params: SpatialParams,
    volume: f32,
}

impl Default for SpotifyState {
    fn default() -> Self {
        Self {
            want_play: false,
            direct_stereo: false,
            params: SpatialParams::SILENT,
            volume: 1.0,
        }
    }
}

struct ControllerShared {
    stop: AtomicBool,
    state: Mutex<SpotifyState>,
    cv: Condvar,
}

struct SpotifyController {
    shared: Arc<ControllerShared>,
    thread: Option<JoinHandle<()>>,
}

static CONTROLLER: Mutex<Option<SpotifyController>> = Mutex::new(None);

pub fn ensure_controller() {
    let mut guard = CONTROLLER.lock().unwrap_or_else(|p| p.into_inner());
    // A script tick can outlive a source change or the start of core unload.
    if crate::stopping() || super::mode() != super::SourceMode::Spotify {
        return;
    }
    if guard.is_none() {
        let shared = Arc::new(ControllerShared {
            stop: AtomicBool::new(false),
            state: Mutex::new(SpotifyState::default()),
            cv: Condvar::new(),
        });
        let s = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("mk-spotify-ctrl".into())
            .spawn(move || controller_thread(s))
            .ok();
        *guard = Some(SpotifyController { shared, thread });
    }
}

fn stop_controller() {
    if let Some(mut ctrl) = CONTROLLER.lock().unwrap_or_else(|p| p.into_inner()).take() {
        ctrl.shared.stop.store(true, Ordering::Relaxed);
        ctrl.shared.cv.notify_all();
        if let Some(h) = ctrl.thread.take() {
            let _ = h.join();
        }
    }
}

/// Wakes Spotify controller and loopback threads immediately (e.g. right after unpausing).
pub fn notify_wake() {
    if let Ok(guard) = CONTROLLER.try_lock() {
        if let Some(ctrl) = guard.as_ref() {
            ctrl.shared.cv.notify_all();
        }
    }
    if let Ok(lb_guard) = LOOPBACK.try_lock() {
        if let Some(lb) = lb_guard.as_ref() {
            lb.shared.cv.notify_all();
        }
    }
}

/// Stops playback on an already-running controller/loopback without spawning a new thread.
pub(crate) fn stop_playback_if_running(volume: f32) {
    if let Ok(lb_guard) = LOOPBACK.try_lock() {
        if let Some(lb) = lb_guard.as_ref() {
            lb.update_spatial(SpatialParams::SILENT, volume);
            lb.set_playing(false);
        }
    }
    if let Ok(guard) = CONTROLLER.try_lock() {
        if let Some(ctrl) = guard.as_ref() {
            let mut st = ctrl.shared.state.lock().unwrap_or_else(|p| p.into_inner());
            st.want_play = false;
            st.direct_stereo = false;
            st.params = SpatialParams::SILENT;
            st.volume = volume;
            ctrl.shared.cv.notify_all();
        }
    }
}

/// Non-blocking state update called from the game script thread (<1 us, zero OS/COM calls).
pub fn push_state(want_play: bool, direct_stereo: bool, params: SpatialParams, volume: f32) {
    ensure_controller();
    // Immediately forward spatial pan/volume to loopback if already active.
    if let Ok(lb_guard) = LOOPBACK.try_lock() {
        if let Some(lb) = lb_guard.as_ref() {
            lb.update_spatial(params, volume);
        }
    }
    if let Ok(guard) = CONTROLLER.try_lock() {
        if let Some(ctrl) = guard.as_ref() {
            let mut st = ctrl.shared.state.lock().unwrap_or_else(|p| p.into_inner());
            let changed_play = st.want_play != want_play;
            let changed_gain = (st.params.gain.left - params.gain.left).abs() > 0.03
                || (st.params.gain.right - params.gain.right).abs() > 0.03;
            *st = SpotifyState {
                want_play,
                direct_stereo,
                params,
                volume,
            };
            if changed_play || changed_gain {
                ctrl.shared.cv.notify_all();
            }
        }
    }
}

fn controller_thread(shared: Arc<ControllerShared>) {
    let _com = ComApartment::init();
    let mut game_pause_owner = None;
    while let Some(closed) = control_until_close(&shared, &mut game_pause_owner) {
        // Ignore trailing ticks during suspend. If a close was cancelled,
        // resume only when gameplay is still advancing after the grace period.
        let since_close = Instant::now();
        stop_loopback();
        while !shared.stop.load(Ordering::Relaxed) {
            let tick = super::LAST_TICK_MS.load(Ordering::Relaxed);
            let guard = shared.state.lock().unwrap_or_else(|p| p.into_inner());
            let _ = shared.cv.wait_timeout(guard, Duration::from_millis(100));
            if super::LAST_TICK_MS.load(Ordering::Relaxed) != tick
                && closed.can_resume(since_close.elapsed())
            {
                break;
            }
        }
    }
}

fn control_until_close(
    shared: &ControllerShared,
    game_pause_owner: &mut Option<SpotifyWindow>,
) -> Option<exit_restore::ClosingWindow> {
    // Keep ownership across pauses, station changes and temporary loss of the session.
    let mut restore = exit_restore::ExitRestore::default();
    let mut was_tuned = false;
    let mut untuned_since: Option<Instant> = None;
    let mut last_appcommand: Option<Instant> = None;
    let mut resume_attempts: u8 = 0;
    let mut alt_tab = AltTabState::new(is_game_window_focused());
    let mut paused_window = None;
    let mut last_sync = Instant::now() - Duration::from_secs(10);
    let mut last_applied: Option<(bool, i32, i32, i32)> = None;
    let mut known_route = AudioRoute::None;

    while !shared.stop.load(Ordering::Relaxed) {
        if let Some(window) = restore.closing_window() {
            PAUSED_BY_ALT_TAB.store(false, Ordering::Relaxed);
            return Some(window);
        }
        let st = {
            let guard = shared.state.lock().unwrap_or_else(|p| p.into_inner());
            *guard
        };

        let alt_tab_enabled = spotify_alt_tab_pause();
        let (_, playback) = poll_window(alt_tab_enabled);
        let target = playback.map(|(window, _)| window);
        let gameplay_paused = crate::custom_radio::is_gameplay_paused();
        let focused = if alt_tab_enabled || alt_tab.is_paused_by_alt_tab() {
            is_game_window_focused()
        } else {
            true
        };
        let mut cmd_settled = last_appcommand.is_none_or(|t| t.elapsed() >= APPCOMMAND_SETTLE);

        // A newly launched Spotify instance never inherits an earlier pause.
        if alt_tab.is_paused_by_alt_tab() && target.is_some() && target != paused_window {
            alt_tab.reset(focused);
        }
        if target.is_some() && target != *game_pause_owner {
            *game_pause_owner = None;
        }
        match alt_tab.update(
            alt_tab_enabled,
            focused,
            st.want_play && (target.is_some() || known_route != AudioRoute::None),
            gameplay_paused,
            playback.map(|(_, playing)| playing),
            cmd_settled,
            game_pause_owner.is_some(),
        ) {
            AltTabAction::Pause => {
                if target.is_some_and(|window| window.toggle_if_playing_is(true)) {
                    log!("custom_radio: game lost focus, pausing Spotify (Alt-Tab Auto-Pause)");
                    last_appcommand = Some(Instant::now());
                    cmd_settled = false;
                    paused_window = target;
                    alt_tab.mark_paused();
                }
            }
            AltTabAction::Resume => {
                if target == paused_window && target.is_some_and(|window| window.toggle_if_playing_is(false)) {
                    last_appcommand = Some(Instant::now());
                    cmd_settled = false;
                    alt_tab.mark_resume_attempted();
                    log!("custom_radio: game regained focus, resuming Spotify");
                }
            }
            AltTabAction::None => {}
        }
        PAUSED_BY_ALT_TAB.store(alt_tab.is_paused_by_alt_tab(), Ordering::Relaxed);

        let radio_active = st.want_play && !gameplay_paused;
        let effective_play = radio_active && !alt_tab.is_silencing(focused);

        if radio_active {
            untuned_since = None;
            if !was_tuned {
                log!("custom_radio: tuned/resumed WKTT (Spotify, direct_stereo={})", st.direct_stereo);
                was_tuned = true;
                resume_attempts = 0;
            }
            let allow_mod_resume = !alt_tab.is_paused_by_alt_tab() && (!alt_tab_enabled || focused);
            if cmd_settled && allow_mod_resume
                && let Some((window, playing)) = playback
                && *game_pause_owner == Some(window)
            {
                if playing || resume_attempts >= MAX_RESUME_ATTEMPTS {
                    *game_pause_owner = None;
                    resume_attempts = 0;
                } else if window.toggle_if_playing_is(false) {
                    last_appcommand = Some(Instant::now());
                    resume_attempts += 1;
                    log!("custom_radio: resuming Spotify (attempt {})", resume_attempts);
                }
            }
        } else {
            let since = *untuned_since.get_or_insert_with(Instant::now);
            let grace = if gameplay_paused { PAUSE_GRACE_MENU } else { PAUSE_GRACE_UNPAUSED };
            if was_tuned && since.elapsed() >= grace && cmd_settled {
                // Some games open their pause menu as soon as focus changes.
                // Use the same verified tray window for either cause of pause.
                if !alt_tab.is_paused_by_alt_tab()
                    && let Some((window, true)) = playback
                    && window.toggle_if_playing_is(true)
                {
                    log!("custom_radio: paused/tuned away WKTT (Spotify)");
                    *game_pause_owner = Some(window);
                    last_appcommand = Some(Instant::now());
                }
                was_tuned = false;
                resume_attempts = 0;
            }
        }

        let (eff, balance) = if !effective_play {
            (0.0, [1.0, 1.0])
        } else if known_route == AudioRoute::AlternateEndpoint {
            // Keep AlternateEndpoint session at 100% so loopback captures full signal.
            (1.0, [1.0, 1.0])
        } else if (st.params.mode & MODE_INTERIOR) != 0 {
            (st.volume, [1.0, 1.0])
        } else {
            let max_g = st.params.gain.left.max(st.params.gain.right).clamp(0.0, 1.0);
            let eff = (st.volume * max_g).clamp(0.0, 1.0);
            let bal = if max_g > 0.001 {
                [
                    (st.params.gain.left / max_g).clamp(0.0, 1.0),
                    (st.params.gain.right / max_g).clamp(0.0, 1.0),
                ]
            } else {
                [1.0, 1.0]
            };
            (eff, bal)
        };
        let pct = (eff * 100.0).round() as i32;
        let bal_l = (balance[0] * 100.0).round() as i32;
        let bal_r = (balance[1] * 100.0).round() as i32;
        let state_key = (effective_play, pct, bal_l, bal_r);
        if last_applied != Some(state_key) || last_sync.elapsed() >= Duration::from_millis(1500) {
            let mut route = sync_audio_sessions(&mut restore, eff, balance, !effective_play);
            if effective_play && route == AudioRoute::AlternateEndpoint && known_route != AudioRoute::AlternateEndpoint {
                // First detection of AlternateEndpoint: ensure session is at 100% unmuted.
                route = sync_audio_sessions(&mut restore, 1.0, [1.0, 1.0], false);
            }
            known_route = route;
            last_applied = Some(state_key);
            last_sync = Instant::now();
        }

        // Close may have arrived during a session scan. Don't start loopback
        // or sleep through a notification sent while we were busy.
        if let Some(window) = restore.closing_window() {
            PAUSED_BY_ALT_TAB.store(false, Ordering::Relaxed);
            return Some(window);
        }
        if effective_play && known_route == AudioRoute::AlternateEndpoint {
            update_loopback(true, st.params, st.volume);
        } else if !effective_play {
            update_loopback(false, SpatialParams::SILENT, st.volume);
        } else {
            stop_loopback();
        }

        let wait_ms = if effective_play
            && known_route != AudioRoute::AlternateEndpoint
            && (st.params.mode & MODE_INTERIOR) == 0
        {
            40
        } else {
            100
        };
        if let Some(window) = restore.closing_window() {
            PAUSED_BY_ALT_TAB.store(false, Ordering::Relaxed);
            return Some(window);
        }
        let guard = shared.state.lock().unwrap_or_else(|p| p.into_inner());
        if shared.stop.load(Ordering::Relaxed) {
            break;
        }
        let _ = shared.cv.wait_timeout(guard, Duration::from_millis(wait_ms));
    }
    PAUSED_BY_ALT_TAB.store(false, Ordering::Relaxed);
    None
}

// ---------------------------------------------------------------------------
// Minimal Core Audio COM FFI for multi-endpoint ISimpleAudioVolume + inspection
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid { data1: 0xBCDE0395, data2: 0xE52F, data3: 0x467C, data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E] };
const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid { data1: 0xA95664D2, data2: 0x9614, data3: 0x4F35, data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6] };
const IID_IAUDIO_SESSION_MANAGER2: Guid = Guid { data1: 0x77AA99A0, data2: 0x1BD6, data3: 0x484F, data4: [0x8B, 0xC7, 0x2C, 0x65, 0x4C, 0x9A, 0x9B, 0x6F] };
const IID_IAUDIO_SESSION_CONTROL2: Guid = Guid { data1: 0xbfb7ff88, data2: 0x7239, data3: 0x4fc9, data4: [0x8f, 0xa2, 0x07, 0xc9, 0x50, 0xbe, 0x9c, 0x6d] };
const IID_ISIMPLE_AUDIO_VOLUME: Guid = Guid { data1: 0x87CE5498, data2: 0x68D6, data3: 0x44E5, data4: [0x92, 0x15, 0x6D, 0xA4, 0x7E, 0xF8, 0x83, 0xD8] };
// {1C158861-B533-4B30-B1CF-E853E51C59B8}
const IID_ICHANNEL_AUDIO_VOLUME: Guid = Guid { data1: 0x1C15_8861, data2: 0xB533, data3: 0x4B30, data4: [0xB1, 0xCF, 0xE8, 0x53, 0xE5, 0x1C, 0x59, 0xB8] };
const IID_IAUDIO_CLIENT: Guid = Guid { data1: 0x1CB9AD4C, data2: 0xDBFA, data3: 0x4C32, data4: [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2] };
const IID_IAUDIO_CAPTURE_CLIENT: Guid = Guid { data1: 0xC8ADBD64, data2: 0xE71E, data3: 0x48A0, data4: [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17] };
const IID_IUNKNOWN: Guid = Guid { data1: 0x00000000, data2: 0x0000, data3: 0x0000, data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46] };
const IID_IAGILE_OBJECT: Guid = Guid { data1: 0x94EA2B94, data2: 0xE9CC, data3: 0x49E0, data4: [0xC0, 0xFF, 0xEE, 0x64, 0xCA, 0x8F, 0x5B, 0x90] };
const IID_IACTIVATE_AUDIO_INTERFACE_COMPLETION_HANDLER: Guid =
    Guid { data1: 0x41D949AB, data2: 0x9862, data3: 0x444A, data4: [0x80, 0xF6, 0xC2, 0x61, 0x33, 0x4D, 0xA5, 0xEB] };
const GUID_NULL: Guid = Guid { data1: 0, data2: 0, data3: 0, data4: [0; 8] };

fn guid_eq(a: &Guid, b: &Guid) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, context: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
    fn CoTaskMemFree(ptr: *const c_void);
}

// Initialize COM once per audio thread. The session references must all
// be released before that thread uninitializes its apartment.
struct ComApartment(std::marker::PhantomData<*mut ()>);

impl ComApartment {
    fn init() -> Option<Self> {
        let hr = unsafe { CoInitializeEx(std::ptr::null_mut(), 0) }; // COINIT_MULTITHREADED
        (hr >= 0).then(|| Self(std::marker::PhantomData))
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

unsafe fn com_release(obj: *mut c_void) {
    if obj.is_null() {
        return;
    }
    let vtbl = *(obj as *const *const *const c_void);
    let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
    f(obj);
}

unsafe fn com_qi(obj: *mut c_void, iid: &Guid) -> *mut c_void {
    let vtbl = *(obj as *const *const *const c_void);
    let f: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
        std::mem::transmute(*vtbl.add(0));
    let mut out: *mut c_void = std::ptr::null_mut();
    if f(obj, iid, &mut out) >= 0 {
        out
    } else {
        std::ptr::null_mut()
    }
}

unsafe fn device_id(device: *mut c_void) -> Option<String> {
    // IMMDevice::GetId = vtable[5]
    let vtbl = *(device as *const *const *const c_void);
    let get_id: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> i32 = std::mem::transmute(*vtbl.add(5));
    let mut ptr: *mut u16 = std::ptr::null_mut();
    if get_id(device, &mut ptr) < 0 || ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    let id = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
    CoTaskMemFree(ptr.cast());
    Some(id)
}

// Own the two QueryInterface references on the controller's COM thread.
// Reuse them at close so the reset doesn't need a fresh process or device scan.
struct SessionVolume {
    volume: *mut c_void,
    channels: *mut c_void,
}

impl SessionVolume {
    fn set(&self, level: f32, balance: [f32; 2], mute: bool) -> bool {
        let mut applied = false;
        unsafe {
            let vol = self.volume;
            if !vol.is_null() {
                let vvtbl = *(vol as *const *const *const c_void);
                let set_vol: unsafe extern "system" fn(*mut c_void, f32, *const Guid) -> i32 =
                    std::mem::transmute(*vvtbl.add(3));
                applied |= set_vol(vol, level, &GUID_NULL) >= 0;
                // ISimpleAudioVolume::SetMute = vtable[5]
                let set_mute: unsafe extern "system" fn(*mut c_void, i32, *const Guid) -> i32 =
                    std::mem::transmute(*vvtbl.add(5));
                applied |= set_mute(vol, i32::from(mute), &GUID_NULL) >= 0;
            }
            let cvol = self.channels;
            if !cvol.is_null() {
                let cvvtbl = *(cvol as *const *const *const c_void);
                let get_ch_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                    std::mem::transmute(*cvvtbl.add(3));
                let set_all_vols: unsafe extern "system" fn(*mut c_void, u32, *const f32, *const Guid) -> i32 =
                    std::mem::transmute(*cvvtbl.add(6));
                let mut ch_count = 0u32;
                if get_ch_count(cvol, &mut ch_count) >= 0 {
                    if ch_count == 2 {
                        applied |= set_all_vols(cvol, 2, balance.as_ptr(), &GUID_NULL) >= 0;
                    } else if ch_count > 2 && ch_count <= 16 {
                        let mid = ((balance[0] + balance[1]) * 0.5).clamp(0.0, 1.0);
                        let mut vols = [mid; 16];
                        vols[0] = balance[0].clamp(0.0, 1.0);
                        vols[1] = balance[1].clamp(0.0, 1.0);
                        applied |= set_all_vols(cvol, ch_count, vols.as_ptr(), &GUID_NULL) >= 0;
                    }
                }
            }
        }
        applied
    }
}

impl Drop for SessionVolume {
    fn drop(&mut self) {
        unsafe {
            com_release(self.volume);
            com_release(self.channels);
        }
    }
}

unsafe fn inspect_sessions(pids: &[u32]) -> (AudioRoute, Vec<SessionVolume>) {
    let mut sessions = Vec::new();
    let mut enumerator: *mut c_void = std::ptr::null_mut();
    if CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, std::ptr::null_mut(), 23, &IID_IMM_DEVICE_ENUMERATOR, &mut enumerator) < 0
        || enumerator.is_null()
    {
        return (AudioRoute::None, sessions);
    }

    let evtbl = *(enumerator as *const *const *const c_void);
    // GetDefaultAudioEndpoint = vtable[4] (eRender=0, eMultimedia=1)
    let get_def: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32 =
        std::mem::transmute(*evtbl.add(4));
    let mut def_dev: *mut c_void = std::ptr::null_mut();
    let def_id = if get_def(enumerator, 0, 1, &mut def_dev) >= 0 && !def_dev.is_null() {
        let id = device_id(def_dev);
        com_release(def_dev);
        id
    } else {
        None
    };

    // EnumAudioEndpoints = vtable[3] (eRender=0, DEVICE_STATE_ACTIVE=1)
    let enum_eps: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32 =
        std::mem::transmute(*evtbl.add(3));
    let mut col: *mut c_void = std::ptr::null_mut();
    let mut on_default_active = false;
    let mut on_alt_active = false;
    let mut on_default_any = false;
    let mut on_alt_any = false;

    if enum_eps(enumerator, 0, 1, &mut col) >= 0 && !col.is_null() {
        let cvtbl = *(col as *const *const *const c_void);
        let col_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 = std::mem::transmute(*cvtbl.add(3));
        let col_item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(*cvtbl.add(4));
        let mut dev_count = 0u32;
        if col_count(col, &mut dev_count) >= 0 {
            for d in 0..dev_count {
                let mut device: *mut c_void = std::ptr::null_mut();
                if col_item(col, d, &mut device) < 0 || device.is_null() {
                    continue;
                }
                let is_default = match (&def_id, device_id(device)) {
                    (Some(a), Some(b)) => a == &b,
                    _ => d == 0,
                };
                let dvtbl = *(device as *const *const *const c_void);
                let activate: unsafe extern "system" fn(*mut c_void, *const Guid, u32, *mut c_void, *mut *mut c_void) -> i32 =
                    std::mem::transmute(*dvtbl.add(3));
                let mut mgr: *mut c_void = std::ptr::null_mut();
                if activate(device, &IID_IAUDIO_SESSION_MANAGER2, 23, std::ptr::null_mut(), &mut mgr) >= 0
                    && !mgr.is_null()
                {
                    let mvtbl = *(mgr as *const *const *const c_void);
                    let get_enum: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
                        std::mem::transmute(*mvtbl.add(5));
                    let mut senum: *mut c_void = std::ptr::null_mut();
                    if get_enum(mgr, &mut senum) >= 0 && !senum.is_null() {
                        let svtbl = *(senum as *const *const *const c_void);
                        let get_count: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                            std::mem::transmute(*svtbl.add(3));
                        let get_sess: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32 =
                            std::mem::transmute(*svtbl.add(4));
                        let mut count = 0i32;
                        if get_count(senum, &mut count) >= 0 {
                            for i in 0..count {
                                let mut ctrl: *mut c_void = std::ptr::null_mut();
                                if get_sess(senum, i, &mut ctrl) >= 0 && !ctrl.is_null() {
                                    let ctrl2 = com_qi(ctrl, &IID_IAUDIO_SESSION_CONTROL2);
                                    if !ctrl2.is_null() {
                                        let c2vtbl = *(ctrl2 as *const *const *const c_void);
                                        let get_state: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                                            std::mem::transmute(*c2vtbl.add(3));
                                        let get_pid: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                                            std::mem::transmute(*c2vtbl.add(14));
                                        let mut pid = 0u32;
                                        if get_pid(ctrl2, &mut pid) >= 0 && pids.contains(&pid) {
                                            let mut state = 0u32;
                                            let active = get_state(ctrl2, &mut state) >= 0 && state == 1;
                                            if is_default {
                                                on_default_any = true;
                                                if active {
                                                    on_default_active = true;
                                                }
                                            } else {
                                                on_alt_any = true;
                                                if active {
                                                    on_alt_active = true;
                                                }
                                            }
                                            sessions.push(SessionVolume {
                                                volume: com_qi(ctrl, &IID_ISIMPLE_AUDIO_VOLUME),
                                                channels: com_qi(ctrl, &IID_ICHANNEL_AUDIO_VOLUME),
                                            });
                                        }
                                        com_release(ctrl2);
                                    }
                                    com_release(ctrl);
                                }
                            }
                        }
                        com_release(senum);
                    }
                    com_release(mgr);
                }
                com_release(device);
            }
        }
        com_release(col);
    }
    com_release(enumerator);

    let route = if on_default_active {
        AudioRoute::DefaultEndpoint
    } else if on_alt_active {
        AudioRoute::AlternateEndpoint
    } else if on_default_any {
        AudioRoute::DefaultEndpoint
    } else if on_alt_any {
        AudioRoute::AlternateEndpoint
    } else {
        AudioRoute::None
    };
    (route, sessions)
}

// ---------------------------------------------------------------------------
// WASAPI Process Loopback capture (for Spotify routed to a silent/alternate output)
// ---------------------------------------------------------------------------

#[repr(C)]
struct AudioClientProcessLoopbackParams {
    target_process_id: u32,
    process_loopback_mode: u32,
}

#[repr(C)]
struct AudioClientActivationParams {
    activation_type: u32,
    process_loopback_params: AudioClientProcessLoopbackParams,
}

#[repr(C)]
struct PropVariantBlob {
    vt: u16,
    w_reserved1: u16,
    w_reserved2: u16,
    w_reserved3: u16,
    cb_size: u32,
    _pad: u32,
    p_blob_data: *mut u8,
}

#[repr(C)]
struct WaveFormatEx {
    w_format_tag: u16,
    n_channels: u16,
    n_samples_per_sec: u32,
    n_avg_bytes_per_sec: u32,
    n_block_align: u16,
    w_bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C)]
struct CompletionVtbl {
    query_interface: unsafe extern "system" fn(*mut CompletionObj, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut CompletionObj) -> u32,
    release: unsafe extern "system" fn(*mut CompletionObj) -> u32,
    activate_completed: unsafe extern "system" fn(*mut CompletionObj, *mut c_void) -> i32,
}

#[repr(C)]
struct CompletionObj {
    vtbl: *const CompletionVtbl,
    refs: AtomicU32,
    event: HANDLE,
    result: AtomicI32,
    client: Mutex<usize>, // stores *mut c_void as usize
}

unsafe extern "system" fn comp_qi(this: *mut CompletionObj, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if out.is_null() || iid.is_null() {
        return -2147467261i32; // E_POINTER
    }
    let g = &*iid;
    if guid_eq(g, &IID_IUNKNOWN)
        || guid_eq(g, &IID_IACTIVATE_AUDIO_INTERFACE_COMPLETION_HANDLER)
        || guid_eq(g, &IID_IAGILE_OBJECT)
    {
        comp_add_ref(this);
        *out = this as *mut c_void;
        0
    } else {
        *out = std::ptr::null_mut();
        -2147467262i32 // E_NOINTERFACE
    }
}

unsafe extern "system" fn comp_add_ref(this: *mut CompletionObj) -> u32 {
    (*this).refs.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn comp_release(this: *mut CompletionObj) -> u32 {
    let prev = (*this).refs.fetch_sub(1, Ordering::AcqRel);
    if prev == 1 {
        let boxed = Box::from_raw(this);
        if !boxed.event.is_null() {
            CloseHandle(boxed.event);
        }
    }
    prev.saturating_sub(1)
}

unsafe extern "system" fn comp_activate_completed(this: *mut CompletionObj, op: *mut c_void) -> i32 {
    if !op.is_null() {
        // IActivateAudioInterfaceAsyncOperation::GetActivateResult = vtable[3]
        let vtbl = *(op as *const *const *const c_void);
        let get_res: unsafe extern "system" fn(*mut c_void, *mut i32, *mut *mut c_void) -> i32 =
            std::mem::transmute(*vtbl.add(3));
        let mut act_hr = -1i32;
        let mut iface: *mut c_void = std::ptr::null_mut();
        let hr = get_res(op, &mut act_hr, &mut iface);
        let final_hr = if hr < 0 { hr } else { act_hr };
        (*this).result.store(final_hr, Ordering::Release);
        if final_hr >= 0 && !iface.is_null() {
            let client = com_qi(iface, &IID_IAUDIO_CLIENT);
            com_release(iface);
            if !client.is_null() {
                if let Ok(mut g) = (*this).client.lock() {
                    *g = client as usize;
                }
            }
        }
    }
    if !(*this).event.is_null() {
        SetEvent((*this).event);
    }
    0
}

static COMPLETION_VTBL: CompletionVtbl = CompletionVtbl {
    query_interface: comp_qi,
    add_ref: comp_add_ref,
    release: comp_release,
    activate_completed: comp_activate_completed,
};

unsafe fn open_process_loopback(root_pid: u32) -> Option<*mut c_void> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
    type FnActivate = unsafe extern "system" fn(
        *const u16,
        *const Guid,
        *const PropVariantBlob,
        *mut c_void,
        *mut *mut c_void,
    ) -> i32;

    let mmdev = LoadLibraryA(c"mmdevapi.dll".as_ptr() as *const u8);
    if mmdev.is_null() {
        return None;
    }
    let ptr = GetProcAddress(mmdev, c"ActivateAudioInterfaceAsync".as_ptr() as *const u8)?;
    let activate_async: FnActivate = std::mem::transmute(ptr);

    let mut params = AudioClientActivationParams {
        activation_type: 1, // AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK
        process_loopback_params: AudioClientProcessLoopbackParams {
            target_process_id: root_pid,
            process_loopback_mode: 0, // PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE
        },
    };
    let prop = PropVariantBlob {
        vt: 65, // VT_BLOB
        w_reserved1: 0,
        w_reserved2: 0,
        w_reserved3: 0,
        cb_size: std::mem::size_of::<AudioClientActivationParams>() as u32,
        _pad: 0,
        p_blob_data: (&mut params as *mut AudioClientActivationParams) as *mut u8,
    };

    let ev = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
    if ev.is_null() {
        return None;
    }
    let comp = Box::into_raw(Box::new(CompletionObj {
        vtbl: &COMPLETION_VTBL,
        refs: AtomicU32::new(1),
        event: ev,
        result: AtomicI32::new(-1),
        client: Mutex::new(0),
    }));

    let path: Vec<u16> = "VAD\\Process_Loopback\0".encode_utf16().collect();
    let mut op: *mut c_void = std::ptr::null_mut();
    let hr = activate_async(
        path.as_ptr(),
        &IID_IAUDIO_CLIENT,
        &prop,
        comp as *mut c_void,
        &mut op,
    );
    let mut client_ptr: *mut c_void = std::ptr::null_mut();
    if hr >= 0 {
        let wait = WaitForSingleObject(ev, 5000);
        if wait != WAIT_OBJECT_0 {
            log!("custom_radio: ActivateAudioInterfaceAsync wait failed ({})", wait);
        } else {
            let res_hr = (*comp).result.load(Ordering::Acquire);
            if res_hr < 0 {
                log!("custom_radio: ActivateAudioInterfaceAsync completion failed hr={:#x}", res_hr);
            } else if let Ok(mut g) = (*comp).client.lock() {
                client_ptr = (*g) as *mut c_void;
                *g = 0;
            }
        }
    } else {
        log!("custom_radio: ActivateAudioInterfaceAsync failed hr={:#x}", hr);
    }
    if !op.is_null() {
        com_release(op);
    }
    comp_release(comp);
    if client_ptr.is_null() { None } else { Some(client_ptr) }
}

#[derive(Clone, Copy)]
struct LoopbackSpatial {
    params: SpatialParams,
    volume: f32,
}

impl Default for LoopbackSpatial {
    fn default() -> Self {
        Self {
            params: SpatialParams::DIRECT,
            volume: 1.0,
        }
    }
}

struct LoopbackShared {
    root_pid: u32,
    playing: AtomicBool,
    stop: AtomicBool,
    spatial: Mutex<LoopbackSpatial>,
    cv: Condvar,
}

struct SpotifyLoopback {
    shared: Arc<LoopbackShared>,
    thread: Option<JoinHandle<()>>,
}

impl SpotifyLoopback {
    fn start(root_pid: u32) -> Self {
        let shared = Arc::new(LoopbackShared {
            root_pid,
            playing: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            spatial: Mutex::new(LoopbackSpatial::default()),
            cv: Condvar::new(),
        });
        let s = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("mk-spotify-loopback".into())
            .spawn(move || loopback_thread(s))
            .ok();
        Self { shared, thread }
    }

    fn root_pid(&self) -> u32 {
        self.shared.root_pid
    }

    fn set_playing(&self, playing: bool) {
        let prev = self.shared.playing.swap(playing, Ordering::Relaxed);
        if prev != playing {
            self.shared.cv.notify_all();
        }
    }

    fn update_spatial(&self, params: SpatialParams, volume: f32) {
        if let Ok(mut g) = self.shared.spatial.lock() {
            g.params = params;
            g.volume = volume.clamp(0.0, 1.0);
        }
    }

    fn shutdown(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.playing.store(false, Ordering::Relaxed);
        self.shared.cv.notify_all();
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for SpotifyLoopback {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn loopback_thread(shared: Arc<LoopbackShared>) {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
    type FnTimePeriod = unsafe extern "system" fn(u32) -> u32;
    type FnGetCurThread = unsafe extern "system" fn() -> HANDLE;
    type FnSetThreadPrio = unsafe extern "system" fn(HANDLE, i32) -> i32;

    let _com = ComApartment::init();
    let mut time_end: Option<FnTimePeriod> = None;
    unsafe {
        let k32 = LoadLibraryA(c"kernel32.dll".as_ptr() as *const u8);
        if !k32.is_null() {
            if let (Some(gct), Some(stp)) = (
                GetProcAddress(k32, c"GetCurrentThread".as_ptr() as *const u8),
                GetProcAddress(k32, c"SetThreadPriority".as_ptr() as *const u8),
            ) {
                let get_cur: FnGetCurThread = std::mem::transmute(gct);
                let set_prio: FnSetThreadPrio = std::mem::transmute(stp);
                let _ = set_prio(get_cur(), 1); // THREAD_PRIORITY_ABOVE_NORMAL
            }
        }
        let winmm = LoadLibraryA(c"winmm.dll".as_ptr() as *const u8);
        if !winmm.is_null() {
            if let (Some(tb), Some(te)) = (
                GetProcAddress(winmm, c"timeBeginPeriod".as_ptr() as *const u8),
                GetProcAddress(winmm, c"timeEndPeriod".as_ptr() as *const u8),
            ) {
                let begin: FnTimePeriod = std::mem::transmute(tb);
                let end: FnTimePeriod = std::mem::transmute(te);
                if begin(1) == 0 {
                    time_end = Some(end);
                }
            }
        }
    }

    let client = unsafe { open_process_loopback(shared.root_pid) };
    let Some(client) = client else {
        log!("custom_radio: WASAPI process loopback unavailable for pid {}", shared.root_pid);
        if let Some(end) = time_end {
            unsafe { end(1) };
        }
        return;
    };

    unsafe {
        let fmt = WaveFormatEx {
            w_format_tag: 1,
            n_channels: 2,
            n_samples_per_sec: 44100,
            n_avg_bytes_per_sec: 176400,
            n_block_align: 4,
            w_bits_per_sample: 16,
            cb_size: 0,
        };
        let cvtbl = *(client as *const *const *const c_void);
        let init: unsafe extern "system" fn(*mut c_void, u32, u32, i64, i64, *const WaveFormatEx, *const Guid) -> i32 =
            std::mem::transmute(*cvtbl.add(3));
        let start: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(*cvtbl.add(10));
        let stop: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(*cvtbl.add(11));
        let get_svc: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            std::mem::transmute(*cvtbl.add(14));

        // AUDCLNT_SHAREMODE_SHARED = 0
        // Prefer LOOPBACK | AUTOCONVERTPCM | SRC_DEFAULT_QUALITY (0x8802_0000), fallback to LOOPBACK (0x0002_0000)
        let mut hr_init = init(client, 0, 0x8802_0000, 2_000_000, 0, &fmt, std::ptr::null());
        if hr_init < 0 {
            hr_init = init(client, 0, 0x0002_0000, 2_000_000, 0, &fmt, std::ptr::null());
        }
        if hr_init < 0 {
            log!("custom_radio: WASAPI process loopback Initialize failed hr={:#x}", hr_init);
            com_release(client);
            return;
        }
        let mut capture: *mut c_void = std::ptr::null_mut();
        let hr_svc = get_svc(client, &IID_IAUDIO_CAPTURE_CLIENT, &mut capture);
        if hr_svc < 0 || capture.is_null() {
            log!("custom_radio: WASAPI GetService(IAudioCaptureClient) failed hr={:#x}", hr_svc);
            com_release(client);
            return;
        }
        let hr_start = start(client);
        if hr_start < 0 {
            log!("custom_radio: WASAPI Start failed hr={:#x}", hr_start);
            com_release(capture);
            com_release(client);
            return;
        }

        let cap_vtbl = *(capture as *const *const *const c_void);
        let get_buf: unsafe extern "system" fn(*mut c_void, *mut *mut u8, *mut u32, *mut u32, *mut u64, *mut u64) -> i32 =
            std::mem::transmute(*cap_vtbl.add(3));
        let rel_buf: unsafe extern "system" fn(*mut c_void, u32) -> i32 = std::mem::transmute(*cap_vtbl.add(4));
        let next_pkt: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
            std::mem::transmute(*cap_vtbl.add(5));

        let mut dsp = SpatialProcessor::with_global_eq(
            SpatialSettings::default(),
            fmt.n_samples_per_sec as f32,
        );
        let mut wave = WaveOut::open();
        if wave.is_none() {
            log!("custom_radio: WaveOut::open failed for Spotify loopback");
        }
        let mut pcm_in = Vec::<i16>::with_capacity(BLOCK_FRAMES * 16);
        let mut pcm_out = vec![0i16; BLOCK_FRAMES * 2];
        let mut logged_first_pkt = false;
        let mut primed = false;
        let mut wave_active = false;

        log!("custom_radio: WASAPI process loopback started (pid {})", shared.root_pid);

        while !shared.stop.load(Ordering::Relaxed) {
            let active = shared.playing.load(Ordering::Relaxed) && !crate::custom_radio::is_gameplay_paused();
            // Always drain capture packets so the ring doesn't stall while paused.
            let mut frames = 0u32;
            while next_pkt(capture, &mut frames) >= 0 && frames > 0 {
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut flags = 0u32;
                if get_buf(capture, &mut data, &mut frames, &mut flags, std::ptr::null_mut(), std::ptr::null_mut()) < 0
                {
                    break;
                }
                if active {
                    if (flags & 0x2) != 0 {
                        // AUDCLNT_BUFFERFLAGS_SILENT: keep output clock continuous once primed
                        if primed {
                            pcm_in.resize(pcm_in.len() + (frames as usize) * 2, 0);
                        }
                    } else if !data.is_null() && (primed || (flags & 0x1) == 0) {
                        let slice = std::slice::from_raw_parts(data as *const i16, (frames as usize) * 2);
                        pcm_in.extend_from_slice(slice);
                    }
                }
                let _ = rel_buf(capture, frames);
            }

            // Cap backlog to ~280 ms while keeping a pre-buffer cushion to avoid underruns.
            let max_samples = BLOCK_FRAMES * 24;
            if pcm_in.len() > max_samples {
                let keep = PRIME_BLOCKS * BLOCK_FRAMES * 2;
                let excess = pcm_in.len().saturating_sub(keep) & !1;
                pcm_in.drain(..excess);
            }

            if !active {
                pcm_in.clear();
                primed = false;
                dsp.reset_ramp();
                if wave_active {
                    if let Some(w) = wave.as_mut() {
                        w.reset();
                    }
                    wave_active = false;
                }
                let guard = shared.spatial.lock().unwrap_or_else(|p| p.into_inner());
                let _ = shared.cv.wait_timeout(guard, Duration::from_millis(25));
                continue;
            }

            if wave.is_none() {
                wave = WaveOut::open();
                if wave.is_none() {
                    log!("custom_radio: WaveOut::open failed for Spotify loopback");
                }
            }
            if !primed && pcm_in.len() < BLOCK_FRAMES * 2 * PRIME_BLOCKS {
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            primed = true;
            if let Some(w) = wave.as_mut() {
                while pcm_in.len() >= BLOCK_FRAMES * 2 && !shared.stop.load(Ordering::Relaxed) {
                    if !logged_first_pkt {
                        logged_first_pkt = true;
                        log!("custom_radio: Spotify loopback receiving & writing audio packets");
                    }
                    let sp = shared.spatial.lock().map(|g| *g).unwrap_or_default();
                    dsp.set_radio_volume(sp.volume);
                    dsp.render_params(
                        Some(&pcm_in[..BLOCK_FRAMES * 2]),
                        &mut pcm_out[..BLOCK_FRAMES * 2],
                        BLOCK_FRAMES,
                        sp.params,
                    );
                    pcm_in.drain(..BLOCK_FRAMES * 2);
                    w.write(&pcm_out[..BLOCK_FRAMES * 2]);
                    wave_active = true;
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }

        if let Some(mut w) = wave {
            w.close();
        }
        let _ = stop(client);
        com_release(capture);
        com_release(client);
        if let Some(end) = time_end {
            end(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spotify_window_titles() {
        let p = parse_window_title("Daft Punk - Instant Crush");
        assert!(p.playing);
        assert_eq!(p.artist, "Daft Punk");
        assert_eq!(p.title, "Instant Crush");

        let paused = parse_window_title("Spotify Premium");
        assert!(!paused.playing);
        assert!(paused.title.is_empty());
    }

    #[test]
    fn tray_detection_requires_one_recognizable_spotify_title_and_prefers_visible_windows() {
        let hidden = SpotifyWindow { hwnd: std::ptr::null_mut(), pid: 10 };
        let visible = SpotifyWindow { pid: 20, ..hidden };
        let mut ctx = EnumCtx {
            pids: vec![10, 20],
            include_tray: false,
            found: None,
            ambiguous_tray: false,
        };
        assert!(!ctx.consider(hidden, false, "Artist - Track".into()));
        assert!(ctx.found.is_none());
        ctx.include_tray = true;
        for title in ["", "Helper", "Artist - ", " - Track"] {
            assert_eq!(known_playback(title), None);
            assert!(!ctx.consider(hidden, false, title.into()));
            assert!(ctx.found.is_none());
        }
        assert!(!ctx.consider(hidden, false, "Artist - Track".into()));
        assert_eq!(ctx.found.as_ref().map(|(window, _)| *window), Some(hidden));
        assert_eq!(known_playback("Artist - Track"), Some(true));
        assert_eq!(known_playback("Spotify Free"), Some(false));
        assert!(!ctx.consider(visible, false, "Spotify Free".into()));
        assert!(ctx.found.is_none());
        assert!(ctx.consider(visible, true, "Spotify".into()));
        assert_eq!(ctx.found.map(|(window, _)| window), Some(visible));
    }

    #[test]
    fn alt_tab_waits_for_metadata_and_never_resumes_a_mute_only_fallback() {
        let mut st = AltTabState::new(true);
        for _ in 0..3 {
            assert_eq!(st.update(true, false, true, false, None, true, false), AltTabAction::None);
            assert!(st.is_silencing(false));
            assert!(!st.is_paused_by_alt_tab());
        }
        assert_eq!(st.update(true, true, true, false, Some(false), true, false), AltTabAction::None);
        assert!(!st.is_silencing(true));

        assert_eq!(st.update(true, false, true, false, None, true, false), AltTabAction::None);
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::Pause);
        st.mark_paused();
        assert_eq!(st.update(true, true, true, false, Some(false), true, false), AltTabAction::Resume);

        st.reset(true);
        assert_eq!(st.update(true, false, true, false, None, true, false), AltTabAction::None);
        assert_eq!(st.update(true, false, true, false, Some(false), true, false), AltTabAction::None);
        assert!(!st.is_silencing(false));
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::None);
    }

    #[test]
    fn alt_tab_disabled_never_pauses_or_resumes_and_clears_state() {
        let mut st = AltTabState::new(true);
        assert_eq!(
            st.update(false, false, true, false, Some(true), true, false),
            AltTabAction::None
        );
        assert!(!st.is_paused_by_alt_tab());

        // Enable, pause on Alt-Tab, then disable -> resets cleanly.
        assert_eq!(st.update(true, true, true, false, Some(true), true, false), AltTabAction::None);
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::Pause);
        st.mark_paused();
        assert!(st.is_paused_by_alt_tab());
        assert!(st.is_silencing(false));
        assert_eq!(st.update(false, false, true, false, Some(false), true, false), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());
        assert!(!st.is_silencing(false));
    }

    #[test]
    fn alt_tab_pauses_active_playback_and_resumes_on_focus_return() {
        let mut st = AltTabState::new(true);
        // Active in-game playback.
        assert_eq!(st.update(true, true, true, false, Some(true), true, false), AltTabAction::None);

        // Alt-Tab away while settled -> requests Pause.
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::Pause);
        st.mark_paused();
        assert!(st.is_paused_by_alt_tab());
        assert!(st.is_silencing(false));

        // While unfocused and paused, stays silent without double-pausing.
        assert_eq!(st.update(true, false, true, false, Some(false), true, false), AltTabAction::None);
        assert!(st.is_paused_by_alt_tab());

        // Focus returns -> stops silencing immediately and requests Resume.
        assert!(!st.is_silencing(true));
        assert_eq!(st.update(true, true, true, false, Some(false), true, false), AltTabAction::Resume);
        st.mark_resume_attempted();

        // Once Spotify reports playing, paused_by_alt_tab clears cleanly.
        assert_eq!(st.update(true, true, true, false, Some(true), true, false), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());
    }

    #[test]
    fn alt_tab_respects_manual_pause_and_manual_resume() {
        let mut st = AltTabState::new(true);
        // User manually paused Spotify before Alt-Tabbing.
        assert_eq!(st.update(true, false, true, false, Some(false), true, false), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());
        // Even if user hits Play in Spotify while unfocused, do not fight them.
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());
        // Returning to game does not send any stray Play/Pause command.
        assert_eq!(st.update(true, true, true, false, Some(false), true, false), AltTabAction::None);

        // Now test manual resume while Alt-Tabbed after auto-pause.
        assert_eq!(st.update(true, true, true, false, Some(true), true, false), AltTabAction::None);
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::Pause);
        st.mark_paused();
        // During settle window, Spotify's old playing title does not prematurely clear state.
        assert_eq!(st.update(true, false, true, false, Some(true), false, false), AltTabAction::None);
        assert!(st.is_paused_by_alt_tab());
        // After settle, user manually pressed Play in Spotify -> yield cleanly.
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());
        // Still unfocused -> do not re-pause.
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::None);
    }

    #[test]
    fn alt_tab_handles_untuned_gameplay_pause_and_retry_cap() {
        let mut st = AltTabState::new(true);
        // Untuned on focus loss -> never pauses.
        assert_eq!(st.update(true, false, false, false, Some(true), true, false), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());

        // Gameplay already paused or already mod-paused on focus loss -> never double-pauses.
        assert_eq!(st.update(true, true, true, false, Some(true), true, false), AltTabAction::None);
        assert_eq!(st.update(true, false, true, true, Some(true), true, false), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());
        assert_eq!(st.update(true, true, true, false, Some(true), true, false), AltTabAction::None);
        assert_eq!(st.update(true, false, true, false, Some(true), true, true), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());

        // Focus returns while pause menu is open -> defers resume until gameplay unpauses.
        assert_eq!(st.update(true, true, true, false, Some(true), true, false), AltTabAction::None);
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::Pause);
        st.mark_paused();
        assert_eq!(st.update(true, true, true, true, Some(false), true, false), AltTabAction::None);
        assert!(st.is_paused_by_alt_tab());
        assert_eq!(st.update(true, true, true, false, Some(false), true, false), AltTabAction::Resume);

        // Retry cap prevents infinite toggling if Spotify refuses to resume.
        for _ in 0..MAX_RESUME_ATTEMPTS {
            st.mark_resume_attempted();
        }
        assert_eq!(st.update(true, true, true, false, Some(false), true, false), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());

        // Becoming untuned before focus return clears state without resuming.
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::Pause);
        st.mark_paused();
        assert_eq!(st.update(true, true, false, false, Some(false), true, false), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());

        // A live session may temporarily lack a title on focus return.
        assert_eq!(st.update(true, true, true, false, Some(true), true, false), AltTabAction::None);
        assert_eq!(st.update(true, false, true, false, Some(true), true, false), AltTabAction::Pause);
        st.mark_paused();
        assert_eq!(st.update(true, true, true, false, None, true, false), AltTabAction::None);
        assert!(st.is_paused_by_alt_tab());
        assert_eq!(st.update(true, true, true, false, Some(false), true, false), AltTabAction::Resume);
        assert!(st.missing_since.is_none());
        // Missing metadata cannot cause a late resume after the grace period.
        st.missing_since = Some(Instant::now() - APPCOMMAND_SETTLE);
        assert_eq!(st.update(true, true, true, false, None, true, false), AltTabAction::None);
        assert!(!st.is_paused_by_alt_tab());
        assert_eq!(st.update(true, true, true, false, Some(false), true, false), AltTabAction::None);
    }
}
