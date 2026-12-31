#![allow(unsafe_op_in_unsafe_fn)]
//! Local folder music player for Custom Radio.
//!
//! Scans a directory for audio files (MP3, FLAC, WAV, M4A, AAC, WMA), decodes them
//! to 44.1 kHz 16-bit stereo PCM via Windows Media Foundation (`IMFSourceReader`),
//! processes them through [`SpatialProcessor`], and outputs via `winmm.dll` (`waveOut`).

use crate::custom_radio::spatial::{SpatialParams, SpatialProcessor, SpatialSettings};
use crate::log;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SAMPLE_RATE: u32 = 44100;
const CHANNELS: u16 = 2;
const BITS_PER_SAMPLE: u16 = 16;
const BLOCK_FRAMES: usize = 1024; // ~23.2 ms per buffer
const NUM_BUFFERS: usize = 8;

const AUDIO_EXTS: &[&str] = &["mp3", "flac", "wav", "m4a", "aac", "wma"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalTrack {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
}

impl LocalTrack {
    pub fn from_path(path: PathBuf) -> Self {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Unknown Track")
            .trim()
            .to_string();
        if let Some((artist, title)) = stem.split_once(" - ") {
            let a = artist.trim().to_string();
            let t = title.trim().to_string();
            if !a.is_empty() && !t.is_empty() {
                return Self {
                    path,
                    title: t,
                    artist: a,
                };
            }
        }
        Self {
            path,
            title: stem,
            artist: String::new(),
        }
    }

    pub fn display(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} - {}", self.artist, self.title)
        }
    }
}

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            let lower = e.to_ascii_lowercase();
            AUDIO_EXTS.iter().any(|&ok| ok == lower)
        })
        .unwrap_or(false)
}

pub fn scan_folder(dir: &Path, subfolders: bool) -> Vec<LocalTrack> {
    let mut out = Vec::new();
    scan_rec(dir, subfolders, 0, &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn scan_rec(dir: &Path, subfolders: bool, depth: usize, out: &mut Vec<LocalTrack>) {
    if depth > 8 {
        return;
    }
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) => {
            if depth == 0 {
                log!("custom_radio: cannot read folder {}: {e}", dir.display());
            }
            return;
        }
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() && !ft.is_symlink() {
            if subfolders {
                scan_rec(&path, true, depth + 1, out);
            }
        } else if ft.is_file() && is_audio_file(&path) {
            out.push(LocalTrack::from_path(path));
        }
    }
}

/// Playlist queue with shuffle and previous-track history.
pub struct LocalQueue {
    tracks: Vec<LocalTrack>,
    order: Vec<usize>,
    pos: usize,
    history: Vec<usize>,
    shuffle: bool,
    rng: u64,
}

impl LocalQueue {
    pub fn new(tracks: Vec<LocalTrack>, shuffle: bool) -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            | 1;
        let mut q = Self {
            tracks,
            order: Vec::new(),
            pos: 0,
            history: Vec::new(),
            shuffle,
            rng: seed,
        };
        q.rebuild_order();
        q
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn current(&self) -> Option<&LocalTrack> {
        let &idx = self.order.get(self.pos)?;
        self.tracks.get(idx)
    }

    pub fn next(&mut self) -> Option<&LocalTrack> {
        if self.order.is_empty() {
            return None;
        }
        if let Some(&cur) = self.order.get(self.pos) {
            self.history.push(cur);
            if self.history.len() > 64 {
                self.history.remove(0);
            }
        }
        self.pos += 1;
        if self.pos >= self.order.len() {
            self.rebuild_order();
        }
        self.current()
    }

    pub fn prev(&mut self) -> Option<&LocalTrack> {
        if self.order.is_empty() {
            return None;
        }
        if let Some(prev_idx) = self.history.pop() {
            if let Some(p) = self.order.iter().position(|&x| x == prev_idx) {
                self.pos = p;
                return self.current();
            }
        }
        self.pos = if self.pos == 0 {
            self.order.len() - 1
        } else {
            self.pos - 1
        };
        self.current()
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        if self.shuffle == shuffle {
            return;
        }
        let cur = self.order.get(self.pos).copied();
        self.shuffle = shuffle;
        self.rebuild_order();
        if let Some(c) = cur {
            if let Some(p) = self.order.iter().position(|&x| x == c) {
                self.pos = p;
            }
        }
    }

    fn rebuild_order(&mut self) {
        self.order = (0..self.tracks.len()).collect();
        self.pos = 0;
        if self.shuffle && self.order.len() > 1 {
            for i in (1..self.order.len()).rev() {
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 7;
                self.rng ^= self.rng << 17;
                let j = (self.rng as usize) % (i + 1);
                self.order.swap(i, j);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct SpatialState {
    pub params: SpatialParams,
}

impl Default for SpatialState {
    fn default() -> Self {
        Self {
            params: SpatialParams::DIRECT,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Cmd {
    None,
    Next,
    Prev,
    Restart,
    SeekDelta(f32),
    Rescan,
}

struct Shared {
    playing: AtomicBool,
    stop: AtomicBool,
    volume_bits: AtomicU32,
    spatial: Mutex<SpatialState>,
    cmd: Mutex<Cmd>,
    cv: Condvar,
    now: Mutex<Option<LocalTrack>>,
    scanned: AtomicBool,
    track_count: AtomicU32,
    folder: Mutex<PathBuf>,
    shuffle: AtomicBool,
    subfolders: AtomicBool,
    repeat: AtomicBool,
    pos_ms: AtomicU32,
    dur_ms: AtomicU32,
}

pub struct LocalPlayer {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl LocalPlayer {
    pub fn start(folder: PathBuf, shuffle: bool, subfolders: bool, volume: f32) -> Self {
        let shared = Arc::new(Shared {
            playing: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            volume_bits: AtomicU32::new(volume.clamp(0.0, 1.0).to_bits()),
            spatial: Mutex::new(SpatialState::default()),
            cmd: Mutex::new(Cmd::None),
            cv: Condvar::new(),
            now: Mutex::new(None),
            scanned: AtomicBool::new(false),
            track_count: AtomicU32::new(0),
            folder: Mutex::new(folder),
            shuffle: AtomicBool::new(shuffle),
            subfolders: AtomicBool::new(subfolders),
            repeat: AtomicBool::new(false),
            pos_ms: AtomicU32::new(0),
            dur_ms: AtomicU32::new(0),
        });
        let s = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("mk-local-radio".into())
            .spawn(move || player_thread(s))
            .inspect_err(|e| { log!("custom_radio: player thread failed to start: {e}"); })
            .ok();
        Self { shared, thread }
    }

    pub fn set_playing(&self, play: bool) {
        let prev = self.shared.playing.swap(play, Ordering::Relaxed);
        if prev != play {
            self.shared.cv.notify_all();
        }
    }

    pub fn notify_wake(&self) {
        self.shared.cv.notify_all();
    }

    pub fn set_volume(&self, volume: f32) {
        self.shared
            .volume_bits
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn update_spatial(&self, params: SpatialParams) {
        if let Ok(mut s) = self.shared.spatial.lock() {
            s.params = params;
        }
    }

    pub fn next(&self) {
        if let Ok(mut c) = self.shared.cmd.lock() {
            *c = Cmd::Next;
            self.shared.cv.notify_all();
        }
    }

    pub fn prev(&self) {
        if let Ok(mut c) = self.shared.cmd.lock() {
            *c = Cmd::Prev;
            self.shared.cv.notify_all();
        }
    }

    pub fn restart(&self) {
        self.shared.pos_ms.store(0, Ordering::Relaxed);
        if let Ok(mut c) = self.shared.cmd.lock() {
            *c = Cmd::Restart;
            self.shared.cv.notify_all();
        }
    }

    pub fn seek_delta(&self, delta_sec: f32) -> f32 {
        let cur = self.shared.pos_ms.load(Ordering::Relaxed);
        let dur = self.shared.dur_ms.load(Ordering::Relaxed);
        let target = clamp_seek_ms(cur, dur, delta_sec);
        if let Ok(mut c) = self.shared.cmd.lock() {
            *c = Cmd::SeekDelta(delta_sec);
            self.shared.cv.notify_all();
        }
        target as f32 / 1000.0
    }

    pub fn set_repeat(&self, on: bool) {
        self.shared.repeat.store(on, Ordering::Relaxed);
    }

    pub fn progress(&self) -> Option<(f32, f32)> {
        let dur = self.shared.dur_ms.load(Ordering::Relaxed);
        if dur == 0 {
            return None;
        }
        let pos = self.shared.pos_ms.load(Ordering::Relaxed).min(dur);
        Some((pos as f32 / 1000.0, dur as f32 / 1000.0))
    }

    pub fn rescan(&self, folder: PathBuf, shuffle: bool, subfolders: bool) {
        if let Ok(mut f) = self.shared.folder.lock() {
            *f = folder;
        }
        self.shared.shuffle.store(shuffle, Ordering::Relaxed);
        self.shared.subfolders.store(subfolders, Ordering::Relaxed);
        if let Ok(mut c) = self.shared.cmd.lock() {
            *c = Cmd::Rescan;
            self.shared.cv.notify_all();
        }
    }

    pub fn now_playing(&self) -> Option<LocalTrack> {
        self.shared.now.lock().ok().and_then(|g| g.clone())
    }

    pub fn scan_status(&self) -> String {
        use crate::lang::tr;
        if self.thread.as_ref().is_none_or(|t| t.is_finished()) {
            tr("player unavailable").into()
        } else if !self.shared.scanned.load(Ordering::Acquire) {
            tr("scanning").into()
        } else {
            format!("{}: {}", tr("tracks"), self.track_count())
        }
    }

    pub fn live_status(&self) -> String {
        use crate::lang::tr;
        if self.thread.as_ref().is_none_or(|t| t.is_finished()) {
            tr("player unavailable").into()
        } else if !self.shared.scanned.load(Ordering::Acquire) {
            tr("scanning").into()
        } else {
            match self.track_count() {
                0 => tr("Folder empty").into(),
                1 => format!("1 {}", tr("track loaded")),
                n => format!("{n} {}", tr("tracks loaded")),
            }
        }
    }

    pub fn track_count(&self) -> usize {
        self.shared.track_count.load(Ordering::Relaxed) as usize
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed) && self.track_count() > 0
    }

    pub fn shutdown(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.playing.store(false, Ordering::Relaxed);
        self.shared.cv.notify_all();
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for LocalPlayer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn take_cmd(shared: &Shared) -> Cmd {
    shared
        .cmd
        .lock()
        .map(|mut c| std::mem::replace(&mut *c, Cmd::None))
        .unwrap_or(Cmd::None)
}

fn init_com_mta() {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
    type FnCoInitializeEx = unsafe extern "system" fn(*mut c_void, u32) -> i32;
    unsafe {
        let ole = LoadLibraryA(c"ole32.dll".as_ptr() as *const u8);
        if !ole.is_null() {
            if let Some(p) = GetProcAddress(ole, c"CoInitializeEx".as_ptr() as *const u8) {
                let co_init: FnCoInitializeEx = std::mem::transmute(p);
                let _ = co_init(std::ptr::null_mut(), 0); // COINIT_MULTITHREADED
            }
        }
    }
}

fn player_thread(shared: Arc<Shared>) {
    init_com_mta();
    let mf = MfRuntime::init();
    if mf.is_none() {
        log!("custom_radio: Windows Media Foundation init failed; local playback unavailable");
        return;
    }
    let mf = mf.unwrap();

    let mut queue = {
        let dir = shared.folder.lock().map(|g| g.clone()).unwrap_or_default();
        let tracks = scan_folder(&dir, shared.subfolders.load(Ordering::Relaxed));
        log!("custom_radio: local scan '{}' -> {} track(s)", dir.display(), tracks.len());
        shared.track_count.store(tracks.len() as u32, Ordering::Relaxed);
        shared.scanned.store(true, Ordering::Release);
        LocalQueue::new(tracks, shared.shuffle.load(Ordering::Relaxed))
    };

    let mut dsp = SpatialProcessor::with_global_eq(SpatialSettings::default(), SAMPLE_RATE as f32);
    let mut wave = WaveOut::open();
    if wave.is_none() {
        log!("custom_radio: WaveOut::open failed on local player startup");
    }
    let mut wave_active = false;

    while !shared.stop.load(Ordering::Relaxed) {
        match take_cmd(&shared) {
            Cmd::Rescan => {
                let dir = shared.folder.lock().map(|g| g.clone()).unwrap_or_default();
                let tracks = scan_folder(&dir, shared.subfolders.load(Ordering::Relaxed));
                log!("custom_radio: local scan '{}' -> {} track(s)", dir.display(), tracks.len());
                shared.track_count.store(tracks.len() as u32, Ordering::Relaxed);
                shared.scanned.store(true, Ordering::Release);
                queue = LocalQueue::new(tracks, shared.shuffle.load(Ordering::Relaxed));
            }
            Cmd::Next => {
                queue.next();
            }
            Cmd::Prev => {
                queue.prev();
            }
            Cmd::Restart | Cmd::SeekDelta(_) | Cmd::None => {}
        }

        let active = shared.playing.load(Ordering::Relaxed) && !crate::custom_radio::is_gameplay_paused();
        if !active || queue.is_empty() {
            dsp.reset_ramp();
            if wave_active {
                if let Some(w) = wave.as_mut() {
                    w.reset();
                }
                wave_active = false;
            }
            let guard = shared.cmd.lock().unwrap_or_else(|p| p.into_inner());
            let _ = shared.cv.wait_timeout(guard, Duration::from_millis(80));
            continue;
        }

        let Some(track) = queue.current().cloned() else {
            std::thread::sleep(Duration::from_millis(80));
            continue;
        };
        if let Ok(mut n) = shared.now.lock() {
            *n = Some(track.clone());
        }

        let Some(mut reader) = mf.open_track(&track.path) else {
            log!("custom_radio: failed to decode {}", track.path.display());
            queue.next();
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        shared.pos_ms.store(0, Ordering::Relaxed);
        shared.dur_ms.store(reader.duration_ms(), Ordering::Relaxed);
        log!("custom_radio: local playing '{}'", track.display());

        if wave.is_none() {
            wave = WaveOut::open();
            if wave.is_none() {
                log!("custom_radio: WaveOut::open failed");
            }
        }
        let Some(w) = wave.as_mut() else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };

        let mut pcm_in = Vec::<i16>::with_capacity(BLOCK_FRAMES * 4);
        let mut pcm_out = vec![0i16; BLOCK_FRAMES * 2];
        let mut track_done = false;

        while !shared.stop.load(Ordering::Relaxed) {
            match take_cmd(&shared) {
                Cmd::Next => {
                    queue.next();
                    if wave_active {
                        w.reset();
                        wave_active = false;
                    }
                    break;
                }
                Cmd::Prev => {
                    queue.prev();
                    if wave_active {
                        w.reset();
                        wave_active = false;
                    }
                    break;
                }
                Cmd::Restart => {
                    if reader.seek_ms(0) {
                        pcm_in.clear();
                        if wave_active {
                            w.reset();
                            wave_active = false;
                        }
                        track_done = false;
                        shared.pos_ms.store(0, Ordering::Relaxed);
                    }
                }
                Cmd::SeekDelta(delta) => {
                    let cur = shared.pos_ms.load(Ordering::Relaxed);
                    let dur = shared.dur_ms.load(Ordering::Relaxed);
                    let target = clamp_seek_ms(cur, dur, delta);
                    if reader.seek_ms(target) {
                        pcm_in.clear();
                        if wave_active {
                            w.reset();
                            wave_active = false;
                        }
                        track_done = false;
                        shared.pos_ms.store(target, Ordering::Relaxed);
                    }
                }
                Cmd::Rescan => {
                    let dir = shared.folder.lock().map(|g| g.clone()).unwrap_or_default();
                    let tracks = scan_folder(&dir, shared.subfolders.load(Ordering::Relaxed));
                    log!("custom_radio: local scan '{}' -> {} track(s)", dir.display(), tracks.len());
                    shared.track_count.store(tracks.len() as u32, Ordering::Relaxed);
                    shared.scanned.store(true, Ordering::Release);
                    queue = LocalQueue::new(tracks, shared.shuffle.load(Ordering::Relaxed));
                    if wave_active {
                        w.reset();
                        wave_active = false;
                    }
                    break;
                }
                Cmd::None => {}
            }

            if !shared.playing.load(Ordering::Relaxed) || crate::custom_radio::is_gameplay_paused() {
                dsp.reset_ramp();
                if wave_active {
                    w.reset();
                    wave_active = false;
                }
                let guard = shared.cmd.lock().unwrap_or_else(|p| p.into_inner());
                let _ = shared.cv.wait_timeout(guard, Duration::from_millis(50));
                continue;
            }

            while pcm_in.len() < BLOCK_FRAMES * 2 && !track_done {
                let (ok, ts_ms) = reader.read_chunk(&mut pcm_in);
                if let Some(ms) = ts_ms {
                    shared.pos_ms.store(ms, Ordering::Relaxed);
                }
                if !ok {
                    track_done = true;
                }
            }

            if pcm_in.is_empty() && track_done {
                if !shared.repeat.load(Ordering::Relaxed) {
                    queue.next();
                }
                break;
            }

            let take_samples = pcm_in.len().min(BLOCK_FRAMES * 2);
            let frames = take_samples / 2;
            let vol = f32::from_bits(shared.volume_bits.load(Ordering::Relaxed));
            dsp.set_radio_volume(vol);
            let sp = shared.spatial.lock().map(|g| *g).unwrap_or_default();
            dsp.render_params(Some(&pcm_in[..frames * 2]), &mut pcm_out[..frames * 2], frames, sp.params);
            pcm_in.drain(..frames * 2);

            w.write(&pcm_out[..frames * 2]);
            wave_active = true;
        }
    }

    if let Some(mut w) = wave {
        w.close();
    }
}

// ---------------------------------------------------------------------------
// Minimal Windows Media Foundation FFI (mfplat.dll + mfreadwrite.dll)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

pub(crate) fn clamp_seek_ms(cur_ms: u32, dur_ms: u32, delta_sec: f32) -> u32 {
    let raw = cur_ms as f64 + (delta_sec as f64) * 1000.0;
    let max_ms = if dur_ms > 500 {
        (dur_ms - 500) as f64
    } else {
        raw.max(0.0)
    };
    raw.clamp(0.0, max_ms) as u32
}

#[repr(C)]
struct PropVariantI64 {
    vt: u16,
    r1: u16,
    r2: u16,
    r3: u16,
    val: i64,
    _pad: u64,
}

const MF_VERSION: u32 = 0x0002_0070;
const MF_SOURCE_READER_FIRST_AUDIO_STREAM: u32 = 0xFFFF_FFFD;
const MF_SOURCE_READER_ALL_STREAMS: u32 = 0xFFFF_FFFE;
const MF_SOURCE_READER_MEDIASOURCE: u32 = 0xFFFF_FFFF;
const MF_SOURCE_READERF_ENDOFSTREAM: u32 = 0x0000_0002;
const GUID_NULL: Guid = Guid { data1: 0, data2: 0, data3: 0, data4: [0; 8] };
const MF_PD_DURATION: Guid = Guid { data1: 0x6c990d33, data2: 0xbb8e, data3: 0x477a, data4: [0x85, 0x98, 0x0d, 0x5d, 0x96, 0xfc, 0xd8, 0x88] };

const MF_MT_MAJOR_TYPE: Guid = Guid { data1: 0x48eba18e, data2: 0xf8c9, data3: 0x4687, data4: [0xbf, 0x11, 0x0a, 0x74, 0xc9, 0xf9, 0x6a, 0x8f] };
const MF_MT_SUBTYPE: Guid = Guid { data1: 0xf7e34c9a, data2: 0x42e8, data3: 0x4714, data4: [0xb7, 0x4b, 0xcb, 0x29, 0xd7, 0x2c, 0x35, 0xe5] };
const MF_MT_AUDIO_NUM_CHANNELS: Guid = Guid { data1: 0x37e48bf5, data2: 0x645e, data3: 0x4c5b, data4: [0x89, 0xde, 0xad, 0xa9, 0xe2, 0x9b, 0x69, 0x6a] };
const MF_MT_AUDIO_SAMPLES_PER_SECOND: Guid = Guid { data1: 0x5faeeae7, data2: 0x0290, data3: 0x4c31, data4: [0x9e, 0x8a, 0xc5, 0x34, 0xf6, 0x8d, 0x9d, 0xba] };
const MF_MT_AUDIO_BITS_PER_SAMPLE: Guid = Guid { data1: 0xf2deb57f, data2: 0x40fa, data3: 0x4764, data4: [0xaa, 0x33, 0xed, 0x4f, 0x2d, 0x1f, 0xf6, 0x69] };
const MFMEDIA_TYPE_AUDIO: Guid = Guid { data1: 0x73647561, data2: 0x0000, data3: 0x0010, data4: [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71] };
const MFAUDIO_FORMAT_PCM: Guid = Guid { data1: 0x00000001, data2: 0x0000, data3: 0x0010, data4: [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71] };

type FnMfStartup = unsafe extern "system" fn(u32, u32) -> i32;
type FnMfShutdown = unsafe extern "system" fn() -> i32;
type FnMfCreateMediaType = unsafe extern "system" fn(*mut *mut c_void) -> i32;
type FnMfCreateSourceReaderFromURL =
    unsafe extern "system" fn(*const u16, *mut c_void, *mut *mut c_void) -> i32;

struct MfRuntime {
    shutdown: FnMfShutdown,
    create_media_type: FnMfCreateMediaType,
    create_reader: FnMfCreateSourceReaderFromURL,
}

impl MfRuntime {
    fn init() -> Option<Self> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
        unsafe {
            let mfplat = LoadLibraryA(c"mfplat.dll".as_ptr() as *const u8);
            let mfrw = LoadLibraryA(c"mfreadwrite.dll".as_ptr() as *const u8);
            if mfplat.is_null() || mfrw.is_null() {
                return None;
            }
            let startup: FnMfStartup = std::mem::transmute(GetProcAddress(mfplat, c"MFStartup".as_ptr() as *const u8)?);
            let shutdown: FnMfShutdown = std::mem::transmute(GetProcAddress(mfplat, c"MFShutdown".as_ptr() as *const u8)?);
            let create_media_type: FnMfCreateMediaType =
                std::mem::transmute(GetProcAddress(mfplat, c"MFCreateMediaType".as_ptr() as *const u8)?);
            let create_reader: FnMfCreateSourceReaderFromURL =
                std::mem::transmute(GetProcAddress(mfrw, c"MFCreateSourceReaderFromURL".as_ptr() as *const u8)?);
            if startup(MF_VERSION, 0) < 0 {
                return None;
            }
            Some(Self {
                shutdown,
                create_media_type,
                create_reader,
            })
        }
    }

    fn open_track(&self, path: &Path) -> Option<MfReader> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            let mut reader: *mut c_void = std::ptr::null_mut();
            let hr_open = (self.create_reader)(wide.as_ptr(), std::ptr::null_mut(), &mut reader);
            if hr_open < 0 || reader.is_null() {
                log!("custom_radio: MFCreateSourceReaderFromURL failed hr={:#x}", hr_open);
                return None;
            }
            // Deselect all streams, select first audio stream
            let _ = com_call_u32_i32(reader, 4, MF_SOURCE_READER_ALL_STREAMS, 0);
            let _ = com_call_u32_i32(reader, 4, MF_SOURCE_READER_FIRST_AUDIO_STREAM, 1);

            let mut mt: *mut c_void = std::ptr::null_mut();
            let hr_mt = (self.create_media_type)(&mut mt);
            if hr_mt < 0 || mt.is_null() {
                log!("custom_radio: MFCreateMediaType failed hr={:#x}", hr_mt);
                com_release(reader);
                return None;
            }
            // IMFAttributes: SetGUID = vtable[24], SetUINT32 = vtable[21]
            let _ = com_set_guid(mt, &MF_MT_MAJOR_TYPE, &MFMEDIA_TYPE_AUDIO);
            let _ = com_set_guid(mt, &MF_MT_SUBTYPE, &MFAUDIO_FORMAT_PCM);
            let _ = com_set_u32(mt, &MF_MT_AUDIO_NUM_CHANNELS, CHANNELS as u32);
            let _ = com_set_u32(mt, &MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE);
            let _ = com_set_u32(mt, &MF_MT_AUDIO_BITS_PER_SAMPLE, BITS_PER_SAMPLE as u32);

            // IMFSourceReader::SetCurrentMediaType = vtable[7]
            let hr = com_set_current_media_type(reader, MF_SOURCE_READER_FIRST_AUDIO_STREAM, mt);
            com_release(mt);
            if hr < 0 {
                log!("custom_radio: SetCurrentMediaType failed hr={:#x}", hr);
                com_release(reader);
                return None;
            }
            // IMFSourceReader::GetPresentationAttribute = vtable[12]
            let mut dur_ms = 0u32;
            let mut prop: PropVariantI64 = std::mem::zeroed();
            let vtbl = *(reader as *const *const *const c_void);
            let get_attr: unsafe extern "system" fn(*mut c_void, u32, *const Guid, *mut PropVariantI64) -> i32 =
                std::mem::transmute(*vtbl.add(12));
            if get_attr(reader, MF_SOURCE_READER_MEDIASOURCE, &MF_PD_DURATION, &mut prop) >= 0 && prop.vt == 21 {
                dur_ms = ((prop.val as u64) / 10_000) as u32;
            }
            Some(MfReader { reader, dur_ms })
        }
    }
}

impl Drop for MfRuntime {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
        }
    }
}

struct MfReader {
    reader: *mut c_void,
    dur_ms: u32,
}

impl MfReader {
    fn duration_ms(&self) -> u32 {
        self.dur_ms
    }

    fn seek_ms(&mut self, target_ms: u32) -> bool {
        unsafe {
            let prop = PropVariantI64 {
                vt: 20, // VT_I8
                r1: 0,
                r2: 0,
                r3: 0,
                val: (target_ms as i64) * 10_000,
                _pad: 0,
            };
            // IMFSourceReader::SetCurrentPosition = vtable[8]
            let vtbl = *(self.reader as *const *const *const c_void);
            let set_pos: unsafe extern "system" fn(*mut c_void, *const Guid, *const PropVariantI64) -> i32 =
                std::mem::transmute(*vtbl.add(8));
            set_pos(self.reader, &GUID_NULL, &prop) >= 0
        }
    }

    fn read_chunk(&mut self, out: &mut Vec<i16>) -> (bool, Option<u32>) {
        unsafe {
            let mut stream_idx = 0u32;
            let mut flags = 0u32;
            let mut timestamp = 0i64;
            let mut sample: *mut c_void = std::ptr::null_mut();
            // IMFSourceReader::ReadSample = vtable[9]
            let vtbl = *(self.reader as *const *const *const c_void);
            let read_sample: unsafe extern "system" fn(
                *mut c_void,
                u32,
                u32,
                *mut u32,
                *mut u32,
                *mut i64,
                *mut *mut c_void,
            ) -> i32 = std::mem::transmute(*vtbl.add(9));
            let hr = read_sample(
                self.reader,
                MF_SOURCE_READER_FIRST_AUDIO_STREAM,
                0,
                &mut stream_idx,
                &mut flags,
                &mut timestamp,
                &mut sample,
            );
            if hr < 0 || (flags & MF_SOURCE_READERF_ENDOFSTREAM) != 0 {
                if !sample.is_null() {
                    com_release(sample);
                }
                return (false, None);
            }
            if sample.is_null() {
                return (true, None);
            }
            let ts_ms = if timestamp >= 0 {
                Some((timestamp / 10_000) as u32)
            } else {
                None
            };
            // IMFSample::ConvertToContiguousBuffer = vtable[41]
            let svtbl = *(sample as *const *const *const c_void);
            let conv: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(*svtbl.add(41));
            let mut buf: *mut c_void = std::ptr::null_mut();
            if conv(sample, &mut buf) >= 0 && !buf.is_null() {
                // IMFMediaBuffer::Lock = vtable[3], Unlock = vtable[4]
                let bvtbl = *(buf as *const *const *const c_void);
                let lock: unsafe extern "system" fn(*mut c_void, *mut *const u8, *mut u32, *mut u32) -> i32 =
                    std::mem::transmute(*bvtbl.add(3));
                let unlock: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(*bvtbl.add(4));
                let mut ptr: *const u8 = std::ptr::null();
                let mut max_len = 0u32;
                let mut cur_len = 0u32;
                if lock(buf, &mut ptr, &mut max_len, &mut cur_len) >= 0 && !ptr.is_null() && cur_len >= 2 {
                    let count = (cur_len as usize) / 2;
                    let slice = std::slice::from_raw_parts(ptr as *const i16, count);
                    out.extend_from_slice(slice);
                    unlock(buf);
                }
                com_release(buf);
            }
            com_release(sample);
            (true, ts_ms)
        }
    }
}

impl Drop for MfReader {
    fn drop(&mut self) {
        unsafe {
            com_release(self.reader);
        }
    }
}

unsafe fn com_release(obj: *mut c_void) {
    if obj.is_null() {
        return;
    }
    let vtbl = *(obj as *const *const *const c_void);
    let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
    release(obj);
}

unsafe fn com_call_u32_i32(obj: *mut c_void, slot: usize, a: u32, b: i32) -> i32 {
    let vtbl = *(obj as *const *const *const c_void);
    let f: unsafe extern "system" fn(*mut c_void, u32, i32) -> i32 = std::mem::transmute(*vtbl.add(slot));
    f(obj, a, b)
}

unsafe fn com_set_u32(obj: *mut c_void, key: &Guid, val: u32) -> i32 {
    let vtbl = *(obj as *const *const *const c_void);
    let f: unsafe extern "system" fn(*mut c_void, *const Guid, u32) -> i32 = std::mem::transmute(*vtbl.add(21));
    f(obj, key, val)
}

unsafe fn com_set_guid(obj: *mut c_void, key: &Guid, val: &Guid) -> i32 {
    let vtbl = *(obj as *const *const *const c_void);
    let f: unsafe extern "system" fn(*mut c_void, *const Guid, *const Guid) -> i32 =
        std::mem::transmute(*vtbl.add(24));
    f(obj, key, val)
}

unsafe fn com_set_current_media_type(reader: *mut c_void, stream: u32, mt: *mut c_void) -> i32 {
    let vtbl = *(reader as *const *const *const c_void);
    let f: unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut c_void) -> i32 =
        std::mem::transmute(*vtbl.add(7));
    f(reader, stream, std::ptr::null_mut(), mt)
}

// ---------------------------------------------------------------------------
// Minimal winmm.dll waveOut audio sink (44.1 kHz 16-bit stereo)
// ---------------------------------------------------------------------------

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
struct WaveHdr {
    lp_data: *mut u8,
    dw_buffer_length: u32,
    dw_bytes_recorded: u32,
    dw_user: usize,
    dw_flags: u32,
    dw_loops: u32,
    lp_next: *mut WaveHdr,
    reserved: usize,
}

const WHDR_DONE: u32 = 0x0000_0001;
const WHDR_PREPARED: u32 = 0x0000_0002;
const WHDR_INQUEUE: u32 = 0x10;
const WAVE_MAPPER: u32 = 0xFFFF_FFFF;

type FnWaveOutOpen = unsafe extern "system" fn(*mut *mut c_void, u32, *const WaveFormatEx, usize, usize, u32) -> u32;
type FnWaveOutPrepareHeader = unsafe extern "system" fn(*mut c_void, *mut WaveHdr, u32) -> u32;
type FnWaveOutUnprepareHeader = unsafe extern "system" fn(*mut c_void, *mut WaveHdr, u32) -> u32;
type FnWaveOutWrite = unsafe extern "system" fn(*mut c_void, *mut WaveHdr, u32) -> u32;
type FnWaveOutReset = unsafe extern "system" fn(*mut c_void) -> u32;
type FnWaveOutClose = unsafe extern "system" fn(*mut c_void) -> u32;

pub(crate) struct WaveOut {
    handle: *mut c_void,
    prepare: FnWaveOutPrepareHeader,
    unprepare: FnWaveOutUnprepareHeader,
    write: FnWaveOutWrite,
    reset: FnWaveOutReset,
    close: FnWaveOutClose,
    buffers: Vec<Box<[u8]>>,
    headers: Vec<Box<WaveHdr>>,
    next_buf: usize,
    warned: bool,
}

fn slot_available(flags: u32) -> bool {
    flags & WHDR_INQUEUE == 0 && (flags & WHDR_PREPARED == 0 || flags & WHDR_DONE != 0)
}

impl WaveOut {
    pub(crate) fn open() -> Option<Self> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
        unsafe {
            let dll = LoadLibraryA(c"winmm.dll".as_ptr() as *const u8);
            if dll.is_null() {
                return None;
            }
            let open: FnWaveOutOpen = std::mem::transmute(GetProcAddress(dll, c"waveOutOpen".as_ptr() as *const u8)?);
            let prepare: FnWaveOutPrepareHeader =
                std::mem::transmute(GetProcAddress(dll, c"waveOutPrepareHeader".as_ptr() as *const u8)?);
            let unprepare: FnWaveOutUnprepareHeader =
                std::mem::transmute(GetProcAddress(dll, c"waveOutUnprepareHeader".as_ptr() as *const u8)?);
            let write: FnWaveOutWrite = std::mem::transmute(GetProcAddress(dll, c"waveOutWrite".as_ptr() as *const u8)?);
            let reset: FnWaveOutReset = std::mem::transmute(GetProcAddress(dll, c"waveOutReset".as_ptr() as *const u8)?);
            let close: FnWaveOutClose = std::mem::transmute(GetProcAddress(dll, c"waveOutClose".as_ptr() as *const u8)?);

            let fmt = WaveFormatEx {
                w_format_tag: 1, // WAVE_FORMAT_PCM
                n_channels: CHANNELS,
                n_samples_per_sec: SAMPLE_RATE,
                n_avg_bytes_per_sec: SAMPLE_RATE * (CHANNELS as u32) * (BITS_PER_SAMPLE as u32 / 8),
                n_block_align: CHANNELS * (BITS_PER_SAMPLE / 8),
                w_bits_per_sample: BITS_PER_SAMPLE,
                cb_size: 0,
            };
            let mut handle: *mut c_void = std::ptr::null_mut();
            let mmr = open(&mut handle, WAVE_MAPPER, &fmt, 0, 0, 0);
            static OPEN_WARNED: AtomicBool = AtomicBool::new(false);
            if mmr != 0 || handle.is_null() {
                if !OPEN_WARNED.swap(true, Ordering::Relaxed) {
                    log!("custom_radio: waveOutOpen failed mmr={mmr}");
                }
                return None;
            }

            OPEN_WARNED.store(false, Ordering::Relaxed);
            let buf_bytes = BLOCK_FRAMES * 2 * 2;
            let mut buffers = Vec::with_capacity(NUM_BUFFERS);
            let mut headers = Vec::with_capacity(NUM_BUFFERS);
            for _ in 0..NUM_BUFFERS {
                let mut b = vec![0u8; buf_bytes].into_boxed_slice();
                let hdr = Box::new(WaveHdr {
                    lp_data: b.as_mut_ptr(),
                    dw_buffer_length: buf_bytes as u32,
                    dw_bytes_recorded: 0,
                    dw_user: 0,
                    dw_flags: WHDR_DONE,
                    dw_loops: 0,
                    lp_next: std::ptr::null_mut(),
                    reserved: 0,
                });
                buffers.push(b);
                headers.push(hdr);
            }

            Some(Self {
                handle,
                prepare,
                unprepare,
                write,
                reset,
                close,
                buffers,
                headers,
                next_buf: 0,
                warned: false,
            })
        }
    }

    pub(crate) fn write(&mut self, samples: &[i16]) {
        let idx = self.next_buf;
        self.next_buf = (self.next_buf + 1) % self.headers.len();

        let hdr_ptr = &raw mut *self.headers[idx];
        let size = std::mem::size_of::<WaveHdr>() as u32;
        // WinMM updates the flags asynchronously. A timeout does not transfer ownership.
        unsafe {
            let flags = || std::ptr::read_volatile(&raw const (*hdr_ptr).dw_flags);
            for _ in 0..200 {
                if slot_available(flags()) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            let state = flags();
            if !slot_available(state) {
                if !self.warned {
                    log!("custom_radio: waveOut buffer timeout");
                    self.warned = true;
                }
                return;
            }
            if state & WHDR_PREPARED != 0 {
                let rc = (self.unprepare)(self.handle, hdr_ptr, size);
                if !self.accepted("waveOutUnprepareHeader", rc) {
                    return;
                }
            }
            let bytes = std::slice::from_raw_parts(samples.as_ptr() as *const u8, samples.len() * 2);
            let n = bytes.len().min(self.buffers[idx].len());
            self.buffers[idx][..n].copy_from_slice(&bytes[..n]);
            (*hdr_ptr).lp_data = self.buffers[idx].as_mut_ptr();
            (*hdr_ptr).dw_buffer_length = n as u32;
            (*hdr_ptr).dw_flags = 0;
            let rc = (self.prepare)(self.handle, hdr_ptr, size);
            if !self.accepted("waveOutPrepareHeader", rc) {
                return;
            }
            let rc = (self.write)(self.handle, hdr_ptr, size);
            if !self.accepted("waveOutWrite", rc) {
                // A rejected block was prepared but never queued.
                let _ = (self.unprepare)(self.handle, hdr_ptr, size);
                return;
            }
            self.warned = false;
        }
    }

    fn accepted(&mut self, operation: &str, rc: u32) -> bool {
        if rc != 0 && !self.warned {
            log!("custom_radio: {operation} failed mmr={rc}");
            self.warned = true;
        }
        rc == 0
    }

    pub(crate) fn reset(&mut self) {
        let rc = unsafe { (self.reset)(self.handle) };
        self.accepted("waveOutReset", rc);
    }

    pub(crate) fn close(&mut self) {
        self.reset();
        for (mut hdr, buffer) in self.headers.drain(..).zip(self.buffers.drain(..)) {
            let ptr = &raw mut *hdr;
            let flags = unsafe { std::ptr::read_volatile(&raw const (*ptr).dw_flags) };
            if flags & WHDR_PREPARED != 0 {
                let rc = unsafe { (self.unprepare)(self.handle, ptr, std::mem::size_of::<WaveHdr>() as u32) };
                if rc != 0 {
                    // On shutdown only: never free memory WinMM may still reference.
                    log!("custom_radio: waveOutUnprepareHeader failed on close mmr={rc}; retaining buffer");
                    std::mem::forget((hdr, buffer));
                }
            }
        }
        let rc = unsafe { (self.close)(self.handle) };
        if rc != 0 {
            log!("custom_radio: waveOutClose failed mmr={rc}");
        }
        self.handle = std::ptr::null_mut();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_reuse_a_prepared_buffer_before_completion() {
        assert!(slot_available(0));
        assert!(slot_available(WHDR_DONE));
        assert!(slot_available(WHDR_DONE | WHDR_PREPARED));
        assert!(!slot_available(WHDR_PREPARED));
        assert!(!slot_available(WHDR_PREPARED | WHDR_INQUEUE | WHDR_DONE));
    }

    #[test]
    fn rejected_unprepare_preserves_buffer_and_later_writes_still_work() {
        unsafe extern "system" fn reject(_: *mut c_void, _: *mut WaveHdr, _: u32) -> u32 { 33 }
        unsafe extern "system" fn ok(_: *mut c_void, _: *mut WaveHdr, _: u32) -> u32 { 0 }
        unsafe extern "system" fn noop(_: *mut c_void) -> u32 { 0 }

        let mut data = vec![9u8; 4].into_boxed_slice();
        let mut header: Box<WaveHdr> = Box::new(unsafe { std::mem::zeroed() });
        header.lp_data = data.as_mut_ptr();
        header.dw_flags = WHDR_PREPARED | WHDR_DONE;
        let mut wave = WaveOut {
            handle: std::ptr::null_mut(),
            prepare: ok, unprepare: reject, write: ok, reset: noop, close: noop,
            headers: vec![header], buffers: vec![data], next_buf: 0, warned: false,
        };
        wave.write(&[0, 0]);
        assert_eq!(&*wave.buffers[0], &[9; 4]);
        assert_eq!(wave.headers[0].dw_flags, WHDR_PREPARED | WHDR_DONE);
        assert!(wave.warned);
        wave.unprepare = ok;
        wave.write(&[0, 0]);
        assert_eq!(&*wave.buffers[0], &[0; 4]);
        assert!(!wave.warned);
        wave.write = reject;
        wave.write(&[1, 1]);
        assert!(wave.warned);
        wave.close();
    }

    #[test]
    fn parses_artist_and_title_from_filename() {
        let t = LocalTrack::from_path(PathBuf::from(r"C:\Music\Kavinsky - Nightcall.mp3"));
        assert_eq!(t.artist, "Kavinsky");
        assert_eq!(t.title, "Nightcall");
        assert_eq!(t.display(), "Kavinsky - Nightcall");

        let t2 = LocalTrack::from_path(PathBuf::from(r"C:\Music\Instrumental.flac"));
        assert_eq!(t2.artist, "");
        assert_eq!(t2.title, "Instrumental");
        assert_eq!(t2.display(), "Instrumental");
    }

    #[test]
    fn queue_next_and_prev_roundtrip() {
        let tracks = vec![
            LocalTrack::from_path(PathBuf::from("a.mp3")),
            LocalTrack::from_path(PathBuf::from("b.mp3")),
            LocalTrack::from_path(PathBuf::from("c.mp3")),
        ];
        let mut q = LocalQueue::new(tracks, false);
        assert_eq!(q.current().unwrap().title, "a");
        assert_eq!(q.next().unwrap().title, "b");
        assert_eq!(q.next().unwrap().title, "c");
        assert_eq!(q.prev().unwrap().title, "b");
        assert_eq!(q.prev().unwrap().title, "a");
    }

    #[test]
    fn propvariant_size_and_seek_clamp() {
        assert_eq!(std::mem::size_of::<PropVariantI64>(), 24);
        assert_eq!(clamp_seek_ms(5_000, 60_000, -15.0), 0);
        assert_eq!(clamp_seek_ms(10_000, 60_000, 15.0), 25_000);
        assert_eq!(clamp_seek_ms(55_000, 60_000, 15.0), 59_500);
    }
}
