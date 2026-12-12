
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static PATH: OnceLock<PathBuf> = OnceLock::new();
static DEV: OnceLock<bool> = OnceLock::new();
/// Opened once on the first line and kept for the session; a failed open (log
/// folder missing, disk full) retries on the next line.
static SINK: Mutex<Option<File>> = Mutex::new(None);
/// Output bytes this session, seeded from the file at init so the release cap
/// costs no stat per line.
static SIZE: AtomicU64 = AtomicU64::new(0);
/// Set once the release cap is reached; non-dev logging stops there.
static FULL: AtomicBool = AtomicBool::new(false);

const RELEASE_CAP: u64 = 1 << 20;

pub fn dev() -> bool {
    *DEV.get().unwrap_or(&false)
}

pub fn init(dir: PathBuf) {
    let _ = DEV.set(dir.join("mktrainervi.dev").exists());
    let path = dir.join("mktrainervi.log");
    if !dev() && std::fs::metadata(&path).is_ok_and(|m| m.len() > RELEASE_CAP) {
        let _ = std::fs::remove_file(&path);
    } else if let Ok(m) = std::fs::metadata(&path) {
        SIZE.store(m.len(), Ordering::Relaxed);
    }
    let _ = PATH.set(path);
}

/// Case-insensitive `contains` without allocating a lowercase copy. The
/// needles are already lowercase ASCII.
fn contains_ci(hay: &str, needle: &str) -> bool {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    if n.is_empty() || h.len() < n.len() {
        return false;
    }
    'outer: for i in 0..=h.len() - n.len() {
        for (j, &b) in n.iter().enumerate() {
            if h[i + j].to_ascii_lowercase() != b {
                continue 'outer;
            }
        }
        return true;
    }
    false
}

fn worth_keeping(text: &str) -> bool {
    ["error", "fail", "could not", "cannot", "refused", "panic", "timeout", "not found", "unsupported", "unknown build", "game build", "radio:", "host:", "pad:"]
        .iter()
        .any(|w| contains_ci(text, w))
}

pub fn beside(name: &str) -> Option<PathBuf> {
    Some(PATH.get()?.with_file_name(name))
}

pub fn line(text: &str) {
    let Some(path) = PATH.get() else { return };
    if FULL.load(Ordering::Relaxed) {
        return; // release log is at its cap; dev mode never sets this
    }
    if !dev() && !worth_keeping(text) {
        return;
    }
    let mut guard = SINK.lock().unwrap_or_else(|p| p.into_inner());
    if guard.is_none() {
        // Keep retrying on later lines (the folder may appear late).
        *guard = OpenOptions::new().create(true).append(true).open(path).ok();
    }
    let Some(f) = guard.as_mut() else { return };
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    // One write, one flush per line: a hard kill (the usual way a modding
    // session ends) never loses the tail the log exists for.
    if writeln!(f, "[{secs:.3}] {text}").is_ok() && f.flush().is_ok() {
        let _ = SIZE.fetch_add(text.len() as u64 + 24, Ordering::Relaxed);
        if !dev() && SIZE.load(Ordering::Relaxed) > RELEASE_CAP {
            FULL.store(true, Ordering::Relaxed);
        }
    }
}

#[macro_export]
macro_rules! log {
    ($($t:tt)*) => { $crate::log::line(&format!($($t)*)) };
}
