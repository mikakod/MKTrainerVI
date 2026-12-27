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
const IS_WEAPON_VALID: u64 = 0xA30C_CB4C_6C83_8EE9;
const IS_PED_CARRYING_WEAPON: u64 = 0x2BD7_4AAD_0D65_E791;
const GET_CURRENT_PED_WEAPON: u64 = 0x465F_E2AB_C578_1BB4;

#[derive(Clone, Copy)]
pub struct Weapon {
    pub base: u32,
    pub preset: u32,
    pub category: &'static str,
    pub group: Option<&'static str>,
    pub name: &'static str,
}

// The upper word of give_one is a complete loadout preset (worldsmith by
// worldsmithh). Passing the catalog's unique part ID there would be incorrect.
pub static WEAPONS: std::sync::LazyLock<Vec<Weapon>> = std::sync::LazyLock::new(|| {
    include_str!("../../resources/shipped/weapons.tsv")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let mut fields = line.split('\t');
            let base = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
            let preset = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
            let category = fields.next().unwrap();
            let group = fields.next().filter(|&s| s != "-");
            let name = fields.next().unwrap();
            Weapon { base, preset, category, group, name }
        })
        .collect()
});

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

fn carried(p: [u64; 2], w: u32) -> Option<bool> {
    native(IS_PED_CARRYING_WEAPON, &[p[0], p[1], u64::from(w)]).map(|r| r[0] & 0xff != 0)
}

/// A single pick leaves other slots alone. Only an explicit, confirmed swap
/// allows the game's remove-on-full behaviour. Never use the drop mode.
pub fn pick(g: &Game, weapon: Weapon, swap: bool) -> String {
    use crate::scriptthread::call;
    use std::time::Duration;
    let Weapon { base, preset, name, .. } = weapon;
    let Some((p, valid, already)) = call(move || {
        let p = me()?;
        let valid = native(IS_WEAPON_VALID, &[u64::from(base)])?[0] & 0xff != 0;
        Some((p, valid, valid && carried(p, base)?))
    }).flatten() else {
        return tr("Player inventory unavailable").into();
    };
    if !valid {
        return format!("{name} · {}", tr("Weapon unavailable"));
    }
    // Checking only the base would skip every variant of an owned weapon.
    if !already || preset != 0 {
        let landing = if swap { 2 << 32 } else { 0 };
        if !crate::people::give_one(g, base, preset, landing).is_some_and(|r| r != 0) {
            return format!("{name} · {}", tr("Request refused or slot full"));
        }
    }
    // The async grant can finish a few frames before the wheel updates.
    for _ in 0..30 {
        let Some(on_wheel) = call(move || (me()? == p).then(|| carried(p, base)).flatten()).flatten() else {
            return tr("Player inventory unavailable").into();
        };
        if on_wheel {
            if crate::scriptthread::call_if_pending(move || {
                if me() != Some(p) { return false; }
                fill_ammo(p, base);
                true
            }) != Some(true) { return tr("Weapon wheel change unconfirmed").into(); }
            crate::people::equip(base);
            // A current-weapon hash identifies the base only, never its preset.
            if preset != 0 {
                return format!("{name} · {}", tr("Base carried, variant unverified"));
            }
            let held = call(move || {
                let mut out = [0u64; 4];
                me() == Some(p) && native(GET_CURRENT_PED_WEAPON, &[p[0], p[1], out.as_mut_ptr() as u64, 0, 0])
                    .is_some_and(|_| out[0] as u32 == base)
            }).unwrap_or(false);
            return format!("{name} · {}", if held { tr("Equipped") } else { tr("On weapon wheel") });
        }
        if !crate::nap(Duration::from_millis(16)) {
            break;
        }
    }
    format!("{name} · {}", tr("Weapon wheel change unconfirmed"))
}

/// Clear long / handgun / melee carry places (classes 1–3), waiting briefly between.
fn clear_places(p: [u64; 2]) -> bool {
    for cls in 1u64..=3 {
        if me() != Some(p) || native(REMOVE_PED_WEAPONS_OF_TYPE, &[p[0], p[1], cls]).is_none()
            || !crate::nap(std::time::Duration::from_millis(80)) {
            return false;
        }
    }
    true
}

fn apply_list(g: &Game, name: &str, weapons: &[u32]) -> String {
    let want: Vec<u32> = weapons.iter().copied().filter(|&w| w != 0).collect();
    if want.is_empty() { return tr("Weapon unavailable").into(); }
    let Some(p) = crate::scriptthread::call(me).flatten() else {
        return tr("no player").into();
    };
    if crate::scriptthread::call_if_pending(move || clear_places(p)) != Some(true)
        || !crate::nap(std::time::Duration::from_millis(200)) {
        return tr("Weapon wheel change unconfirmed").into();
    }
    let mut given = 0;
    for &w in &want {
        match crate::scriptthread::call(move || (me() == Some(p)).then(|| owns(p, w))).flatten() {
            Some(true) => continue,
            Some(false) => {}
            None => return tr("Weapon wheel change unconfirmed").into(),
        }
        // Fit::Keep (last cell 0): equip only where there's room after the clear.
        if crate::people::give_one(g, w, 0, 0).is_some_and(|r| r != 0) {
            given += 1;
            if !crate::nap(std::time::Duration::from_millis(120)) {
                return tr("Weapon wheel change unconfirmed").into();
            }
        }
    }
    if crate::scriptthread::call_if_pending(move || {
        if me() != Some(p) { return false; }
        for &w in &want {
            if owns(p, w) {
                fill_ammo(p, w);
            }
        }
        true
    }) != Some(true) { return tr("Weapon wheel change unconfirmed").into(); }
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

/// Saved loadouts store base IDs only. Ownership alone can include locker items.
fn snapshot_weapons() -> Vec<u32> {
    let mut known: Vec<u32> = PRESETS.iter().flat_map(|(_, w)| w.iter().copied()).chain(crate::people::known_weapon_hashes()).collect();
    for w in WEAPONS.iter().filter(|w| w.preset == 0).map(|w| w.base) {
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
            if carried(p, w).unwrap_or_else(|| owns(p, w)) {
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
    fn empty_loadouts_stop_before_accessing_the_player_or_clearing_slots() {
        let g = crate::locate::Game { base: 0, build: &crate::build::BUILDS[0] };
        for entries in [&[][..], &[0, 0][..]] {
            assert_eq!(super::apply_list(&g, "empty", entries), super::tr("Weapon unavailable"));
        }
    }

    #[test]
    fn unique_presets_have_distinct_ids_and_matching_base_items() {
        use super::WEAPONS;
        use std::collections::HashSet;
        let mut bases = HashSet::new();
        let mut presets = HashSet::new();
        let mut variants = HashSet::new();
        let mut names = HashSet::new();
        for w in WEAPONS.iter() {
            assert_ne!(w.base, 0);
            assert!(!w.name.is_empty() && names.insert(w.name));
            assert_eq!(w.group.is_some(), w.preset != 0);
            if w.preset == 0 {
                assert!(bases.insert(w.base));
            } else {
                assert!(presets.insert(w.preset));
                variants.insert(w.base);
                assert!(WEAPONS.iter().any(|b| b.preset == 0 && b.base == w.base && b.category == w.category));
            }
        }
        assert_eq!((bases.len(), variants.len(), presets.len()), (113, 51, 130));
        let shop = WEAPONS.iter().find(|w| w.preset == 0xF780_CD54).unwrap();
        assert_eq!(shop.base, 0x6370_1876);
        #[cfg(bundled_lists)]
        assert_eq!(shop.name, "The Silver 1922");
        #[cfg(not(bundled_lists))]
        assert_eq!(shop.name, "1922 pistol / shop 1");
    }

    #[test]
    fn presets_are_nonempty() {
        assert!(super::PRESETS.iter().all(|(_, w)| !w.is_empty()));
    }
}
