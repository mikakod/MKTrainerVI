
use crate::locate::Game;
use crate::mem::{ptr_ok, read};
use crate::scriptthread::cmd;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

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

pub fn read_time() -> Option<(i32, i32, i32)> {
    crate::scriptthread::call(|| {
        use crate::scriptthread::native;
        let h = native(GET_CLOCK_HOURS, &[])?[0] as i32;
        let m = native(GET_CLOCK_MINUTES, &[])?[0] as i32;
        let s = native(GET_CLOCK_SECONDS, &[])?[0] as i32;
        Some((h, m, s))
    })
    .flatten()
    .filter(|&(h, m, s)| (0..24).contains(&h) && (0..60).contains(&m) && (0..60).contains(&s))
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

pub fn set_time(g: &Game, hour: i32) {
    set_time_hms(g, hour, 0, 0);
}

pub fn tick(g: &Game) {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if now < LAST.load(Ordering::Relaxed) + 2 {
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
    }
    if ammo {
        set_ammo(g, ped, true);
    }
    if stamina {
        set_stamina(g, ped, true);
    }
}
