//! Weapon loadouts: clear body places, then give a preset (no Give All / no drop spam).
//! Adapted from Kerosene weapons loadouts (MIT).

use crate::lang::tr;
use crate::locate::Game;
use crate::log;
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const GET_PED_AMMO_TYPE_FROM_WEAPON: u64 = 0xCD94_608B_8015_2C74;
const GET_PED_AMMO_BY_TYPE: u64 = 0xAA86_B93E_C62D_DFCE;
const GET_MAX_AMMO: u64 = 0x85DF_36CC_23E9_EDD3;
const SET_PED_AMMO_BY_TYPE: u64 = 0xEE18_9281_A02E_1E0F;
const REMOVE_PED_WEAPONS_OF_TYPE: u64 = 0xEA2B_B989_24C1_1E6C;
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const GET_BEST_PED_WEAPON: u64 = 0x7477_751D_7B7C_1671;
const IS_WEAPON_VALID: u64 = 0xA30C_CB4C_6C83_8EE9;
const IS_PED_CARRYING_WEAPON: u64 = 0x2BD7_4AAD_0D65_E791;
const GET_CURRENT_PED_WEAPON: u64 = 0x465F_E2AB_C578_1BB4;
// Kerosene's unarmed selection and the conventional weapon_unarmed name hash
// both mean empty hands. Neither should become a carried item during undo.
fn is_loadout_weapon(id: u32) -> bool {
    !matches!(id, 0 | 0x5595_784F | 0xA271_9263)
}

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct LoadoutSnapshot {
    ped: [u64; 2],
    weapons: Vec<u32>,
    ammo: Vec<(u32, u32)>,
    equipped: Option<u32>,
}

static LAST_LOADOUT: Mutex<Option<LoadoutSnapshot>> = Mutex::new(None);

fn ped_exists(p: [u64; 2]) -> bool {
    p[0] != 0 && native(DOES_ENTITY_EXIST, &p).is_some_and(|r| r[0] & 0xff != 0)
}

fn me() -> Option<[u64; 2]> {
    native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]]).filter(|&p| ped_exists(p))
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
pub fn pick(g: &Game, weapon: Weapon, name: &str, swap: bool) -> String {
    use crate::scriptthread::call;
    use std::time::Duration;
    let Weapon { base, preset, .. } = weapon;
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

fn restore_weapon_ammo(
    nat: &impl Fn(u64, &[u64]) -> Option<[u64; 4]>,
    p: [u64; 2],
    w: u32,
    saved_ammo: Option<&[(u32, u32)]>,
    targets: &mut Vec<(u32, u32)>,
) {
    let ty = nat(GET_PED_AMMO_TYPE_FROM_WEAPON, &[p[0], p[1], u64::from(w)])
        .map_or(0, |r| (r[0] & 0xffff_ffff) as u32);
    if ty == 0 || targets.iter().any(|&(seen, _)| seen == ty) {
        return;
    }
    let mut max = 0u64;
    nat(GET_MAX_AMMO, &[p[0], p[1], &raw mut max as u64, u64::from(w)]);
    let max_i32 = max as u32 as i32;
    if max_i32 <= 0 {
        return;
    }
    let target = saved_ammo
        .and_then(|list| list.iter().find_map(|&(t, count)| (t == ty).then_some(count)))
        .map_or(max_i32 as u32, |count| count.min(max_i32 as u32));
    if nat(SET_PED_AMMO_BY_TYPE, &[p[0], p[1], u64::from(ty), u64::from(target), 0x4EB1_D11A]).is_some() {
        targets.push((ty, target));
    }
}

fn known_base_weapons() -> Vec<u32> {
    let mut known: Vec<u32> = PRESETS
        .iter()
        .flat_map(|(_, w)| w.iter().copied())
        .chain(crate::people::known_weapon_hashes())
        .collect();
    for w in WEAPONS.iter().filter(|w| w.preset == 0).map(|w| w.base) {
        if !known.contains(&w) {
            known.push(w);
        }
    }
    known
}

fn capture_loadout_with(
    nat: &impl Fn(u64, &[u64]) -> Option<[u64; 4]>,
    known: &[u32],
) -> Option<LoadoutSnapshot> {
    let p = nat(PLAYER_PED_ID, &[])
        .map(|r| [r[0], r[1]])
        .filter(|&p| p[0] != 0 && nat(DOES_ENTITY_EXIST, &p).is_some_and(|r| r[0] & 0xff != 0))?;
    let mut weapons = Vec::new();
    let push = |out: &mut Vec<u32>, w: u32| {
        if !out.contains(&w) {
            out.push(w);
        }
    };
    // A missing carry query cannot distinguish an empty wheel from locker items.
    let is_carried = |w: u32| {
        nat(IS_PED_CARRYING_WEAPON, &[p[0], p[1], u64::from(w)])
            .map(|r| r[0] & 0xff != 0)
    };
    if let Some(best) = nat(GET_BEST_PED_WEAPON, &[p[0], p[1], 0, 1])
        .map(|r| r[0] as u32)
        .filter(|&w| is_loadout_weapon(w))
        && is_carried(best)?
    {
        push(&mut weapons, best);
    }
    for &w in known {
        if is_loadout_weapon(w) && is_carried(w)? {
            push(&mut weapons, w);
        }
    }
    let mut cur_out = [0u64; 4];
    let held = nat(GET_CURRENT_PED_WEAPON, &[p[0], p[1], cur_out.as_mut_ptr() as u64, 0, 0])
        .map(|_| cur_out[0] as u32)
        .filter(|&w| is_loadout_weapon(w));
    if let Some(w) = held
        && is_carried(w)?
    {
        push(&mut weapons, w);
    }
    let equipped = held.filter(|w| weapons.contains(w));
    let mut ammo = Vec::new();
    for &w in &weapons {
        let ty = nat(GET_PED_AMMO_TYPE_FROM_WEAPON, &[p[0], p[1], u64::from(w)])
            .map_or(0, |r| (r[0] & 0xffff_ffff) as u32);
        if ty == 0 || ammo.iter().any(|&(seen, _)| seen == ty) {
            continue;
        }
        if let Some(count) = nat(GET_PED_AMMO_BY_TYPE, &[p[0], p[1], u64::from(ty)])
            .map(|r| r[0] as u32 as i32)
            .filter(|&c| c >= 0)
        {
            ammo.push((ty, count as u32));
        }
    }
    Some(LoadoutSnapshot { ped: p, weapons, ammo, equipped })
}

fn capture_current_loadout() -> Option<LoadoutSnapshot> {
    let known = known_base_weapons();
    crate::scriptthread::call(move || capture_loadout_with(&native, &known)).flatten()
}

fn store_undo(snapshot: LoadoutSnapshot) {
    *LAST_LOADOUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(snapshot);
}

fn consume_undo(expected: &LoadoutSnapshot) {
    let mut guard = LAST_LOADOUT.lock().unwrap_or_else(|e| e.into_inner());
    if guard.as_ref() == Some(expected) {
        *guard = None;
    }
}

pub fn can_undo() -> bool {
    LAST_LOADOUT.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

pub fn clear_undo() {
    *LAST_LOADOUT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Clear carry places first, then fit each weapon via `Fit::Keep` (never Give All / drop mode).
fn replace_loadout_with(
    weapons: &[u32],
    saved_ammo: Option<&[(u32, u32)]>,
    equipped: Option<u32>,
    mut clear: impl FnMut() -> bool,
    mut has_weapon: impl FnMut(u32) -> Option<bool>,
    mut give_weapon: impl FnMut(u32) -> bool,
    mut pause: impl FnMut(std::time::Duration) -> bool,
    mut apply_ammo: impl FnMut(&[u32], Option<&[(u32, u32)]>) -> bool,
    mut equip_weapon: impl FnMut(u32) -> bool,
) -> Result<usize, &'static str> {
    if !clear() || !pause(std::time::Duration::from_millis(200)) {
        return Err("Weapon wheel change unconfirmed");
    }
    // Presets may contain unavailable weapons. Undo requires every captured item.
    let restoring = saved_ammo.is_some();
    let mut given = 0;
    for &w in weapons {
        match has_weapon(w) {
            Some(true) => continue,
            Some(false) => {}
            None => return Err("Weapon wheel change unconfirmed"),
        }
        if !give_weapon(w) {
            if restoring {
                return Err("Weapon wheel change unconfirmed");
            }
            continue;
        }
        // The script task can finish before the weapon appears on the wheel.
        let mut confirmed = false;
        for attempt in 0..30 {
            if !pause(std::time::Duration::from_millis(if attempt == 0 { 120 } else { 16 })) {
                return Err("Weapon wheel change unconfirmed");
            }
            if has_weapon(w).ok_or("Weapon wheel change unconfirmed")? {
                confirmed = true;
                break;
            }
        }
        if confirmed {
            given += 1;
        } else if restoring {
            return Err("Weapon wheel change unconfirmed");
        }
    }
    if !weapons.is_empty() && !apply_ammo(weapons, saved_ammo) {
        return Err("Weapon wheel change unconfirmed");
    }
    if let Some(w) = equipped
        && (!weapons.contains(&w) || has_weapon(w) != Some(true) || !equip_weapon(w))
    {
        return Err("Weapon wheel change unconfirmed");
    }
    Ok(given)
}

#[derive(Default)]
struct LoadoutChange {
    given: usize,
    ammo_targets: Vec<(u32, u32)>,
}

fn replace_loadout_live(
    g: &Game,
    p: [u64; 2],
    weapons: &[u32],
    saved_ammo: Option<&[(u32, u32)]>,
    equipped: Option<u32>,
) -> Result<LoadoutChange, &'static str> {
    let mut change = LoadoutChange::default();
    change.given = replace_loadout_with(
        weapons,
        saved_ammo,
        equipped,
        || crate::scriptthread::call_if_pending(move || clear_places(p)) == Some(true),
        |w| crate::scriptthread::call(move || (me() == Some(p)).then(|| carried(p, w)).flatten()).flatten(),
        // Fit::Keep (last cell 0): equip only where there's room after the clear.
        |w| crate::people::give_one_for(g, Some(p), w, 0, 0).is_some_and(|r| r != 0),
        crate::nap,
        |list, ammo| {
            let list = list.to_vec();
            let ammo = ammo.map(ToOwned::to_owned);
            let targets = crate::scriptthread::call_if_pending(move || {
                if me() != Some(p) {
                    return None;
                }
                let mut targets = Vec::new();
                for &w in &list {
                    if carried(p, w) == Some(true) {
                        restore_weapon_ammo(&native, p, w, ammo.as_deref(), &mut targets);
                    } else if ammo.is_some() {
                        return None;
                    }
                }
                Some(targets)
            }).flatten();
            let Some(targets) = targets else { return false };
            // Only require readback for captured types. The game can lower the
            // current maximum, so verify the clamped amount actually requested.
            if let Some(saved) = saved_ammo {
                for &(ty, _) in saved {
                    let Some(&target) = targets.iter().find(|&&(seen, _)| seen == ty) else { return false };
                    change.ammo_targets.push(target);
                }
            }
            true
        },
        |w| crate::people::equip_for(Some(p), w).is_some(),
    )?;
    Ok(change)
}

fn apply_list(g: &Game, name: &str, weapons: &[u32]) -> String {
    let want: Vec<u32> = weapons.iter().copied().filter(|&w| w != 0).collect();
    if want.is_empty() { return tr("Weapon unavailable").into(); }
    let Some(prior) = capture_current_loadout() else {
        return tr("Player inventory unavailable").into();
    };
    let p = prior.ped;
    store_undo(prior);
    let given = match replace_loadout_live(g, p, &want, None, None) {
        Ok(change) => change.given,
        Err(why) => return tr(why).into(),
    };
    log!("loadouts: applied {name} ({given} given)");
    format!("{name}: {given} {}", tr("weapons equipped"))
}

fn try_undo(
    snapshot: &LoadoutSnapshot,
    current: [u64; 2],
    restore: impl FnOnce() -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    if current != snapshot.ped {
        return Err("Switch back to the character who changed loadouts");
    }
    restore()?;
    consume_undo(snapshot);
    Ok(())
}

fn wheel_matches(want: &LoadoutSnapshot, actual: &LoadoutSnapshot) -> bool {
    actual.ped == want.ped
        && actual.weapons.len() == want.weapons.len()
        && want.weapons.iter().all(|w| actual.weapons.contains(w))
        && want.ammo.iter().all(|target| actual.ammo.contains(target))
        && want.equipped.is_none_or(|w| actual.equipped == Some(w))
}

pub fn undo_last_loadout(g: &Game) -> String {
    let Some(snapshot) = LAST_LOADOUT.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return tr("No previous loadout to undo").into();
    };
    let Some(p) = crate::scriptthread::call(me).flatten() else {
        return tr("no player").into();
    };
    if let Err(why) = try_undo(&snapshot, p, || {
        let change = replace_loadout_live(g, p, &snapshot.weapons, Some(&snapshot.ammo), snapshot.equipped)?;
        let expected = LoadoutSnapshot { ammo: change.ammo_targets, ..snapshot.clone() };
        // Equipping can lag behind the grant. Also check the empty-wheel case.
        for _ in 0..15 {
            let actual = capture_current_loadout().ok_or("Weapon wheel change unconfirmed")?;
            if wheel_matches(&expected, &actual) {
                return Ok(());
            }
            if actual.ped != p || !crate::nap(std::time::Duration::from_millis(16)) {
                break;
            }
        }
        Err("Weapon wheel change unconfirmed")
    }) {
        return tr(why).into();
    }
    let given = snapshot.weapons.len();
    log!("loadouts: restored previous loadout ({given} on wheel)");
    if snapshot.weapons.is_empty() {
        tr("Previous loadout restored (unarmed)").into()
    } else {
        format!("{}: {given} {}", tr("Previous loadout restored"), tr("weapons equipped"))
    }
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
    capture_current_loadout()
        .map(|snap| snap.weapons)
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
    use super::*;
    use std::cell::RefCell;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn empty_loadouts_stop_before_accessing_the_player_or_clearing_slots() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_undo();
        let g = crate::locate::Game { base: 0, build: &crate::build::BUILDS[0] };
        for entries in [&[][..], &[0, 0][..]] {
            assert_eq!(super::apply_list(&g, "empty", entries), super::tr("Weapon unavailable"));
        }
        assert!(!can_undo());
    }

    #[test]
    fn undo_buffer_lifecycle_and_empty_undo_guard() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_undo();
        assert!(!can_undo());
        let g = crate::locate::Game { base: 0, build: &crate::build::BUILDS[0] };
        assert_eq!(undo_last_loadout(&g), tr("No previous loadout to undo"));

        let first = LoadoutSnapshot {
            ped: [1, 2],
            weapons: vec![0x5DD5_E66D, 0x5875_B5DC],
            ammo: vec![(0x1001, 42)],
            equipped: Some(0x5DD5_E66D),
        };
        let second = LoadoutSnapshot {
            ped: [1, 2],
            weapons: vec![0x2E40_179C],
            ammo: vec![(0x2002, 12)],
            equipped: Some(0x2E40_179C),
        };
        store_undo(first.clone());
        assert!(can_undo());
        // A stale consume must not erase a newer snapshot.
        store_undo(second.clone());
        consume_undo(&first);
        assert!(can_undo());
        consume_undo(&second);
        assert!(!can_undo());

        // Unarmed snapshots are valid undo states and clear_undo removes them cleanly.
        store_undo(LoadoutSnapshot::default());
        assert!(can_undo());
        clear_undo();
        assert!(!can_undo());
    }

    #[test]
    fn capture_loadout_snapshots_carried_weapons_ammo_and_equipped() {
        let ped = [0x1111, 0x2222];
        let rifle = 0x5DD5_E66D;
        let pistol = 0x5875_B5DC;
        let pistol2 = 0x6370_1876;
        let locker_only = 0x2E40_179C;
        let melee = 0x517A_B3F0;
        let nat = |id: u64, args: &[u64]| -> Option<[u64; 4]> {
            match id {
                PLAYER_PED_ID => Some([ped[0], ped[1], 0, 0]),
                DOES_ENTITY_EXIST => Some([1, 0, 0, 0]),
                GET_BEST_PED_WEAPON => Some([u64::from(rifle), 0, 0, 0]),
                IS_PED_CARRYING_WEAPON => {
                    let w = args[2] as u32;
                    let yes = [rifle, pistol, pistol2, melee].contains(&w);
                    Some([u64::from(yes), 0, 0, 0])
                }
                GET_CURRENT_PED_WEAPON => {
                    unsafe { *(args[2] as *mut u64) = u64::from(pistol) };
                    Some([1, 0, 0, 0])
                }
                GET_PED_AMMO_TYPE_FROM_WEAPON => {
                    let ty = match args[2] as u32 {
                        x if x == rifle => 0xAAAA_0001u64,
                        x if x == pistol || x == pistol2 => 0xAAAA_0002u64,
                        _ => 0,
                    };
                    Some([ty, 0, 0, 0])
                }
                GET_PED_AMMO_BY_TYPE => {
                    let count = match args[2] as u32 {
                        0xAAAA_0001 => 95u64,
                        0xAAAA_0002 => 27u64,
                        _ => 0,
                    };
                    Some([count, 0, 0, 0])
                }
                _ => panic!("unexpected native {id:#x}"),
            }
        };
        let snap = capture_loadout_with(&nat, &[pistol, locker_only, pistol2, melee]).unwrap();
        assert_eq!(snap.ped, ped);
        assert_eq!(snap.weapons, vec![rifle, pistol, pistol2, melee]);
        assert_eq!(snap.ammo, vec![(0xAAAA_0001, 95), (0xAAAA_0002, 27)]);
        assert_eq!(snap.equipped, Some(pistol));
    }

    #[test]
    fn capture_loadout_distinguishes_missing_player_from_unarmed() {
        let missing = |id: u64, _: &[u64]| -> Option<[u64; 4]> {
            match id {
                PLAYER_PED_ID => Some([0, 0, 0, 0]),
                _ => None,
            }
        };
        assert!(capture_loadout_with(&missing, &[0x5DD5_E66D]).is_none());

        let unarmed = |id: u64, _: &[u64]| -> Option<[u64; 4]> {
            match id {
                PLAYER_PED_ID => Some([1, 2, 0, 0]),
                DOES_ENTITY_EXIST => Some([1, 0, 0, 0]),
                IS_PED_CARRYING_WEAPON => Some([0, 0, 0, 0]),
                _ => None,
            }
        };
        let snap = capture_loadout_with(&unarmed, &[0x5DD5_E66D]).unwrap();
        assert!(snap.weapons.is_empty());
        assert!(snap.ammo.is_empty());
        assert_eq!(snap.equipped, None);
    }

    #[test]
    fn empty_hands_are_never_queried_as_inventory_during_undo_capture() {
        for empty in [0u64, 0x5595_784F, 0xA271_9263] {
            let nat = |id: u64, args: &[u64]| -> Option<[u64; 4]> {
                match id {
                    PLAYER_PED_ID => Some([1, 2, 0, 0]),
                    DOES_ENTITY_EXIST => Some([1, 0, 0, 0]),
                    GET_BEST_PED_WEAPON => Some([empty, 0, 0, 0]),
                    GET_CURRENT_PED_WEAPON => {
                        unsafe { *(args[2] as *mut u64) = empty };
                        Some([1, 0, 0, 0])
                    }
                    _ => panic!("unexpected inventory query {id:#x} for {empty:#x}"),
                }
            };
            let snap = capture_loadout_with(&nat, &[empty as u32]).unwrap();
            assert_eq!(snap, LoadoutSnapshot { ped: [1, 2], ..Default::default() });
        }
    }

    #[test]
    fn restore_ammo_clamps_saved_count_dedupes_types_and_falls_back_to_max() {
        let ped = [10, 20];
        let writes = RefCell::new(Vec::new());
        let nat = |id: u64, args: &[u64]| -> Option<[u64; 4]> {
            match id {
                GET_PED_AMMO_TYPE_FROM_WEAPON => {
                    let ty = match args[2] as u32 {
                        1 | 2 => 0x100u64,
                        3 => 0x200u64,
                        4 => 0x300u64,
                        _ => 0,
                    };
                    Some([ty, 0, 0, 0])
                }
                GET_MAX_AMMO => {
                    let max = match args[3] as u32 {
                        1 | 2 => 120u64,
                        3 => 60u64,
                        4 => 80u64,
                        _ => 0,
                    };
                    unsafe { *(args[2] as *mut u64) = max };
                    Some([1, 0, 0, 0])
                }
                SET_PED_AMMO_BY_TYPE => {
                    writes.borrow_mut().push((args[2] as u32, args[3] as u32));
                    Some([0; 4])
                }
                _ => panic!("unexpected native {id:#x}"),
            }
        };
        let saved = [(0x100, 45), (0x200, 999)];
        let mut seen = Vec::new();
        for w in [1, 2, 3, 4, 5] {
            restore_weapon_ammo(&nat, ped, w, Some(&saved), &mut seen);
        }
        assert_eq!(seen, *writes.borrow());
        assert_eq!(
            writes.into_inner(),
            vec![
                (0x100, 45),  // restored exact captured count once across weapons 1 & 2
                (0x200, 60),  // clamped to max ammo
                (0x300, 80),  // fell back to max ammo when missing from snapshot
            ]
        );
    }

    #[test]
    fn replace_loadout_always_clears_before_giving_and_supports_unarmed_undo() {
        let log_ops = RefCell::new(Vec::<&'static str>::new());
        let owned = RefCell::new(Vec::<u32>::new());
        let given = replace_loadout_with(
            &[0x1111, 0x2222],
            Some(&[(0xAA, 30)][..]),
            Some(0x2222),
            || {
                log_ops.borrow_mut().push("clear");
                true
            },
            |w| Some(owned.borrow().contains(&w)),
            |w| {
                log_ops.borrow_mut().push("give");
                owned.borrow_mut().push(w);
                true
            },
            |_| true,
            |list, ammo| {
                assert_eq!(list, &[0x1111, 0x2222]);
                assert_eq!(ammo, Some(&[(0xAA, 30)][..]));
                log_ops.borrow_mut().push("ammo");
                true
            },
            |w| {
                assert_eq!(w, 0x2222);
                log_ops.borrow_mut().push("equip");
                true
            },
        )
        .unwrap();
        assert_eq!(given, 2);
        assert_eq!(log_ops.into_inner(), vec!["clear", "give", "give", "ammo", "equip"]);

        // Unarmed undo clears carry places and gives nothing.
        let unarmed_ops = RefCell::new(Vec::<&'static str>::new());
        let given_unarmed = replace_loadout_with(
            &[],
            Some(&[][..]),
            None,
            || {
                unarmed_ops.borrow_mut().push("clear");
                true
            },
            |_| panic!("should not query weapons for unarmed restore"),
            |_| panic!("should not give weapons for unarmed restore"),
            |_| true,
            |_, _| panic!("should not restore ammo for unarmed restore"),
            |_| panic!("should not equip weapon for unarmed restore"),
        )
        .unwrap();
        assert_eq!(given_unarmed, 0);
        assert_eq!(unarmed_ops.into_inner(), vec!["clear"]);

        // Failed clear stops immediately before giving anything.
        let err = replace_loadout_with(
            &[0x1111],
            None,
            None,
            || false,
            |_| panic!("must not check ownership after failed clear"),
            |_| panic!("must not give weapon after failed clear"),
            |_| true,
            |_, _| panic!("must not set ammo after failed clear"),
            |_| panic!("must not equip after failed clear"),
        );
        assert_eq!(err, Err("Weapon wheel change unconfirmed"));
    }

    #[test]
    fn undo_refuses_a_different_character_and_preserves_failed_changes_for_retry() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let a = LoadoutSnapshot {
            ped: [10, 1],
            weapons: vec![42],
            equipped: Some(42),
            ..Default::default()
        };
        store_undo(a.clone());
        assert!(try_undo(&a, [10, 2], || panic!("must not clear another wheel")).is_err());
        assert!(can_undo());
        for (accepted, appears, equipped) in [(false, false, false), (true, false, false), (true, true, false)] {
            let result = try_undo(&a, a.ped, || {
                let granted = std::cell::Cell::new(false);
                replace_loadout_with(
                    &a.weapons, Some(&a.ammo), a.equipped, || true,
                    |_| Some(granted.get() && appears),
                    |_| { granted.set(true); accepted },
                    |_| true, |_, _| true, |_| equipped,
                ).map(|_| ())
            });
            assert_eq!(result, Err("Weapon wheel change unconfirmed"));
            assert!(can_undo());
        }
        assert!(!wheel_matches(&a, &LoadoutSnapshot { equipped: None, ..a.clone() }));
        assert!(!wheel_matches(&a, &LoadoutSnapshot { weapons: vec![], ..a.clone() }));
        assert!(!wheel_matches(&a, &LoadoutSnapshot { ped: [10, 2], ..a.clone() }));
        assert!(wheel_matches(&a, &a));
        assert_eq!(try_undo(&a, a.ped, || Ok(())), Ok(()));
        assert!(!can_undo());
    }

    #[test]
    fn undo_waits_for_ammo_readback_before_consuming_the_snapshot() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved = LoadoutSnapshot { ped: [2, 3], weapons: vec![9], ammo: vec![(1, 60)], equipped: Some(9) };
        store_undo(saved.clone());
        for ammo in [vec![], vec![(1, 0)], vec![(2, 60)], vec![(1, 60)]] {
            let actual = LoadoutSnapshot { ammo, ..saved.clone() };
            let confirmed = actual.ammo == saved.ammo;
            let result = try_undo(&saved, saved.ped, || {
                wheel_matches(&saved, &actual).then_some(()).ok_or("Weapon wheel change unconfirmed")
            });
            assert_eq!(result.is_ok(), confirmed);
            assert_eq!(can_undo(), !confirmed);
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
