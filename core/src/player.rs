
use crate::locate::Game;
use crate::mem::{ptr_ok, read};
use crate::scriptthread::{PLAYER_PED_ID, cmd, native};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

const GET_SECONDARY_PLAYER_PED: u64 = 0xDA47_D31E_9BE2_9968;
const GET_PARTNER_CHARACTER_HASH: u64 = 0xD619_914E_19AA_62DD;
const QUERY_PERSCHAR_INDEX_FROM_HASH: u64 = 0xCFF4_391A_EED2_20A9;
const GET_PERSCHAR_PED_INDEX: u64 = 0x9351_E011_CE38_F58E;
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const IS_PED_DEAD_OR_DYING: u64 = 0x7736_AFC7_CCE8_2124;
const IS_PLAYER_SWITCH_IN_PROGRESS: u64 = 0xAD68_86E2_12DF_34E0;
const CHARACTER_IS_SWITCHING: u64 = 0xDDDB_538E_4C47_4272;
static PARTNER_GOD: AtomicU64 = AtomicU64::new(0);

const DAMAGE_TYPES: i32 = 19;
const INFINITE_STAMINA_FLAG: u32 = 540;
const SET_ENTITY_INVINCIBLE: u64 = 0x3BD9_0347_5A3C_78C9;
const SET_PED_INFINITE_AMMO_CLIP: u64 = 0x4943_58BE_0455_E1F9;
const SET_PED_INFINITE_AMMO_ALL_WEAPONS: u64 = 0xB974_9640_0434_A90C;
const SET_PED_CONFIG_FLAG: u64 = 0x40BE_3B9C_E6EC_01B3;
const SET_ENTITY_HEALTH: u64 = 0x7420_54EA_53D8_9812;
const GET_PED_MAX_HEALTH: u64 = 0x17CD_B10C_B8FF_5BE9;
const SET_VEHICLE_FIXED: u64 = 0x562E_51A9_867E_ED7D;
const SET_VEHICLE_DIRT_LEVEL: u64 = 0x116E_A2F5_8A73_CB9F;
const SET_CLOCK_TIME: u64 = 0x04D2_1127_C5AD_3A60;
const GET_CLOCK_HOURS: u64 = 0x3D4E_6E66_37D3_0DF7;
const GET_CLOCK_MINUTES: u64 = 0x47DC_2440_B1E9_DDCE;
const GET_CLOCK_SECONDS: u64 = 0x9D4A_0F7F_49EF_E541;

pub static GOD: AtomicBool = AtomicBool::new(false);
pub static AMMO: AtomicBool = AtomicBool::new(false);
pub static STAMINA: AtomicBool = AtomicBool::new(false);

fn on_game<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    crate::gamethread::call(f)
}

pub fn set_god(g: &Game, ped: u64, on: bool) {
    if !crate::spawn::is_live_ped(g, ped) {
        return;
    }
    let g2 = *g;
    if crate::scriptthread::call(move || {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, ped);
        if h[0] == 0 {
            return None;
        }
        crate::scriptthread::native(SET_ENTITY_INVINCIBLE, &[h[0], h[1], u64::from(on)])
    })
    .flatten()
    .is_some()
    {
        return;
    }
    let g2 = *g;
    on_game(move || unsafe {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return;
        }
        let f: unsafe extern "system" fn(u64, i32, f32) = std::mem::transmute(g2.base + 0x04be_3640);
        for t in 0..DAMAGE_TYPES {
            f(ped, t, if on { 0.0 } else { 1.0 });
        }
    });
}

pub fn set_ammo(g: &Game, ped: u64, on: bool) {
    if !crate::spawn::is_live_ped(g, ped) {
        return;
    }
    let g2 = *g;
    if crate::scriptthread::call(move || {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return false;
        }
        let h = crate::scriptthread::handle_of(g2.base, ped);
        if h[0] == 0 {
            return false;
        }
        crate::scriptthread::native(SET_PED_INFINITE_AMMO_CLIP, &[h[0], h[1], u64::from(on)]).is_some()
            && crate::scriptthread::native(SET_PED_INFINITE_AMMO_ALL_WEAPONS, &[h[0], h[1], u64::from(on)]).is_some()
    })
    .unwrap_or(false)
    {
        return;
    }
    let Some(id) = read::<u32>(ped + 0x9c) else { return };
    let base = g.base;
    on_game(move || unsafe {
        let inv_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(base + 0x050a_b0d0);
        let inv = inv_of(id);
        if !ptr_ok(inv) {
            return;
        }
        let clip: unsafe extern "system" fn(u64, u8) = std::mem::transmute(base + 0x02ee_5150);
        let ammo: unsafe extern "system" fn(u64, u8) = std::mem::transmute(base + 0x01db_4130);
        clip(inv + 0x190, u8::from(on));
        ammo(inv + 0x190, u8::from(on));
    });
}

pub fn set_stamina(g: &Game, ped: u64, on: bool) {
    if !crate::spawn::is_live_ped(g, ped) {
        return;
    }
    let g2 = *g;
    if crate::scriptthread::call(move || {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, ped);
        if h[0] == 0 {
            return None;
        }
        crate::scriptthread::native(SET_PED_CONFIG_FLAG, &[h[0], h[1], u64::from(INFINITE_STAMINA_FLAG), u64::from(on)])
    })
    .flatten()
    .is_some()
    {
        return;
    }
    let g2 = *g;
    on_game(move || unsafe {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return;
        }
        let f: unsafe extern "system" fn(u64, u32, u8) = std::mem::transmute(g2.base + 0x0126_7370);
        f(ped, INFINITE_STAMINA_FLAG, u8::from(on));
    });
}

fn yes(id: u64, args: &[u64]) -> bool {
    native(id, args).is_some_and(|r| r[0] & 0xff != 0)
}

fn handle_pair(r: Option<[u64; 4]>) -> Option<[u64; 2]> {
    r.map(|v| [v[0], v[1]]).filter(|h| h[0] != 0)
}

pub(crate) fn partner_z_ok(z: f32) -> bool {
    z.is_finite() && (-100.0..=2000.0).contains(&z)
}

// Script thread only. Reject the active lead and unstable handles during a switch.
pub(crate) fn partner_handle() -> Option<[u64; 2]> {
    if yes(IS_PLAYER_SWITCH_IN_PROGRESS, &[]) || yes(CHARACTER_IS_SWITCHING, &[]) {
        return None;
    }
    let me = handle_pair(native(PLAYER_PED_ID, &[]))?;
    let mut partner = handle_pair(native(GET_SECONDARY_PLAYER_PED, &[]));
    if partner.is_none() {
        partner = native(GET_PARTNER_CHARACTER_HASH, &[])
            .map(|r| r[0] as u32)
            .filter(|&h| h != 0)
            .and_then(|hash| handle_pair(native(QUERY_PERSCHAR_INDEX_FROM_HASH, &[u64::from(hash)])))
            .and_then(|idx| handle_pair(native(GET_PERSCHAR_PED_INDEX, &idx)));
    }
    let partner = partner.filter(|&h| h != me)?;
    (yes(DOES_ENTITY_EXIST, &partner) && !yes(IS_PED_DEAD_OR_DYING, &[partner[0], partner[1], 1])).then_some(partner)
}

fn partner_entity(g: &Game, me: u64) -> Option<u64> {
    let g2 = *g;
    let ped = crate::scriptthread::call(move || {
        let handle = partner_handle()?;
        let ped = crate::game::ped_from_handle(&g2, handle[0] as u32)?;
        let got = crate::scriptthread::handle_of(g2.base, ped);
        (got[0] != 0 && (got == handle || got[0] == handle[0])).then_some(ped)
    })
    .flatten()?;
    if ped == me || !crate::spawn::is_live_ped(g, ped) {
        return None;
    }
    crate::game::world_position(ped).filter(|p| partner_z_ok(p[2])).map(|_| ped)
}

fn switching() -> bool {
    crate::scriptthread::call(|| yes(IS_PLAYER_SWITCH_IN_PROGRESS, &[]) || yes(CHARACTER_IS_SWITCHING, &[])).unwrap_or(false)
}

fn sync_partner_god(g: &Game, me: u64) {
    if switching() {
        return;
    }
    let now = partner_entity(g, me);
    let last = PARTNER_GOD.load(Ordering::Relaxed);
    if last != 0 && Some(last) != now && last != me && crate::spawn::is_live_ped(g, last) {
        set_god(g, last, false);
    }
    if let Some(ped) = now {
        set_god(g, ped, true);
        PARTNER_GOD.store(ped, Ordering::Relaxed);
    } else if last != 0 && (last == me || !crate::spawn::is_live_ped(g, last)) {
        PARTNER_GOD.store(0, Ordering::Relaxed);
    }
}

pub fn set_player_god(g: &Game, on: bool) {
    if on {
        if let Ok(ped) = crate::game::player_ped(g) {
            set_god(g, ped, true);
            sync_partner_god(g, ped);
        }
        return;
    }
    release_player_god(g);
}

pub fn release_player_god(g: &Game) {
    let me = crate::game::player_ped(g).ok();
    if let Some(ped) = me {
        set_god(g, ped, false);
    }
    let last = PARTNER_GOD.swap(0, Ordering::Relaxed);
    if last != 0 && Some(last) != me && crate::spawn::is_live_ped(g, last) {
        set_god(g, last, false);
    }
    if let Some(ped) = me.and_then(|me| partner_entity(g, me))
        && Some(ped) != me
    {
        set_god(g, ped, false);
    }
}

pub fn heal(g: &Game, ped: u64) -> bool {
    if !crate::spawn::is_live_ped(g, ped) {
        return false;
    }
    let g2 = *g;
    let by_cmd = crate::scriptthread::call(move || {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, ped);
        if h[0] == 0 {
            return None;
        }
        let max = crate::scriptthread::native(GET_PED_MAX_HEALTH, &h)?[0] as u32;
        if max == 0 {
            return None;
        }
        crate::scriptthread::native(SET_ENTITY_HEALTH, &[h[0], h[1], u64::from(max), 0, 0, 1, 1])
    })
    .flatten();
    if by_cmd.is_some() {
        return true;
    }
    let g2 = *g;
    on_game(move || unsafe {
        if !crate::spawn::is_live_ped(&g2, ped) {
            return false;
        }
        let max: unsafe extern "system" fn(u64) -> f32 = std::mem::transmute(g2.base + 0x0088_b860);
        let set: unsafe extern "system" fn(u64, f32, u8) = std::mem::transmute(g2.base + 0x0191_d9b0);
        let m = max(ped);
        if m.is_finite() && m > 0.0 {
            set(ped, m, 0);
            true
        } else {
            false
        }
    })
    .unwrap_or(false)
}

pub fn heal_player(g: &Game) -> bool {
    let Ok(me) = crate::game::player_ped(g) else { return false };
    let healed = heal(g, me);
    if let Some(partner) = partner_entity(g, me) {
        let g2 = *g;
        let ready = crate::scriptthread::call(move || crate::world::ensure_ped_health(g2.base, partner)).unwrap_or(false);
        if ready {
            let _ = heal(g, partner);
        }
    }
    healed
}

pub fn fix_car(g: &Game, veh: u64) -> bool {
    if !crate::spawn::is_live_vehicle(g, veh) {
        return false;
    }
    let g2 = *g;
    if crate::scriptthread::call(move || {
        if !crate::spawn::is_live_vehicle(&g2, veh) {
            return None;
        }
        let h = crate::scriptthread::handle_of(g2.base, veh);
        if h[0] == 0 {
            return None;
        }
        let r = crate::scriptthread::native(SET_VEHICLE_FIXED, &h)?;
        crate::scriptthread::native(SET_VEHICLE_DIRT_LEVEL, &[h[0], h[1], u64::from(0.0f32.to_bits())]);
        Some(r)
    })
    .flatten()
    .is_some()
    {
        return true;
    }
    let g2 = *g;
    on_game(move || unsafe {
        if !crate::spawn::is_live_vehicle(&g2, veh) {
            return false;
        }
        let f: unsafe extern "system" fn(u64) = std::mem::transmute(g2.base + 0x01d1_b1c0);
        f(veh);
        true
    })
    .unwrap_or(false)
}

pub(crate) fn read_time_on_script_thread() -> Option<(i32, i32, i32)> {
    let h = native(GET_CLOCK_HOURS, &[])?[0] as i32;
    let m = native(GET_CLOCK_MINUTES, &[])?[0] as i32;
    let s = native(GET_CLOCK_SECONDS, &[])?[0] as i32;
    ((0..24).contains(&h) && (0..60).contains(&m) && (0..60).contains(&s)).then_some((h, m, s))
}

pub fn read_time() -> Option<(i32, i32, i32)> {
    crate::scriptthread::call(read_time_on_script_thread).flatten()
}

pub fn read_hm() -> Option<(i32, i32)> {
    read_time().map(|(h, m, _)| (h, m))
}

pub(crate) fn set_time_on_script_thread(hour: i32, minute: i32, second: i32) -> bool {
    let hour = hour.rem_euclid(24);
    let minute = minute.rem_euclid(60);
    let second = second.rem_euclid(60);
    native(SET_CLOCK_TIME, &[hour as u32 as u64, minute as u32 as u64, second as u32 as u64, 0]).is_some()
}

pub fn format_hm(hour: i32, minute: i32) -> String {
    format!("{:02}:{:02}", hour.rem_euclid(24), minute.rem_euclid(60))
}

pub fn step_hour_value(hour: i32, fwd: bool) -> i32 {
    (hour + if fwd { 1 } else { -1 }).rem_euclid(24)
}

/// Steps a minute value forward or back by `step` minutes (clamped to `1..=30`),
/// snapping cleanly onto the `step`-minute grid and wrapping across `0..60`.
pub fn step_minute_value(minute: i32, fwd: bool, step: i32) -> i32 {
    let m = minute.rem_euclid(60);
    let s = step.clamp(1, 30);
    if fwd {
        ((m / s) * s + s).rem_euclid(60)
    } else if m % s == 0 {
        (m - s).rem_euclid(60)
    } else {
        (m / s) * s
    }
}

pub fn set_time_hms(g: &Game, hour: i32, minute: i32, second: i32) {
    let hour = hour.rem_euclid(24);
    let minute = minute.rem_euclid(60);
    let second = second.rem_euclid(60);
    if cmd(SET_CLOCK_TIME, &[hour as u32 as u64, minute as u32 as u64, second as u32 as u64, 0]).is_some() {
        return;
    }
    let base = g.base;
    on_game(move || unsafe {
        let f: unsafe extern "system" fn(i32, i32, i32) = std::mem::transmute(base + 0x01ab_9b20);
        f(hour, minute, second);
    });
}

pub fn set_hm(g: &Game, hour: i32, minute: i32) {
    set_time_hms(g, hour, minute, 0);
}

pub fn set_time(g: &Game, hour: i32) {
    set_time_hms(g, hour, 0, 0);
}

pub fn step_hour(g: &Game, fwd: bool) -> Option<(i32, i32)> {
    let (h, m) = read_hm()?;
    let next = step_hour_value(h, fwd);
    set_time_hms(g, next, m, 0);
    Some((next, m))
}

pub fn step_minute(g: &Game, fwd: bool, step: i32) -> Option<(i32, i32)> {
    let (h, m) = read_hm()?;
    let next = step_minute_value(m, fwd, step);
    set_time_hms(g, h, next, 0);
    Some((h, next))
}

pub fn tick(g: &Game) {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
    if now < LAST.load(Ordering::Relaxed) + 500 {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    let (god, ammo, stamina) = (GOD.load(Ordering::Relaxed), AMMO.load(Ordering::Relaxed), STAMINA.load(Ordering::Relaxed));
    if !(god || ammo || stamina) {
        return;
    }
    let Ok(ped) = crate::game::player_ped(g) else { return };
    if god {
        set_god(g, ped, true);
        sync_partner_god(g, ped);
    }
    if ammo {
        set_ammo(g, ped, true);
    }
    if stamina {
        set_stamina(g, ped, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partner_world_z_accepts_in_world_heights_and_rejects_parked() {
        assert!(partner_z_ok(12.5));
        assert!(partner_z_ok(-20.0));
        assert!(!partner_z_ok(-100.1));
        assert!(!partner_z_ok(2000.1));
        assert!(!partner_z_ok(f32::NAN));
    }

    #[test]
    fn clock_math_wraps_and_formats_cleanly() {
        assert_eq!(format_hm(0, 0), "00:00");
        assert_eq!(format_hm(7, 5), "07:05");
        assert_eq!(format_hm(23, 59), "23:59");
        assert_eq!(format_hm(-1, -5), "23:55");
        assert_eq!(format_hm(24, 60), "00:00");

        assert_eq!(step_hour_value(23, true), 0);
        assert_eq!(step_hour_value(0, false), 23);
        assert_eq!(step_hour_value(12, true), 13);
        assert_eq!(step_hour_value(12, false), 11);

        // 5-minute steps snap cleanly onto the 5-minute grid and wrap 0 <-> 55.
        assert_eq!(step_minute_value(0, true, 5), 5);
        assert_eq!(step_minute_value(0, false, 5), 55);
        assert_eq!(step_minute_value(55, true, 5), 0);
        assert_eq!(step_minute_value(59, true, 5), 0);
        assert_eq!(step_minute_value(59, false, 5), 55);
        assert_eq!(step_minute_value(13, true, 5), 15);
        assert_eq!(step_minute_value(13, false, 5), 10);
        assert_eq!(step_minute_value(15, false, 5), 10);

        // 1-minute steps wrap 0 <-> 59.
        assert_eq!(step_minute_value(0, false, 1), 59);
        assert_eq!(step_minute_value(59, true, 1), 0);
        assert_eq!(step_minute_value(42, true, 1), 43);
    }
}
