
use crate::locate::Game;
use crate::log;
use crate::mem::read;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

pub const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
pub const IS_WAYPOINT_ACTIVE: u64 = 0x3954_A11B_DFD4_E440;
pub const GET_WAYPOINT_COORDS: u64 = 0x3C08_78C4_D64C_F2F8;
pub const GET_CLOSEST_VEHICLE: u64 = 0xC9BA_E7E4_AD0B_A2FC;
pub const GET_VEHICLE_ENGINE_HEALTH: u64 = 0xBC4D_DF7E_6F24_0053;
pub const GET_VEHICLE_PETROL_TANK_HEALTH: u64 = 0x92AF_6741_E1A5_64CA;
pub const SET_VEHICLE_FIXED: u64 = 0x562E_51A9_867E_ED7D;
pub const SET_VEHICLE_ON_GROUND_PROPERLY: u64 = 0xFE1F_80AD_8D9C_CCDA;
pub const ACTIVATE_PHYSICS: u64 = 0x0F1D_F8CF_8EFC_EE52;
pub const IS_VEHICLE_DRIVEABLE: u64 = 0xF09D_8C86_4792_D64E;
pub const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
pub const SET_ENTITY_COORDS: u64 = 0xF9F5_FD94_F97B_C258;
pub const GET_ID_OF_THIS_THREAD: u64 = 0x9410_969F_AAAD_A3CB;

const EXPECT: u64 = u64::from_le_bytes([0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x83]);
const PROLOGUE: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30];

static HANDLERS: OnceLock<HashMap<u64, u64>> = OnceLock::new();
static GAME_BASE: AtomicU64 = AtomicU64::new(0);
static GET_THREAD_ID_FN: AtomicUsize = AtomicUsize::new(0);

pub fn game_base() -> u64 {
    GAME_BASE.load(Ordering::SeqCst)
}

type Job = Box<dyn FnOnce() + Send>;
static QUEUE: Mutex<Vec<Job>> = Mutex::new(Vec::new());

struct Affine {
    thread: u64,
    want: fn() -> bool,
    pending: Arc<AtomicBool>,
    job: Box<dyn FnOnce(u64) + Send>,
}

impl Affine {
    fn run(self, id: u64) {
        if self.pending.swap(false, Ordering::AcqRel) {
            (self.job)(id);
        }
    }
}

fn cancel_affine(queue: &mut Vec<Affine>, pending: &Arc<AtomicBool>) {
    // A matched batch may already have left the queue. Cancel only this
    // request, including if it is still waiting behind another job.
    pending.store(false, Ordering::Release);
    queue.retain(|task| !Arc::ptr_eq(&task.pending, pending));
}

static AFFINE: Mutex<Vec<Affine>> = Mutex::new(Vec::new());
static AFFINE_PENDING: AtomicBool = AtomicBool::new(false);
static HOOK: Mutex<Option<crate::vmhook::Patch>> = Mutex::new(None);
static OPEN: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static ELECTED: AtomicU64 = AtomicU64::new(u64::MAX);
static ELECTED_SEEN: Mutex<Option<std::time::Instant>> = Mutex::new(None);
static ELECTED_TID: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
struct Ctx {
    args: *mut u64,
    ret: *mut u64,
    argc: i32,
    retc: i32,
}

fn scan(base: u64) -> HashMap<u64, u64> {
    let mut ids: HashMap<u64, u64> = HashMap::new();
    let mut dup = std::collections::HashSet::new();
    let Some((t0, t1)) = crate::natives::text_range(base) else { return ids };
    let Some(pe) = read::<u32>(base + 0x3c).map(u64::from) else { return ids };
    if read::<u32>(base + pe + 24 + 108).is_none_or(|n| n <= 3) {
        return ids;
    }
    let (Some(pd), Some(size)) = (read::<u32>(base + pe + 24 + 112 + 24), read::<u32>(base + pe + 24 + 112 + 28)) else { return ids };
    if pd == 0 || size == 0 || size > 64 * 1024 * 1024 {
        return ids;
    }
    let Some(table) = crate::mem::read_bytes(base + u64::from(pd), size as usize) else { return ids };
    for e in table.chunks_exact(12) {
        let (b, end) = (base + u64::from(u32::from_le_bytes(e[0..4].try_into().unwrap())), base + u64::from(u32::from_le_bytes(e[4..8].try_into().unwrap())));
        if b < t0 || end > t1 || end - b < 0x10 {
            continue;
        }
        let Some(f) = crate::mem::read_bytes(b, (end - b).min(0x50) as usize) else { continue };
        let Some(q) = f.windows(4).position(|w| w == [0x83, 0x79, 0x10, 0x00]) else { continue };
        let mut tgt = None;
        for k in q + 4..(q + 16).min(f.len().saturating_sub(6)) {
            if f[k] == 0x78 {
                tgt = Some((b + k as u64 + 2).wrapping_add(f[k + 1] as i8 as i64 as u64));
                break;
            }
            if f[k] == 0x0f && f[k + 1] == 0x88 {
                tgt = Some((b + k as u64 + 6).wrapping_add(i32::from_le_bytes(f[k + 2..k + 6].try_into().unwrap()) as i64 as u64));
                break;
            }
        }
        let Some(t) = tgt.filter(|&t| t >= t0 && t + 24 <= t1) else { continue };
        let Some(c) = crate::mem::read_bytes(t, 24) else { continue };
        if let Some(k) = (0..14).find(|&k| (c[k] == 0x48 || c[k] == 0x49) && (0xb8..=0xbf).contains(&c[k + 1])) {
            let id = u64::from_le_bytes(c[k + 2..k + 10].try_into().unwrap());
            if ids.insert(id, b).is_some() {
                dup.insert(id);
            }
        }
    }
    for d in dup {
        ids.remove(&d);
    }
    ids
}

extern "system" fn on_tick() {
    if OPEN.load(Ordering::SeqCst) && BUSY.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
        crate::guard("script thread tick", || {
            if elected() {
                ELECTED_TID.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
                let jobs = QUEUE.try_lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
                for j in jobs {
                    j();
                }
                crate::toggles::tick();
                crate::radio::tick();
                crate::character::tick();
                crate::profile::tick();
                crate::training::tick();
                crate::condition::tick();
                crate::worldtime::tick();
                crate::padmenu::block_game_controls();
            }
            run_affine();
            crate::people::tick();
        });
        ELECTED_TID.store(0, Ordering::Release);
        BUSY.store(false, Ordering::SeqCst);
    }
}

fn current_thread_id() -> Option<u64> {
    let f = GET_THREAD_ID_FN.load(Ordering::Acquire);
    if f != 0 {
        let mut a = [0u64; 32];
        let mut ret = [0u64; 16];
        let mut ctx = Ctx { args: a.as_mut_ptr(), ret: ret.as_mut_ptr(), argc: 0, retc: 4 };
        let func: unsafe extern "system" fn(*mut Ctx) = unsafe { std::mem::transmute(f) };
        unsafe { func(&mut ctx) };
        return Some(ret[0] as u32 as u64);
    }
    native(GET_ID_OF_THIS_THREAD, &[]).map(|r| r[0] as u32 as u64)
}

fn run_affine() {
    if !AFFINE_PENDING.load(Ordering::Acquire) {
        return;
    }
    let (id, mine) = {
        let Ok(mut q) = AFFINE.try_lock() else { return };
        if q.is_empty() {
            AFFINE_PENDING.store(false, Ordering::Release);
            return;
        }
        let Some(id) = current_thread_id() else { return };
        let all = std::mem::take(&mut *q);
        let (mine, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|task| task.thread == id || (task.thread == 0 && (task.want)()));
        *q = rest;
        AFFINE_PENDING.store(!q.is_empty(), Ordering::Release);
        (id, mine)
    };
    for task in mine {
        task.run(id);
    }
}

pub fn call_in<R: Send + 'static>(thread: u64, want: fn() -> bool, wait: Duration, f: impl FnOnce() -> R + Send + 'static) -> Option<(R, u64)> {
    if !OPEN.load(Ordering::SeqCst) {
        return None;
    }
    let (tx, rx) = mpsc::channel();
    let pending = Arc::new(AtomicBool::new(true));
    {
        let mut q = AFFINE.lock().unwrap_or_else(|e| e.into_inner());
        q.push(Affine {
            thread,
            want,
            pending: pending.clone(),
            job: Box::new(move |id| { let _ = tx.send((f(), id)); }),
        });
        AFFINE_PENDING.store(true, Ordering::Release);
    }
    let r = rx.recv_timeout(wait).ok();
    if r.is_none() {
        let mut q = AFFINE.lock().unwrap_or_else(|e| e.into_inner());
        cancel_affine(&mut q, &pending);
        AFFINE_PENDING.store(!q.is_empty(), Ordering::Release);
    }
    r
}

fn elected() -> bool {
    let Some(id) = current_thread_id() else { return false };
    let Ok(mut seen) = ELECTED_SEEN.try_lock() else { return false };
    let now = std::time::Instant::now();
    let cur = ELECTED.load(Ordering::SeqCst);
    if cur == id || cur == u64::MAX || seen.is_none_or(|t| now - t > Duration::from_secs(1)) {
        if cur != id {
            log!("scriptthread: running in game script thread {id}");
        }
        ELECTED.store(id, Ordering::SeqCst);
        *seen = Some(now);
        return true;
    }
    false
}

// ViceHook 0.11 uses MinHook's five-byte jump to an absolute relay. Only
// accept that layout and a destination in the loaded ViceHook image.
fn vice_relay(site: u64, entry: u64, module: u64) -> Option<u64> {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_EXECUTE_READ,
        PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, VirtualQuery,
    };
    let b = entry.to_le_bytes();
    // A previous standalone MK hook may have padded the last two bytes.
    if module == 0 || b[0] != 0xe9 || !matches!(&b[5..], [0xec, 0x30, 0x83] | [0x90, 0x90, 0x83]) {
        return None;
    }
    let offset = i32::from_le_bytes(b[1..5].try_into().ok()?);
    let relay = (site + 5).checked_add_signed(i64::from(offset))?;
    let code = read::<[u8; 14]>(relay)?;
    if code[..6] != [0xff, 0x25, 0, 0, 0, 0] {
        return None;
    }
    let target = u64::from_le_bytes(code[6..].try_into().ok()?);
    for addr in [relay, target] {
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(addr as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0
            || info.State != MEM_COMMIT
            || !matches!(info.Protect, PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY)
            || (addr == target && info.AllocationBase as u64 != module)
        {
            return None;
        }
    }
    Some(relay)
}

// A later hook can retain a jump to our trampoline even after core unload.
// Count callers in the permanent, zero-filled trampoline page, before any
// reference to the DLL. The sign bit closes admission to the Rust callback.
const GATE: usize = 0x200;
const CLOSED: u64 = 1 << 63;

fn trampoline(back: u64, relay: Option<u64>, tick: extern "system" fn()) -> Vec<u8> {
    let mut c = vec![0xf0, 0x48, 0xff, 0x05]; // lock inc qword [rip + gate]
    c.extend(((GATE - 8) as i32).to_le_bytes());
    c.extend([0x0f, 0x88, 0, 0, 0, 0]); // js release
    let body = c.len();
    c.extend([0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53]);
    c.extend([0x48, 0x83, 0xec, 0x60]);
    for n in 0..6u8 {
        c.extend([0xf3, 0x0f, 0x7f, 0x44 | (n << 3), 0x24, n * 0x10]);
    }
    c.extend([0x48, 0x83, 0xec, 0x20]);
    c.extend([0x48, 0xb8]);
    c.extend((tick as usize as u64).to_le_bytes());
    c.extend([0xff, 0xd0]);
    c.extend([0x48, 0x83, 0xc4, 0x20]);
    for n in 0..6u8 {
        c.extend([0xf3, 0x0f, 0x6f, 0x44 | (n << 3), 0x24, n * 0x10]);
    }
    c.extend([0x48, 0x83, 0xc4, 0x60]);
    c.extend([0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58]);
    let release = c.len();
    c[body - 4..body].copy_from_slice(&((release - body) as i32).to_le_bytes());
    c.extend([0xf0, 0x48, 0xff, 0x0d]); // lock dec qword [rip + gate]
    c.extend(((GATE - release - 8) as i32).to_le_bytes());
    // ViceHook calls the original itself. Replaying the prologue in that
    // case would set up a second stack frame and corrupt the return.
    if relay.is_none() {
        c.extend(PROLOGUE);
    }
    c.extend([0xff, 0x25, 0, 0, 0, 0]);
    c.extend(relay.unwrap_or(back).to_le_bytes());
    assert!(c.len() <= GATE);
    c
}

fn hook_player(site: u64, vice: impl Fn() -> u64, tick: extern "system" fn()) -> Result<crate::vmhook::Patch, &'static str> {
    for _ in 0..2 {
        let entry = read::<u64>(site).ok_or("unreadable PLAYER_PED_ID")?;
        let relay = if entry == EXPECT {
            None
        } else {
            Some(vice_relay(site, entry, vice()).ok_or("unknown PLAYER_PED_ID hook or changed handler")?)
        };
        let code = |_, back| trampoline(back, relay, tick);
        if let Some(patch) = crate::vmhook::patch_tracked(site, entry, code, if relay.is_some() { 0 } else { 2 }) {
            if relay.is_some() {
                log!("host: sharing PLAYER_PED_ID with ViceHook");
            }
            return Ok(patch);
        }
        // ViceHook can finish installing between inspection and publication.
        if read::<u64>(site) == Some(entry) {
            return Err("could not install PLAYER_PED_ID hook");
        }
    }
    Err("PLAYER_PED_ID changed during installation")
}

fn detach(patch: crate::vmhook::Patch) {
    // The aligned gate is outside the emitted code and stays allocated even
    // if another hook has become the owner of the entry.
    let gate = unsafe { &*((patch.trampoline as usize + GATE) as *const AtomicU64) };
    gate.fetch_or(CLOSED, Ordering::SeqCst);
    if !patch.restore() {
        log!("scriptthread: entry changed or unavailable, left callback disabled");
    }
    while gate.load(Ordering::SeqCst) != CLOSED {
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub fn install(g: &Game) {
    crate::physique::configure(g);
    GAME_BASE.store(g.base, Ordering::SeqCst);
    let h = HANDLERS.get_or_init(|| scan(g.base));
    GET_THREAD_ID_FN.store(h.get(&GET_ID_OF_THIS_THREAD).copied().unwrap_or(0) as usize, Ordering::Release);
    let Some(&site) = h.get(&PLAYER_PED_ID) else { return log!("scriptthread: {} commands bound, PLAYER_PED_ID not found", h.len()) };
    let vice = || unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleA(c"ViceHook.dll".as_ptr().cast()) as u64 };
    // Let a concurrently starting MinHook finish creating and enabling its
    // hook together. Otherwise it can cache the unmodified handler, then
    // publish that stale copy over a newly installed MK callback.
    if vice() != 0 {
        for _ in 0..50 {
            if read::<u64>(site) != Some(EXPECT) { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let patch = match hook_player(site, vice, on_tick) {
        Ok(patch) => patch,
        Err(why) => return log!("scriptthread: {} commands bound, hook failed: {why}", h.len()),
    };
    *HOOK.lock().unwrap_or_else(|e| e.into_inner()) = Some(patch);
    OPEN.store(true, Ordering::SeqCst);
    log!("scriptthread: {} commands bound, hook true", h.len());
}

pub fn remove() {
    OPEN.store(false, Ordering::SeqCst);
    if let Some(patch) = HOOK.lock().unwrap_or_else(|e| e.into_inner()).take() {
        detach(patch);
    }
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).clear();
    AFFINE.lock().unwrap_or_else(|e| e.into_inner()).clear();
    AFFINE_PENDING.store(false, Ordering::Release);
    GET_THREAD_ID_FN.store(0, Ordering::Release);
    ELECTED.store(u64::MAX, Ordering::SeqCst);
    *ELECTED_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn call<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    if !OPEN.load(Ordering::SeqCst) {
        return None;
    }
    let tid = ELECTED_TID.load(Ordering::Acquire);
    if tid != 0 && tid == unsafe { GetCurrentThreadId() } {
        return Some(f());
    }
    let (tx, rx) = mpsc::channel();
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push(Box::new(move || {
        let _ = tx.send(f());
    }));
    rx.recv_timeout(crate::gamethread::CALL_TIMEOUT).ok()
}

// For one-shot actions only. Cleanup and restoration may still need to run
// when the game resumes after a long pause.
pub(crate) fn call_if_pending<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    let (_ticket, action) = crate::gamethread::pending_action(f, crate::gamethread::CALL_TIMEOUT);
    call(action).flatten()
}

pub(crate) fn has_native(id: u64) -> bool {
    HANDLERS.get().is_some_and(|handlers| handlers.contains_key(&id))
}

pub fn native(id: u64, args: &[u64]) -> Option<[u64; 4]> {
    if args.len() > 32 {
        return None;
    }
    let &h = HANDLERS.get()?.get(&id)?;
    let mut a = [0u64; 32];
    a[..args.len()].copy_from_slice(args);
    let mut ret = [0u64; 16];
    let mut ctx = Ctx { args: a.as_mut_ptr(), ret: ret.as_mut_ptr(), argc: args.len() as i32, retc: 4 };
    let f: unsafe extern "system" fn(*mut Ctx) = unsafe { std::mem::transmute(h) };
    unsafe { f(&mut ctx) };
    Some([ret[0], ret[1], ret[2], ret[3]])
}

pub fn cmd(id: u64, args: &[u64]) -> Option<[u64; 4]> {
    let args = args.to_vec();
    call(move || native(id, &args)).flatten()
}

pub fn entity_cmd(base: u64, ent: u64, id: u64, rest: &[u64]) -> Option<[u64; 4]> {
    let rest = rest.to_vec();
    call(move || {
        let h = handle_of(base, ent);
        if h[0] == 0 {
            return None;
        }
        native(id, &[&h[..], &rest].concat())
    })
    .flatten()
}

pub fn v3(p: [f32; 3]) -> [u64; 2] {
    [u64::from(p[0].to_bits()) | (u64::from(p[1].to_bits()) << 32), u64::from(p[2].to_bits())]
}

pub fn to_v3(r: &[u64]) -> [f32; 3] {
    [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]
}

pub fn handle_of(base: u64, ent: u64) -> [u64; 2] {
    if base == 0 || !crate::mem::ptr_ok(ent) || read::<u64>(ent).is_none_or(|vt| !crate::mem::ptr_ok(vt)) {
        return [0, 0];
    }
    let mut h = [0u64; 2];
    let f: unsafe extern "system" fn(u64, *mut [u64; 2], i32) = unsafe { std::mem::transmute(base + 0x002a_6520) };
    unsafe { f(ent, &mut h, 2) };
    h
}

pub const SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER: u64 = 0x12C6_863A_44A5_C057;
pub const SET_VEHICLE_DOORS_LOCKED: u64 = 0xF8A2_AA26_6908_7595;
pub const SET_VEHICLE_DOORS_LOCKED_FOR_ALL_PLAYERS: u64 = 0x56B7_0723_DC7E_6882;
pub const SET_VEHICLE_TINT_RGB: u64 = 0xF572_D40E_6E37_C972;
pub const IS_PED_IN_VEHICLE: u64 = 0xD864_4624_5C11_B5F8;
pub const IS_PED_SITTING_IN_ANY_VEHICLE: u64 = 0x1246_0107_7D95_5A79;


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stalled_script_batch_skips_only_expired_actions() {
        let (stale, expired) = crate::gamethread::pending_action(|| panic!("cancelled"), Duration::from_secs(5));
        let (_live, ready) = crate::gamethread::pending_action(|| 7, Duration::from_secs(5));
        let jobs: Vec<Job> = vec![
            Box::new(move || assert_eq!(expired(), None::<()>)),
            Box::new(move || assert_eq!(ready(), Some(7))),
        ];
        drop(stale);
        for job in jobs {
            job();
        }
    }

    #[test]
    fn player_hook_coexists_in_both_load_orders_and_detaches() {
        use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleA;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
        };
        static TICKS: AtomicUsize = AtomicUsize::new(0);
        extern "system" fn tick() { TICKS.fetch_add(1, Ordering::SeqCst); }
        extern "system" fn host(arg: u64) -> u64 { arg + 1 }
        let module = || unsafe { GetModuleHandleA(std::ptr::null()) as u64 };
        let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) };
        assert!(!page.is_null());
        let site = page as u64 + 128;
        let call: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(site as usize) };
        // A stand-in native with the real prologue, returning its argument.
        let mut original = EXPECT.to_le_bytes().to_vec();
        original.extend([0xf9, 0, 0x48, 0x89, 0xc8, 0x48, 0x83, 0xc4, 0x30, 0x5b, 0x5f, 0x5e, 0xc3]);
        unsafe { std::ptr::copy_nonoverlapping(original.as_ptr(), site as *mut u8, original.len()) };
        let publish = |target: u64, padded: bool| {
            let mut relay = vec![0xff, 0x25, 0, 0, 0, 0];
            relay.extend(target.to_le_bytes());
            unsafe { std::ptr::copy_nonoverlapping(relay.as_ptr(), page.cast(), relay.len()) };
            let mut entry = EXPECT.to_le_bytes();
            entry[0] = 0xe9;
            entry[1..5].copy_from_slice(&((page as i64 - site as i64 - 5) as i32).to_le_bytes());
            if padded { entry[5..7].fill(0x90); }
            let bytes = u64::from_le_bytes(entry);
            unsafe { FlushInstructionCache(GetCurrentProcess(), page, 4096) };
            assert!(unsafe { crate::vmhook::store_code(site, bytes) });
            bytes
        };

        // With ViceHook first, reject unrelated module destinations and
        // preserve the exact relay, including the bytes after the jump.
        let first = publish(host as *const () as u64, false);
        assert!(hook_player(site, || 0, tick).is_err());
        assert!(hook_player(site, || page as u64, tick).is_err());
        assert_eq!(read::<u64>(site), Some(first));
        let mk = hook_player(site, module, tick).unwrap();
        let chained = mk.trampoline;
        assert_eq!(call(41), 42);
        detach(mk);
        assert_eq!(read::<u64>(site), Some(first));
        assert_eq!(call(41), 42);
        assert_eq!(TICKS.load(Ordering::SeqCst), 1);

        // Standalone, then a later hook retains the original MK address.
        assert!(unsafe { crate::vmhook::store_code(site, EXPECT) });
        let mk = hook_player(site, || 0, tick).unwrap();
        let standalone = mk.trampoline;
        assert_eq!(call(42), 42);
        let later = publish(standalone, true);
        assert_eq!(call(43), 43);
        assert_eq!(TICKS.load(Ordering::SeqCst), 3);
        detach(mk);
        assert_eq!(read::<u64>(site), Some(later));
        assert_eq!(call(44), 44);
        assert_eq!(TICKS.load(Ordering::SeqCst), 3);

        // A core reload can encounter a ViceHook entry with MK padding.
        let padded = publish(host as *const () as u64, true);
        let mk = hook_player(site, module, tick).unwrap();
        let reloaded = mk.trampoline;
        assert_eq!(call(45), 46);
        assert_eq!(TICKS.load(Ordering::SeqCst), 4);
        detach(mk);
        assert_eq!(read::<u64>(site), Some(padded));
        unsafe {
            VirtualFree(page, 0, MEM_RELEASE);
            VirtualFree(chained as *mut _, 0, MEM_RELEASE);
            VirtualFree(standalone as *mut _, 0, MEM_RELEASE);
            VirtualFree(reloaded as *mut _, 0, MEM_RELEASE);
        }
    }

    #[test]
    fn timeout_does_not_cancel_another_request_for_the_same_thread() {
        let task = |pending: &Arc<AtomicBool>| Affine {
            thread: 7,
            want: test_ready,
            pending: pending.clone(),
            job: Box::new(|id| assert_eq!(id, 7)),
        };
        fn test_ready() -> bool { true }
        let expired = Arc::new(AtomicBool::new(true));
        let next = Arc::new(AtomicBool::new(true));
        let mut queue = vec![task(&expired), task(&next)];
        cancel_affine(&mut queue, &expired);
        assert_eq!(queue.len(), 1);
        assert!(Arc::ptr_eq(&queue[0].pending, &next));
        let claimed = queue.pop().unwrap();
        cancel_affine(&mut queue, &next);
        claimed.run(99); // Already dequeued, but must not execute.
        task(&Arc::new(AtomicBool::new(true))).run(7);
    }
}
