
use crate::fingerprint::Fingerprint;
use crate::locate::Game;
use crate::log;
use crate::mem::read;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, FlushInstructionCache, GetThreadContext};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_IMAGE, MEM_RELEASE, MEM_RESERVE, MEMORY_BASIC_INFORMATION,
    PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread,
    SuspendThread, THREAD_GET_CONTEXT, THREAD_SUSPEND_RESUME,
};

const SITE: u64 = 0x0112_9a48;
const EXPECT: Fingerprint<8> = Fingerprint::new("9c690b95300e64208638a036ad82ef9d881cd257fc8bf8f82cf8bfd1511e86ba");

const ENTRY: u64 = 0x0112_7fb0;
const ENTRY_EXPECT: Fingerprint<8> = Fingerprint::new("6a3d743d43ac58197d5e03d883f38627b4c147ef2d2929827a30b84f54592888");

static ACTIVE: Mutex<[Option<Patch>; 2]> = Mutex::new([None, None]);
static ENTRIES: Mutex<Option<HashMap<u64, u64>>> = Mutex::new(None);

extern "system" fn on_entry(ret: u64) {
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut m) = ENTRIES.try_lock() {
        *m.get_or_insert_with(HashMap::new).entry(ret).or_insert(0) += 1;
    }
    IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
}

fn entry_trampoline(back: u64, previous: [u8; 8]) -> Vec<u8> {
    let mut c = vec![0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53];
    c.extend([0x48, 0x8b, 0x4c, 0x24, 0x38]);
    c.extend([0x48, 0x83, 0xec, 0x20]);
    c.extend([0x48, 0xb8]);
    c.extend((on_entry as extern "system" fn(u64) as usize as u64).to_le_bytes());
    c.extend([0xff, 0xd0]);
    c.extend([0x48, 0x83, 0xc4, 0x20]);
    c.extend([0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58]);
    c.extend(previous);
    c.extend([0xff, 0x25, 0, 0, 0, 0]);
    c.extend(back.to_le_bytes());
    c
}

// Retain the checked in-process value for replay and removal. patch_tracked
// compares it again at publication, and restore only replaces our own change.
pub(crate) fn patch_verified<const N: usize>(
    site: u64, expected: Fingerprint<N>, code: impl FnOnce(u64, u64, [u8; 8]) -> Vec<u8>, nops: usize,
) -> Option<Patch> {
    let checked = expected.read(site)?;
    let previous: [u8; 8] = checked.get(..8)?.try_into().ok()?;
    patch_tracked(site, u64::from_le_bytes(previous), |t, back| code(t, back, previous), nops)
}

#[test]
fn rejects_changed_tail_before_preparing_any_edit() {
    let checked = Fingerprint::fixture(b"original01234567");
    let other = *b"original01234568";
    let at = other.as_ptr() as u64;
    assert!(patch_verified(at, checked, |_, _, _| panic!("unverified bytes"), 0).is_none());
    assert!(patch_verified(0, checked, |_, _, _| panic!("unreadable bytes"), 0).is_none());
    assert_eq!(other, *b"original01234568");
}

pub(crate) struct Patch {
    site: u64,
    previous: u64,
    installed: u64,
    pub(crate) trampoline: u64,
}

impl Patch {
    pub(crate) fn restore(self) -> bool {
        unsafe { store_checked(self.site, self.previous, Some(self.installed)) }
    }
}

pub(crate) fn patch_tracked(site: u64, expect: u64, code: impl FnOnce(u64, u64) -> Vec<u8>, nops: usize) -> Option<Patch> {
    if nops > 3 {
        log!("vmhook: invalid nops count {nops} at {site:#x}");
        return None;
    }
    if read::<u64>(site) != Some(expect) {
        log!("vmhook: unexpected bytes at {site:#x}; not hooking");
        return None;
    }
    let Some(t) = alloc_near(site) else { log!("vmhook: no memory near {site:#x}"); return None };
    let c = code(t, site + 5 + nops as u64);
    if c.len() > 0x1000 {
        log!("vmhook: trampoline too large ({} bytes) at {site:#x}", c.len());
        unsafe { VirtualFree(t as *mut _, 0, MEM_RELEASE) };
        return None;
    }
    let Ok(rel) = i32::try_from(t as i64 - (site as i64 + 5)) else {
        unsafe { VirtualFree(t as *mut _, 0, MEM_RELEASE) };
        return None;
    };
    unsafe {
        std::ptr::copy_nonoverlapping(c.as_ptr(), t as *mut u8, c.len());
        FlushInstructionCache(GetCurrentProcess(), t as *const _, c.len());
    }
    let mut b = expect.to_le_bytes();
    b[0] = 0xe9;
    b[1..5].copy_from_slice(&rel.to_le_bytes());
    for k in 0..nops {
        b[5 + k] = 0x90;
    }
    let installed = u64::from_le_bytes(b);
    if !unsafe { store_checked(site, installed, Some(expect)) } {
        unsafe { VirtualFree(t as *mut _, 0, MEM_RELEASE) };
        return None;
    }
    Some(Patch { site, previous: expect, installed, trampoline: t })
}
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
static SEEN: Mutex<Option<HashMap<u64, (u64, [u64; 4], u64)>>> = Mutex::new(None);
static CODE_LOCK: Mutex<()> = Mutex::new(());

extern "system" fn on_call(obj: u64, vtable: u64) {
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    if crate::mem::ptr_ok(obj)
        && let Ok(mut m) = SEEN.try_lock()
    {
        let e = m.get_or_insert_with(HashMap::new).entry(obj).or_insert_with(|| {
            (vtable, read::<[u64; 4]>(obj + 8).unwrap_or([0; 4]), 0)
        });
        e.2 += 1;
    }
    IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
}

fn alloc_near(target: u64) -> Option<u64> {
    let start = target & !0xffff;
    let try_at = |at: u64| -> Option<u64> {
        if !(0x1_0000..0x7fff_ffff_0000).contains(&at) {
            return None;
        }
        if i32::try_from(at as i64 - (target as i64 + 5)).is_err() {
            return None;
        }
        let p = unsafe { VirtualAlloc(at as *const _, 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) };
        if p.is_null() {
            return None;
        }
        if i32::try_from(p as i64 - (target as i64 + 5)).is_ok() {
            Some(p as u64)
        } else {
            unsafe { VirtualFree(p, 0, MEM_RELEASE) };
            None
        }
    };
    for k in 1..30_000u64 {
        let off = k * 0x1_0000;
        if let Some(at) = start.checked_sub(off)
            && let Some(p) = try_at(at)
        {
            return Some(p);
        }
        if let Some(at) = start.checked_add(off)
            && let Some(p) = try_at(at)
        {
            return Some(p);
        }
    }
    None
}

fn trampoline(back: u64, previous: [u8; 8]) -> Vec<u8> {
    let mut c = previous[..3].to_vec();
    c.extend([0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53]);
    c.extend([0x48, 0x83, 0xec, 0x28]);
    c.extend([0x48, 0x89, 0xc2]);
    c.extend([0x48, 0xb8]);
    c.extend((on_call as extern "system" fn(u64, u64) as usize as u64).to_le_bytes());
    c.extend([0xff, 0xd0]);
    c.extend([0x48, 0x83, 0xc4, 0x28]);
    c.extend([0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58]);
    c.extend(&previous[3..6]);
    c.extend([0xff, 0x25, 0, 0, 0, 0]);
    c.extend(back.to_le_bytes());
    c
}

/// Suspends all other threads in the current process using only stack storage
/// and kernel syscalls (no heap allocations or locks while threads are frozen)
/// so multi-instruction prologues cannot be patched underneath a live RIP.
struct FreezeGuard {
    handles: [HANDLE; 1024],
    len: usize,
}

impl FreezeGuard {
    unsafe fn freeze_avoiding(at: u64, len: u64) -> Option<Self> {
        const CONTEXT_CONTROL_AMD64: u32 = 0x0010_0001;
        #[repr(C, align(16))]
        struct AlignedContext(CONTEXT);

        let pid = unsafe { GetCurrentProcessId() };
        let me = unsafe { GetCurrentThreadId() };
        let end = at.saturating_add(len);

        for _ in 0..24 {
            let mut tids = [0u32; 1024];
            let mut n_tids = 0usize;
            let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
            if snap != INVALID_HANDLE_VALUE && !snap.is_null() {
                let mut te: THREADENTRY32 = unsafe { std::mem::zeroed() };
                te.dwSize = size_of::<THREADENTRY32>() as u32;
                if unsafe { Thread32First(snap, &mut te) } != 0 {
                    loop {
                        if te.th32OwnerProcessID == pid && te.th32ThreadID != me && n_tids < tids.len() {
                            tids[n_tids] = te.th32ThreadID;
                            n_tids += 1;
                        }
                        if unsafe { Thread32Next(snap, &mut te) } == 0 {
                            break;
                        }
                    }
                }
                unsafe { CloseHandle(snap) };
            }

            let mut guard = FreezeGuard { handles: [std::ptr::null_mut(); 1024], len: 0 };
            let mut conflict = false;
            for &tid in &tids[..n_tids] {
                let h = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, 0, tid) };
                if h.is_null() {
                    continue;
                }
                if unsafe { SuspendThread(h) } == u32::MAX {
                    unsafe { CloseHandle(h) };
                    continue;
                }
                guard.handles[guard.len] = h;
                guard.len += 1;
                let mut ctx = AlignedContext(unsafe { std::mem::zeroed() });
                ctx.0.ContextFlags = CONTEXT_CONTROL_AMD64;
                if unsafe { GetThreadContext(h, &mut ctx.0) } != 0 {
                    let rip = ctx.0.Rip;
                    if rip >= at && rip < end {
                        conflict = true;
                        break;
                    }
                }
            }
            if !conflict {
                return Some(guard);
            }
            // Drop resumes all suspended threads before we yield and retry.
            drop(guard);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        None
    }
}

impl Drop for FreezeGuard {
    fn drop(&mut self) {
        for &h in &self.handles[..self.len] {
            unsafe {
                ResumeThread(h);
                CloseHandle(h);
            }
        }
    }
}

pub(crate) unsafe fn poke_byte(at: u64, value: u8) -> bool {
    let _guard = CODE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let page = at & !0xfff;
    let mut old = 0u32;
    unsafe {
        if VirtualProtect(page as *const _, 1, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        (at as *mut u8).write_volatile(value);
        VirtualProtect(page as *const _, 1, old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, 1);
    }
    true
}

pub(crate) unsafe fn store_code(at: u64, value: u64) -> bool {
    unsafe { store_checked(at, value, None) }
}

unsafe fn store_checked(at: u64, value: u64, expected: Option<u64>) -> bool {
    let _guard = CODE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // Wait briefly if a loader (e.g. tls::redirect) temporarily holds the image text writable.
    for _ in 0..100 {
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as *const _, &mut mbi, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        if mbi.Type != MEM_IMAGE || mbi.Protect != PAGE_EXECUTE_READWRITE {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let Some(_frozen) = (unsafe { FreezeGuard::freeze_avoiding(at, 8) }) else {
        log!("vmhook: thread stayed inside patch range at {at:#x}; skipping patch");
        return false;
    };
    // Another loader can change the entry while we're waiting to freeze it.
    if expected.is_some_and(|old| read::<u64>(at) != Some(old)) {
        return false;
    }
    let page1 = at & !0xfff;
    let page2 = (at + 7) & !0xfff;
    let mut old1 = 0u32;
    let mut old2 = 0u32;
    unsafe {
        if VirtualProtect(page1 as *const _, 1, PAGE_EXECUTE_READWRITE, &mut old1) == 0 {
            return false;
        }
        if page2 != page1 && VirtualProtect(page2 as *const _, 1, PAGE_EXECUTE_READWRITE, &mut old2) == 0 {
            VirtualProtect(page1 as *const _, 1, old1, &mut old1);
            return false;
        }
        if at.is_multiple_of(8) {
            (*(at as *const AtomicU64)).store(value, Ordering::SeqCst);
        } else {
            (at as *mut u64).write_unaligned(value);
        }
        if page2 != page1 {
            VirtualProtect(page2 as *const _, 1, old2, &mut old2);
        }
        VirtualProtect(page1 as *const _, 1, old1, &mut old1);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, 8);
    }
    true
}

pub fn install(g: &Game) {
    let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if active[0].is_none() {
        active[0] = patch_verified(g.base + SITE, EXPECT, |_, back, original| trampoline(back, original), 1);
    }
    if active[1].is_none() {
        active[1] = patch_verified(g.base + ENTRY, ENTRY_EXPECT, |_, back, original| entry_trampoline(back, original), 3);
    }
    log!("vmhook: call site {}, entry {}", active[0].is_some(), active[1].is_some());
}

pub fn remove() {
    {
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if active.iter().all(Option::is_none) { return; }
        for patch in active.iter_mut().filter_map(Option::take) {
            if !patch.restore() { log!("vmhook: changed or unavailable on removal"); }
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(200));
    while IN_FLIGHT.load(Ordering::SeqCst) != 0 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    log!("vmhook: removed");
}
