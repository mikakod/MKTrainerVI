
use crate::log;
use crate::mem::{ptr_ok, read, read_bytes};
use crate::scriptthread::{self as st, native};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};

const EVENT_TYPE: u64 = 0xB73A_81DD_DB2C_9477;
pub const SKIP_STAGE: u32 = 4;
const SUBMIT_SCRIPT_EVENT: u64 = 0xE220_C232_4E22_7F3C;
const GET_PLAYER_INDEX: u64 = 0x26A8_372B_B81C_7A4F;

fn owns_event() -> bool {
    crate::scriptspawn::owns(EVENT_TYPE)
}

pub fn send(code: u32) -> String {
    match submit(EVENT_TYPE, owns_event, code) {
        Some((Ok(s), t)) => {
            log!("mission: event {code} sent from thread {t}: {s}");
            if code == SKIP_STAGE { "skip sent (mission stages only)".into() } else { format!("mission event {code} sent") }
        }
        Some((Err(e), _)) => format!("skip failed: {e}"),
        None => "skip failed: no script thread with the mission event type".into(),
    }
}

pub fn submit(ty: u64, want: fn() -> bool, code: u32) -> Option<(Result<String, String>, u64)> {
    st::call_in(0, want, Duration::from_secs(5), move || {
        let rec = crate::scriptspawn::type_record(ty);
        if !crate::mem::ptr_ok(rec) {
            return Err("no event type in this script program".to_string());
        }
        let size = read::<u16>(rec + 0x70).unwrap_or(0);
        if usize::from(size) > 0x2000 {
            return Err("event payload size too large".to_string());
        }
        let id = read::<u32>(rec + 0x18).unwrap_or(0);
        let words = (usize::from(size).max(0x1b0) + 7) / 8;
        let mut payload = vec![0u64; words];
        payload[0] = u64::from(code);
        let tyo = [0u64, 0, rec];
        let player = native(GET_PLAYER_INDEX, &[]).map_or(0, |r| r[0]);
        let mut bits = 1u64 << (player & 63);
        native(SUBMIT_SCRIPT_EVENT, &[payload.as_ptr() as u64, tyo.as_ptr() as u64, &mut bits as *mut u64 as u64]).ok_or("command not bound")?;
        Ok(format!("record {rec:#x} id {id:#x} size {size}"))
    })
}

pub fn skip() -> String {
    send(SKIP_STAGE)
}

const IS_PED_DEAD_OR_DYING: u64 = 0x7736_AFC7_CCE8_2124;
const IS_PLAYER_BEING_ARRESTED: u64 = 0x9C3A_7C8B_37E7_C516;
const IS_SCREEN_FADED_OUT: u64 = 0x20D0_07B8_0AB8_D37F;
const SET_CONTROL_VALUE_NEXT_FRAME: u64 = 0x045C_4FA1_175D_A798;
const INPUT_GAME_MENU_OPTION: u64 = 0xFBD7_B3E6;
const WINDOW_MS: u64 = 30_000;
static FAIL: AtomicU64 = AtomicU64::new(0);
const FADED: u64 = 1 << 63;

fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

pub fn fail_tick(ped: [u64; 2]) {
    let b = |r: Option<[u64; 4]>| r.is_some_and(|r| r[0] & 0xff != 0);
    let failing = b(native(IS_PED_DEAD_OR_DYING, &[ped[0], ped[1], 1])) || b(native(IS_PLAYER_BEING_ARRESTED, &[ped[0], ped[1], 1]));
    let now = now_ms();
    let mut f = FAIL.load(Ordering::Relaxed);
    if f != 0 && now.saturating_sub(f & !FADED) > WINDOW_MS {
        f = 0;
    }
    if f == 0 {
        if failing {
            log!("mission: player down, auto-skip armed");
            f = now;
        }
    } else if f & FADED == 0 && b(native(IS_SCREEN_FADED_OUT, &[])) {
        f |= FADED;
    }
    FAIL.store(f, Ordering::Relaxed);
    if f & FADED == 0 {
        return;
    }
    let t = now.saturating_sub(f & !FADED) % 1000;
    if t % 500 < 200 {
        native(SET_CONTROL_VALUE_NEXT_FRAME, &[if t < 500 { 0 } else { 2 }, INPUT_GAME_MENU_OPTION, u64::from(1.0f32.to_bits())]);
    }
}

// Mission controller module. The per-frame tick jumps over a cold fail-screen
// branch; a short payload there calls the game's own pass routine, then the
// original bytes are restored.
const CONTROLLER: u32 = 0xB63F_E7D7;
const JCC_OFF: usize = 0x1FF47;
const PAYLOAD_OFF: usize = 0x1FF4A;
const ORIG_25: [u8; 25] = [
    0xD7, 0x32, 0x94,
    0x19, 0xB7, 0xB2, 0xC9, 0xC5, 0xF1, 0xB1, 0xB3, 0x11, 0x46, 0xB9, 0xD3, 0xC1, 0x20, 0xA6, 0x44,
    0x1F, 0xCD, 0x45, 0xFC, 0x46, 0x99,
];
const JCC_ARM: u8 = 0xE0;
const PAYLOAD: [u8; 22] = [
    0x19, 0xB7, 0x1A, 0x90, 0xDD, 0x0B, 0xF6, 0xC2, 0xD5, 0x0B, 0x5E, 0x67,
    0xB1, 0xB3, 0x85, 0x1D, 0xA7, 0x7C, 0xC1, 0x69, 0x19, 0x65,
];
const THREAD_PROGRAM: u64 = 624;
const THREAD_STATE: u64 = 836;
const THREAD_ID: u64 = 840;
const PROGRAM_HASH: u64 = 16;
const PROGRAM_CODE: u64 = 232;
const PROGRAM_CODE_LEN: u64 = 0xF8;
const PROGRAM_IMPORT_COUNT: u64 = 324;
const PROGRAM_IMPORTS: u64 = 328;
const PROGRAM_IMPORT_STRIDE: u64 = 24;
const FALLBACK_THREADS: u32 = 0x09DF_7858;
const FALLBACK_COUNT: u32 = 0x09DF_7860;
const DISARM_MS: u64 = 150;
const RESTORE_MS: u64 = 50;

static THREAD_RVAS: Mutex<Option<(u32, u32)>> = Mutex::new(None);
static ARMED_CODE: AtomicU64 = AtomicU64::new(0);
static DISARM_AT: Mutex<Option<Instant>> = Mutex::new(None);
static RESTORE_AT: Mutex<Option<Instant>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn completing() -> bool {
    BUSY.load(Ordering::Relaxed)
}

fn window_state(buf: &[u8]) -> Option<bool> {
    if buf.len() != ORIG_25.len() {
        return None;
    }
    if buf == ORIG_25 {
        Some(false)
    } else if buf[..2] == ORIG_25[..2]
        && (buf[2] == JCC_ARM || buf[2] == ORIG_25[2])
        && buf[3..] == PAYLOAD
    {
        Some(true)
    } else {
        None
    }
}

fn scan_thread_globals(base: u64) -> Option<(u32, u32)> {
    let (lo, hi) = crate::natives::text_range(base)?;
    let mut at = lo;
    let mut found = None;
    while at + 24 <= hi {
        let n = ((hi - at) as usize).min(1 << 20);
        let buf = read_bytes(at, n)?;
        let last = n.saturating_sub(23);
        for i in 0..last {
            if buf[i] != 0x0F || buf[i + 1] != 0xB7 || buf[i + 2] != 0x05 {
                continue;
            }
            if buf[i + 7..i + 13] != [0x48, 0x85, 0xC0, 0x74, 0x27, 0x48]
                || buf[i + 13] != 0x8B
                || buf[i + 14] != 0x0D
                || buf[i + 19..i + 24] != [0x31, 0xD2, 0x4C, 0x8B, 0x04]
            {
                continue;
            }
            let site = at + i as u64;
            let count = site + 7 + i32::from_le_bytes(buf[i + 3..i + 7].try_into().ok()?) as u64;
            let threads = site + 19 + i32::from_le_bytes(buf[i + 15..i + 19].try_into().ok()?) as u64;
            let image = base + 0x0B06_D000;
            if count < base || threads < base || count >= image || threads >= image {
                continue;
            }
            let pair = ((count - base) as u32, (threads - base) as u32);
            if found.is_some_and(|prev| prev != pair) {
                return None;
            }
            found = Some(pair);
        }
        if n < 1 << 20 {
            break;
        }
        at += (n - 23) as u64;
    }
    found
}

fn thread_globals() -> Option<(u64, u64)> {
    let base = st::game_base();
    if base == 0 {
        return None;
    }
    let mut cached = THREAD_RVAS.lock().unwrap_or_else(|e| e.into_inner());
    if cached.is_none() {
        *cached = scan_thread_globals(base).or(Some((FALLBACK_COUNT, FALLBACK_THREADS)));
        if let Some((count, threads)) = *cached {
            log!("mission: script threads {threads:#x} count {count:#x}");
        }
    }
    let (count, threads) = (*cached)?;
    Some((base + u64::from(count), base + u64::from(threads)))
}

fn programs() -> Vec<u64> {
    let Some((count_at, table_at)) = thread_globals() else { return Vec::new() };
    let n = read::<u16>(count_at).unwrap_or(0) as usize;
    let Some(table) = read::<u64>(table_at).filter(|&p| ptr_ok(p)) else { return Vec::new() };
    let mut progs = Vec::new();
    for i in 0..n.min(1024) {
        let Some(thread) = read::<u64>(table + 8 * i as u64).filter(|&p| ptr_ok(p)) else { continue };
        let id = read::<u32>(thread + THREAD_ID).unwrap_or(0);
        let state = read::<u8>(thread + THREAD_STATE).unwrap_or(0);
        if id == 0 || !(1..=3).contains(&state) {
            continue;
        }
        if let Some(prog) = read::<u64>(thread + THREAD_PROGRAM).filter(|&p| ptr_ok(p))
            && !progs.contains(&prog)
        {
            progs.push(prog);
        }
    }
    let mut i = 0;
    while i < progs.len() && progs.len() < 400 {
        let p = progs[i];
        i += 1;
        let ni = read::<u32>(p + PROGRAM_IMPORT_COUNT).unwrap_or(0) as usize;
        let Some(it) = read::<u64>(p + PROGRAM_IMPORTS).filter(|&p| ptr_ok(p)) else { continue };
        if ni == 0 || ni > 1000 {
            continue;
        }
        for k in 0..ni {
            if let Some(m) = read::<u64>(it + PROGRAM_IMPORT_STRIDE * k as u64).filter(|&p| ptr_ok(p))
                && !progs.contains(&m)
            {
                progs.push(m);
            }
        }
    }
    progs
}

fn module_code(hash: u32) -> Option<(u64, usize)> {
    for p in programs() {
        if read::<u32>(p + PROGRAM_HASH) != Some(hash) {
            continue;
        }
        let code = read::<u64>(p + PROGRAM_CODE).unwrap_or(0);
        let len = read::<u32>(p + PROGRAM_CODE_LEN).unwrap_or(0) as usize;
        if ptr_ok(code) && len > 0 && len < 32 << 20 {
            return Some((code, len));
        }
    }
    None
}

fn write_code(at: u64, bytes: &[u8]) -> bool {
    if !ptr_ok(at) || bytes.is_empty() {
        return false;
    }
    let Some(end) = at.checked_add(bytes.len() as u64) else { return false };
    let mut page = at & !0xfff;
    let mut saved = Vec::new();
    while page < end {
        let mut old = 0u32;
        if unsafe { VirtualProtect(page as *const _, 0x1000, PAGE_EXECUTE_READWRITE, &mut old) } == 0 {
            for (p, prot) in saved {
                unsafe { VirtualProtect(p as *const _, 0x1000, prot, &mut old) };
            }
            return false;
        }
        saved.push((page, old));
        page += 0x1000;
    }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
    std::sync::atomic::fence(Ordering::SeqCst);
    let mut old = 0u32;
    for (p, prot) in saved {
        unsafe { VirtualProtect(p as *const _, 0x1000, prot, &mut old) };
    }
    true
}

fn clear_arm() {
    ARMED_CODE.store(0, Ordering::Relaxed);
    *DISARM_AT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *RESTORE_AT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    BUSY.store(false, Ordering::Relaxed);
}

fn still_armed(code: u64) -> bool {
    module_code(CONTROLLER).is_some_and(|(c, len)| c == code && len >= JCC_OFF + ORIG_25.len())
}

fn disarm(code: u64) {
    if still_armed(code) {
        let _ = write_code(code + JCC_OFF as u64 + 2, &[ORIG_25[2]]);
    }
}

fn restore_payload(code: u64) {
    if still_armed(code) {
        let _ = write_code(code + PAYLOAD_OFF as u64, &ORIG_25[3..]);
    }
}

fn arm() -> String {
    let Some((code, len)) = module_code(CONTROLLER) else {
        return "no story mission is running".into();
    };
    if len < JCC_OFF + ORIG_25.len() {
        log!("mission: complete refused, controller too short ({len})");
        return "complete mission is not available".into();
    }
    let Some(buf) = read_bytes(code + JCC_OFF as u64, ORIG_25.len()) else {
        return "complete mission failed".into();
    };
    match window_state(&buf) {
        None => {
            log!("mission: complete refused, controller bytes mismatch");
            "complete mission is not available".into()
        }
        Some(true) => "complete mission already running".into(),
        Some(false) => {
            if !write_code(code + PAYLOAD_OFF as u64, &PAYLOAD) {
                return "complete mission failed".into();
            }
            if !write_code(code + JCC_OFF as u64 + 2, &[JCC_ARM]) {
                let _ = write_code(code + PAYLOAD_OFF as u64, &ORIG_25[3..]);
                return "complete mission failed".into();
            }
            ARMED_CODE.store(code, Ordering::Relaxed);
            *DISARM_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + Duration::from_millis(DISARM_MS));
            *RESTORE_AT.lock().unwrap_or_else(|e| e.into_inner()) = None;
            BUSY.store(true, Ordering::Relaxed);
            log!("mission: complete armed");
            "complete mission sent".into()
        }
    }
}

pub fn complete() -> String {
    if completing() {
        return "complete mission already running".into();
    }
    st::call(arm).unwrap_or_else(arm)
}

fn restore_step() {
    let code = ARMED_CODE.load(Ordering::Relaxed);
    if code == 0 {
        return;
    }
    let now = Instant::now();
    let disarm_at = *DISARM_AT.lock().unwrap_or_else(|e| e.into_inner());
    let restore_at = *RESTORE_AT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = disarm_at && now >= at {
        if still_armed(code) {
            disarm(code);
            *DISARM_AT.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *RESTORE_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(now + Duration::from_millis(RESTORE_MS));
        } else {
            clear_arm();
        }
        return;
    }
    if let Some(at) = restore_at && now >= at {
        restore_payload(code);
        clear_arm();
        log!("mission: complete restored");
    }
}

pub fn restore_tick() {
    if !completing() {
        return;
    }
    if st::call(restore_step).is_none() {
        restore_step();
    }
}

pub fn restore_now() {
    let code = ARMED_CODE.load(Ordering::Relaxed);
    if code == 0 {
        BUSY.store(false, Ordering::Relaxed);
        return;
    }
    disarm(code);
    restore_payload(code);
    clear_arm();
    log!("mission: complete restored on unload");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_window_matches_original_and_armed() {
        assert_eq!(window_state(&ORIG_25), Some(false));
        let mut armed = ORIG_25;
        armed[2] = JCC_ARM;
        armed[3..].copy_from_slice(&PAYLOAD);
        assert_eq!(window_state(&armed), Some(true));
        armed[2] = ORIG_25[2];
        assert_eq!(window_state(&armed), Some(true));
        armed[0] ^= 0xFF;
        assert_eq!(window_state(&armed), None);
        assert_eq!(window_state(&ORIG_25[..24]), None);
    }

    #[test]
    fn script_thread_signature_matches_game_exe() {
        use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_AS_IMAGE_RESOURCE, LoadLibraryExW};
        let Some(exe) = std::env::var_os("MK_GAME_EXE") else { return };
        let wide: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(exe.as_os_str()).chain([0]).collect();
        let h = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_AS_IMAGE_RESOURCE) };
        assert!(!h.is_null(), "could not map the exe");
        let base = h as u64 & !3;
        let got = scan_thread_globals(base);
        unsafe { windows_sys::Win32::Foundation::FreeLibrary(h) };
        assert_eq!(got, Some((FALLBACK_COUNT, FALLBACK_THREADS)));
    }
}
