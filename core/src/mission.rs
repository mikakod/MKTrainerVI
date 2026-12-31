
use crate::fingerprint::Fingerprint;
use crate::lang::tr;
use crate::log;
use crate::mem::{ptr_ok, read, read_bytes};
use crate::scriptthread::{self as st, native};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};

const EVENT_TYPE: u64 = 0xB73A_81DD_DB2C_9477;
const SKIP_STAGE: u32 = 4;
const SUBMIT_SCRIPT_EVENT: u64 = 0xE220_C232_4E22_7F3C;
const GET_PLAYER_INDEX: u64 = 0x26A8_372B_B81C_7A4F;

const GET_FRAME_COUNT: u64 = 0x030E_FF3E_8820_56A7;
const IS_SCREEN_FADED_IN: u64 = 0x0430_B50D_C806_5BD9;
const IS_CUTSCENE_PLAYING: u64 = 0x5729_0336_25ED_A6F2;
const IS_PLAYER_SWITCH_IN_PROGRESS: u64 = 0xAD68_86E2_12DF_34E0;
const CHARACTER_IS_SWITCHING: u64 = 0xDDDB_538E_4C47_4272;
const SKIP_AGE: Duration = Duration::from_millis(150);
const SETTLE: Duration = Duration::from_millis(250);
const NOT_READY: &str = "Wait for a stable mission objective, then press Skip Checkpoint again.";
const EXPIRED: &str = "Skip cancelled. The objective changed or the input expired.";
const ALREADY_SENT: &str = "Skip already sent for this objective.";

// The event carries no target. Observe the game's cached objective before
// accepting input, then compare again in the script that will send it.
// UILOG_SET_CACHED_OBJECTIVE writes a 512-byte C string at +0x130.
// The optional step list changes even when the displayed text stays the same.
const UI_LOG: u64 = 0x09E2_4DE8;
#[derive(PartialEq)]
struct Objective {
    log: u64,
    text: [u8; 512],
    steps: Vec<(u64, u32)>,
}

fn cached_objective(log: u64) -> Option<Objective> {
    if !ptr_ok(log) { return None; }
    let mut text = read::<[u8; 512]>(log + 0x130)?;
    let end = text.iter().position(|&c| c == 0)?;
    if end == 0 { return None; }
    text[end..].fill(0);
    let count = read::<u32>(log + 0x1c)?;
    if count > 32 { return None; }
    let mut steps = Vec::with_capacity(count as usize);
    if count != 0 {
        let items = read::<u64>(log + 0x20).filter(|&p| ptr_ok(p))?;
        for i in 0..u64::from(count) {
            let step = read::<u64>(items + 8 * i).filter(|&p| ptr_ok(p))?;
            steps.push((step, read::<u32>(step + 0x30)?));
        }
    }
    Some(Objective { log, text, steps })
}

fn current_objective() -> Option<Objective> {
    let yes = |id| native(id, &[]).map(|r| r[0] & 0xff != 0);
    if completing() || FAIL.load(Ordering::Relaxed) != 0
        || !yes(IS_SCREEN_FADED_IN)? || yes(IS_CUTSCENE_PLAYING)?
        || yes(IS_PLAYER_SWITCH_IN_PROGRESS)? || yes(CHARACTER_IS_SWITCHING)?
    {
        return None;
    }
    cached_objective(read(st::game_base() + UI_LOG)?)
}

/// Script-thread only. Objectives can remain active after the GPS route ends.
pub(crate) fn has_current_objective() -> bool {
    current_objective().is_some()
}

struct Stage {
    objective: Objective,
    since: Instant,
    seen: Instant,
    frame: u32,
    sent: bool,
}
static STAGE: Mutex<Option<Stage>> = Mutex::new(None);

fn observe(stage: &mut Option<Stage>, objective: Option<Objective>, frame: u32, now: Instant) {
    let Some(objective) = objective else {
        *stage = None;
        return;
    };
    if let Some(old) = stage && old.objective == objective && now.duration_since(old.seen) < SKIP_AGE {
        old.seen = now;
        old.frame = frame;
    } else {
        *stage = Some(Stage { objective, since: now, seen: now, frame, sent: false });
    }
}

fn eligible(stage: Option<&Stage>, pressed: Instant, now: Instant) -> Result<u32, &'static str> {
    if now.duration_since(pressed) >= SKIP_AGE { return Err(EXPIRED); }
    let s = stage.ok_or(NOT_READY)?;
    if pressed < s.since || now.duration_since(s.seen) >= SKIP_AGE { return Err(EXPIRED); }
    if pressed.duration_since(s.since) < SETTLE { return Err(NOT_READY); }
    if s.sent { return Err(ALREADY_SENT); }
    Ok(s.frame)
}

fn dispatch_skip(
    stage: &mut Option<Stage>, pressed: Instant, frame: u32,
    current: Option<Objective>, now_frame: u32, now: Instant, submit: impl FnOnce() -> bool,
) -> &'static str {
    if now_frame.wrapping_sub(frame) > 1 { return EXPIRED; }
    if current.as_ref() != stage.as_ref().map(|s| &s.objective) {
        *stage = None;
        return EXPIRED;
    }
    if let Err(reason) = eligible(stage.as_ref(), pressed, now) { return reason; }
    if !submit() { return NOT_READY; }
    if let Some(s) = stage { s.sent = true; }
    "Skip sent for the current objective."
}

fn owns_event() -> bool {
    crate::scriptspawn::owns(EVENT_TYPE)
}

pub fn skip(pressed: Instant) -> String {
    let now = Instant::now();
    let frame = match eligible(STAGE.lock().unwrap_or_else(|e| e.into_inner()).as_ref(), pressed, now) {
        Ok(frame) => frame,
        Err(reason) => return tr(reason).into(),
    };
    let wait = SKIP_AGE.saturating_sub(now.duration_since(pressed));
    let result = st::call_in(0, owns_event, wait, move || {
        let rec = crate::scriptspawn::type_record(EVENT_TYPE);
        if !ptr_ok(rec) { return NOT_READY; }
        let Some(size @ 4..=0x2000) = read::<u16>(rec + 0x70) else { return NOT_READY };
        let mut payload = vec![0u64; (usize::from(size).max(0x1b0) + 7) / 8];
        payload[0] = u64::from(SKIP_STAGE);
        let tyo = [0u64, 0, rec];
        let Some([player @ 0..=63, ..]) = native(GET_PLAYER_INDEX, &[]) else { return NOT_READY };
        let mut bits = 1u64 << player;
        let current = current_objective();
        let Some([now_frame, ..]) = native(GET_FRAME_COUNT, &[]) else { return NOT_READY };
        let mut stage = STAGE.lock().unwrap_or_else(|e| e.into_inner());
        dispatch_skip(&mut stage, pressed, frame, current, now_frame as u32, Instant::now(), || {
            native(SUBMIT_SCRIPT_EVENT, &[payload.as_ptr() as u64, tyo.as_ptr() as u64, &mut bits as *mut u64 as u64]).is_some()
        })
    });
    tr(result.map_or(EXPIRED, |(msg, _)| msg)).into()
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

pub fn cancel_fail() {
    FAIL.store(0, Ordering::Relaxed);
}

fn fail_state(f: u64, now: u64, failing: bool, faded: bool) -> u64 {
    if f == 0 { return if failing && !faded { now } else { 0 }; }
    if now.saturating_sub(f & !FADED) >= WINDOW_MS { return 0; }
    if faded { f | FADED } else if f & FADED != 0 || !failing { 0 } else { f }
}

pub fn fail_tick(ped: [u64; 2]) {
    if completing() { return cancel_fail(); }
    let b = |r: Option<[u64; 4]>| r.is_some_and(|r| r[0] & 0xff != 0);
    let failing = b(native(IS_PED_DEAD_OR_DYING, &[ped[0], ped[1], 1])) || b(native(IS_PLAYER_BEING_ARRESTED, &[ped[0], ped[1], 1]));
    let now = now_ms();
    let f = fail_state(FAIL.load(Ordering::Relaxed), now, failing, b(native(IS_SCREEN_FADED_OUT, &[])));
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
const WINDOW_LEN: usize = 25;
const ORIGINAL: Fingerprint<WINDOW_LEN> = Fingerprint::new("a7cae83c8c4ab50f29c3b34766f3e299306050611eb76004cc966937276d54e8");
const PREPARED: Fingerprint<WINDOW_LEN> = Fingerprint::new("86cd7b3300f84dce821c1a387a60f70ce23ab2ac52be54a10e1776b3e08e3ab9");
const ARMED: Fingerprint<WINDOW_LEN> = Fingerprint::new("7a3382c1794576532155b20dd8a421298a0474cf80c12b021f99dda99a96f0c4");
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
#[derive(Copy, Clone, PartialEq)]
struct Controller {
    program: u64,
    code: u64,
    len: usize,
}

struct Completion {
    controller: Controller,
    original: [u8; WINDOW_LEN],
    due: Instant,
}
static COMPLETION: Mutex<Option<Completion>> = Mutex::new(None);

pub fn completing() -> bool {
    COMPLETION.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

fn owned_window(bytes: &[u8; WINDOW_LEN], original: &[u8; WINDOW_LEN]) -> bool {
    bytes[..2] == original[..2] && (bytes[2] == JCC_ARM || bytes[2] == original[2]) && bytes[3..] == PAYLOAD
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
            // Keep the opcode prefilter cheap, then verify every fixed byte
            // together. The two relative displacements vary by build.
            if buf[i] != 0x0f || buf[i + 1] != 0xb7 || buf[i + 19] != 0x31 { continue; }
            const FIELDS: Fingerprint<16> = Fingerprint::new("82792172cc7006023f3807745df856b59e6fa9811d039ef61e75cc9687ad143c");
            let mut fields = [0; 16];
            fields[..3].copy_from_slice(&buf[i..i + 3]);
            fields[3..11].copy_from_slice(&buf[i + 7..i + 15]);
            fields[11..].copy_from_slice(&buf[i + 19..i + 24]);
            if !FIELDS.matches(&fields) { continue; }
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

fn controller_at(program: u64) -> Option<Controller> {
    if !ptr_ok(program) || read::<u32>(program + PROGRAM_HASH)? != CONTROLLER { return None; }
    let code = read::<u64>(program + PROGRAM_CODE)?;
    let len = read::<u32>(program + PROGRAM_CODE_LEN)? as usize;
    (ptr_ok(code) && len > 0 && len < 32 << 20).then_some(Controller { program, code, len })
}

// Only the controller base is a typed pointer. Its two byte fields are
// intentionally unaligned. Never widen the shared ptr_ok check.
fn write_part(code: u64, offset: usize, bytes: &[u8]) -> bool {
    if !ptr_ok(code) || !((offset == PAYLOAD_OFF && bytes.len() == PAYLOAD.len())
        || (offset == JCC_OFF + 2 && bytes.len() == 1))
    {
        return false;
    }
    let at = code + offset as u64;
    let end = at + bytes.len() as u64;
    if end > 1 << 47 { return false; }
    let mut saved = Vec::new();
    if !crate::mem::is_writable(at, bytes.len()) {
        // Script bytecode is data. Preserve per-page protections even if the
        // second page is unavailable.
        let mut page = at & !0xfff;
        while page < end {
            let mut old = 0u32;
            if unsafe { VirtualProtect(page as *const _, 0x1000, PAGE_READWRITE, &mut old) } == 0 {
                for (p, prot) in saved {
                    unsafe { VirtualProtect(p as *const _, 0x1000, prot, &mut old) };
                }
                return false;
            }
            saved.push((page, old));
            page += 0x1000;
        }
    }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
    std::sync::atomic::fence(Ordering::SeqCst);
    for (p, prot) in saved {
        let mut old = 0;
        unsafe { VirtualProtect(p as *const _, 0x1000, prot, &mut old) };
    }
    read_bytes(at, bytes.len()).as_deref() == Some(bytes)
}

fn window(code: u64) -> Option<[u8; WINDOW_LEN]> {
    if !ptr_ok(code) { return None; }
    read(code + JCC_OFF as u64)
}

// Restore only a window we own. The actual bytes determine the phase, so
// failed writes retry that same phase and never expose a half-restored call.
fn restore_step(pending: &mut Option<Completion>, now: Instant, force: bool) {
    let Some(job) = pending.as_mut() else { return };
    if !force && now < job.due { return; }
    // The last importing script can exit as the mission passes. Validate
    // the original program directly instead of looking up its successor.
    if controller_at(job.controller.program) != Some(job.controller) {
        log!("mission: original controller no longer present");
        *pending = None;
        return;
    }
    let code = job.controller.code;
    job.due = now + Duration::from_millis(RESTORE_MS);
    let Some(bytes) = window(code) else { return };
    if bytes == job.original {
        *pending = None;
        return;
    }
    if !owned_window(&bytes, &job.original) {
        log!("mission: controller changed externally, leaving it intact");
        *pending = None;
        return;
    }
    if bytes[2] == JCC_ARM {
        if !write_part(code, JCC_OFF + 2, &[job.original[2]]) || !force { return; }
    }
    if write_part(code, PAYLOAD_OFF, &job.original[3..]) && window(code) == Some(job.original) {
        *pending = None;
        log!("mission: complete restored");
    }
}

fn arm(pending: &mut Option<Completion>, controller: Option<Controller>) -> &'static str {
    arm_checked(pending, controller, ORIGINAL)
}

fn arm_checked(pending: &mut Option<Completion>, controller: Option<Controller>, expected: Fingerprint<WINDOW_LEN>) -> &'static str {
    if pending.is_some() { return "complete mission already running"; }
    let Some(controller) = controller else { return "no story mission is running" };
    let code = controller.code;
    if controller.len < JCC_OFF + WINDOW_LEN { return "complete mission is not available"; }
    let Some(buf) = window(code) else { return "complete mission failed" };
    if !expected.matches(&buf) {
        if ARMED.matches(&buf) || PREPARED.matches(&buf) { return "complete mission already running"; }
        return "complete mission is not available";
    }
    let now = Instant::now();
    *pending = Some(Completion { controller, original: buf, due: now + Duration::from_millis(DISARM_MS) });
    if !write_part(code, PAYLOAD_OFF, &PAYLOAD) || !write_part(code, JCC_OFF + 2, &[JCC_ARM]) {
        restore_step(pending, now, true);
        return "complete mission failed";
    }
    log!("mission: complete armed");
    "complete mission sent"
}

fn arm_current() -> &'static str {
    let controller = programs().into_iter().find_map(controller_at);
    let mut pending = COMPLETION.lock().unwrap_or_else(|e| e.into_inner());
    let result = arm(&mut pending, controller);
    if pending.is_some() {
        drop(pending);
        cancel_fail();
        *STAGE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    result
}

pub fn complete() -> String {
    // Cancel late starts and collect any work already in progress. Never
    // run a second copy on the worker while the first is still scheduled.
    let result = crate::swap::while_loaded(|| crate::swap::switch_call(arm_current));
    tr(result.unwrap_or("Complete Mission could not run. Please try again.")).into()
}

pub fn script_tick() {
    // Independent of the menu worker, which can be blocked by another job.
    restore_step(&mut COMPLETION.lock().unwrap_or_else(|e| e.into_inner()), Instant::now(), false);
    if !crate::menu::is_open() && crate::hotkey::KEY_SKIP_CP.load(Ordering::Relaxed) == 0 {
        *STAGE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    let frame = native(GET_FRAME_COUNT, &[]).map(|r| r[0] as u32);
    let mut stage = STAGE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(frame) = frame else { *stage = None; return };
    if stage.as_ref().is_some_and(|s| s.frame == frame) { return; }
    observe(&mut stage, current_objective(), frame, Instant::now());
}

pub fn restore_now() {
    restore_step(&mut COMPLETION.lock().unwrap_or_else(|e| e.into_inner()), Instant::now(), true);
    cancel_fail();
    *STAGE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_arms_unaligned_fields_then_restores_only_its_own_window() {
        // An aligned allocation with the same byte offsets as a live controller.
        // Exercise the production write path, including its address checks.
        let mut storage = vec![0xA5A5_A5A5u32; (JCC_OFF + WINDOW_LEN + 8) / 4];
        let code = storage.as_mut_ptr() as u64;
        let len = storage.len() * 4;
        let buf = unsafe { std::slice::from_raw_parts_mut(storage.as_mut_ptr().cast::<u8>(), len) };
        let fixture = [0x55; WINDOW_LEN];
        let check = Fingerprint::fixture(&fixture);
        buf[JCC_OFF..JCC_OFF + WINDOW_LEN].copy_from_slice(&fixture);
        let original = buf.to_vec();
        let mut program = [0u64; 32];
        program[PROGRAM_HASH as usize / 8] = u64::from(CONTROLLER);
        program[PROGRAM_CODE as usize / 8] = code;
        program[PROGRAM_CODE_LEN as usize / 8] = len as u64;
        let controller = controller_at(program.as_ptr() as u64);
        let mut pending = None;
        assert!(ptr_ok(code));
        assert!(!ptr_ok(code + PAYLOAD_OFF as u64));
        assert!(!ptr_ok(code + JCC_OFF as u64 + 2));
        assert_eq!(arm(&mut pending, controller), "complete mission is not available");
        assert!(pending.is_none());
        assert_eq!(read_bytes(code, len).unwrap(), original);
        assert_eq!(arm_checked(&mut pending, controller, check), "complete mission sent");
        let mut expected = original.clone();
        expected[PAYLOAD_OFF..PAYLOAD_OFF + PAYLOAD.len()].copy_from_slice(&PAYLOAD);
        expected[JCC_OFF + 2] = JCC_ARM;
        assert_eq!(read_bytes(code, len).unwrap(), expected);
        assert_eq!(arm_checked(&mut pending, controller, check), "complete mission already running");
        let due = pending.as_ref().unwrap().due;
        restore_step(&mut pending, due - Duration::from_millis(1), false);
        assert_eq!(window(code).unwrap()[2], JCC_ARM);
        restore_step(&mut pending, due, false);
        expected[JCC_OFF + 2] = fixture[2];
        assert_eq!(read_bytes(code, len).unwrap(), expected);
        let second = due + Duration::from_millis(RESTORE_MS);
        restore_step(&mut pending, second, false);
        assert!(pending.is_none());
        assert_eq!(read_bytes(code, len).unwrap(), original);
        assert_eq!(arm_checked(&mut pending, controller, check), "complete mission sent");
        restore_step(&mut pending, Instant::now(), true);
        assert!(pending.is_none());
        assert_eq!(read_bytes(code, len).unwrap(), original);
        // Never restore over somebody else's edits, even in a known controller.
        assert_eq!(arm_checked(&mut pending, controller, check), "complete mission sent");
        let mut external = PAYLOAD;
        external[0] ^= 0x55;
        assert!(write_part(code, PAYLOAD_OFF, &external));
        restore_step(&mut pending, Instant::now(), true);
        assert!(pending.is_none());
        assert_eq!(window(code).unwrap()[3..], external);
        buf.copy_from_slice(&original);
        // A successor program must never inherit the old cleanup job.
        assert_eq!(arm_checked(&mut pending, controller, check), "complete mission sent");
        program[PROGRAM_CODE as usize / 8] = code + 4;
        restore_step(&mut pending, Instant::now(), true);
        assert!(pending.is_none());
        assert_eq!(window(code).unwrap()[2], JCC_ARM);
        std::hint::black_box(&program);
        drop(storage);
    }

    #[test]
    fn complete_refuses_short_unknown_or_misaligned_controllers() {
        let mut bytes = vec![0u32; JCC_OFF / 4 + 16];
        let code = bytes.as_mut_ptr() as u64;
        let mut pending = None;
        let invalid = |code, len| Some(Controller { program: 0, code, len });
        for controller in [None, invalid(code, JCC_OFF + 24), invalid(code, bytes.len() * 4), invalid(code + 1, bytes.len() * 4)] {
            assert_ne!(arm(&mut pending, controller), "complete mission sent");
            assert!(pending.is_none());
        }
        assert!(!write_part(code, JCC_OFF, &[0xFF]));
        assert!(!write_part(code + 1, PAYLOAD_OFF, &PAYLOAD));
        assert!(bytes.iter().all(|&v| v == 0));
    }

    fn objective(label: u8, step: u32) -> Objective {
        let mut text = [0; 512];
        text[0] = label;
        Objective { log: 1, text, steps: vec![(10, step)] }
    }

    #[test]
    fn objective_cache_checks_the_text_and_active_steps_only() {
        let mut log = [0u64; 112];
        let addr = log.as_mut_ptr() as u64;
        assert!(cached_objective(addr).is_none());
        let mut item = [0u32; 14];
        let items = [item.as_mut_ptr() as u64];
        // Capacity two, one live entry. The second pointer must not be read.
        log[0x18 / 8] = (1 << 32) | 2;
        log[0x20 / 8] = items.as_ptr() as u64;
        log[0x130 / 8] = u64::from_le_bytes(*b"Drive\0AB");
        let a = cached_objective(addr).unwrap();
        assert_eq!(&a.text[..8], b"Drive\0\0\0");
        assert_eq!(a.steps, [(items[0], 0)]);
        log[0x130 / 8] = u64::from_le_bytes(*b"Drive\0CD");
        assert!(cached_objective(addr).unwrap() == a);
        item[0x30 / 4] = 2;
        assert!(cached_objective(addr).unwrap() != a);
        log[0x18 / 8] = u64::MAX;
        assert!(cached_objective(addr).is_none());
        std::hint::black_box((&log, &items, &item));
    }

    fn ready_stage(at: Instant) -> Option<Stage> {
        Some(Stage { objective: objective(b'A', 1), since: at - SETTLE, seen: at, frame: 50, sent: false })
    }

    #[test]
    fn skip_cannot_follow_a_changed_or_cleared_objective_into_dispatch() {
        let pressed = Instant::now();
        let later = pressed + Duration::from_millis(20);
        for next in [Some(objective(b'B', 1)), Some(objective(b'A', 2)), None] {
            let mut stage = ready_stage(pressed);
            let frame = eligible(stage.as_ref(), pressed, pressed).unwrap();
            assert_eq!(dispatch_skip(&mut stage, pressed, frame, next, 51, later, || panic!("stale skip")), EXPIRED);
        }
        // A queued tap still belongs to A even if B was sampled before the worker woke.
        let mut stage = ready_stage(pressed);
        observe(&mut stage, Some(objective(b'B', 1)), 51, later);
        assert_eq!(eligible(stage.as_ref(), pressed, later), Err(EXPIRED));
        // Clearing and reusing the same caption also starts a new observation.
        observe(&mut stage, None, 52, later);
        observe(&mut stage, Some(objective(b'A', 1)), 53, later);
        assert_eq!(dispatch_skip(&mut stage, pressed, 53, Some(objective(b'A', 1)), 53, later, || panic!("reused caption")), EXPIRED);
    }

    #[test]
    fn skip_expires_even_when_no_compatible_script_ran_or_the_frame_stalled() {
        let pressed = Instant::now();
        for (frame, delay) in [(52, Duration::from_millis(20)), (50, SKIP_AGE), (51, Duration::from_secs(5))] {
            let mut stage = ready_stage(pressed);
            assert_eq!(dispatch_skip(&mut stage, pressed, 50, Some(objective(b'A', 1)), frame, pressed + delay, || panic!("late skip")), EXPIRED);
        }
    }

    #[test]
    fn skip_is_one_shot_and_the_next_objective_needs_a_fresh_press() {
        let at = Instant::now();
        let mut stage = ready_stage(at);
        let mut count = 0;
        let mut submit = || { count += 1; true };
        assert_eq!(dispatch_skip(&mut stage, at, 50, Some(objective(b'A', 1)), 51, at, &mut submit), "Skip sent for the current objective.");
        observe(&mut stage, Some(objective(b'A', 1)), 51, at);
        assert_eq!(dispatch_skip(&mut stage, at, 51, Some(objective(b'A', 1)), 51, at, &mut submit), ALREADY_SENT);
        for tick in 1..=7 {
            let t = at + Duration::from_millis(tick * 50);
            observe(&mut stage, Some(objective(b'B', 1)), 51 + tick as u32, t);
            if tick == 2 { assert_eq!(eligible(stage.as_ref(), t, t), Err(NOT_READY)); }
        }
        let fresh = at + Duration::from_millis(350);
        assert_eq!(dispatch_skip(&mut stage, fresh, 58, Some(objective(b'B', 1)), 59, fresh, &mut submit), "Skip sent for the current objective.");
        assert_eq!(count, 2);
    }

    #[test]
    fn automatic_fail_input_ends_at_the_first_return_to_gameplay() {
        let armed = fail_state(0, 100, true, false);
        let faded = fail_state(armed, 150, false, true);
        assert_ne!(faded & FADED, 0);
        assert_eq!(fail_state(faded, 160, false, false), 0);
        assert_eq!(fail_state(armed, 160, false, false), 0);
        assert_eq!(fail_state(faded, 100 + WINDOW_MS, true, true), 0);
        assert_eq!(fail_state(0, 1000, false, true), 0);
    }

    #[test]
    fn ownership_requires_our_exact_payload_and_original_prefix() {
        let original = [0x55; WINDOW_LEN];
        assert!(!ORIGINAL.matches(&original));
        assert!(!owned_window(&original, &original));
        let mut armed = original;
        armed[2] = JCC_ARM;
        armed[3..].copy_from_slice(&PAYLOAD);
        assert!(owned_window(&armed, &original));
        armed[2] = original[2];
        assert!(owned_window(&armed, &original));
        armed[0] ^= 0xFF;
        assert!(!owned_window(&armed, &original));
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
        // Verify the cached objective owner against the game's UILOG accessor.
        let getter = read::<[u8; 8]>(base + 0x5809fc0);
        unsafe { windows_sys::Win32::Foundation::FreeLibrary(h) };
        assert_eq!(got, Some((FALLBACK_COUNT, FALLBACK_THREADS)));
        let getter = getter.unwrap();
        assert_eq!(&getter[..3], &[0x48, 0x8b, 0x05]);
        assert_eq!(getter[7], 0xc3);
        assert_eq!(0x5809fc7 + u64::from(u32::from_le_bytes(getter[3..7].try_into().unwrap())), UI_LOG);
    }
}
