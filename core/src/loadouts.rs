//! Weapon loadouts: clear body places, then give a preset (no Give All / no drop spam).
//! Adapted from Kerosene weapons loadouts (MIT).

use crate::lang::tr;
use crate::locate::Game;
use crate::log;
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const HAS_PED_GOT_WEAPON: u64 = 0x770B_D743_7213_4FD0;
const GET_PED_AMMO_TYPE_FROM_WEAPON: u64 = 0xCD94_608B_8015_2C74;
const GET_MAX_AMMO: u64 = 0x85DF_36CC_23E9_EDD3;
const SET_PED_AMMO_BY_TYPE: u64 = 0xEE18_9281_A02E_1E0F;
const REMOVE_PED_WEAPONS_OF_TYPE: u64 = 0xEA2B_B989_24C1_1E6C;
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const GET_BEST_PED_WEAPON: u64 = 0x7477_751D_7B7C_1671;

/// Built-in presets (hashes from the game's weapon table; missing ones are skipped).
const PRESETS: [(&str, &[u32]); 4] = [
    (
        "Assault",
        &[0x5DD5_E66D, 0x298D_4E30, 0x5875_B5DC, 0xA96D_4140, 0x4969_611C, 0xC24E_18BF],
    ),
    (
        "Close Quarters",
        &[0x2E40_179C, 0x9B87_7501, 0x5875_B5DC, 0xED6E_6008, 0x517A_B3F0],
    ),
    (
        "Marksman",
        &[0xF6F0_83A9, 0xACBF_3E81, 0x5875_B5DC, 0xA96D_4140, 0x6B99_2EEE, 0x82AC_E2D4],
    ),
    (
        "Heavy",
        &[0xD188_2243, 0x1FEF_3CBD, 0x5875_B5DC, 0x40C2_BFB8, 0x027D_F103, 0x25EA_E03C],
    ),
];

pub static PRESET: AtomicUsize = AtomicUsize::new(0);
static SAVED: Mutex<Vec<(String, Vec<u32>)>> = Mutex::new(Vec::new());
pub static SAVED_SEL: AtomicUsize = AtomicUsize::new(0);
static LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn ped_exists(p: [u64; 2]) -> bool {
    p[0] != 0 && native(DOES_ENTITY_EXIST, &p).is_some_and(|r| r[0] & 0xff != 0)
}

fn me() -> Option<[u64; 2]> {
    native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]]).filter(|&p| ped_exists(p))
}

fn owns(p: [u64; 2], w: u32) -> bool {
    native(HAS_PED_GOT_WEAPON, &[p[0], p[1], u64::from(w), 0xffff_ffff, 0]).is_some_and(|r| r[0] & 0xff != 0)
}

fn fill_ammo(p: [u64; 2], w: u32) {
    let ty = native(GET_PED_AMMO_TYPE_FROM_WEAPON, &[p[0], p[1], u64::from(w)]).map_or(0, |r| r[0] & 0xffff_ffff);
    let mut max = 0u64;
    native(GET_MAX_AMMO, &[p[0], p[1], &raw mut max as u64, u64::from(w)]);
    if ty != 0 && max as u32 as i32 > 0 {
        native(SET_PED_AMMO_BY_TYPE, &[p[0], p[1], ty, max & 0xffff_ffff, 0x4EB1_D11A]);
    }
}

/// Clear long / handgun / melee carry places (classes 1–3), waiting briefly between.
fn clear_places(p: [u64; 2]) {
    for cls in 1u64..=3 {
        native(REMOVE_PED_WEAPONS_OF_TYPE, &[p[0], p[1], cls]);
        let _ = crate::nap(std::time::Duration::from_millis(80));
    }
}

fn apply_list(g: &Game, name: &str, weapons: &[u32]) -> String {
    let Some(p) = crate::scriptthread::call(me).flatten() else {
        return tr("no player").into();
    };
    crate::scriptthread::call(move || clear_places(p));
    let _ = crate::nap(std::time::Duration::from_millis(200));
    let want: Vec<u32> = weapons.iter().copied().filter(|&w| w != 0).collect();
    let mut given = 0;
    for &w in &want {
        if crate::scriptthread::call(move || owns(p, w)).unwrap_or(true) {
            continue;
        }
        // Fit::Keep (last cell 0): equip only where there's room after the clear.
        if crate::people::give_one(g, w, 0, 0).is_some_and(|r| r != 0) {
            given += 1;
            let _ = crate::nap(std::time::Duration::from_millis(120));
        }
    }
    crate::scriptthread::call(move || {
        for &w in &want {
            if owns(p, w) {
                fill_ammo(p, w);
            }
        }
    });
    log!("loadouts: applied {name} ({given} given)");
    format!("{name}: {given} {}", tr("weapons equipped"))
}

pub fn label() -> String {
    let i = PRESET.load(Ordering::Relaxed) % PRESETS.len();
    format!("{}: {}", tr("Weapon Loadout"), tr(PRESETS[i].0))
}

pub fn step(fwd: bool) -> String {
    let n = PRESETS.len();
    let cur = PRESET.load(Ordering::Relaxed) % n;
    let next = if fwd { (cur + 1) % n } else { (cur + n - 1) % n };
    PRESET.store(next, Ordering::Relaxed);
    label()
}

pub fn apply(g: &Game) -> String {
    let i = PRESET.load(Ordering::Relaxed) % PRESETS.len();
    let (name, w) = PRESETS[i];
    apply_list(g, tr(name), w)
}

fn ensure_saved() {
    if LOADED.swap(true, Ordering::Relaxed) {
        return;
    }
    let text = crate::log::beside("loadouts.txt")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let mut v = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, hashes)) = line.split_once('|') else { continue };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let weapons: Vec<u32> = hashes
            .split(',')
            .filter_map(|h| u32::from_str_radix(h.trim().trim_start_matches("0x"), 16).ok())
            .filter(|&w| w != 0)
            .collect();
        if !weapons.is_empty() {
            v.push((name.to_string(), weapons));
        }
    }
    *SAVED.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

fn write_saved() {
    ensure_saved();
    let list = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = String::from("# MKTrainerVI loadouts: name|HASH,HASH,...\n");
    for (name, w) in list.iter() {
        out.push_str(name);
        out.push('|');
        for (i, h) in w.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!("{h:08X}"));
        }
        out.push('\n');
    }
    if let Some(path) = crate::log::beside("loadouts.txt") {
        let _ = std::fs::write(path, out);
    }
}

/// Snapshot carried weapons: presets + Give Weapons tables, plus whatever
/// GET_BEST_PED_WEAPON reports (covers guns outside the known lists).
fn snapshot_weapons() -> Vec<u32> {
    let mut known: Vec<u32> = PRESETS.iter().flat_map(|(_, w)| w.iter().copied()).chain(crate::people::known_weapon_hashes()).collect();
    // Extra hashes that show up in presets / tables but may not be in WEAPONS/LONG.
    for w in [0x298D_4E30u32, 0xA96D_4140, 0x4969_611C, 0x2E40_179C, 0x9B87_7501, 0xED6E_6008, 0x82AC_E2D4, 0xD188_2243, 0x40C2_BFB8, 0x027D_F103, 0x25EA_E03C, 0x5875_B5DC] {
        if !known.contains(&w) {
            known.push(w);
        }
    }
    crate::scriptthread::call(|| {
        let Some(p) = me() else { return Vec::new() };
        let mut out = Vec::new();
        let push = |out: &mut Vec<u32>, w: u32| {
            if w != 0 && !out.contains(&w) {
                out.push(w);
            }
        };
        if let Some(w) = native(GET_BEST_PED_WEAPON, &[p[0], p[1], 0, 1]).map(|r| r[0] as u32).filter(|&w| w != 0) {
            push(&mut out, w);
        }
        for w in known {
            if owns(p, w) {
                push(&mut out, w);
            }
        }
        out
    })
    .unwrap_or_default()
}

pub fn save_current() -> String {
    ensure_saved();
    let weapons = snapshot_weapons();
    if weapons.is_empty() {
        return tr("no weapons to save").into();
    }
    let mut list = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    let name = format!("{} {}", tr("Loadout"), list.len() + 1);
    list.push((name.clone(), weapons));
    drop(list);
    write_saved();
    format!("{} \"{name}\"", tr("saved"))
}

pub fn saved_label() -> String {
    ensure_saved();
    let list = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    if list.is_empty() {
        return format!("{}: {}", tr("Saved Loadout"), tr("none"));
    }
    let i = SAVED_SEL.load(Ordering::Relaxed) % list.len();
    format!("{}: {}", tr("Saved Loadout"), list[i].0)
}

pub fn step_saved(fwd: bool) -> String {
    ensure_saved();
    let n = SAVED.lock().unwrap_or_else(|e| e.into_inner()).len().max(1);
    let cur = SAVED_SEL.load(Ordering::Relaxed) % n;
    let next = if fwd { (cur + 1) % n } else { (cur + n - 1) % n };
    SAVED_SEL.store(next, Ordering::Relaxed);
    saved_label()
}

pub fn apply_saved(g: &Game) -> String {
    ensure_saved();
    let list = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    if list.is_empty() {
        return tr("no saved loadouts (Save What I Carry first)").into();
    }
    let i = SAVED_SEL.load(Ordering::Relaxed) % list.len();
    let (name, w) = (list[i].0.clone(), list[i].1.clone());
    drop(list);
    apply_list(g, &name, &w)
}

#[cfg(test)]
mod tests {
    #[test]
    fn presets_are_nonempty() {
        assert!(super::PRESETS.iter().all(|(_, w)| !w.is_empty()));
    }
}
