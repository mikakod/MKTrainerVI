
use crate::fingerprint::Fingerprint;
use crate::lang::tr;
use crate::locate::Game;
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const NAMES: [&str; 45] = [
    "No Reload",
    "No Ragdoll",
    "No Fall Damage",
    "Infinite Focus",
    "Explosion-Proof",
    "People",
    "Traffic",
    "Unlimited Nitrous",
    "Retired: more power",
    "Police Ignore",
    "Explosive Ammo",
    "Invincible Vehicle",
    "Auto-Repair Vehicle",
    "Auto-Clean",
    "Slow Motion",
    "Freeze Time of Day",
    "Fast Health Regen",
    "Ignored by Everyone",
    "No Knockdown",
    "Bulletproof",
    "Fireproof",
    "Infinite Fuel",
    "No Rain",
    "Noclip",
    "Weapons Anywhere",
    "Lock Relationship (Max)",
    "Lock Suspect Stars",
    "Skip Cutscenes",
    "Auto-Skip Checkpoint on Fail",
    "First Person",
    "No Wallet Limit",
    "Speedometer",
    "Super Sprint",
    "Ghost Mode",
    "Aggressive Traffic",
    "Free Camera",
    "Hide HUD",
    "Incendiary Ammo",
    "Super Strength",
    "Fly (Jetpack)",
    "Riot",
    "Killable Story NPCs",
    "Remove Letterbox",
    "Vignette",
    "First Person in Vehicles",
];
const AMMO: usize = 0;
pub(crate) const RAGDOLL: usize = 1;
const FALL: usize = 2;
const FOCUS: usize = 3;
const PROOFS: usize = 4;
const GHOST: usize = 5;
const TRAFFIC: usize = 6;
const NITROUS: usize = 7;
pub const POWER: usize = 8;
pub const WANTED: usize = 9;
const EXPLOSIVE: usize = 10;
const CAR_GOD: usize = 11;
const CAR_FIX: usize = 12;
const CAR_CLEAN: usize = 13;
const SLOWMO: usize = 14;
const FREEZE: usize = 15;
const REGEN: usize = 16;
pub const IGNORED: usize = 17;
pub(crate) const STAGGER: usize = 18;
const BULLET: usize = 19;
const FIRE: usize = 20;
const FUEL: usize = 21;
pub(crate) const NO_RAIN: usize = 22;
pub const NOCLIP: usize = 23;
const ARMED: usize = 24;
pub const BOND: usize = 25;
const CRIME: usize = 26;
pub(crate) const SKIP: usize = 27;
pub(crate) const FAIL_SKIP: usize = 28;
pub(crate) const FIRST_PERSON: usize = 29;
pub const WALLET: usize = 30;
pub(crate) const SPEEDO: usize = 31;
pub const FAST_RUN: usize = 32;
pub const SEE_THROUGH: usize = 33;
pub const AGGRO: usize = 34;
pub const FREECAM: usize = 35;
const HIDE_HUD: usize = 36;
const FIRE_AMMO: usize = 37;
const STRENGTH: usize = 38;
pub const JETPACK: usize = 39;
pub const RIOT: usize = 40;
pub const ANYONE_DIES: usize = 41;
pub(crate) const NO_BARS: usize = 42;
pub const VIGNETTE_BIT: usize = 43;
pub const AUTO_FPP: usize = 44;
pub static DEV_OFF: AtomicU32 = AtomicU32::new(0);
pub const DEV_SPEEDO: u32 = 1;
pub const DEV_ALPHA: u32 = 2;
pub const DEV_TRAFFIC: u32 = 4;
pub const DEV_CAM: u32 = 8;
pub const DEV_HUD: u32 = 16;
pub const DEV_LOOT: u32 = 32;
pub const DEV_STRENGTH: u32 = 128;
pub const DEV_JET: u32 = 256;
pub const DEV_JIGGLE: u32 = 512;
pub const DEV_RIOT: u32 = 1024;
pub const DEV_DIE: u32 = 2048;
pub const DEV_BARS: u32 = 8192;
pub const DEV_VIGNETTE: u32 = 16384;
pub fn dev_off(bit: u32) -> bool {
    DEV_OFF.load(Ordering::Relaxed) & bit != 0
}
const GET_ENTITY_SPEED: u64 = 0x5ACC_207E_0494_5AEF;
const SET_ENTITY_ALPHA: u64 = 0xE261_8458_F208_96D4;
const RESET_ENTITY_ALPHA: u64 = 0xB886_2654_8BB4_610B;
const SEE_THROUGH_ALPHA: u64 = 110;
pub static SPEED: AtomicU32 = AtomicU32::new(0x7fc0_0000);
static TOP_SPEED: AtomicU32 = AtomicU32::new(0);
static GAME_FIRST_PERSON: AtomicBool = AtomicBool::new(false);
static AUTO_IN_VEHICLE: AtomicBool = AtomicBool::new(false);
static AUTO_FPP_HELD: AtomicBool = AtomicBool::new(false);
const GET_VEHICLE_ESTIMATED_MAX_SPEED: u64 = 0x6EAD_60F4_01AD_0CBB;
const IS_FIRST_PERSON_CAMERA_ACTIVE: u64 = 0xE391_F2AC_5DB3_E2CB;
const CAM_SETTINGS: u64 = 0x0507_3C20;
const CAM_REQUEST_VIEW: u64 = 0x041F_8D60;
const CAM_MODE_OFF: u64 = 0x98;
const IS_IN_GAMEPLAY_CAM_VIEW_MODE: u64 = 0xBCEC_0400_5EA6_1048;
const CLEAR_GAMEPLAY_CAM_SCRIPT_STATE: u64 = 0x94C7_B901_D0D1_98CD;
const SET_GAMEPLAY_CAM_BASE_VIEW_MODE: u64 = 0x9A7E_E6A1_D666_1AD0;
static VIEW_MODE: AtomicU32 = AtomicU32::new(1);
const FP_OFF: u8 = 0;
const FP_ON: u8 = 1;
const FP_RESTORING: u8 = 2;
const FP_RESTORE_TICKS: u32 = 120;
static FP_STATE: AtomicU8 = AtomicU8::new(FP_OFF);
static FP_RESTORE_LEFT: AtomicU32 = AtomicU32::new(0);
const IS_CUTSCENE_PLAYING: u64 = 0x5729_0336_25ED_A6F2;
const SET_CONTROL_VALUE_NEXT_FRAME: u64 = 0x045C_4FA1_175D_A798;
const INPUT_SKIP_CUTSCENE: u64 = 0xCDC4_E4E9;
static SCENE_AT: AtomicU64 = AtomicU64::new(0);
const IS_WEAPON_SELECTION_DISABLED: u64 = 0x1DCC_2C16_FEAF_F6BF;
const ENABLE_WEAPON_SELECTION: u64 = 0xF3EC_1BE5_8156_9450;
const DISABLE_PLAYER_FIRING: u64 = 0x2A06_0376_D68F_6D60;

const GET_PLAYER_INDEX: u64 = 0x26A8_372B_B81C_7A4F;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const SET_PED_INFINITE_AMMO_CLIP: u64 = 0x4943_58BE_0455_E1F9;
const SET_PED_CAN_RAGDOLL: u64 = 0xA95A_B1D5_4ED7_C88F;
const SET_PLAYER_DEFENSE_TYPE_MODIFIER: u64 = 0x1AC0_32FA_6C0B_6635;
const SET_PED_FALL_DAMAGE_SCALE: u64 = 0x904A_2993_EA9F_3327;
const SET_SPECIAL_ABILITY_METER: u64 = 0x74C5_D2DA_F356_C98E;
const SET_ENTITY_PROOFS: u64 = 0x9076_F447_0511_F663;
const EXPLOSION_PROOF: u64 = 4;
const BULLET_PROOF: u64 = 1;
const FIRE_PROOF: u64 = 2;
const PED_DENSITY: [u64; 3] = [0x20E1_0293_D13A_DD21, 0x1DF5_91DA_54F2_AAC0, 0x5E3F_C767_85AA_9EBC];
const TRAFFIC_DENSITY: [u64; 3] = [0x03D8_4ECC_9F9C_8B14, 0x6F1E_15F3_E06E_2BBB, 0x48E2_4B32_73B0_167D];
const SET_RANDOM_TRAINS: u64 = 0x817D_5675_EEA9_3911;
const HAS_NITROUS: u64 = 0xCAC4_3A3D_F623_52DD;
const FIT_NITROUS: u64 = 0xF8D9_720A_B963_3C40;
const SET_NITROUS_LEVEL: u64 = 0xF860_8BD9_6BB7_A1E7;
const SET_FIRE_AMMO: u64 = 0x080F_FE81_EDA3_499E;
const ABSOLVE_PED_BY_FACTION: u64 = 0xF617_1953_0675_1EC8;
const SET_WANTED_ACTION_INHIBITED: u64 = 0xC6E0_04E4_798B_2EC7;
const SET_ENTITY_INVINCIBLE: u64 = 0x3BD9_0347_5A3C_78C9;
const SET_VEHICLE_FIXED: u64 = 0x562E_51A9_867E_ED7D;
const SET_VEHICLE_DIRT_LEVEL: u64 = 0x116E_A2F5_8A73_CB9F;
const SET_VEHICLE_MUD_LEVEL: u64 = 0x9B34_CD75_B2EA_1B68;
const SET_INTERIOR_DIRT_LEVEL: u64 = 0x5575_CDEB_38C8_B5A0;
const SET_VEHICLE_WET_LEVEL: u64 = 0x9042_E078_A554_4F60;
const TRIGGER_LOCALIZED_DIRT_AT_COORD: u64 = 0xB9B3_74CC_2F03_0170;
const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
const RESET_ALL_VEHICLE_DIRT: u64 = 0x64F3_F111_0638_A77E;
const REMOVE_DECALS_FROM_VEHICLE: u64 = 0x28D1_EA2E_EAD3_4512;
const SET_VEHICLE_STRONG: u64 = 0x3607_7FC2_54CE_AAEA;
const SET_VEHICLE_TYRES_CAN_BURST: u64 = 0xCAEF_901A_142F_5B16;
const SET_TIME_SCALE: u64 = 0xAF7A_B7A9_697D_509F;
const PAUSE_CLOCK: u64 = 0x6D40_C881_B2E5_A6F3;
const SET_PLAYER_HEALTH_RECHARGE_MULTIPLIER: u64 = 0x1430_8F21_7766_3DBB;
const SET_EVERYONE_IGNORE_PLAYER: u64 = 0x76DA_47AD_CB9C_F589;
const GET_ENTITY_ROTATION: u64 = 0x3CD3_4B70_1F63_5079;
const SET_ENTITY_ROTATION: u64 = 0x0121_BBE1_6337_CEB2;
const SET_VEHICLE_ON_GROUND_PROPERLY: u64 = 0xFE1F_80AD_8D9C_CCDA;
pub(crate) const SET_VEHICLE_FORWARD_SPEED: u64 = 0x60ED_0918_0606_D50B;
const SET_PETROL_LEVEL_FRACTION: u64 = 0x27AF_2B2C_B362_AC7B;
const GET_PETROL_CAPACITY_AND_LEVEL: u64 = 0x9D38_25FF_88C2_ACF0;
const SET_WEATHER_TYPE: u64 = 0x01F6_A4A5_A6E8_B0E5;
const SET_WEATHER_TYPE_FROZEN: u64 = 0x247E_EB50_28B5_3208;
const CLEAR_WEATHER_TYPE_PERSIST: u64 = 0xECE1_B516_27A2_01A3;
const CLEAR_OVERRIDE_WEATHER: u64 = 0x9001_C33C_7F5C_670E;
const GET_NEXT_WEATHER_TYPE_HASH_NAME: u64 = 0x09D5_557C_AEFD_E2C9;
const GET_FORCED_WEATHER: u64 = 0x0A2C_87B3_22A9_F541;
const SET_RANDOM_WEATHER_TYPE: u64 = 0x1354_C38D_91A5_8041;
pub const WEATHERS: [(&str, &str); 13] = [
    ("Game", ""),
    ("Sunny", "am_sunny"),
    ("Clear", "am_clear"),
    ("Cloudy", "am_clouds"),
    ("Overcast", "am_overcast"),
    ("Haze", "am_haze"),
    ("Fog", "am_fog"),
    ("Drizzle", "am_drizzle"),
    ("Rain", "am_rain"),
    ("Heavy Rain", "am_heavyrain"),
    ("Storm", "am_thunder_storm"),
    ("Hurricane", "am_hurricane"),
    ("Sandstorm", "sandstorm"),
];
pub static WEATHER: AtomicU32 = AtomicU32::new(0);
static GAME_WEATHER: AtomicU32 = AtomicU32::new(0);
// The menu can remember an override while a mission owns the actual weather.
static APPLIED_WEATHER: AtomicU32 = AtomicU32::new(0);
pub const LEVELS: [f32; 4] = [1.0, 0.5, 0.25, 0.0];
pub static LEVEL: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
const SET_RAGDOLL_BLOCKING_FLAGS: u64 = 0x988D_727B_D996_A138;
const CLEAR_RAGDOLL_BLOCKING_FLAGS: u64 = 0x302F_F5B4_2792_EFE0;
const SET_PED_CAN_RAGDOLL_FROM_PLAYER_IMPACT: u64 = 0x16F5_45DA_2066_C11A;
const ALL_RAGDOLL_BLOCKS: u64 = 0x2_F7F7;
const SET_EXPLOSIVE_AMMO: u64 = 0xFC2F_B742_A0E6_A6F3;

const NITROUS_KIT: u64 = 0x587B_20F4;
const FALL_DAMAGE_TYPE: u64 = 10;
const FALL_SCALE_DEFAULT: f32 = 15.0;
const SLOWMO_SCALE: f32 = 0.4;
const REGEN_MULT: f32 = 8.0;

pub const FLIP: u32 = 1;
pub const BOOST: u32 = 2;
pub const REFUEL: u32 = 4;
pub const FILTHY: u32 = 8;
static ONCE: AtomicU32 = AtomicU32::new(0);

pub fn in_vehicle() -> bool {
    crate::scriptthread::call(|| {
        let p = native(PLAYER_PED_ID, &[])?;
        native(GET_VEHICLE_PED_IS_USING, &[p[0], p[1], 0]).map(|r| r[0] != 0)
    })
    .flatten()
    .unwrap_or(false)
}

pub fn once(what: u32) {
    ONCE.fetch_or(what, Ordering::Relaxed);
}

static ON: AtomicU64 = AtomicU64::new(0);
static DONE: AtomicU64 = AtomicU64::new(0);
static NEXT_SLOW: AtomicU64 = AtomicU64::new(0);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;

fn exists(e: [u64; 2]) -> bool {
    e[0] != 0 && native(DOES_ENTITY_EXIST, &e).is_some_and(|r| r[0] & 0xff != 0)
}

fn finite3(v: [f32; 3]) -> bool {
    v.iter().all(|x| x.is_finite())
}

pub fn is_on(i: usize) -> bool {
    i < NAMES.len() && ON.load(Ordering::Relaxed) >> i & 1 == 1
}

pub fn toggle(i: usize) -> bool {
    if i >= NAMES.len() || SHUTTING_DOWN.load(Ordering::Relaxed) {
        return false;
    }
    let now_on = ON.fetch_xor(1 << i, Ordering::Relaxed) >> i & 1 == 0;
    if i == 15 && now_on {
        crate::worldtime::on_freeze_time_enabled();
    }
    now_on
}

fn f(x: f32) -> u64 {
    u64::from(x.to_bits())
}

fn ent(id: u64, h: [u64; 2], rest: &[u64]) {
    native(id, &[&h[..], rest].concat());
}

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

fn slow_due() -> bool {
    let now = now_ms();
    if now < NEXT_SLOW.load(Ordering::Relaxed) {
        return false;
    }
    NEXT_SLOW.store(now + Duration::from_secs(1).as_millis() as u64, Ordering::Relaxed);
    true
}

struct Ctx {
    ped: [u64; 2],
    player: u64,
    veh: Option<[u64; 2]>,
    proofs: u64,
}

fn level(k: usize) -> f32 {
    LEVELS[LEVEL[k].load(Ordering::Relaxed) as usize % LEVELS.len()]
}

pub fn cycle_level(k: usize) -> String {
    let n = (LEVEL[k].load(Ordering::Relaxed) + 1) % LEVELS.len() as u32;
    set_level(k, n);
    level_label(k)
}

pub fn prev_level(k: usize) -> String {
    let n = LEVELS.len() as u32;
    set_level(k, (LEVEL[k].load(Ordering::Relaxed) + n - 1) % n);
    level_label(k)
}

pub fn set_level(k: usize, n: u32) {
    if SHUTTING_DOWN.load(Ordering::Relaxed) {
        return;
    }
    LEVEL[k].store(n % LEVELS.len() as u32, Ordering::Relaxed);
    let bit = 1 << [GHOST, TRAFFIC][k];
    if n % LEVELS.len() as u32 == 0 { ON.fetch_and(!bit, Ordering::Relaxed) } else { ON.fetch_or(bit, Ordering::Relaxed) };
}

pub fn level_label(k: usize) -> String {
    format!("{}: {:.0}%", tr(NAMES[[GHOST, TRAFFIC][k]]), level(k) * 100.0)
}

fn forced_persist() -> u32 {
    let mut persist = 0u64;
    let mut other = 0u64;
    if native(GET_FORCED_WEATHER, &[&mut persist as *mut u64 as u64, &mut other as *mut u64 as u64]).is_some() {
        persist as u32
    } else {
        0
    }
}

/// Hands weather back to the game's cycle (Kerosene `releaseWeather`).
/// A forced weather outside the cycle (`am_*`) stays persistent after clear
/// until a cycle weather is set non-persistently (`now=1, persist=0`).
pub(crate) fn release_weather_on_script_thread() {
    let ours = APPLIED_WEATHER.swap(0, Ordering::Relaxed);
    if ours == 0 {
        return;
    }
    let saved = GAME_WEATHER.swap(0, Ordering::Relaxed);
    let current = forced_persist();
    if current != 0 && current != ours {
        // A mission already replaced our override. Leave its choice untouched.
        return;
    }
    native(SET_WEATHER_TYPE_FROZEN, &[0]);
    native(CLEAR_OVERRIDE_WEATHER, &[]);
    native(CLEAR_WEATHER_TYPE_PERSIST, &[]);
    let next = native(GET_NEXT_WEATHER_TYPE_HASH_NAME, &[]).map_or(0, |r| r[0] as u32);
    for h in [saved, next] {
        if forced_persist() == 0 {
            break;
        }
        if h != 0 {
            native(SET_WEATHER_TYPE, &[u64::from(h), 1, 0, 0, f(0.0), 0, 0]);
        }
    }
    if forced_persist() != 0 {
        native(SET_RANDOM_WEATHER_TYPE, &[0, 0]);
        let h = native(GET_NEXT_WEATHER_TYPE_HASH_NAME, &[]).map_or(0, |r| r[0] as u32);
        if h != 0 {
            native(SET_WEATHER_TYPE, &[u64::from(h), 1, 0, 0, f(0.0), 0, 0]);
        }
    }
}

pub(crate) fn weather_applied() -> bool {
    APPLIED_WEATHER.load(Ordering::Relaxed) != 0
}

pub(crate) fn apply_weather_on_script_thread(ty: &str, instant: bool) {
    if crate::worldtime::weather_writes_paused_on_script_thread() {
        return;
    }
    if ty.is_empty() {
        release_weather_on_script_thread();
        return;
    }
    if !weather_applied() {
        let cur = native(GET_NEXT_WEATHER_TYPE_HASH_NAME, &[]).map_or(0, |r| r[0] as u32);
        GAME_WEATHER.store(cur, Ordering::Relaxed);
    }
    let hash = crate::garage::joaat(ty);
    // Keep weather updates unfrozen so atmosphere overlays still apply.
    // flags=2 switches clouds immediately, flags=0 blends them after a mission.
    native(SET_WEATHER_TYPE_FROZEN, &[0]);
    let flags = if instant { 2 } else { 0 };
    if native(SET_WEATHER_TYPE, &[u64::from(hash), 1, 1, 0, f(0.0), flags, 0]).is_some() {
        APPLIED_WEATHER.store(hash, Ordering::Relaxed);
    }
}

pub fn next_weather() -> String {
    let i = (WEATHER.load(Ordering::Relaxed) as usize + 1) % WEATHERS.len();
    WEATHER.store(i as u32, Ordering::Relaxed);
    set_weather(i)
}

pub fn prev_weather() -> String {
    let n = WEATHERS.len();
    let i = (WEATHER.load(Ordering::Relaxed) as usize + n - 1) % n;
    WEATHER.store(i as u32, Ordering::Relaxed);
    set_weather(i)
}

pub fn set_weather(i: usize) -> String {
    let (name, ty) = WEATHERS[i % WEATHERS.len()];
    crate::scriptthread::call(move || {
        apply_weather_on_script_thread(ty, true);
        // Reset any Rain overlay back to Game so the newly chosen weather comes in clean.
        crate::worldtime::clear_rain_on_script_thread();
        if crate::worldtime::weather_yielded() {
            return format!("{}: {} ({})", tr("Weather"), tr(name), tr("paused for mission"));
        }
        let now = native(GET_NEXT_WEATHER_TYPE_HASH_NAME, &[]).map_or(0, |r| r[0] as u32);
        if ty.is_empty() || now == crate::garage::joaat(ty) { format!("weather: {name}") } else { format!("weather: {name} did not take ({now:#x})") }
    })
    .unwrap_or_else(|| "script thread not ready".into())
}

pub fn gauge() -> Option<(f32, f32)> {
    let s = f32::from_bits(SPEED.load(Ordering::Relaxed));
    let top = f32::from_bits(TOP_SPEED.load(Ordering::Relaxed)) * 3.6;
    let fp = FP_STATE.load(Ordering::Relaxed) == FP_ON || GAME_FIRST_PERSON.load(Ordering::Relaxed);
    (is_on(SPEEDO) && s.is_finite() && !fp).then(|| (s * 3.6, dial_top(top.max(s * 3.6))))
}

fn dial_top(kmh: f32) -> f32 {
    [160.0, 200.0, 260.0, 320.0, 400.0].into_iter().find(|&m| m >= kmh * 1.05).unwrap_or(400.0)
}

fn tank(v: [u64; 2]) -> Option<(f32, f32)> {
    let (mut cap, mut lvl) = (0f32, 0f32);
    native(GET_PETROL_CAPACITY_AND_LEVEL, &[v[0], v[1], &mut cap as *mut f32 as u64, &mut lvl as *mut f32 as u64])?;
    Some((lvl, cap))
}

pub fn fuel() -> Option<([u64; 2], String)> {
    crate::scriptthread::call(|| {
        let p = native(PLAYER_PED_ID, &[])?;
        let v = native(GET_VEHICLE_PED_IS_USING, &[p[0], p[1], 0]).filter(|r| r[0] != 0)?;
        tank([v[0], v[1]]).map(|(l, c)| ([v[0], v[1]], format!("{l:.1} / {c:.1}")))
    })
    .flatten()
}

pub fn bits() -> u64 {
    ON.load(Ordering::Relaxed)
}

// Apply on both save and load so older settings cannot hide the HUD at startup.
fn without_session_modes(b: u64) -> u64 {
    b & !(1 << NOCLIP | 1 << FREECAM | 1 << JETPACK | 1 << HIDE_HUD)
}

/// Persist the choices from before Ghost Observer, omitting session modes
/// and First Person while the vehicle auto-toggle owns it.
pub fn saved_bits() -> u64 {
    let mut b = without_session_modes(crate::director::bits_without_ghost());
    if AUTO_FPP_HELD.load(Ordering::Relaxed) {
        b &= !(1 << FIRST_PERSON);
    }
    b
}

pub(crate) fn auto_fpp_held() -> bool {
    AUTO_FPP_HELD.load(Ordering::Relaxed)
}

pub(crate) fn clear_transient() {
    ON.fetch_and(!(1 << NOCLIP | 1 << FREECAM | 1 << JETPACK), Ordering::Relaxed);
}

pub fn set_bits(b: u64) {
    if SHUTTING_DOWN.load(Ordering::Relaxed) {
        return;
    }
    ON.store(
        without_session_modes(b) & ((1 << NAMES.len()) - 1) & !(1 << POWER) & !(1 << RIOT) & !(1 << ANYONE_DIES),
        Ordering::Relaxed,
    );
}

/// Like `set_bits`, but keeps freecam / noclip when the director needs them (Ghost Observer).
pub fn force_bits(b: u64) {
    if SHUTTING_DOWN.load(Ordering::Relaxed) {
        return;
    }
    ON.store(b & ((1 << NAMES.len()) - 1) & !(1 << POWER), Ordering::Relaxed);
}

fn law() -> u64 {
    u64::from(crate::garage::joaat("law"))
}

fn apply(i: usize, c: &Ctx, first: bool, slow: bool) {
    let sticky = first || slow;
    match i {
        AMMO if sticky => ent(SET_PED_INFINITE_AMMO_CLIP, c.ped, &[1]),
        RAGDOLL if sticky => ent(SET_PED_CAN_RAGDOLL, c.ped, &[0]),
        FALL if sticky => {
            native(SET_PLAYER_DEFENSE_TYPE_MODIFIER, &[c.player, FALL_DAMAGE_TYPE, f(0.0)]);
            ent(SET_PED_FALL_DAMAGE_SCALE, c.ped, &[f(-1.0)]);
        }
        ARMED => {
            if native(IS_WEAPON_SELECTION_DISABLED, &[c.ped[0], c.ped[1], 0]).is_some_and(|r| r[0] & 0xff != 0) {
                ent(ENABLE_WEAPON_SELECTION, c.ped, &[0]);
            }
            native(DISABLE_PLAYER_FIRING, &[c.player, 0]);
        }
        CRIME if first => {
            let saved = crate::wanted::CRIME_LOCK.load(Ordering::Relaxed);
            if saved == 0 {
                crate::wanted::CRIME_LOCK.store(crate::wanted::crime_tier(c.ped), Ordering::Relaxed);
            } else if crate::wanted::crime_tier(c.ped) != saved {
                crate::wanted::set_crime_tier(c.ped, saved);
            }
        }
        CRIME if sticky => {
            let want = crate::wanted::CRIME_LOCK.load(Ordering::Relaxed);
            if crate::wanted::crime_tier(c.ped) != want {
                crate::wanted::set_crime_tier(c.ped, want);
            }
        }
        SKIP if !crate::mission::completing() => skip_cutscene(),
        FAIL_SKIP => crate::mission::fail_tick(c.ped),
        FIRST_PERSON => {
            if first {
                if let Some(m) = (0..2).find(|&m| native(IS_IN_GAMEPLAY_CAM_VIEW_MODE, &[m]).is_some_and(|r| r[0] & 0xff != 0)) {
                    VIEW_MODE.store(m as u32, Ordering::Relaxed);
                }
                FP_RESTORE_LEFT.store(0, Ordering::Relaxed);
                FP_STATE.store(FP_ON, Ordering::SeqCst);
            }
        }
        AUTO_FPP => {
            let in_vehicle = c.veh.is_some();
            let was_in_vehicle = AUTO_IN_VEHICLE.swap(in_vehicle, Ordering::Relaxed);
            let (engage, release, held) = auto_fpp_step(in_vehicle, was_in_vehicle, is_on(FIRST_PERSON), AUTO_FPP_HELD.load(Ordering::Relaxed));
            if engage {
                // Mark the hold before the bit is set: a settings save must
                // never persist an auto-owned First Person bit.
                AUTO_FPP_HELD.store(true, Ordering::Relaxed);
                ON.fetch_or(1 << FIRST_PERSON, Ordering::Relaxed);
            } else if release {
                ON.fetch_and(!(1 << FIRST_PERSON), Ordering::Relaxed);
                AUTO_FPP_HELD.store(false, Ordering::Relaxed);
            } else {
                AUTO_FPP_HELD.store(held, Ordering::Relaxed);
            }
        }
        FOCUS => ent(SET_SPECIAL_ABILITY_METER, c.ped, &[0, f(1.0)]),
        PROOFS | BULLET | FIRE if sticky => ent(SET_ENTITY_PROOFS, c.ped, &[c.proofs, 0]),
        FUEL if slow => c.veh.into_iter().for_each(|v| ent(SET_PETROL_LEVEL_FRACTION, v, &[f(1.0)])),
        GHOST => PED_DENSITY.iter().for_each(|&id| {
            native(id, &[f(level(0))]);
        }),
        TRAFFIC => {
            TRAFFIC_DENSITY.iter().for_each(|&id| {
                native(id, &[f(level(1))]);
            });
            if sticky {
                native(SET_RANDOM_TRAINS, &[u64::from(level(1) > 0.0)]);
            }
        }
        NITROUS => {
            if let Some(v) = c.veh {
                if native(HAS_NITROUS, &v).is_none_or(|r| r[0] & 0xff == 0) {
                    ent(FIT_NITROUS, v, &[NITROUS_KIT]);
                }
                ent(SET_NITROUS_LEVEL, v, &[f(1.0)]);
            }
        }
        FIRE_AMMO if sticky => {
            native(SET_FIRE_AMMO, &[c.player, 1]);
        }
        WANTED if sticky => {
            ent(ABSOLVE_PED_BY_FACTION, c.ped, &[law(), 1]);
            ent(SET_WANTED_ACTION_INHIBITED, c.ped, &[1]);
        }
        EXPLOSIVE if sticky => {
            native(SET_EXPLOSIVE_AMMO, &[c.player, 1]);
        }
        CAR_GOD if sticky => c.veh.into_iter().for_each(|v| {
            ent(SET_ENTITY_INVINCIBLE, v, &[1]);
            ent(SET_VEHICLE_STRONG, v, &[1]);
            ent(SET_VEHICLE_TYRES_CAN_BURST, v, &[0]);
        }),
        SLOWMO => {
            native(SET_TIME_SCALE, &[f(SLOWMO_SCALE)]);
        }
        FREEZE if first => {
            native(PAUSE_CLOCK, &[1, 0]);
        }
        REGEN if sticky => {
            native(SET_PLAYER_HEALTH_RECHARGE_MULTIPLIER, &[c.player, f(REGEN_MULT)]);
        }
        IGNORED if sticky => ent(SET_EVERYONE_IGNORE_PLAYER, c.ped, &[1]),
        STAGGER if sticky => {
            ent(SET_RAGDOLL_BLOCKING_FLAGS, c.ped, &[ALL_RAGDOLL_BLOCKS]);
            ent(SET_PED_CAN_RAGDOLL_FROM_PLAYER_IMPACT, c.ped, &[0]);
        }
        SPEEDO => {
            let car = c.veh.filter(|_| !dev_off(DEV_SPEEDO));
            let v = car.and_then(|v| native(GET_ENTITY_SPEED, &v));
            SPEED.store(v.map_or(f32::NAN, |r| f32::from_bits(r[0] as u32)).to_bits(), Ordering::Relaxed);
            if let Some(car) = car {
                if sticky {
                    if let Some(top) = native(GET_VEHICLE_ESTIMATED_MAX_SPEED, &car).map(|r| f32::from_bits(r[0] as u32)).filter(|x| x.is_finite()) {
                        TOP_SPEED.store(top.to_bits(), Ordering::Relaxed);
                    }
                }
                GAME_FIRST_PERSON.store(native(IS_FIRST_PERSON_CAMERA_ACTIVE, &[1, 0, 0]).is_some_and(|r| r[0] & 0xff != 0), Ordering::Relaxed);
            }
        }
        SEE_THROUGH if sticky && !dev_off(DEV_ALPHA) => ent(SET_ENTITY_ALPHA, c.ped, &[SEE_THROUGH_ALPHA, 0]),
        FREECAM => free_cam(c, first),
        STRENGTH if !dev_off(DEV_STRENGTH) => strength(c),
        JETPACK if !dev_off(DEV_JET) => crate::jetpack::tick(c.ped, c.veh.is_some(), first, sticky),
        HIDE_HUD => hide_hud(!dev_off(DEV_HUD)),
        NO_BARS if !dev_off(DEV_BARS) => no_bars(),
        VIGNETTE_BIT => vignette(!dev_off(DEV_VIGNETTE)),
        CAR_FIX if slow => c.veh.into_iter().for_each(|v| ent(SET_VEHICLE_FIXED, v, &[])),
        CAR_CLEAN if sticky => c.veh.into_iter().for_each(|v| {
            ent(RESET_ALL_VEHICLE_DIRT, v, &[]);
            ent(REMOVE_DECALS_FROM_VEHICLE, v, &[]);
            for id in [SET_VEHICLE_DIRT_LEVEL, SET_VEHICLE_MUD_LEVEL, SET_INTERIOR_DIRT_LEVEL, SET_VEHICLE_WET_LEVEL] {
                ent(id, v, &[f(0.0)]);
            }
        }),
        _ => {}
    }
}

/// Carry First Person across a vehicle enter/leave edge. Returns whether to
/// engage or release the camera and whether the auto-toggle still owns it.
fn auto_fpp_step(in_vehicle: bool, was_in_vehicle: bool, fp_on: bool, held: bool) -> (bool, bool, bool) {
    if in_vehicle && !was_in_vehicle && !fp_on {
        (true, false, true)
    } else if !in_vehicle && was_in_vehicle && held {
        (false, true, false)
    } else if in_vehicle && held && !fp_on {
        // The player turned First Person off by hand while driving;
        // leaving the vehicle should not fight them.
        (false, false, false)
    } else {
        (false, false, held)
    }
}

fn skip_cutscene() {
    if !native(IS_CUTSCENE_PLAYING, &[]).is_some_and(|r| r[0] & 0xff != 0) {
        SCENE_AT.store(0, Ordering::Relaxed);
        return;
    }
    let now = now_ms();
    let at = match SCENE_AT.load(Ordering::Relaxed) {
        0 => {
            SCENE_AT.store(now, Ordering::Relaxed);
            crate::log!("toggles: cutscene playing, holding skip");
            now
        }
        t => t,
    };
    if now.saturating_sub(at) % 2500 < 2000 {
        native(SET_CONTROL_VALUE_NEXT_FRAME, &[0, INPUT_SKIP_CUTSCENE, f(1.0)]);
    }
}

fn saved_view_mode() -> u32 {
    let m = VIEW_MODE.load(Ordering::Relaxed);
    if m < 2 { m } else { 1 }
}

fn fp_tick_step(state: u8, left: u32, cur_mode: Option<i32>) -> (Option<u32>, u8, u32, bool) {
    match state {
        FP_ON => (Some(2), FP_ON, 0, false),
        FP_RESTORING => {
            let sent_before = left < FP_RESTORE_TICKS;
            if sent_before && cur_mode.is_some_and(|m| m != 2) {
                (None, FP_OFF, 0, false)
            } else if left == 0 {
                (None, FP_OFF, 0, cur_mode == Some(2))
            } else {
                (Some(0), FP_RESTORING, left - 1, false)
            }
        }
        _ => (None, FP_OFF, 0, false),
    }
}

pub fn fp_game_tick() {
    let state = FP_STATE.load(Ordering::Acquire);
    if state == FP_OFF {
        return;
    }
    let b = crate::scriptthread::game_base();
    if b == 0 {
        return;
    }
    let c = unsafe {
        let get: unsafe extern "system" fn() -> u64 = std::mem::transmute(b + CAM_SETTINGS);
        get()
    };
    let cur_mode = crate::mem::ptr_ok(c).then(|| crate::mem::read::<i32>(c + CAM_MODE_OFF)).flatten();
    let left = if state == FP_RESTORING { FP_RESTORE_LEFT.load(Ordering::Relaxed) } else { 0 };
    let (req, next_state, next_left, timed_out) = fp_tick_step(state, left, cur_mode);
    if let Some(mode) = req
        && crate::mem::ptr_ok(c)
    {
        unsafe {
            let f: unsafe extern "system" fn(u64, u32) = std::mem::transmute(b + CAM_REQUEST_VIEW);
            f(c, mode);
        }
    }
    if state == FP_RESTORING {
        FP_RESTORE_LEFT.store(next_left, Ordering::Relaxed);
        if next_state == FP_OFF {
            let _ = FP_STATE.compare_exchange(FP_RESTORING, FP_OFF, Ordering::SeqCst, Ordering::Relaxed);
            if timed_out {
                if crate::host::has_camera_hotkeys() {
                    crate::log!("toggles: first person still active after restore (host camera hotkey F7 / F10 may be on)");
                } else {
                    crate::log!("toggles: first person still active after restore");
                }
            }
        }
    }
}

pub fn request_view(state: u32) {
    let b = crate::scriptthread::game_base();
    if b == 0 {
        return;
    }
    unsafe {
        let get: unsafe extern "system" fn() -> u64 = std::mem::transmute(b + CAM_SETTINGS);
        let c = get();
        if crate::mem::ptr_ok(c) {
            let req: unsafe extern "system" fn(u64, u32) = std::mem::transmute(b + CAM_REQUEST_VIEW);
            req(c, state);
        }
    }
}

const LETTERBOX_OFF: u64 = 0x0323_8F10;
const LETTERBOX_KILL: u64 = 0x0801_2A29;

fn letterbox_flag(base: u64) -> Option<u64> {
    let code = crate::mem::read::<[u8; 8]>(base + LETTERBOX_OFF)?;
    if code[..2] != [0xc6, 0x05] || code[6..] != [1, 0xc3] {
        return None;
    }
    let flag = (base + LETTERBOX_OFF + 7).wrapping_add(i32::from_le_bytes([code[2], code[3], code[4], code[5]]) as i64 as u64);
    (flag == base + LETTERBOX_KILL && crate::mem::is_writable(flag, 1)).then_some(flag)
}

fn letterbox_ready() -> Option<u64> {
    static FLAG: OnceLock<Option<u64>> = OnceLock::new();
    let base = crate::scriptthread::game_base();
    if base == 0 {
        return None;
    }
    *FLAG.get_or_init(|| {
        let flag = letterbox_flag(base);
        if flag.is_none() {
            crate::log!("toggles: no black bars off, unexpected code at {:#x}", base + LETTERBOX_OFF);
        }
        flag
    })
}

/// Addresses of the immediate byte in `mov byte [flag], 0` instructions.
fn letterbox_off_stores(base: u64, flag: u64) -> &'static [u64] {
    static SITES: OnceLock<Vec<u64>> = OnceLock::new();
    SITES.get_or_init(|| {
        let Some((lo, hi)) = crate::natives::text_range(base) else { return Vec::new() };
        let mut sites = Vec::new();
        let mut at = lo;
        while at + 7 <= hi {
            let n = ((hi - at) as usize).min(1 << 20);
            let Some(buf) = crate::mem::read_bytes(at, n) else { break };
            sites.extend(byte_stores_of(&buf, at, flag, 0));
            if n <= 6 {
                break;
            }
            at += (n - 6) as u64;
        }
        sites.sort_unstable();
        sites.dedup();
        crate::log!("toggles: letterbox has {} places that turn the bars back on", sites.len());
        sites
    })
}

fn byte_stores_of(buf: &[u8], base: u64, flag: u64, imm: u8) -> Vec<u64> {
    let mut out = Vec::new();
    for i in 0..buf.len().saturating_sub(6) {
        if buf[i] == 0xc6 && buf[i + 1] == 0x05 && buf[i + 6] == imm {
            let rel = i32::from_le_bytes(buf[i + 2..i + 6].try_into().unwrap_or([0; 4]));
            let next = base + i as u64 + 7;
            if next.wrapping_add(rel as i64 as u64) == flag {
                out.push(next - 1);
            }
        }
    }
    out
}

fn force_imm(at: u64, want: u8) {
    if crate::mem::read::<u8>(at) == Some(want) {
        return;
    }
    unsafe { crate::vmhook::poke_byte(at, want) };
}

fn hold_letterbox(base: u64, flag: u64, off: bool) {
    for &site in letterbox_off_stores(base, flag) {
        force_imm(site, if off { 1 } else { 0 });
    }
    unsafe { (flag as *mut u8).write_volatile(u8::from(off)) };
}

fn no_bars() {
    let Some(flag) = letterbox_ready() else { return };
    hold_letterbox(crate::scriptthread::game_base(), flag, true);
}

fn clear_no_bars() {
    let Some(flag) = letterbox_ready() else { return };
    hold_letterbox(crate::scriptthread::game_base(), flag, false);
}

pub fn hold_bars() {
    if !SHUTTING_DOWN.load(Ordering::Relaxed) && is_on(NO_BARS) && !dev_off(DEV_BARS) {
        no_bars();
    }
}

const TC_TASK: u64 = 0x0049_4C90;
const TC_UPDATE: u64 = 0x052A_9590;
const TC_VIGNETTE: u64 = 0x0AB4_8D40 + 0x2E2 * 4;
const TC_TASK_CODE: Fingerprint<16> = Fingerprint::new("45f43cbd6738945c360d8824b6e21bfac5314d0bb878ab80570b27d771afee59");
pub const VIGNETTES: [(&str, [f32; 4]); 8] = [
    ("Game", [0.0; 4]),
    ("Off", [0.0, 0.0, 0.0, 0.0]),
    ("Black", [0.0, 0.0, 0.0, 0.6]),
    ("Strong black", [0.0, 0.0, 0.0, 1.0]),
    ("Red", [1.0, 0.0, 0.0, 0.6]),
    ("Pink", [1.0, 0.173, 0.463, 0.6]),
    ("Cyan", [0.251, 0.933, 1.0, 0.6]),
    ("Orange", [1.0, 0.455, 0.024, 0.6]),
];
pub static VIGNETTE: AtomicU32 = AtomicU32::new(0);
const SLOT: usize = 0x80;
const PRESETS: usize = 0x90;
static VIGNETTE_SLOT: AtomicU64 = AtomicU64::new(0);
static VIGNETTE_FAILED: AtomicBool = AtomicBool::new(false);
static VIGNETTE_HOOK: Mutex<Option<crate::vmhook::Patch>> = Mutex::new(None);

pub fn set_vignette(k: usize) {
    if SHUTTING_DOWN.load(Ordering::Relaxed) {
        return;
    }
    let k = k % VIGNETTES.len();
    VIGNETTE.store(k as u32, Ordering::Relaxed);
    if k == 0 { ON.fetch_and(!(1 << VIGNETTE_BIT), Ordering::Relaxed) } else { ON.fetch_or(1 << VIGNETTE_BIT, Ordering::Relaxed) };
}

pub fn step_vignette(fwd: bool) -> String {
    let n = VIGNETTES.len();
    set_vignette((VIGNETTE.load(Ordering::Relaxed) as usize + if fwd { 1 } else { n - 1 }) % n);
    vignette_label()
}

pub fn vignette_label() -> String {
    format!("{}: {}", tr("Vignette"), tr(VIGNETTES[VIGNETTE.load(Ordering::Relaxed) as usize % VIGNETTES.len()].0))
}

fn vignette(on: bool) {
    if !on || SHUTTING_DOWN.load(Ordering::Relaxed) {
        return vignette_off();
    }
    let mut hook = VIGNETTE_HOOK.lock().unwrap_or_else(|e| e.into_inner());
    let k = (VIGNETTE.load(Ordering::Relaxed) as usize % VIGNETTES.len()).max(1);
    if hook.is_none() && !VIGNETTE_FAILED.load(Ordering::Relaxed) {
        let b = crate::scriptthread::game_base();
        if b == 0 {
            return;
        }
        let site = b + TC_TASK;
        if crate::mem::is_writable(b + TC_VIGNETTE, 16) {
            *hook = crate::vmhook::patch_verified(site, TC_TASK_CODE, |t, _, _| {
                VIGNETTE_SLOT.store(t + SLOT as u64, Ordering::SeqCst);
                vignette_stub(b, t, k)
            }, 3);
        }
        if hook.is_some() {
            crate::log!("toggles: vignette {} (timecycle task hooked)", VIGNETTES[k].0);
        } else {
            VIGNETTE_SLOT.store(0, Ordering::SeqCst);
            VIGNETTE_FAILED.store(true, Ordering::Relaxed);
            crate::log!("toggles: vignette stays the game's, unexpected code at {site:#x}");
        }
    }
    let slot = VIGNETTE_SLOT.load(Ordering::SeqCst);
    if slot != 0 {
        let t = slot - SLOT as u64;
        unsafe { (*(slot as *const AtomicU64)).store(t + (PRESETS + 16 * k) as u64, Ordering::SeqCst) };
    }
}

fn vignette_stub(b: u64, t: u64, k: usize) -> Vec<u8> {
    let mut c = vec![0x48, 0x83, 0xec, 0x28, 0x48, 0xb8];
    c.extend((b + TC_UPDATE).to_le_bytes());
    c.extend([0xff, 0xd0, 0x48, 0xb8]);
    c.extend((t + SLOT as u64).to_le_bytes());
    c.extend([0x48, 0x8b, 0x00, 0x0f, 0x10, 0x00, 0x48, 0xb8]);
    c.extend((b + TC_VIGNETTE).to_le_bytes());
    c.extend([0x0f, 0x11, 0x00, 0xb0, 0x01, 0x48, 0x83, 0xc4, 0x28, 0xc3]);
    c.resize(SLOT, 0xcc);
    c.extend((t + (PRESETS + 16 * k) as u64).to_le_bytes());
    c.resize(PRESETS, 0);
    c.extend(VIGNETTES.iter().flat_map(|p| p.1).flat_map(f32::to_le_bytes));
    c
}

pub fn vignette_off() {
    let mut hook = VIGNETTE_HOOK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(patch) = hook.take() {
        VIGNETTE_SLOT.store(0, Ordering::SeqCst);
        if !patch.restore() {
            crate::log!("toggles: vignette changed or unavailable on removal");
            return;
        }
        crate::log!("toggles: vignette back to the game's (timecycle task restored)");
    }
}

fn restore(i: usize, c: &Ctx) {
    match i {
        FAIL_SKIP => crate::mission::cancel_fail(),
        SKIP => SCENE_AT.store(0, Ordering::Relaxed),
        VIGNETTE_BIT => vignette_off(),
        AMMO => ent(SET_PED_INFINITE_AMMO_CLIP, c.ped, &[0]),
        RAGDOLL => ent(SET_PED_CAN_RAGDOLL, c.ped, &[1]),
        FALL => {
            ent(SET_PED_FALL_DAMAGE_SCALE, c.ped, &[f(FALL_SCALE_DEFAULT)]);
            native(SET_PLAYER_DEFENSE_TYPE_MODIFIER, &[c.player, FALL_DAMAGE_TYPE, f(1.0)]);
        }
        PROOFS | BULLET | FIRE => ent(SET_ENTITY_PROOFS, c.ped, &[c.proofs, 0]),
        TRAFFIC => {
            native(SET_RANDOM_TRAINS, &[1]);
        }
        FIRE_AMMO => {
            native(SET_FIRE_AMMO, &[c.player, 0]);
        }
        WANTED => {
            ent(ABSOLVE_PED_BY_FACTION, c.ped, &[law(), 0]);
            ent(SET_WANTED_ACTION_INHIBITED, c.ped, &[0]);
        }
        CRIME => crate::wanted::CRIME_LOCK.store(0, Ordering::Relaxed),
        EXPLOSIVE => {
            native(SET_EXPLOSIVE_AMMO, &[c.player, 0]);
        }
        CAR_GOD => c.veh.into_iter().for_each(|v| {
            ent(SET_ENTITY_INVINCIBLE, v, &[0]);
            ent(SET_VEHICLE_STRONG, v, &[0]);
            ent(SET_VEHICLE_TYRES_CAN_BURST, v, &[1]);
        }),
        SLOWMO => {
            native(SET_TIME_SCALE, &[f(1.0)]);
        }
        FREEZE => {
            native(PAUSE_CLOCK, &[0, 0]);
        }
        REGEN => {
            native(SET_PLAYER_HEALTH_RECHARGE_MULTIPLIER, &[c.player, f(1.0)]);
        }
        IGNORED => ent(SET_EVERYONE_IGNORE_PLAYER, c.ped, &[0]),
        FIRST_PERSON => {
            if !SHUTTING_DOWN.load(Ordering::Relaxed) {
                FP_RESTORE_LEFT.store(FP_RESTORE_TICKS, Ordering::Relaxed);
                FP_STATE.store(FP_RESTORING, Ordering::SeqCst);
            }
            native(CLEAR_GAMEPLAY_CAM_SCRIPT_STATE, &[]);
            native(SET_GAMEPLAY_CAM_BASE_VIEW_MODE, &[u64::from(saved_view_mode())]);
        }
        AUTO_FPP => {
            if AUTO_FPP_HELD.load(Ordering::Relaxed) {
                ON.fetch_and(!(1 << FIRST_PERSON), Ordering::Relaxed);
                AUTO_FPP_HELD.store(false, Ordering::Relaxed);
            }
            AUTO_IN_VEHICLE.store(false, Ordering::Relaxed);
        }
        SPEEDO => SPEED.store(f32::NAN.to_bits(), Ordering::Relaxed),
        SEE_THROUGH => ent(RESET_ENTITY_ALPHA, c.ped, &[]),
        FREECAM => cam_off(),
        JETPACK => crate::jetpack::off(c.ped, SHUTTING_DOWN.load(Ordering::Relaxed)),
        HIDE_HUD => hide_hud_off(),
        NO_BARS => clear_no_bars(),
        STAGGER => {
            ent(CLEAR_RAGDOLL_BLOCKING_FLAGS, c.ped, &[ALL_RAGDOLL_BLOCKS]);
            ent(SET_PED_CAN_RAGDOLL_FROM_PLAYER_IMPACT, c.ped, &[1]);
        }
        _ => {}
    }
}

pub fn tick() {
    if SHUTTING_DOWN.load(Ordering::SeqCst) {
        return;
    }
    crate::swap::script_tick();
    let (on, done) = (ON.load(Ordering::Relaxed), DONE.load(Ordering::Relaxed));
    if on == 0 && done == 0 && ONCE.load(Ordering::Relaxed) == 0 && !crate::jetpack::needs_tick() {
        return;
    }
    let Some(p) = native(PLAYER_PED_ID, &[]) else { return };
    let ped = [p[0], p[1]];
    let player = native(GET_PLAYER_INDEX, &[]).map_or(0, |r| r[0]);
    let veh = native(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]).map(|r| [r[0], r[1]]).filter(|v| v[0] != 0);
    let proofs = [(PROOFS, EXPLOSION_PROOF), (BULLET, BULLET_PROOF), (FIRE, FIRE_PROOF)].iter().filter(|(i, _)| on >> i & 1 == 1).fold(0, |a, (_, b)| a | b);
    let c = Ctx { ped, player, veh, proofs };
    let once = ONCE.swap(0, Ordering::Relaxed);
    if let Some(v) = c.veh {
        if once & FLIP != 0 {
            if let Some(r) = native(GET_ENTITY_ROTATION, &[v[0], v[1], 2]) {
                ent(SET_ENTITY_ROTATION, v, &[0, r[1] & 0xffff_ffff, 2, 1]);
            }
            ent(SET_VEHICLE_ON_GROUND_PROPERLY, v, &[0, 0, 0]);
        }
        if once & BOOST != 0 {
            ent(SET_VEHICLE_FORWARD_SPEED, v, &[f(45.0), 0]);
        }
        if once & FILTHY != 0 {
            for id in [SET_VEHICLE_DIRT_LEVEL, SET_VEHICLE_MUD_LEVEL, SET_INTERIOR_DIRT_LEVEL, SET_VEHICLE_WET_LEVEL] {
                ent(id, v, &[f(1.0)]);
            }
            if let Some(p) = native(GET_ENTITY_COORDS, &[v[0], v[1], 0]) {
                ent(TRIGGER_LOCALIZED_DIRT_AT_COORD, v, &[p[0], p[1], f(10.0), 0]);
            }
            splatter(v);
        }
        if once & REFUEL != 0 {
            ent(SET_PETROL_LEVEL_FRACTION, v, &[f(1.0)]);
        }
    }
    if on >> NOCLIP & 1 == 1 {
        fly(&c);
    } else if done >> NOCLIP & 1 == 1 {
        land(c.ped);
    }
    let slow = slow_due();
    for i in 0..NAMES.len() {
        let (want, have) = (on >> i & 1 == 1, done >> i & 1 == 1);
        if want {
            apply(i, &c, !have, slow);
        } else if have {
            restore(i, &c);
        }
    }
    if on >> JETPACK & 1 == 0 && crate::jetpack::needs_tick() {
        crate::jetpack::grace_tick(c.ped);
    }
    DONE.store(on, Ordering::Relaxed);
}

const GET_ENTITY_MODEL: u64 = 0x6DEF_2C9A_2589_560C;
const GET_MODEL_DIMENSIONS: u64 = 0x2FAB_5818_2347_222A;
const GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS: u64 = 0x4F1E_D7B7_E766_0CD7;
const REQUEST_SCRIPTED_DECAL_TEXTURES: u64 = 0xC402_7749_4565_3AA1;
const ADD_DECAL_WITH_PARAMS: u64 = 0xD5FD_8059_A5AD_D7F7;
const DECALS: [u32; 14] = [
    0x1E52_3A91, 0xDA59_3ADF, 0xE460_02F3, 0xA5FB_168A, 0x6369_4EE5, 0xD7D2_0E11, 0x3F48_EE5B, 0x49BB_48AC,
    0xFB7C_BAE9, 0x94AD_7EE9, 0xBF73_69A1, 0x7549_1AE1, 0x15C3_FB77, 0x1E52_3A91,
];
const TINTS: [[f32; 3]; 4] = [[0.69, 0.518, 0.192], [0.35, 0.25, 0.15], [0.45, 0.38, 0.28], [0.25, 0.2, 0.14]];

fn rnd() -> f32 {
    (crate::spawn::random() >> 40) as f32 / (1u64 << 24) as f32
}

fn vec_of(r: &[u64]) -> [f32; 3] {
    crate::scriptthread::to_v3(r)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dims(e: [u64; 2]) -> Option<([f32; 3], [f32; 3])> {
    let m = native(GET_ENTITY_MODEL, &e)?[0];
    if m == 0 {
        return None;
    }
    let (mut lo, mut hi) = ([0u64; 2], [0u64; 2]);
    native(GET_MODEL_DIMENSIONS, &[m, lo.as_mut_ptr() as u64, hi.as_mut_ptr() as u64])?;
    let (lo, hi) = (vec_of(&lo), vec_of(&hi));
    (finite3(lo) && finite3(hi)).then_some((lo, hi))
}

fn world(e: [u64; 2], local: [f32; 3]) -> [f32; 3] {
    let l = crate::scriptthread::v3(local);
    native(GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS, &[e[0], e[1], l[0], l[1]]).map_or([0.0; 3], |r| vec_of(&r))
}

fn splatter(v: [u64; 2]) {
    let Some((lo, hi)) = dims(v) else { return };
    #[repr(C, align(16))]
    struct P([u8; 0x80]);
    for _ in 0..8 + crate::spawn::random() % 7 {
        let ty = DECALS[crate::spawn::random() as usize % DECALS.len()];
        let lerp = |a: f32, b: f32, k: f32| a + (b - a) * k;
        let (x, y, z) = (lerp(lo[0] * 0.9, hi[0] * 0.9, rnd()), lerp(lo[1] * 0.85, hi[1] * 0.85, rnd()), lerp(lo[2] + 0.2, hi[2] * 0.8, rnd()));
        let (at, dir, side) = match crate::spawn::random() % 6 {
            0 => ([lo[0] - 0.2, y, z], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            1 => ([hi[0] + 0.2, y, z], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            2 => ([x, hi[1] + 0.2, z], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
            3 => ([x, lo[1] - 0.2, z], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            4 => ([lo[0] - 0.2, y * 0.7, lo[2] + 0.3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            _ => ([x * 0.7, y * 0.7, hi[2] + 0.2], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        };
        let add = |a: [f32; 3], b: [f32; 3]| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
        let p0 = world(v, at);
        let d = sub(world(v, add(at, dir)), p0);
        let s = sub(world(v, add(at, side)), p0);
        if !finite3(p0) || !finite3(d) || !finite3(s) {
            continue;
        }
        let size = lerp(0.5, 1.2, rnd());
        let tint = TINTS[crate::spawn::random() as usize % TINTS.len()];
        let mut p = P([0; 0x80]);
        let put = |p: &mut P, off: usize, x: &[f32]| x.iter().enumerate().for_each(|(i, x)| p.0[off + 4 * i..off + 4 * i + 4].copy_from_slice(&x.to_le_bytes()));
        p.0[0..4].copy_from_slice(&ty.to_le_bytes());
        p.0[4..12].copy_from_slice(&v[0].to_le_bytes());
        p.0[12..20].copy_from_slice(&v[1].to_le_bytes());
        put(&mut p, 0x20, &p0);
        put(&mut p, 0x30, &d);
        put(&mut p, 0x40, &s);
        put(&mut p, 0x50, &[size, size * lerp(0.6, 1.0, rnd()), 2.5]);
        put(&mut p, 0x5C, &tint);
        put(&mut p, 0x68, &[1.0, -1.0, 1.0]);
        p.0[0x74] = 1;
        p.0[0x76] = 1;
        native(REQUEST_SCRIPTED_DECAL_TEXTURES, &[u64::from(ty)]);
        native(ADD_DECAL_WITH_PARAMS, &[p.0.as_ptr() as u64]);
    }
}

const GET_GAMEPLAY_CAM_ROT: u64 = 0xA7D6_A859_FDAD_2D4A;
pub(crate) const FREEZE_ENTITY_POSITION: u64 = 0x294E_68AB_8261_0485;
const SET_ENTITY_COLLISION: u64 = 0xF6BA_C473_0990_7DF6;
const SET_ENTITY_COORDS_NO_OFFSET: u64 = 0x53E2_5C7A_DC65_CCAE;
const SET_ENTITY_HEADING: u64 = 0xBA3B_9AE4_30D4_63F9;
const GET_GROUND_Z_AND_NORMAL: u64 = 0x9CE6_1954_D5D6_3565;
pub const FLY: [(&str, f32); 4] = [("Slow", 4.0), ("Normal", 12.0), ("Fast", 35.0), ("Very fast", 90.0)];
pub static FLY_SPEED: AtomicU32 = AtomicU32::new(1);
static FLYING: std::sync::Mutex<Option<[u64; 2]>> = std::sync::Mutex::new(None);
static FLY_START: Mutex<Option<[f32; 3]>> = Mutex::new(None);

pub fn has_fly_start() -> bool {
    FLY_START.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

pub fn return_fly_start(_g: &Game) -> String {
    let Some(p) = FLY_START.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return "no noclip start saved".into();
    };
    if !finite3(p) {
        return "no noclip start saved".into();
    }
    let was_noclip = is_on(NOCLIP);
    if was_noclip {
        ON.fetch_and(!(1 << NOCLIP), Ordering::Relaxed);
    }
    let ok = crate::scriptthread::call(move || {
        if let Some(old) = FLYING.lock().unwrap_or_else(|e| e.into_inner()).take() {
            hold(old, false);
        }
        let Some(ped) = native(PLAYER_PED_ID, &[]) else { return false };
        let ped = [ped[0], ped[1]];
        let veh = native(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]).map(|r| [r[0], r[1]]).filter(|v| v[0] != 0);
        let e = veh.unwrap_or(ped);
        let at = crate::scriptthread::v3(p);
        ent(SET_ENTITY_COORDS_NO_OFFSET, e, &[at[0], at[1], 0, 1, 1, f(-1.0)]);
        true
    })
    .unwrap_or(false);
    if !ok {
        *FLY_START.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
        if was_noclip {
            ON.fetch_or(1 << NOCLIP, Ordering::Relaxed);
        }
        return "script thread not ready".into();
    }
    "returned to noclip start".into()
}

pub fn fly_label() -> String {
    format!("{}: {}", tr("Noclip / Fly Speed"), tr(FLY[FLY_SPEED.load(Ordering::Relaxed) as usize % FLY.len()].0))
}

pub fn prev_fly() -> String {
    let n = FLY.len() as u32;
    FLY_SPEED.store((FLY_SPEED.load(Ordering::Relaxed) + n - 1) % n, Ordering::Relaxed);
    fly_label()
}

pub fn cycle_fly() -> String {
    FLY_SPEED.store((FLY_SPEED.load(Ordering::Relaxed) + 1) % FLY.len() as u32, Ordering::Relaxed);
    fly_label()
}

fn hold(e: [u64; 2], on: bool) {
    if !exists(e) {
        return;
    }
    ent(FREEZE_ENTITY_POSITION, e, &[u64::from(on)]);
    ent(SET_ENTITY_COLLISION, e, &[u64::from(!on), 0, 0]);
}

fn fly(c: &Ctx) {
    static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let now = Instant::now();
    let dt = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace(now).map_or(0.0, |t| (now - t).as_secs_f32()).min(0.1);
    let e = c.veh.unwrap_or(c.ped);
    let mut last = FLYING.lock().unwrap_or_else(|e| e.into_inner());
    if *last != Some(e) {
        if let Some(old) = *last {
            hold(old, false);
        } else if let Some(p) = native(GET_ENTITY_COORDS, &[e[0], e[1], 0]).map(|r| vec_of(&r)).filter(|&p| finite3(p)) {
            *FLY_START.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
        }
        *last = Some(e);
    }
    drop(last);
    hold(e, true);
    let Some(r) = native(GET_GAMEPLAY_CAM_ROT, &[2]).map(|r| vec_of(&r)).filter(|&r| finite3(r)) else { return };
    let [pitch, _, yaw] = r.map(f32::to_radians);
    ent(SET_ENTITY_HEADING, e, &[f(yaw.to_degrees())]);
    if crate::menu::is_open() {
        return;
    }
    static PREV_HELD: AtomicBool = AtomicBool::new(false);
    static NEXT_HELD: AtomicBool = AtomicBool::new(false);
    let btns = crate::hotkey::pad_mask();
    let prev_down = crate::pressed(0x22) || (btns & 0x0100 != 0 && btns & 0x0200 == 0);
    let next_down = crate::pressed(0x21) || (btns & 0x0200 != 0 && btns & 0x0100 == 0);
    if !PREV_HELD.swap(prev_down, Ordering::Relaxed) && prev_down {
        prev_fly();
    }
    if !NEXT_HELD.swap(next_down, Ordering::Relaxed) && next_down {
        cycle_fly();
    }
    let k = |vk: u16| if crate::pressed(vk) { 1.0 } else { 0.0 };
    let (fwd, right, up) = (k(0x57) - k(0x53), k(0x44) - k(0x41), k(0x20) - k(0x11));
    if fwd == 0.0 && right == 0.0 && up == 0.0 {
        return;
    }
    let step = FLY[FLY_SPEED.load(Ordering::Relaxed) as usize % FLY.len()].1 * dt * if crate::pressed(0x10) { 3.0 } else { 1.0 };
    let (f3, r3) = ([yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()], [yaw.cos(), -yaw.sin(), 0.0]);
    let Some(p) = native(GET_ENTITY_COORDS, &[e[0], e[1], 0]).map(|r| vec_of(&r)).filter(|&p| finite3(p)) else { return };
    let to: [f32; 3] = std::array::from_fn(|i| p[i] + step * (f3[i] * fwd + r3[i] * right + if i == 2 { up } else { 0.0 }));
    if !finite3(to) {
        return;
    }
    let at = crate::scriptthread::v3(to);
    ent(SET_ENTITY_COORDS_NO_OFFSET, e, &[at[0], at[1], 0, 1, 1, f(-1.0)]);
}

fn land(ped: [u64; 2]) {
    let Some(e) = FLYING.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    if !exists(e) {
        return;
    }
    hold(e, false);
    let Some(p) = native(GET_ENTITY_COORDS, &[e[0], e[1], 0]).map(|r| vec_of(&r)).filter(|&p| finite3(p)) else { return };
    let ground = |from: f32| {
        let (mut z, mut n) = (0f32, [0u64; 2]);
        let at = crate::scriptthread::v3([p[0], p[1], from]);
        native(GET_GROUND_Z_AND_NORMAL, &[at[0], at[1], &mut z as *mut f32 as u64, n.as_mut_ptr() as u64])
            .filter(|r| r[0] & 0xff != 0 && z.is_finite())
            .map(|_| z)
    };
    let Some(z) = ground(p[2] + 1.0).or_else(|| ground(1000.0)) else { return };
    let lift = dims(e).map_or(1.0, |(lo, _)| (-lo[2]).clamp(0.0, 10.0)) + 0.1;
    let to = [p[0], p[1], z + lift];
    if !finite3(to) {
        return;
    }
    let at = crate::scriptthread::v3(to);
    ent(SET_ENTITY_COORDS_NO_OFFSET, e, &[at[0], at[1], 0, 1, 1, f(-1.0)]);
    if e != ped {
        ent(SET_VEHICLE_ON_GROUND_PROPERLY, e, &[0, 0, 0]);
    }
}

const PED_COMPONENT_51: u64 = 0x04DA_6540;
const PED_COMPONENT_51_CODE: Fingerprint<8> = Fingerprint::new("6b29e8e7d1adbcd4ca14c2f66cbdf4b843aa67204a0b7e1435d9a750507500c8");
const RUN_MULTIPLIER: u64 = 0x1C0;
const FAST_RUN_MULT: f32 = 1.5;
static RUN_HELD: std::sync::Mutex<Option<(u64, f32)>> = std::sync::Mutex::new(None);
static RUN_NEXT: AtomicU64 = AtomicU64::new(0);
static RUN_GAME: std::sync::Mutex<Option<crate::locate::Game>> = std::sync::Mutex::new(None);

fn check_ped_component_51(base: u64) -> Option<u64> {
    if base == 0 {
        return None;
    }
    let f = base + PED_COMPONENT_51;
    if PED_COMPONENT_51_CODE.read(f).is_none() {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            crate::log!("toggles: fast run off, unexpected code at {f:#x}");
        }
        return None;
    }
    Some(f)
}

pub fn run_tick(g: &crate::locate::Game) {
    if SHUTTING_DOWN.load(Ordering::Relaxed) {
        return;
    }
    let now = now_ms();
    if now < RUN_NEXT.load(Ordering::Relaxed) {
        return;
    }
    RUN_NEXT.store(now + 1000, Ordering::Relaxed);
    *RUN_GAME.lock().unwrap_or_else(|e| e.into_inner()) = Some(*g);
    if !is_on(FAST_RUN) {
        restore_run(g);
        return;
    }
    let Ok(ped) = crate::game::player_ped(g) else { return };
    let Some(id) = crate::mem::read::<u32>(ped + 0x9c).filter(|&id| id != 0) else { return };
    let Some(f) = check_ped_component_51(g.base) else { return };
    let res = crate::gamethread::call(move || {
        let comp = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u32) -> u64>(f)(id) };
        if !crate::mem::ptr_ok(comp) {
            return None;
        }
        let at = comp + RUN_MULTIPLIER;
        if !crate::mem::is_writable(at, 4) {
            return None;
        }
        let cur = unsafe { (at as *const f32).read_unaligned() };
        if cur != FAST_RUN_MULT {
            unsafe { (at as *mut f32).write_unaligned(FAST_RUN_MULT) };
        }
        Some((at, cur))
    })
    .flatten();
    let Some((at, cur)) = res else { return };
    let mut held = RUN_HELD.lock().unwrap_or_else(|e| e.into_inner());
    if held.is_none_or(|(a, _)| a != at) {
        *held = Some((at, if cur.is_finite() { cur } else { 1.0 }));
    }
}

pub fn restore_run(g: &crate::locate::Game) {
    let Some((expect_at, old)) = RUN_HELD.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let Ok(ped) = crate::game::player_ped(g) else { return };
    let Some(id) = crate::mem::read::<u32>(ped + 0x9c).filter(|&id| id != 0) else { return };
    let Some(f) = check_ped_component_51(g.base) else { return };
    let val = if old.is_finite() { old.clamp(0.0, 2.0) } else { 1.0 };
    crate::gamethread::call(move || {
        let comp = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u32) -> u64>(f)(id) };
        let at = comp + RUN_MULTIPLIER;
        if crate::mem::ptr_ok(comp) && at == expect_at && crate::mem::is_writable(at, 4) {
            unsafe { (at as *mut f32).write_unaligned(val) };
        }
    });
}

pub fn shutdown() {
    SHUTTING_DOWN.store(true, Ordering::SeqCst);
    FP_STATE.store(FP_OFF, Ordering::SeqCst);
    FP_RESTORE_LEFT.store(0, Ordering::Relaxed);
    AUTO_FPP_HELD.store(false, Ordering::SeqCst);
    AUTO_IN_VEHICLE.store(false, Ordering::SeqCst);
    let g = *RUN_GAME.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(g) = g {
        restore_run(&g);
    }
    let active = ON.swap(0, Ordering::SeqCst) | DONE.swap(0, Ordering::SeqCst);
    let clear_weather = WEATHER.swap(0, Ordering::Relaxed) != 0;
    crate::scriptthread::call(move || {
        crate::positions::release_ground_focus_on_shutdown();
        if CAM.load(Ordering::Relaxed) != 0 {
            cam_off();
        }
        if let Some(old) = FLYING.lock().unwrap_or_else(|e| e.into_inner()).take() {
            hold(old, false);
        }
        if let Some(p) = native(PLAYER_PED_ID, &[]) {
            let ped = [p[0], p[1]];
            let player = native(GET_PLAYER_INDEX, &[]).map_or(0, |r| r[0]);
            let veh = native(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]).map(|r| [r[0], r[1]]).filter(|v| v[0] != 0);
            let c = Ctx { ped, player, veh, proofs: 0 };
            for i in 0..NAMES.len() {
                if active >> i & 1 == 1 {
                    restore(i, &c);
                }
            }
            if crate::jetpack::needs_tick() {
                crate::jetpack::force_restore(ped);
            }
        } else {
            if active >> SLOWMO & 1 == 1 {
                native(SET_TIME_SCALE, &[f(1.0)]);
            }
            if active >> FREEZE & 1 == 1 {
                native(PAUSE_CLOCK, &[0, 0]);
            }
            if active >> FIRST_PERSON & 1 == 1 {
                native(CLEAR_GAMEPLAY_CAM_SCRIPT_STATE, &[]);
                native(SET_GAMEPLAY_CAM_BASE_VIEW_MODE, &[u64::from(saved_view_mode())]);
            }
        }
        if clear_weather {
            release_weather_on_script_thread();
        }
    });
    if active >> FIRST_PERSON & 1 == 1 {
        let _ = crate::gamethread::call(|| request_view(0));
    }
    if active >> NO_BARS & 1 == 1 {
        clear_no_bars();
    }
    hide_hud_off();
    vignette_off();
}

const GET_MELEE_TARGET_FOR_PED: u64 = 0xED68_02C6_E75C_1611;
const HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY: u64 = 0xEEBC_5379_8491_8413;
const GET_ENTITY_HEALTH: u64 = 0x158C_3F08_7DC9_7878;
pub(crate) const SET_ENTITY_VELOCITY: u64 = 0x9169_2E90_E366_4484;
const APPLY_FORCE_TO_ENTITY_CENTER_OF_MASS: u64 = 0xACCB_24C8_CE25_8313;
const PUSH: f32 = 18.0;
const LIFT: f32 = 7.0;
static STRUCK: std::sync::Mutex<([u64; 2], u32)> = std::sync::Mutex::new(([0; 2], 0));

fn strength(c: &Ctx) {
    let Some(t) = native(GET_MELEE_TARGET_FOR_PED, &c.ped).map(|r| [r[0], r[1]]).filter(|&t| exists(t)) else { return };
    let hp = native(GET_ENTITY_HEALTH, &t).map_or(0, |r| r[0] as u32);
    let mut s = STRUCK.lock().unwrap_or_else(|e| e.into_inner());
    let hit = s.0 == t && hp < s.1;
    *s = (t, hp);
    drop(s);
    if !hit || !native(HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY, &[t[0], t[1], c.ped[0], c.ped[1], 1, 1]).is_some_and(|r| r[0] & 0xff != 0) {
        return;
    }
    let (Some(a), Some(b)) = (
        native(GET_ENTITY_COORDS, &[c.ped[0], c.ped[1], 0]).map(|r| vec_of(&r)).filter(|&v| finite3(v)),
        native(GET_ENTITY_COORDS, &[t[0], t[1], 0]).map(|r| vec_of(&r)).filter(|&v| finite3(v)),
    ) else { return };
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let n = dx.hypot(dy).max(0.01);
    let vel = [dx / n * PUSH, dy / n * PUSH, LIFT];
    if !finite3(vel) {
        return;
    }
    let v = crate::scriptthread::v3(vel);
    ent(SET_PED_CAN_RAGDOLL, t, &[1]);
    ent(SET_ENTITY_VELOCITY, t, &v);
    ent(APPLY_FORCE_TO_ENTITY_CENTER_OF_MASS, t, &[1, v[0], v[1], 0, 0, 1, 0]);
}

const SCALEFORM_DRAW: u64 = 0x0538_A130;
const SCALEFORM_DRAW_CODE: Fingerprint<16> = Fingerprint::new("50b216fe925727b9b56e5804d673e3b8aeaf96d16ee2b4e59d976eff277366f2");
const USER_PAUSE_SET: u64 = 0x0222_6A70;
const USER_PAUSE_CODE: Fingerprint<8> = Fingerprint::new("f57713899c094507a531d8d44d8e9d2c5b35754adaeb64c5edbd840e40d99501");
const USER_PAUSE_FLAG: u64 = 0x0744_6279;
const HUD_FLAG_OFF: usize = 0x80;
static HUD_FLAG_PTR: AtomicU64 = AtomicU64::new(0);
static HUD_FAILED: AtomicBool = AtomicBool::new(false);
static HUD_HOOK: Mutex<Option<crate::vmhook::Patch>> = Mutex::new(None);

fn hide_hud_stub(base: u64, t: u64, back: u64, previous: [u8; 8]) -> Vec<u8> {
    let mut c = Vec::with_capacity(HUD_FLAG_OFF + 1);
    // 0x00: mov rax, t + HUD_FLAG_OFF; cmp byte ptr [rax], 0; je +0x10 (.orig)
    c.extend([0x48, 0xb8]);
    c.extend((t + HUD_FLAG_OFF as u64).to_le_bytes());
    c.extend([0x80, 0x38, 0x00, 0x74, 0x10]);
    // 0x0f: mov rax, base + USER_PAUSE_FLAG; cmp byte ptr [rax], 0; jne +0x01 (.orig); ret
    c.extend([0x48, 0xb8]);
    c.extend((base + USER_PAUSE_FLAG).to_le_bytes());
    c.extend([0x80, 0x38, 0x00, 0x75, 0x01, 0xc3]);
    // 0x1f (.orig): original 7-byte prologue + abs jmp back
    c.extend(&previous[..7]);
    c.extend([0xff, 0x25, 0, 0, 0, 0]);
    c.extend(back.to_le_bytes());
    c.resize(HUD_FLAG_OFF, 0xcc);
    c.push(1);
    c
}

fn hide_hud(on: bool) {
    if !on || SHUTTING_DOWN.load(Ordering::Relaxed) {
        return hide_hud_off();
    }
    let mut hook = HUD_HOOK.lock().unwrap_or_else(|e| e.into_inner());
    if hook.is_none() && !HUD_FAILED.load(Ordering::Relaxed) {
        let b = crate::scriptthread::game_base();
        if b == 0 {
            return;
        }
        let site = b + SCALEFORM_DRAW;
        if USER_PAUSE_CODE.read(b + USER_PAUSE_SET).is_some() {
            *hook = crate::vmhook::patch_verified(site, SCALEFORM_DRAW_CODE, |t, back, previous| {
                HUD_FLAG_PTR.store(t + HUD_FLAG_OFF as u64, Ordering::SeqCst);
                hide_hud_stub(b, t, back, previous)
            }, 2);
        }
        if hook.is_some() {
            crate::log!("toggles: hide HUD on (Scaleform draw hooked)");
        } else {
            HUD_FLAG_PTR.store(0, Ordering::SeqCst);
            HUD_FAILED.store(true, Ordering::Relaxed);
            crate::log!("toggles: hide HUD unavailable, unexpected code at {site:#x}");
        }
    }
    let flag = HUD_FLAG_PTR.load(Ordering::SeqCst);
    if flag != 0 {
        unsafe { (flag as *mut u8).write_volatile(1) };
    }
}

pub fn hide_hud_off() {
    let mut hook = HUD_HOOK.lock().unwrap_or_else(|e| e.into_inner());
    let flag = HUD_FLAG_PTR.swap(0, Ordering::SeqCst);
    if flag != 0 {
        unsafe { (flag as *mut u8).write_volatile(0) };
    }
    if let Some(patch) = hook.take() {
        if !patch.restore() {
            crate::log!("toggles: HUD changed or unavailable on removal");
            return;
        }
        crate::log!("toggles: hide HUD off (Scaleform draw restored)");
    }
}
const CREATE_CAMERA: u64 = 0x15B9_93B9_A832_0786;
const DEFAULT_SCRIPTED_CAMERA: u64 = 0x0192_86A9;
const SET_CAM_ACTIVE: u64 = 0x9EC7_FF37_78D6_A435;
const RENDER_SCRIPT_CAMS: u64 = 0x1B6B_D1B0_CCD7_EE98;
const SET_CAM_COORD: u64 = 0x611B_6219_0611_82BE;
const SET_CAM_ROT: u64 = 0xF528_78E6_9C20_597E;
const DESTROY_CAM: u64 = 0x2802_AEBA_B198_1F49;
pub(crate) const SET_FOCUS_POS_AND_VEL: u64 = 0x99BA_BF1D_DA09_1077;
pub(crate) const CLEAR_FOCUS: u64 = 0x1B6C_1041_7933_5083;
const GET_GAMEPLAY_CAM_COORD: u64 = 0xF467_A691_A6AC_DFDF;
static CAM: AtomicU64 = AtomicU64::new(0);
static CAM_AT: std::sync::Mutex<([f32; 3], Option<[u64; 2]>)> = std::sync::Mutex::new(([0.0; 3], None));

fn free_cam(c: &Ctx, first: bool) {
    if dev_off(DEV_CAM) {
        if CAM.load(Ordering::Relaxed) != 0 {
            cam_off();
        }
        return;
    }
    let mut cam = CAM.load(Ordering::Relaxed);
    if first || cam == 0 {
        if cam != 0 {
            cam_off();
        }
        let Some(at) = native(GET_GAMEPLAY_CAM_COORD, &[]).map(|r| vec_of(&r)).filter(|&v| finite3(v)) else { return };
        cam = native(CREATE_CAMERA, &[DEFAULT_SCRIPTED_CAMERA, 0]).map_or(0, |r| r[0] & 0xffff_ffff);
        if cam == 0 || cam == 0xffff_ffff {
            ON.fetch_and(!(1 << FREECAM), Ordering::Relaxed);
            return crate::log!("toggles: free camera not created, turned off");
        }
        CAM.store(cam, Ordering::Relaxed);
        let e = c.veh.unwrap_or(c.ped);
        ent(FREEZE_ENTITY_POSITION, e, &[1]);
        *CAM_AT.lock().unwrap_or_else(|e| e.into_inner()) = (at, Some(e));
        let v = crate::scriptthread::v3(at);
        native(SET_CAM_COORD, &[cam, v[0], v[1], 0]);
        native(SET_CAM_ACTIVE, &[cam, 1]);
        native(RENDER_SCRIPT_CAMS, &[1, 0, 3000, 1, 0, 0]);
        crate::log!("toggles: free camera {cam:#x} at {at:?}");
    }
    static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let now = Instant::now();
    let dt = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace(now).map_or(0.0, |t| (now - t).as_secs_f32()).min(0.1);
    let Some(rot) = native(GET_GAMEPLAY_CAM_ROT, &[2]).map(|r| vec_of(&r)).filter(|&v| finite3(v)) else { return };
    let rv = crate::scriptthread::v3(rot);
    native(SET_CAM_ROT, &[cam, rv[0], rv[1], 2, 0]);
    let mut at = CAM_AT.lock().unwrap_or_else(|e| e.into_inner());
    if !crate::menu::is_open() {
        let [pitch, _, yaw] = rot.map(f32::to_radians);
        let k = |vk: u16| if crate::pressed(vk) { 1.0 } else { 0.0 };
        let (fwd, right, up) = (k(0x57) - k(0x53), k(0x44) - k(0x41), k(0x20) - k(0x11));
        let step = FLY[FLY_SPEED.load(Ordering::Relaxed) as usize % FLY.len()].1 * CAM_SPEED * dt * if crate::pressed(0x10) { 3.0 } else { 1.0 };
        let (f3, r3) = ([yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()], [yaw.cos(), -yaw.sin(), 0.0]);
        let next: [f32; 3] = std::array::from_fn(|i| at.0[i] + step * (f3[i] * fwd + r3[i] * right + if i == 2 { up } else { 0.0 }));
        if finite3(next) {
            at.0 = next;
        }
    }
    if !finite3(at.0) {
        return;
    }
    let v = crate::scriptthread::v3(at.0);
    native(SET_CAM_COORD, &[cam, v[0], v[1], 0]);
    if native(SET_FOCUS_POS_AND_VEL, &[v[0], v[1], 0, 0]).is_some() {
        crate::positions::camera_took_focus();
    }
}

const CAM_SPEED: f32 = 0.33;

fn cam_off() {
    let cam = CAM.swap(0, Ordering::Relaxed);
    if cam != 0 {
        native(RENDER_SCRIPT_CAMS, &[0, 0, 3000, 1, 0, 0]);
        native(SET_CAM_ACTIVE, &[cam, 0]);
        native(DESTROY_CAM, &[cam, 0]);
        native(CLEAR_FOCUS, &[]);
    }
    if let Some(e) = CAM_AT.lock().unwrap_or_else(|e| e.into_inner()).1.take() && exists(e) {
        ent(FREEZE_ENTITY_POSITION, e, &[0]);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn guarded_weather_changes_and_resets_never_touch_the_missions_weather() {
        use super::{APPLIED_WEATHER, GAME_WEATHER, WEATHER, WEATHERS, apply_weather_on_script_thread, release_weather_on_script_thread};
        use crate::worldtime;
        use std::sync::atomic::Ordering::Relaxed;
        let _lock = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let old_guard = worldtime::mission_safe_weather();
        let old_selection = WEATHER.swap(1, Relaxed);
        let old_applied = APPLIED_WEATHER.swap(crate::garage::joaat(WEATHERS[1].1), Relaxed);
        let old_saved = GAME_WEATHER.swap(123, Relaxed);
        worldtime::set_mission_safe_weather(true);
        worldtime::tick_with_mission_state(true);
        assert!(worldtime::weather_yielded());
        assert_eq!(APPLIED_WEATHER.load(Relaxed), 0);
        assert_eq!(GAME_WEATHER.load(Relaxed), 0);

        // A new selection cannot take ownership or replace the saved baseline.
        GAME_WEATHER.store(456, Relaxed);
        WEATHER.store(2, Relaxed);
        apply_weather_on_script_thread(WEATHERS[2].1, true);
        assert_eq!(GAME_WEATHER.load(Relaxed), 456);
        assert_eq!(APPLIED_WEATHER.load(Relaxed), 0);
        WEATHER.store(0, Relaxed);
        apply_weather_on_script_thread("", true);
        release_weather_on_script_thread();
        assert_eq!(GAME_WEATHER.load(Relaxed), 456);
        worldtime::set_mission_safe_weather(false);
        assert!(!worldtime::weather_yielded());
        worldtime::set_mission_safe_weather(old_guard);
        WEATHER.store(old_selection, Relaxed);
        APPLIED_WEATHER.store(old_applied, Relaxed);
        GAME_WEATHER.store(old_saved, Relaxed);
    }

    #[test]
    fn letterbox_scan_finds_only_stores_of_zero() {
        let flag = 0x1400_8012_a29u64;
        let at = 0x1400_3238_f18u64;
        let rel = flag.wrapping_sub(at + 7) as i32;
        let mut buf = vec![0x90u8; 32];
        buf[4..6].copy_from_slice(&[0xc6, 0x05]);
        buf[6..10].copy_from_slice(&rel.to_le_bytes());
        buf[10] = 0;
        buf[16..18].copy_from_slice(&[0xc6, 0x05]);
        buf[18..22].copy_from_slice(&rel.to_le_bytes());
        buf[22] = 1;
        let sites = super::byte_stores_of(&buf, at - 4, flag, 0);
        assert_eq!(sites, vec![at + 6]);
    }

    #[test]
    fn vignette_stub_layout() {
        use super::{PRESETS, SLOT, VIGNETTES};
        let (b, t) = (0x7ff0_0000_0000, 0x7fef_0000_0000);
        let c = super::vignette_stub(b, t, 5);
        let q = |at: usize| u64::from_le_bytes(c[at..at + 8].try_into().unwrap());
        assert_eq!(c[..6], [0x48, 0x83, 0xec, 0x28, 0x48, 0xb8]);
        assert_eq!(q(6), b + 0x052a_9590);
        assert_eq!(c[14..18], [0xff, 0xd0, 0x48, 0xb8]);
        assert_eq!(q(18), t + SLOT as u64);
        assert_eq!(c[26..34], [0x48, 0x8b, 0x00, 0x0f, 0x10, 0x00, 0x48, 0xb8]);
        assert_eq!(q(34), b + 0x0ab4_98c8);
        assert_eq!(c[42..52], [0x0f, 0x11, 0x00, 0xb0, 0x01, 0x48, 0x83, 0xc4, 0x28, 0xc3]);
        assert!(c[52..SLOT].iter().all(|&x| x == 0xcc));
        assert_eq!(q(SLOT), t + PRESETS as u64 + 16 * 5);
        assert_eq!(c.len(), PRESETS + 16 * VIGNETTES.len());
        let f = |at: usize| f32::from_le_bytes(c[at..at + 4].try_into().unwrap());
        let pink = PRESETS + 16 * 5;
        assert_eq!((VIGNETTES[5].0, f(pink), f(pink + 12)), ("Pink", 1.0, 0.6));
        assert_eq!((VIGNETTES[1].0, f(PRESETS + 16 + 12)), ("Off", 0.0));
        assert!(c.len() <= 0x1000);
    }

    #[test]
    fn hide_hud_is_session_only() {
        let camera = 1 << super::FIRST_PERSON;
        assert_eq!(super::without_session_modes(camera | (1 << super::HIDE_HUD)), camera);
    }

    #[test]
    fn hide_hud_stub_layout() {
        use super::{HUD_FLAG_OFF, USER_PAUSE_FLAG};
        let (b, t, back) = (0x7ff0_0000_0000u64, 0x7fef_0000_0000u64, 0x7ff0_0538_a137u64);
        let c = super::hide_hud_stub(b, t, back, *b"fixture!");
        let q = |at: usize| u64::from_le_bytes(c[at..at + 8].try_into().unwrap());
        assert_eq!(c[0..2], [0x48, 0xb8]);
        assert_eq!(q(2), t + HUD_FLAG_OFF as u64);
        assert_eq!(c[10..15], [0x80, 0x38, 0x00, 0x74, 0x10]);
        assert_eq!(c[15..17], [0x48, 0xb8]);
        assert_eq!(q(17), b + USER_PAUSE_FLAG);
        assert_eq!(c[25..31], [0x80, 0x38, 0x00, 0x75, 0x01, 0xc3]);
        // .orig starts at 31 (0x1f): 15 + 0x10 == 31, 30 + 0x01 == 31
        assert_eq!(&c[31..38], b"fixture");
        assert_eq!(c[38..44], [0xff, 0x25, 0, 0, 0, 0]);
        assert_eq!(q(44), back);
        assert!(c[52..HUD_FLAG_OFF].iter().all(|&x| x == 0xcc));
        assert_eq!(c[HUD_FLAG_OFF], 1);
        assert_eq!(c.len(), HUD_FLAG_OFF + 1);
    }

    #[test]
    fn auto_fpp_follows_vehicle_edges() {
        use super::auto_fpp_step;
        // Entering with First Person off takes it and remembers the hold.
        assert_eq!(auto_fpp_step(true, false, false, false), (true, false, true));
        // Entering with First Person already on leaves it alone.
        assert_eq!(auto_fpp_step(true, false, true, false), (false, false, false));
        // Leaving gives the camera back only when the toggle owned it.
        assert_eq!(auto_fpp_step(false, true, true, true), (false, true, false));
        assert_eq!(auto_fpp_step(false, true, true, false), (false, false, false));
        // Turning First Person off by hand while driving ends the hold.
        assert_eq!(auto_fpp_step(true, true, false, true), (false, false, false));
        assert_eq!(auto_fpp_step(true, true, true, true), (false, false, true));
        assert_eq!(auto_fpp_step(false, false, false, false), (false, false, false));
    }

    #[test]
    fn fp_restore_holds_third_person_until_camera_leaves_mode_2() {
        use super::{FP_OFF, FP_ON, FP_RESTORE_TICKS, FP_RESTORING, fp_tick_step};
        // Off does nothing; On requests mode 2.
        assert_eq!(fp_tick_step(FP_OFF, 0, Some(0)), (None, FP_OFF, 0, false));
        assert_eq!(fp_tick_step(FP_ON, 0, Some(2)), (Some(2), FP_ON, 0, false));
        // First restore tick always sends request_view(0), even if mode reads 0 already.
        assert_eq!(fp_tick_step(FP_RESTORING, FP_RESTORE_TICKS, Some(0)), (Some(0), FP_RESTORING, FP_RESTORE_TICKS - 1, false));
        // While mode is still 2, keep requesting 0 and counting down.
        assert_eq!(fp_tick_step(FP_RESTORING, FP_RESTORE_TICKS - 1, Some(2)), (Some(0), FP_RESTORING, FP_RESTORE_TICKS - 2, false));
        // Once mode leaves 2 after at least one request_view(0), finish cleanly.
        assert_eq!(fp_tick_step(FP_RESTORING, FP_RESTORE_TICKS - 1, Some(0)), (None, FP_OFF, 0, false));
        // If another layer holds mode 2 until timeout, stop and report timed_out.
        assert_eq!(fp_tick_step(FP_RESTORING, 0, Some(2)), (None, FP_OFF, 0, true));
        // If camera mode is unreadable at timeout, stop without falsely flagging a lock.
        assert_eq!(fp_tick_step(FP_RESTORING, 0, None), (None, FP_OFF, 0, false));
    }
}

pub(crate) fn current_vehicle(g: &Game, nearby: Vec<u64>) -> Option<u64> {
    let g = *g;
    crate::scriptthread::call(move || {
        let ped = native(PLAYER_PED_ID, &[])?;
        let veh = native(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0])?;
        if veh[0] == 0 { return None; }
        nearby.into_iter().find(|&v| crate::spawn::is_live_vehicle(&g, v)
            && crate::scriptthread::handle_of(g.base, v) == [veh[0], veh[1]])
    }).flatten()
}
