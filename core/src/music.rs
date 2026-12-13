//! Mission-score music via `_TRIGGER_MUSIC_EVENT` / `CANCEL_MUSIC_EVENT`.
//!
//! Event hashes are discovered at runtime from the music manager's loaded map
//! (`[mgr+0x130]` bucket list) and remembered in a player-side cache — no
//! shipped name/hash table. Stop uses cancel of the last play plus the script
//! cleanup hash `0x72370C52` that missions pass on the override path.

use crate::lang::tr;
use crate::log;
use crate::mem::{ptr_ok, read};
use crate::scriptthread::{cmd, game_base};
use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

const PREPARE_MUSIC_EVENT: u64 = 0x5725_91FA_22E2_583C;
const TRIGGER_MUSIC_EVENT: u64 = 0x4B2B_D70B_FA29_E6A0;
const CANCEL_MUSIC_EVENT: u64 = 0x07A9_CA3B_C0D5_87C8;
/// Same body as `_OVERRIDE_MUSIC_EVENT_STATE`; scripts pass [`CLEANUP_HASH`] here.
const OVERRIDE_MUSIC_EVENT_STOP: u64 = 0x732F_3E59_4FEF_9A13;
const AUDIO_IS_MUSIC_PLAYING: u64 = 0xB011_05C1_7BA0_03C5;

const MUSIC_MANAGER_RVA: u64 = 0x0AB7_3228;
/// Proven cleanup / stop hash from mission teardown call sites.
const CLEANUP_HASH: u32 = 0x7237_0C52;

const CACHE_HEADER: &str = "# mktrainervi-music-cache v1";

static SEL: AtomicUsize = AtomicUsize::new(0);
static LAST: AtomicU32 = AtomicU32::new(0);
static PLAYING: AtomicBool = AtomicBool::new(false);
static EVENTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn events() -> Vec<u32> {
    EVENTS.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

fn set_events(list: Vec<u32>) {
    let n = list.len();
    *EVENTS.lock().unwrap_or_else(|p| p.into_inner()) = list;
    if n == 0 {
        SEL.store(0, Ordering::Relaxed);
    } else {
        SEL.store(SEL.load(Ordering::Relaxed) % n, Ordering::Relaxed);
    }
}

fn selected() -> Option<u32> {
    let list = events();
    if list.is_empty() {
        return None;
    }
    Some(list[SEL.load(Ordering::Relaxed) % list.len()])
}

fn music_slot(base: u64) -> Option<u64> {
    let mgr = read::<u64>(base + MUSIC_MANAGER_RVA).filter(|&m| m != 0 && ptr_ok(m))?;
    Some(mgr + 0x130)
}

/// Walk `[mgr+0x130]` hash map: `+0` buckets, `+8` count; nodes `{hash, value, next@+0x10}`.
fn scan_loaded(base: u64) -> Vec<u32> {
    let Some(slot) = music_slot(base) else { return Vec::new() };
    let Some(buckets) = read::<u64>(slot).filter(|&p| p != 0 && ptr_ok(p)) else {
        return Vec::new();
    };
    let Some(n) = read::<u32>(slot + 8).map(|c| c as usize) else { return Vec::new() };
    if n == 0 || n > 4096 {
        return Vec::new();
    }
    let mut out = BTreeSet::new();
    for i in 0..n {
        let Some(mut node) = read::<u64>(buckets + (i as u64) * 8) else { continue };
        for _ in 0..64 {
            if node == 0 || !ptr_ok(node) {
                break;
            }
            if let Some(h) = read::<u32>(node).filter(|&h| h != 0) {
                out.insert(h);
            }
            node = read::<u64>(node + 0x10).unwrap_or(0);
        }
    }
    out.into_iter().collect()
}

fn load_cache() -> Vec<u32> {
    let text = crate::log::beside("music.cache.txt")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let hex = line.split_whitespace().next().unwrap_or("");
        if let Ok(h) = u32::from_str_radix(hex, 16) {
            if h != 0 {
                out.insert(h);
            }
        }
    }
    out.into_iter().collect()
}

fn save_cache(list: &[u32]) {
    let Some(path) = crate::log::beside("music.cache.txt") else { return };
    let mut body = String::from(CACHE_HEADER);
    body.push('\n');
    for h in list {
        body.push_str(&format!("{h:08x}\n"));
    }
    let _ = std::fs::write(path, body);
}

fn merge_into_cache(extra: &[u32]) {
    if extra.is_empty() {
        return;
    }
    let mut set: BTreeSet<u32> = load_cache().into_iter().collect();
    let before = set.len();
    set.extend(extra.iter().copied().filter(|&h| h != 0));
    if set.len() == before {
        return;
    }
    let list: Vec<u32> = set.into_iter().collect();
    save_cache(&list);
}

fn refresh_list() {
    let base = game_base();
    let mut set: BTreeSet<u32> = load_cache().into_iter().collect();
    if base != 0 {
        let loaded = scan_loaded(base);
        if !loaded.is_empty() {
            merge_into_cache(&loaded);
            set.extend(loaded);
        }
    }
    set_events(set.into_iter().collect());
}

fn playing_on_script_thread() -> bool {
    cmd(AUDIO_IS_MUSIC_PLAYING, &[]).is_some_and(|r| r[0] & 0xff != 0)
}

/// Refreshes playing status on the script thread (called from worker while menu is open).
pub fn refresh() {
    if LAST.load(Ordering::Relaxed) != 0 {
        PLAYING.store(playing_on_script_thread(), Ordering::Relaxed);
    } else {
        PLAYING.store(false, Ordering::Relaxed);
    }
}

pub fn line() -> String {
    refresh_list();
    let list = events();
    if list.is_empty() {
        return format!("{}: {}", tr("Mission Score"), tr("none loaded"));
    }
    let i = SEL.load(Ordering::Relaxed) % list.len();
    let h = list[i];
    let mark = if LAST.load(Ordering::Relaxed) == h && PLAYING.load(Ordering::Relaxed) { " *" } else { "" };
    format!("{}: {:08x} ({}/{}){mark}", tr("Mission Score"), h, i + 1, list.len())
}

pub fn slider() -> (usize, usize) {
    refresh_list();
    let n = events().len().max(1);
    (SEL.load(Ordering::Relaxed) % n, n)
}

pub fn step(fwd: bool) -> String {
    refresh_list();
    let n = events().len();
    if n == 0 {
        return format!("{}: {}", tr("Mission Score"), tr("none loaded"));
    }
    let cur = SEL.load(Ordering::Relaxed) % n;
    let next = if fwd { (cur + 1) % n } else { (cur + n - 1) % n };
    SEL.store(next, Ordering::Relaxed);
    line()
}

pub fn play() -> String {
    refresh_list();
    let Some(h) = selected() else {
        return tr("no score events loaded yet (play a mission once, or Stop still works)").into();
    };
    let ok = cmd(PREPARE_MUSIC_EVENT, &[u64::from(h)]).is_some()
        && cmd(TRIGGER_MUSIC_EVENT, &[u64::from(h)]).is_some_and(|r| r[0] & 0xff != 0);
    if ok {
        LAST.store(h, Ordering::Relaxed);
        PLAYING.store(true, Ordering::Relaxed);
        merge_into_cache(&[h]);
        log!("music: triggered {h:08x}");
        format!("{}: {:08x}", tr("playing"), h)
    } else {
        log!("music: trigger failed {h:08x}");
        tr("could not start that score (bank may not be loaded)").into()
    }
}

pub fn stop() -> String {
    let last = LAST.swap(0, Ordering::Relaxed);
    let mut cancelled = false;
    if last != 0 {
        cancelled |= cmd(CANCEL_MUSIC_EVENT, &[u64::from(last)]).is_some_and(|r| r[0] & 0xff != 0);
    }
    // Mission teardown hash — kills leftover scripted score without knowing the start event.
    let _ = cmd(OVERRIDE_MUSIC_EVENT_STOP, &[u64::from(CLEANUP_HASH)]);
    let _ = cmd(CANCEL_MUSIC_EVENT, &[u64::from(CLEANUP_HASH)]);
    log!("music: stop last={last:08x} cancel_ok={cancelled}");
    if playing_on_script_thread() && last != 0 {
        // One more cancel pass if the engine still reports music.
        let _ = cmd(CANCEL_MUSIC_EVENT, &[u64::from(last)]);
    }
    PLAYING.store(false, Ordering::Relaxed);
    tr("score stopped").into()
}
