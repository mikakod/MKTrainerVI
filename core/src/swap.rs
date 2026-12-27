use crate::locate::Game;
use crate::log;
use crate::lang::tr;
use crate::scriptthread::{PLAYER_PED_ID, native};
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

static ORIGINAL: Mutex<Option<[u64; 2]>> = Mutex::new(None);
static BORROWED: Mutex<Option<[u64; 2]>> = Mutex::new(None);
// Serialize character changes with the loader's final check. Once a request
// is accepted, don't start another borrow while the loader is waking up.
static UNLOADING: Mutex<bool> = Mutex::new(false);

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
        if let Some(why) = busy(me) {
            return Some(Err(why.to_string()));
        }
        let p = near
            .into_iter()
            .filter(|&(_, e)| crate::spawn::is_live_ped(&g2, e))
            .map(|(_, e)| crate::scriptthread::handle_of(g2.base, e))
            .find(|&p| {
                p[0] != 0 && p != me && yes(DOES_ENTITY_EXIST, &p) && !yes(IS_PED_DEAD_OR_DYING, &[p[0], p[1], 1]) && yes(IS_PED_HUMAN, &p) && !story_character(p)
            })?;
        Some(if become_ped(me, p) { Ok(me) } else { Err("the game did not switch".to_string()) })
    })
    .flatten();
    match r {
        Some(Ok(me)) => {
            ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert(me);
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
        if let Some(why) = busy(me) {
            return Some(Err(why.to_string()));
        }
        if !crate::spawn::is_live_ped(&g2, e) || !crate::people::valid_ped_ptr(e) {
            return Some(Err("selected ped is gone".into()));
        }
        let p = crate::scriptthread::handle_of(g2.base, e);
        if p[0] == 0 || p == me || !yes(DOES_ENTITY_EXIST, &p) || yes(IS_PED_DEAD_OR_DYING, &[p[0], p[1], 1]) {
            return Some(Err("selected ped is gone".into()));
        }
        if !yes(IS_PED_HUMAN, &p) {
            return Some(Err("not a human ped".into()));
        }
        if story_character(p) {
            return Some(Err("not story / mission cast".into()));
        }
        Some(if become_ped(me, p) { Ok(me) } else { Err("the game did not switch".into()) })
    })
    .flatten();
    match r {
        Some(Ok(me)) => {
            ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert(me);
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
    let why = crate::scriptthread::call(|| native(PLAYER_PED_ID, &[]).and_then(|r| busy([r[0], r[1]]))).flatten();
    if let Some(why) = why {
        return why.into();
    }
    let p = match crate::people::spawn_story(g, key) {
        Ok(p) => p,
        Err(e) => return format!("{name}: {e}"),
    };
    let r = switch_call(move || {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        if let Some(why) = busy(me) {
            return Some(Err(why));
        }
        Some(if become_ped(me, p) { Ok(me) } else { Err("the game did not switch") })
    })
    .flatten();
    match r {
        Some(Ok(me)) => {
            *ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()) = Some(me);
            *BORROWED.lock().unwrap_or_else(|p| p.into_inner()) = Some(p);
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

pub(crate) fn original_ped() -> Option<[u64; 2]> {
    *ORIGINAL.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn back_to_me() -> String {
    let _gate = UNLOADING.lock().unwrap_or_else(|p| p.into_inner());
    match return_original() {
        Ok(false) => "you are yourself".into(),
        Ok(true) => "back to yourself".into(),
        Err(why) => return_reason(why).into(),
    }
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
        Some(if become_ped(me, own) { Ok(()) } else { Err("the game did not switch") })
    })
    .flatten();
    match r {
        Some(Ok(())) => {
            *ORIGINAL.lock().unwrap_or_else(|p| p.into_inner()) = None;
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
    arm_unload(&mut gate, return_original)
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
        "the game did not switch" => tr("the game did not switch characters"),
        _ => tr("the game is not ready to switch characters"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
