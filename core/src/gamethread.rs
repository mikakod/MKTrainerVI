
use crate::locate::Game;
use crate::log;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

const SITE: u64 = 0x051f_20f0;
const EXPECT: u64 = u64::from_le_bytes([0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57]);

type Job = Box<dyn FnOnce() + Send>;
pub(crate) const CALL_TIMEOUT: Duration = Duration::from_secs(5);
static QUEUE: Mutex<Vec<Job>> = Mutex::new(Vec::new());
static AT: AtomicU64 = AtomicU64::new(0);
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
static OPEN: AtomicBool = AtomicBool::new(false);
static TICK_TID: AtomicU32 = AtomicU32::new(0);

extern "system" fn on_tick() {
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    if OPEN.load(Ordering::SeqCst) {
        crate::guard("first person", crate::toggles::fp_game_tick);
    }
    if OPEN.load(Ordering::SeqCst)
        && let Ok(mut q) = QUEUE.try_lock()
        && !q.is_empty()
    {
        let jobs = std::mem::take(&mut *q);
        drop(q);
        TICK_TID.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
        crate::guard("game thread tick", || {
            for j in jobs {
                j();
            }
        });
        TICK_TID.store(0, Ordering::Release);
    }
    IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
}

fn trampoline(back: u64) -> Vec<u8> {
    let mut c = vec![0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53];
    c.extend([0x48, 0x83, 0xec, 0x60]);
    for n in 0..6u8 {
        c.extend([0xf3, 0x0f, 0x7f, 0x44 | (n << 3), 0x24, n * 0x10]);
    }
    c.extend([0x48, 0x83, 0xec, 0x20]);
    c.extend([0x48, 0xb8]);
    c.extend((on_tick as extern "system" fn() as usize as u64).to_le_bytes());
    c.extend([0xff, 0xd0]);
    c.extend([0x48, 0x83, 0xc4, 0x20]);
    for n in 0..6u8 {
        c.extend([0xf3, 0x0f, 0x6f, 0x44 | (n << 3), 0x24, n * 0x10]);
    }
    c.extend([0x48, 0x83, 0xc4, 0x60]);
    c.extend([0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58]);
    c.extend(EXPECT.to_le_bytes());
    c.extend([0xff, 0x25, 0, 0, 0, 0]);
    c.extend(back.to_le_bytes());
    c
}

pub fn install(g: &Game) {
    let site = g.base + SITE;
    if crate::vmhook::patch(site, EXPECT, trampoline, 3) {
        AT.store(site, Ordering::SeqCst);
        OPEN.store(true, Ordering::SeqCst);
        log!("gamethread: installed");
    }
}

pub fn remove() {
    OPEN.store(false, Ordering::SeqCst);
    let site = AT.swap(0, Ordering::SeqCst);
    if site != 0 {
        unsafe { crate::vmhook::store_code(site, EXPECT) };
    }
    std::thread::sleep(Duration::from_millis(200));
    while IN_FLIGHT.load(Ordering::SeqCst) != 0 {
        std::thread::sleep(Duration::from_millis(5));
    }
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub fn call<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    if !OPEN.load(Ordering::SeqCst) {
        return None;
    }
    let tid = TICK_TID.load(Ordering::Acquire);
    if tid != 0 && tid == unsafe { GetCurrentThreadId() } {
        return Some(f());
    }
    let (tx, rx) = mpsc::channel();
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push(Box::new(move || {
        let _ = tx.send(f());
    }));
    rx.recv_timeout(CALL_TIMEOUT).ok()
}

// Use for user actions that must not start after the caller has timed out.
// Restoration jobs keep their existing dispatch semantics.
pub(crate) fn call_if_pending<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    let (_ticket, action) = pending_action(f, CALL_TIMEOUT);
    call(action).flatten()
}

// Keep the ticket only while the caller waits. Check elapsed time as well
// in case the waiting thread isn't scheduled when its timeout expires.
pub(crate) fn pending_action<R>(f: impl FnOnce() -> R, timeout: Duration) -> (std::sync::Arc<()>, impl FnOnce() -> Option<R>) {
    let ticket = std::sync::Arc::new(());
    let pending = std::sync::Arc::downgrade(&ticket);
    let start = Instant::now();
    (ticket, move || {
        let _claim = pending.upgrade()?;
        (start.elapsed() < timeout).then(f)
    })
}

#[test]
fn expired_action_cannot_start_after_timeout() {
    let (ticket, late) = pending_action(|| panic!("cancelled action started"), CALL_TIMEOUT);
    drop(ticket);
    assert_eq!(late(), None::<()>);
    let (_waiting, expired) = pending_action(|| panic!("expired action started"), Duration::ZERO);
    assert_eq!(expired(), None::<()>);
    let (_ticket, ready) = pending_action(|| 17, CALL_TIMEOUT);
    assert_eq!(ready(), Some(17));
}
