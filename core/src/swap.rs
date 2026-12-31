use crate::locate::Game;
use crate::log;
use crate::lang::tr;
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const GET_PLAYER_INDEX: u64 = 0x26A8_372B_B81C_7A4F;
const CHANGE_PLAYER_TO_PED: u64 = 0x0AB7_68C9_0340_657C;
const GET_PARTNER_CHARACTER_HASH: u64 = 0xD619_914E_19AA_62DD;
const QUERY_PERSCHAR_INDEX_FROM_HASH: u64 = 0xCFF4_391A_EED2_20A9;
const GET_PERSCHAR_PED_INDEX: u64 = 0x9351_E011_CE38_F58E;
const GET_PERSCHAR_INDEX_FROM_PED_INDEX: u64 = 0xC2AF_EF69_CD5E_1C47;
const GET_PERSCHAR_INFO_HASH: u64 = 0xE14D_40F7_F7B2_B95D;
const IS_PLAYER_SWITCH_IN_PROGRESS: u64 = 0xAD68_86E2_12DF_34E0;
const CHARACTER_IS_SWITCHING: u64 = 0xDDDB_538E_4C47_4272;
const IS_CUTSCENE_PLAYING: u64 = 0x5729_0336_25ED_A6F2;
const IS_SCREEN_FADED_OUT: u64 = 0x20D0_07B8_0AB8_D37F;
const HAS_ROUTE_IN_GPS_SLOT: u64 = 0xA622_71C0_366E_CBA9;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const IS_PED_DEAD_OR_DYING: u64 = 0x7736_AFC7_CCE8_2124;
const IS_PED_HUMAN: u64 = 0x566D_8862_467F_F9E2;
const GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS: u64 = 0x4F1E_D7B7_E766_0CD7;
const SET_ENTITY_COORDS: u64 = crate::scriptthread::SET_ENTITY_COORDS;
// Verified read-only savegame status natives (openrage `exe-ghidra-consensus-3`).
// No script native exists to suppress or hold autosaves directly; these let us
// refuse starting a morph while a save is active and immediately revert back to
// the original protagonist if an autosave queues while morphed.
const IS_AUTOSAVE_QUEUED: u64 = 0x0F62_045B_14D3_B3B1;
const IS_SAVE_IN_PROGRESS: u64 = 0xF5B0_5E48_C919_637E;

static ORIGINAL: Mutex<Option<[u64; 2]>> = Mutex::new(None);
static BORROWED: Mutex<Option<[u64; 2]>> = Mutex::new(None);
// Serialize character changes with the loader's final check. Once a request
// is accepted, don't start another borrow while the loader is waking up.
static UNLOADING: Mutex<bool> = Mutex::new(false);
static HOLD_SAVES_WHILE_MORPHED: AtomicBool = AtomicBool::new(true);
static IS_MORPHED: AtomicBool = AtomicBool::new(false);
static SAVE_WARNING_POSTED: AtomicBool = AtomicBool::new(false);
static PENDING_DELETE: Mutex<Vec<[u64; 2]>> = Mutex::new(Vec::new());
static GUARD_NOTICE: Mutex<Option<String>> = Mutex::new(None);

// A script-thread timeout normally leaves the closure queued. For a character
// switch that's not safe: its caller may have already deleted the target or
// authorized unloading. Cancel a late start; if already running, collect the
// actual outcome before releasing the swap gate. Jobs here are single-tick.
fn switch_job<R: Send + 'static>(
    work: impl FnOnce() -> R + Send + 'static,
    dispatch: impl FnOnce(Box<dyn FnOnce() + Send>),
) -> Option<R> {
    let task = Arc::new(Mutex::new((Some(work), None)));
    let queued = Arc::clone(&task);
    dispatch(Box::new(move || {
        let mut state = queued.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(run) = state.0.take() { state.1 = Some(run()); }
    }));
    let mut state = task.lock().unwrap_or_else(|p| p.into_inner());
    state.0.take();
    state.1.take()
}

pub(crate) fn switch_call<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    switch_job(f, |job| { crate::scriptthread::call(job); })
}

fn yes(id: u64, args: &[u64]) -> bool {
    native(id, args).is_some_and(|r| r[0] & 0xff != 0)
}

pub(crate) fn busy(me: [u64; 2]) -> Option<&'static str> {
    if yes(IS_PLAYER_SWITCH_IN_PROGRESS, &[]) || yes(CHARACTER_IS_SWITCHING, &[]) {
        Some("a switch is already going on")
    } else if yes(IS_CUTSCENE_PLAYING, &[]) || yes(IS_SCREEN_FADED_OUT, &[]) {
        Some("not during a cutscene")
    } else if crate::spawn::MISSION_GPS_SLOTS.iter().any(|&s| yes(HAS_ROUTE_IN_GPS_SLOT, &[s])) {
        Some("not during a mission")
    } else if native(GET_VEHICLE_PED_IS_USING, &[me[0], me[1], 0]).is_some_and(|r| r[0] != 0) {
        Some("get out of the car first")
    } else {
        None
    }
}

fn story_character(p: [u64; 2]) -> bool {
    native(GET_PERSCHAR_INDEX_FROM_PED_INDEX, &p).filter(|r| r[0] != 0).and_then(|i| native(GET_PERSCHAR_INFO_HASH, &[i[0], i[1]])).is_some_and(|r| r[0] as u32 != 0)
}

fn check_ped_eligible(is_human: bool, is_story: bool) -> Result<(), &'static str> {
    if !is_human {
        return Err("not a human ped");
    }
    if is_story {
        return Err("not story / mission cast");
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveState {
    Idle,
    Queued,
    Saving,
    Unavailable,
}

const SAVE_UNAVAILABLE: &str = "Save status unavailable";
const SAVE_WRITING: &str = "Save in progress. Wait before switching characters.";

fn save_state(queued: Option<bool>, saving: Option<bool>) -> SaveState {
    match (queued, saving) {
        (_, Some(true)) => SaveState::Saving,
        (Some(true), Some(false)) => SaveState::Queued,
        (Some(false), Some(false)) => SaveState::Idle,
        _ => SaveState::Unavailable,
    }
}

fn save_state_now() -> SaveState {
    // Both flags can be set together. Always check writing last, even if a save is queued.
    let read = |id| native(id, &[]).map(|r| r[0] & 0xff != 0);
    save_state(read(IS_AUTOSAVE_QUEUED), read(IS_SAVE_IN_PROGRESS))
}

fn check_morph_allowed(guard_enabled: bool, state: SaveState) -> Result<(), &'static str> {
    match (guard_enabled, state) {
        (false, _) | (_, SaveState::Idle) => Ok(()),
        (_, SaveState::Unavailable) => Err(SAVE_UNAVAILABLE),
        _ => Err("a save is in progress, try again in a moment"),
    }
}

fn morph_blocked_by_save() -> Option<&'static str> {
    check_morph_allowed(hold_saves_while_morphed(), save_state_now()).err().map(tr)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GuardAction {
    Idle,
    AlreadyOriginal,
    AutoReturned,
    Warn(&'static str),
}

fn guard_step(
    enabled: bool,
    morphed: bool,
    state: SaveState,
    warning_posted: &mut bool,
    attempt_return: impl FnOnce() -> Result<bool, &'static str>,
) -> GuardAction {
    if !enabled || !morphed || state == SaveState::Idle {
        *warning_posted = false;
        return GuardAction::Idle;
    }
    let result = match state {
        SaveState::Queued => attempt_return(),
        SaveState::Saving => Err(SAVE_WRITING),
        SaveState::Unavailable => Err(SAVE_UNAVAILABLE),
        SaveState::Idle => return GuardAction::Idle,
    };
    match result {
        Ok(true) => {
            *warning_posted = false;
            GuardAction::AutoReturned
        }
        Ok(false) => {
            *warning_posted = false;
            GuardAction::AlreadyOriginal
        }
        Err(why) => {
            if *warning_posted {
                GuardAction::Idle
            } else {
                *warning_posted = true;
                GuardAction::Warn(why)
            }
        }
    }
}

pub fn hold_saves_while_morphed() -> bool {
    HOLD_SAVES_WHILE_MORPHED.load(Ordering::Relaxed)
}

pub fn set_hold_saves_while_morphed(on: bool) {
    HOLD_SAVES_WHILE_MORPHED.store(on, Ordering::Relaxed);
    if !on {
        SAVE_WARNING_POSTED.store(false, Ordering::Release);
        *GUARD_NOTICE.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

pub fn toggle_hold_saves_while_morphed() -> String {
    let on = !hold_saves_while_morphed();
    set_hold_saves_while_morphed(on);
    format!(
        "{} {}",
        tr("Save Guard While Morphed"),
        tr(if on { "on" } else { "off" })
    )
}

pub fn save_detection_available() -> bool {
    crate::scriptthread::has_native(IS_AUTOSAVE_QUEUED)
        && crate::scriptthread::has_native(IS_SAVE_IN_PROGRESS)
}

pub fn morph_save_warning() -> Option<&'static str> {
    is_borrowed().then(|| tr("Morphed: return to yourself before saving"))
}

pub fn take_guard_notice() -> Option<String> {
    GUARD_NOTICE.lock().unwrap_or_else(|p| p.into_inner()).take()
}

fn become_ped(me: [u64; 2], p: [u64; 2]) -> bool {
    let side = crate::scriptthread::v3([1.5, 0.0, 0.0]);
    if let Some(w) = native(GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS, &[me[0], me[1], side[0], side[1]]) {
        native(SET_ENTITY_COORDS, &[p[0], p[1], w[0], w[1], 0, 1, 1, 0, u64::from((-1.0f32).to_bits())]);
    }
    let player = native(GET_PLAYER_INDEX, &[]).map_or(0, |r| r[0]);
    native(CHANGE_PLAYER_TO_PED, &[player, p[0], p[1], 0, 0, 0]);
    native(PLAYER_PED_ID, &[]).is_some_and(|r| [r[0], r[1]] == p)
}

pub fn switch_lead() -> String {
    let gate = UNLOADING.lock().unwrap_or_else(|p| p.into_inner());
    if *gate { return tr("unloading").into(); }
    if ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
        return "go back to yourself first".into();
    }
    switch_call(|| {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        if let Some(why) = busy(me) {
            return Some(why.to_string());
        }
        let partner = native(GET_PARTNER_CHARACTER_HASH, &[])?[0] as u32;
        let e = native(QUERY_PERSCHAR_INDEX_FROM_HASH, &[u64::from(partner)]).filter(|r| r[0] != 0)?;
        let p = native(GET_PERSCHAR_PED_INDEX, &[e[0], e[1]]).map(|r| [r[0], r[1]]).filter(|p| p[0] != 0 && yes(DOES_ENTITY_EXIST, p) && !yes(IS_PED_DEAD_OR_DYING, &[p[0], p[1], 1]))?;
        let ok = become_ped(me, p);
        log!("swap: lead switch to {partner:#x}: {ok}");
        Some(if ok { "switched".to_string() } else { "the game did not switch".to_string() })
    })
    .flatten()
    .unwrap_or_else(|| "your partner is not available here".into())
}

pub fn play_nearest(g: &Game) -> String {
    let gate = UNLOADING.lock().unwrap_or_else(|p| p.into_inner());
    if *gate { return tr("unloading").into(); }
    if ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
        return "go back to yourself first".into();
    }
    let Ok(me_e) = crate::game::player_ped(g) else { return "no player".into() };
    let Some(at) = crate::game::world_position(me_e) else { return "no player".into() };
    let mut near: Vec<(f32, u64)> = crate::people::peds_near(g, me_e, at, 10.0).into_iter().filter_map(|e| crate::game::world_position(e).map(|q| ((q[0] - at[0]).hypot(q[1] - at[1]), e))).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let g2 = *g;
    let r = switch_call(move || {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        if let Some(why) = busy(me).or_else(morph_blocked_by_save) {
            return Some(Err(why.to_string()));
        }
        let p = near
            .into_iter()
            .filter(|&(_, e)| crate::spawn::is_live_ped(&g2, e))
            .map(|(_, e)| crate::scriptthread::handle_of(g2.base, e))
            .find(|&p| {
                p[0] != 0
                    && p != me
                    && yes(DOES_ENTITY_EXIST, &p)
                    && !yes(IS_PED_DEAD_OR_DYING, &[p[0], p[1], 1])
                    && check_ped_eligible(yes(IS_PED_HUMAN, &p), story_character(p)).is_ok()
            })?;
        Some(if become_ped(me, p) { Ok(me) } else { Err("the game did not switch".to_string()) })
    })
    .flatten();
    match r {
        Some(Ok(me)) => {
            ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert(me);
            IS_MORPHED.store(true, Ordering::Release);
            SAVE_WARNING_POSTED.store(false, Ordering::Release);
            log!("swap: playing as a nearby person");
            "you are them now (Back to yourself to return)".into()
        }
        Some(Err(e)) => e,
        None => "nobody within 10 m".into(),
    }
}

/// Take over an existing world ped. Refuses mission busy state, story cast, animals.
pub fn play_entity(g: &Game, e: u64) -> String {
    let gate = UNLOADING.lock().unwrap_or_else(|p| p.into_inner());
    if *gate {
        return tr("unloading").into();
    }
    if ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
        return "go back to yourself first".into();
    }
    if !crate::people::valid_ped_ptr(e) {
        return "no ped".into();
    }
    let g2 = *g;
    let r = switch_call(move || {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        if let Some(why) = busy(me).or_else(morph_blocked_by_save) {
            return Some(Err(why.to_string()));
        }
        if !crate::spawn::is_live_ped(&g2, e) || !crate::people::valid_ped_ptr(e) {
            return Some(Err("selected ped is gone".into()));
        }
        let p = crate::scriptthread::handle_of(g2.base, e);
        if p[0] == 0 || p == me || !yes(DOES_ENTITY_EXIST, &p) || yes(IS_PED_DEAD_OR_DYING, &[p[0], p[1], 1]) {
            return Some(Err("selected ped is gone".into()));
        }
        if let Err(why) = check_ped_eligible(yes(IS_PED_HUMAN, &p), story_character(p)) {
            return Some(Err(why.into()));
        }
        Some(if become_ped(me, p) { Ok(me) } else { Err("the game did not switch".into()) })
    })
    .flatten();
    match r {
        Some(Ok(me)) => {
            ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert(me);
            IS_MORPHED.store(true, Ordering::Release);
            SAVE_WARNING_POSTED.store(false, Ordering::Release);
            log!("swap: playing as selected ped {e:#x}");
            "you are them now (Back to yourself to return)".into()
        }
        Some(Err(e)) => e,
        None => "script thread not ready".into(),
    }
}

pub fn play_as(g: &Game, key: u64, name: &str) -> String {
    let gate = UNLOADING.lock().unwrap_or_else(|p| p.into_inner());
    if *gate { return tr("unloading").into(); }
    if ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
        return "go back to yourself first".into();
    }
    let why = crate::scriptthread::call(|| {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        busy(me).or_else(morph_blocked_by_save)
    })
    .flatten();
    if let Some(why) = why {
        return why.into();
    }
    let p = match crate::people::spawn_story(g, key) {
        Ok(p) => p,
        Err(e) => return format!("{name}: {e}"),
    };
    let r = switch_call(move || {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        if let Some(why) = busy(me).or_else(morph_blocked_by_save) {
            return Some(Err(why));
        }
        Some(if become_ped(me, p) { Ok(me) } else { Err("the game did not switch") })
    })
    .flatten();
    match r {
        Some(Ok(me)) => {
            *ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()) = Some(me);
            *BORROWED.lock().unwrap_or_else(|p| p.into_inner()) = Some(p);
            IS_MORPHED.store(true, Ordering::Release);
            SAVE_WARNING_POSTED.store(false, Ordering::Release);
            log!("swap: playing as {name} {p:x?}");
            format!("you are {name} now (Back to yourself to return)")
        }
        other => {
            crate::people::delete(p);
            other.map_or("script thread not ready", |e| e.err().unwrap_or("")).into()
        }
    }
}

pub fn is_borrowed() -> bool {
    ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()).is_some()
}

pub fn is_morphed() -> bool {
    is_borrowed()
}

pub(crate) fn original_ped() -> Option<[u64; 2]> {
    *ORIGINAL.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn back_to_me() -> String {
    let result = {
        let _gate = UNLOADING.lock().unwrap_or_else(|p| p.into_inner());
        match return_original() {
            Ok(false) => "you are yourself".into(),
            Ok(true) => "back to yourself".into(),
            Err(why) => return_reason(why).into(),
        }
    };
    drain_pending_deletes();
    result
}

fn return_original() -> Result<bool, &'static str> {
    let Some(own) = *ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()) else { return Ok(false) };
    let r = switch_call(move || {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        if me == own { return Some(Ok(())); }
        if !yes(DOES_ENTITY_EXIST, &own) {
            return Some(Err("your own ped is gone"));
        }
        if let Some(why) = busy(me) {
            return Some(Err(why));
        }
        if hold_saves_while_morphed() && save_state_now() == SaveState::Saving {
            return Some(Err(SAVE_WRITING));
        }
        Some(if become_ped(me, own) { Ok(()) } else { Err("the game did not switch") })
    })
    .flatten();
    match r {
        Some(Ok(())) => {
            *ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()) = None;
            IS_MORPHED.store(false, Ordering::Release);
            SAVE_WARNING_POSTED.store(false, Ordering::Release);
            *GUARD_NOTICE.lock().unwrap_or_else(|p| p.into_inner()) = None;
            if let Some(b) = BORROWED.lock().unwrap_or_else(|p| p.into_inner()).take()
                && crate::scriptthread::call(move || yes(DOES_ENTITY_EXIST, &b)) == Some(true)
            {
                crate::people::delete(b);
            }
            Ok(true)
        }
        Some(Err(e)) => Err(e),
        None => Err("script thread not ready"),
    }
}

/// Runs on the game script thread (`scriptthread::on_tick`).
/// Non-blocking: when morphed and the save guard is enabled, polls verified
/// save-status natives and immediately restores the original protagonist if
/// an autosave queues. Borrowed ped cleanup is deferred to `swap::tick()`.
pub fn script_tick() {
    if !HOLD_SAVES_WHILE_MORPHED.load(Ordering::Relaxed) || !IS_MORPHED.load(Ordering::Acquire) {
        return;
    }
    let Ok(gate) = UNLOADING.try_lock() else {
        return;
    };
    if *gate {
        return;
    }
    let own = *ORIGINAL.lock().unwrap_or_else(|p| p.into_inner());
    let Some(own) = own else {
        IS_MORPHED.store(false, Ordering::Release);
        SAVE_WARNING_POSTED.store(false, Ordering::Release);
        return;
    };
    let mut warned = SAVE_WARNING_POSTED.load(Ordering::Acquire);
    let action = guard_step(true, true, save_state_now(), &mut warned, || {
        let Some(me) = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]]) else {
            return Err("script thread not ready");
        };
        if me == own {
            return Ok(false);
        }
        if !yes(DOES_ENTITY_EXIST, &own) {
            return Err("your own ped is gone");
        }
        if let Some(why) = busy(me) {
            return Err(why);
        }
        if become_ped(me, own) {
            Ok(true)
        } else {
            Err("the game did not switch")
        }
    });
    SAVE_WARNING_POSTED.store(warned, Ordering::Release);
    match action {
        GuardAction::Idle => {}
        GuardAction::AlreadyOriginal | GuardAction::AutoReturned => {
            *ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()) = None;
            IS_MORPHED.store(false, Ordering::Release);
            if let Some(b) = BORROWED.lock().unwrap_or_else(|p| p.into_inner()).take() {
                PENDING_DELETE.lock().unwrap_or_else(|p| p.into_inner()).push(b);
            }
            if action == GuardAction::AutoReturned {
                log!("swap: save detected while morphed, restored original character");
                *GUARD_NOTICE.lock().unwrap_or_else(|p| p.into_inner()) =
                    Some(tr("Save detected: returned to your original character").into());
            }
        }
        GuardAction::Warn(why) => {
            log!("swap: save detected while morphed, could not auto-return ({why})");
            let notice = match why {
                SAVE_WRITING | SAVE_UNAVAILABLE => tr(why).to_string(),
                _ => format!(
                    "{} ({})",
                    tr("Save detected while morphed: return to yourself before saving"),
                    return_reason(why)
                ),
            };
            *GUARD_NOTICE.lock().unwrap_or_else(|p| p.into_inner()) = Some(notice);
        }
    }
}

fn drain_pending_deletes() {
    let pending = {
        let mut q = PENDING_DELETE.lock().unwrap_or_else(|p| p.into_inner());
        if q.is_empty() {
            return;
        }
        std::mem::take(&mut *q)
    };
    for b in pending {
        if crate::scriptthread::call(move || yes(DOES_ENTITY_EXIST, &b)) == Some(true) {
            crate::people::delete(b);
        }
    }
}

/// Worker-thread maintenance hook: deletes any borrowed ped retired by
/// `script_tick()` and returns any pending one-shot guard notice.
pub fn tick() -> Option<String> {
    drain_pending_deletes();
    take_guard_notice()
}

pub fn shutdown() {
    SAVE_WARNING_POSTED.store(false, Ordering::Release);
    *GUARD_NOTICE.lock().unwrap_or_else(|p| p.into_inner()) = None;
    PENDING_DELETE.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

fn arm_unload(armed: &mut bool, restore: impl FnOnce() -> Result<bool, &'static str>) -> Result<(), &'static str> {
    if !*armed {
        restore()?;
        *armed = true;
    }
    Ok(())
}

pub fn prepare_unload() -> Result<(), &'static str> {
    let mut gate = UNLOADING.lock().unwrap_or_else(|p| p.into_inner());
    if crate::mission::completing() { return Err("complete mission already running"); }
    arm_unload(&mut gate, return_original)?;
    drop(gate);
    drain_pending_deletes();
    SAVE_WARNING_POSTED.store(false, Ordering::Release);
    *GUARD_NOTICE.lock().unwrap_or_else(|p| p.into_inner()) = None;
    Ok(())
}

pub(crate) fn while_loaded<T>(action: impl FnOnce() -> Option<T>) -> Option<T> {
    let gate = UNLOADING.lock().unwrap_or_else(|p| p.into_inner());
    if *gate { return None; }
    action()
}

pub fn cancel_unload() {
    *UNLOADING.lock().unwrap_or_else(|p| p.into_inner()) = false;
}

pub fn return_reason(why: &'static str) -> &'static str {
    match why {
        "complete mission already running" => tr("complete mission already running"),
        "your own ped is gone" => tr("your original character is unavailable"),
        "a switch is already going on" => tr("a character switch is in progress"),
        "not during a cutscene" => tr("wait for the cutscene to end"),
        "not during a mission" => tr("finish the mission first"),
        "get out of the car first" => tr("leave the vehicle first"),
        "a save is in progress, try again in a moment" => tr("a save is in progress, try again in a moment"),
        SAVE_WRITING | SAVE_UNAVAILABLE => tr(why),
        "the game did not switch" => tr("the game did not switch characters"),
        _ => tr("the game is not ready to switch characters"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn timed_out_switch_cannot_change_character_after_caller_returns() {
        let mut late = None;
        assert_eq!(switch_job(|| panic!("timed-out switch executed"), |job| late = Some(job)), None::<()>);
        late.unwrap()();
        assert_eq!(switch_job(|| 7, |job| job()), Some(7));
    }

    #[test]
    fn refused_unload_can_retry_and_success_only_restores_once() {
        let mut armed = false;
        assert_eq!(arm_unload(&mut armed, || Err("busy")), Err("busy"));
        assert!(!armed);
        assert_eq!(arm_unload(&mut armed, || Ok(true)), Ok(()));
        assert!(armed);
        assert_eq!(arm_unload(&mut armed, || panic!("duplicate restore")), Ok(()));
    }

    #[test]
    fn ped_eligibility_refuses_non_human_and_story_cast() {
        assert_eq!(check_ped_eligible(false, false), Err("not a human ped"));
        assert_eq!(check_ped_eligible(false, true), Err("not a human ped"));
        assert_eq!(check_ped_eligible(true, true), Err("not story / mission cast"));
        assert_eq!(check_ped_eligible(true, false), Ok(()));
    }

    #[test]
    fn pre_morph_guard_requires_both_save_checks_to_be_clear() {
        assert_eq!(save_state(Some(false), Some(false)), SaveState::Idle);
        assert_eq!(save_state(Some(true), Some(false)), SaveState::Queued);
        assert!(check_morph_allowed(true, SaveState::Idle).is_ok());
        for state in [SaveState::Queued, SaveState::Saving, SaveState::Unavailable] {
            assert!(check_morph_allowed(false, state).is_ok());
            assert!(check_morph_allowed(true, state).is_err());
        }
    }

    #[test]
    fn auto_return_never_switches_during_a_write_or_with_missing_save_checks() {
        for (queued, saving, expected) in [
            (Some(false), Some(true), SaveState::Saving),
            (Some(true), Some(true), SaveState::Saving),
            (None, Some(true), SaveState::Saving),
            (None, Some(false), SaveState::Unavailable),
            (Some(true), None, SaveState::Unavailable),
            (Some(false), None, SaveState::Unavailable),
            (None, None, SaveState::Unavailable),
        ] {
            let state = save_state(queued, saving);
            assert_eq!(state, expected);
            let mut warned = false;
            let blocked = || -> Result<bool, &'static str> { panic!("character changed without a confirmed queue-only save") };
            assert!(matches!(guard_step(true, true, state, &mut warned, blocked), GuardAction::Warn(_)));
            assert_eq!(guard_step(true, true, state, &mut warned, blocked), GuardAction::Idle);
        }
    }

    #[test]
    fn guard_step_auto_returns_on_queued_save_when_morphed() {
        let mut warned = false;
        assert_eq!(
            guard_step(true, true, SaveState::Idle, &mut warned, || panic!("must not return when idle")),
            GuardAction::Idle
        );
        assert!(!warned);
        assert_eq!(
            guard_step(true, true, SaveState::Queued, &mut warned, || Ok(true)),
            GuardAction::AutoReturned
        );
        assert!(!warned);
    }

    #[test]
    fn guard_step_warns_once_while_blocked_then_retries_and_returns() {
        let mut warned = false;
        assert_eq!(
            guard_step(true, true, SaveState::Queued, &mut warned, || Err("get out of the car first")),
            GuardAction::Warn("get out of the car first")
        );
        assert!(warned);
        // The player can leave the car after the save has already started.
        assert_eq!(
            guard_step(true, true, SaveState::Saving, &mut warned, || panic!("save already writing")),
            GuardAction::Idle
        );
        // Subsequent ticks while still blocked do not spam warnings.
        assert_eq!(
            guard_step(true, true, SaveState::Queued, &mut warned, || Err("get out of the car first")),
            GuardAction::Idle
        );
        assert!(warned);
        // Once the blocker clears while the save is still active, auto-return succeeds.
        assert_eq!(
            guard_step(true, true, SaveState::Queued, &mut warned, || Ok(true)),
            GuardAction::AutoReturned
        );
        assert!(!warned);

        // Save cycle clearing resets the warning latch for future saves.
        assert_eq!(
            guard_step(true, true, SaveState::Queued, &mut warned, || Err("not during a cutscene")),
            GuardAction::Warn("not during a cutscene")
        );
        assert_eq!(
            guard_step(true, true, SaveState::Idle, &mut warned, || panic!("idle")),
            GuardAction::Idle
        );
        assert!(!warned);
        assert_eq!(
            guard_step(true, true, SaveState::Queued, &mut warned, || Err("not during a cutscene")),
            GuardAction::Warn("not during a cutscene")
        );
    }

    #[test]
    fn guard_step_handles_already_original_and_disabled_cleanly() {
        let mut warned = true;
        assert_eq!(
            guard_step(false, true, SaveState::Queued, &mut warned, || panic!("disabled must not run")),
            GuardAction::Idle
        );
        assert!(!warned);
        assert_eq!(
            guard_step(true, false, SaveState::Queued, &mut warned, || panic!("unmorphed must not run")),
            GuardAction::Idle
        );
        assert_eq!(
            guard_step(true, true, SaveState::Queued, &mut warned, || Ok(false)),
            GuardAction::AlreadyOriginal
        );
    }

    #[test]
    fn hold_saves_setting_warning_and_shutdown_cleanup() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        set_hold_saves_while_morphed(true);
        assert!(hold_saves_while_morphed());
        assert!(!is_morphed());
        assert!(morph_save_warning().is_none());

        *ORIGINAL.lock().unwrap() = Some([1, 42]);
        IS_MORPHED.store(true, Ordering::Release);
        SAVE_WARNING_POSTED.store(true, Ordering::Release);
        *GUARD_NOTICE.lock().unwrap() = Some("test notice".into());
        PENDING_DELETE.lock().unwrap().push([2, 99]);

        assert!(is_morphed());
        assert!(morph_save_warning().is_some());

        set_hold_saves_while_morphed(false);
        assert!(!hold_saves_while_morphed());
        assert!(take_guard_notice().is_none());
        assert!(!SAVE_WARNING_POSTED.load(Ordering::Acquire));

        *GUARD_NOTICE.lock().unwrap() = Some("unload notice".into());
        shutdown();
        assert!(take_guard_notice().is_none());
        assert!(PENDING_DELETE.lock().unwrap().is_empty());

        *ORIGINAL.lock().unwrap() = None;
        IS_MORPHED.store(false, Ordering::Release);
        set_hold_saves_while_morphed(true);
    }
}
