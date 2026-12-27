
use crate::character::{APPLY_INVENTORY_ITEM_TO_PED, OUTFIT_TASK, RELEASE_OUTFIT};
use crate::lang::tr;
use crate::locate::Game;
use crate::mem::read;
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::Mutex;

const MODEL_OUTFITS: u64 = 0x00fb_4c70;
const APPEARANCE: u64 = 0x050a_16e0;
const KIT_DEF: u64 = 0x0006_5fb0;
const PED_TONE: u64 = 0x0399_8b20;
const TONE: u32 = 0x0e56_e910;
const BODY_PART: u32 = 0xfcef_23e3;
const REQUEST_OUTFIT_FROM_PED: u64 = 0x0D70_5C30_D6E4_6F42;
const REQUEST_OUTFIT_FOR_PED_FROM_KIT: u64 = 0xAAB1_DA03_8E5C_18C0;
const GET_EQUIPPED_OUTFIT_FOR_PED: u64 = 0xC876_0534_6745_7493;
const REQUEST_OUTFIT_FROM_MODEL: u64 = 0xF523_2E67_08E8_7849;
const REMOVE_OUTFIT_KIT_FROM_PED: u64 = 0xD91A_A37E_72B9_1618;
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const LAST_NEAR: f32 = 10.0;
const NEAR: f32 = 3.0;

static OFF: Mutex<Vec<([u64; 2], u32, u32)>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn ped_exists(ped: [u64; 2]) -> bool {
    ped[0] != 0 && native(DOES_ENTITY_EXIST, &ped).is_some_and(|r| r[0] & 0xff != 0)
}

fn model_of(e: u64) -> u64 {
    if !crate::people::valid_ped_ptr(e) {
        return 0;
    }
    read::<u64>(e + 0x20).filter(|&m| crate::mem::ptr_ok(m)).and_then(|m| read::<u64>(m + 0x60)).unwrap_or(0)
}

fn outfits(g: &Game, model: u64) -> Vec<u32> {
    if model == 0 {
        return Vec::new();
    }
    let f = g.base + MODEL_OUTFITS;
    crate::gamethread::call(move || unsafe {
        let l = std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(f)(model, 0);
        if !crate::mem::ptr_ok(l) {
            return Vec::new();
        }
        let (Some(n), Some(at)) = (read::<u32>(l + 4), read::<u64>(l + 8).filter(|&a| crate::mem::ptr_ok(a))) else {
            return Vec::new();
        };
        (0..u64::from(n.min(256))).filter_map(|i| read::<u32>(at + i * 0x20)).collect()
    })
    .unwrap_or_default()
}

fn garments(g: &Game, e: u64) -> Vec<(u32, u32)> {
    worn(g, e, false).into_iter().map(|(k, v, _)| (k, v)).collect()
}

fn worn(g: &Game, e: u64, all: bool) -> Vec<(u32, u32, u32)> {
    read_worn(g, e, all, false).unwrap_or_default()
}

// Browsing can tolerate a missing entry. A recovery snapshot cannot.
fn read_worn(g: &Game, e: u64, all: bool, strict: bool) -> Option<Vec<(u32, u32, u32)>> {
    if !crate::people::valid_ped_ptr(e) {
        return None;
    }
    let base = g.base;
    crate::gamethread::call(move || {
        if !crate::people::valid_ped_ptr(e) {
            return None;
        }
        let f = |rva: u64, a: u64, b: u64| unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + rva)(a, b) };
        let comp = f(APPEARANCE, u64::from(read::<u32>(e + 0x9c)?), 0);
        if !crate::mem::ptr_ok(comp) {
            return None;
        }
        let count = read::<i32>(comp + 0x160)?;
        if strict && !(0..=256).contains(&count) {
            return None;
        }
        let entry = |i: u64| {
            let chunk = read::<u64>(comp + 0x168 + (i / 3) * 8).filter(|&c| crate::mem::ptr_ok(c))?;
            let it = read::<u64>(chunk + (i % 3) * 40 + 8).filter(|&c| crate::mem::ptr_ok(c))?;
            let (kit, var) = (read::<u32>(it)?, read::<u32>(it + 4)?);
            let d = f(KIT_DEF, 0, u64::from(kit));
            if !crate::mem::ptr_ok(d) {
                return None;
            }
            Some((kit, var, read::<u32>(d + 0x24)?, read::<u32>(d + 0x1c)?))
        };
        let mut pieces = Vec::new();
        for i in 0..count.clamp(0, 256) as u64 {
            let Some((kit, var, item, tag)) = entry(i) else {
                if strict { return None; }
                continue;
            };
            if all || (item != 0 && tag != BODY_PART) {
                if strict && kit == 0 { return None; }
                pieces.push((kit, var, item));
            }
        }
        Some(pieces)
    }).flatten()
}

type Pieces = Vec<(u32, u32)>;

#[derive(Clone, Copy)]
struct Wearer {
    e: u64,
    ped: [u64; 2],
    model: u64,
}

impl Wearer {
    fn player(g: &Game) -> Option<Self> {
        let (e, ped, _) = target(g, true)?;
        let model = model_of(e);
        (model != 0).then_some(Self { e, ped, model })
    }

    fn current(self, g: &Game) -> bool {
        target(g, true) == Some((self.e, self.ped, true)) && model_of(self.e) == self.model
    }

    fn read(self, g: &Game) -> Option<Pieces> {
        let pieces = read_worn(g, self.e, false, true)?;
        self.current(g).then(|| pieces.into_iter().map(|(k, v, _)| (k, v)).collect())
    }

    fn snapshot(self, g: &Game) -> Option<Pieces> {
        let first = self.read(g)?;
        if first.is_empty() || !crate::nap(std::time::Duration::from_millis(120)) { return None; }
        let second = self.read(g)?;
        same_pieces(&first, &second).then_some(first)
    }

    fn settled(self, g: &Game, expected: &[(u32, u32)], exact: bool) -> Option<Pieces> {
        let mut last = None;
        let result = verify_samples(expected, exact, || {
            if !crate::nap(std::time::Duration::from_millis(180)) { return None; }
            last = self.read(g);
            last.clone()
        });
        if result.is_none() {
            crate::log!("outfit: verification failed, expected {expected:08x?}, last read {last:08x?}");
        }
        result
    }
}

fn contains_pieces(actual: &[(u32, u32)], expected: &[(u32, u32)]) -> bool {
    let mut remaining = actual.to_vec();
    for piece in expected {
        let Some(i) = remaining.iter().position(|p| p == piece) else { return false };
        remaining.swap_remove(i);
    }
    true
}

fn same_pieces(actual: &[(u32, u32)], expected: &[(u32, u32)]) -> bool {
    actual.len() == expected.len() && contains_pieces(actual, expected)
}

// Allow streaming to converge, then require two consecutive stable samples.
fn verify_samples(expected: &[(u32, u32)], exact: bool, mut read: impl FnMut() -> Option<Pieces>) -> Option<Pieces> {
    let mut previous: Option<Pieces> = None;
    for _ in 0..6 {
        let now = read()?;
        if (!exact || now.len() == expected.len()) && contains_pieces(&now, expected) {
            if previous.as_ref().is_some_and(|p| same_pieces(p, &now)) { return Some(now); }
            previous = Some(now);
        } else {
            previous = None;
        }
    }
    None
}

fn target(g: &Game, me_only: bool) -> Option<(u64, [u64; 2], bool)> {
    let me = crate::game::player_ped(g).ok()?;
    let p = crate::game::world_position(me)?;
    let last = *lock(&crate::people::LAST);
    let g_copy = *g;
    let dist = move |e: u64| crate::game::world_position(e).map_or(f32::MAX, |q| (q[0] - p[0]).hypot(q[1] - p[1]));
    crate::scriptthread::call(move || {
        let alive = |h: [u64; 2]| ped_exists(h) && native(0x7736_AFC7_CCE8_2124, &[h[0], h[1], 1]).is_some_and(|r| r[0] & 0xff == 0);
        if !me_only {
            let near = crate::people::peds_near(&g_copy, me, p, 50.0);
            if let Some(l) = last
                && let Some(e) = near.iter().copied().find(|&e| crate::scriptthread::handle_of(g_copy.base, e) == l && dist(e) < LAST_NEAR)
                && alive(l)
            {
                return Some((e, l, false));
            }
            if let Some(e) = near.iter().copied().filter(|&e| dist(e) < NEAR).min_by(|a, b| dist(*a).total_cmp(&dist(*b))) {
                let h = crate::scriptthread::handle_of(g_copy.base, e);
                if alive(h) {
                    return Some((e, h, false));
                }
            }
        }
        let r = native(PLAYER_PED_ID, &[]).filter(|r| ped_exists([r[0], r[1]]))?;
        Some((me, [r[0], r[1]], true))
    })
    .flatten()
}

fn label(g: &Game, e: u64, player: bool) -> String {
    if player { "you".into() } else { crate::people::name_of(g, model_of(e)) }
}

fn put_on(g: &Game, ped: [u64; 2], id: u64, flags: u64, cells: impl FnOnce(u32) -> Vec<u64> + Send + 'static) -> bool {
    let want = || crate::scriptspawn::owns(OUTFIT_TASK);
    let Some((o, thread)) = crate::scriptspawn::run_task(g, want, OUTFIT_TASK, id, cells).filter(|(o, _)| o[0] as u32 != 0) else { return false };
    crate::scriptthread::call_in(thread, want, std::time::Duration::from_secs(5), move || {
        let r = ped_exists(ped) && native(APPLY_INVENTORY_ITEM_TO_PED, &[ped[0], ped[1], o[0], o[1], flags]).is_some_and(|r| r[0] & 0xff != 0);
        native(RELEASE_OUTFIT, &[o[0], o[1]]);
        r
    })
    .is_some_and(|(r, _)| r)
}

pub fn next_outfit(g: &Game) -> String {
    let Some((e, ped, player)) = target(g, false) else { return "nobody".into() };
    if player {
        return "outfits: spawn a person or stand within 3 m of one (yours come from the wardrobe)".into();
    }
    let list = outfits(g, model_of(e));
    if list.len() < 2 {
        return format!("{}: {} outfit(s), nothing to change", label(g, e, false), list.len());
    }
    let now = equipped(ped);
    let i = list.iter().position(|&o| o == now).map_or(0, |i| (i + 1) % list.len());
    let o = u64::from(list[i]);
    lock(&OFF).retain(|x| x.0 != ped);
    let ok = put_on(g, ped, REQUEST_OUTFIT_FROM_PED, 0, move |t| vec![ped[0], ped[1], o, 0, u64::from(t)]);
    format!("{}: outfit {}/{}{}", label(g, e, false), i + 1, list.len(), if ok { "" } else { " (not applied)" })
}

/// Apply look `nth` from the player's (or nearest NPC's) model outfit list.
pub fn player_look(g: &Game, nth: usize) -> String {
    let Some((e, ped, player)) = target(g, true) else { return "nobody".into() };
    let model = model_of(e);
    let list = outfits(g, model);
    if list.is_empty() {
        // Fall back to nearest NPC cycling when the player has no model outfits.
        if player {
            return next_outfit(g);
        }
        return "no looks for this model".into();
    }
    let i = nth % list.len();
    let o = list[i];
    lock(&OFF).retain(|x| x.0 != ped);
    let ok = if player {
        put_on(g, ped, REQUEST_OUTFIT_FROM_MODEL, 0, move |t| vec![model, u64::from(o), 0, u64::from(t)])
    } else {
        put_on(g, ped, REQUEST_OUTFIT_FROM_PED, 0, move |t| vec![ped[0], ped[1], u64::from(o), 0, u64::from(t)])
    };
    format!("{}: look {}/{}{}", label(g, e, player), i + 1, list.len(), if ok { "" } else { " (not applied)" })
}

pub fn wear_outfit(g: &Game, ped: [u64; 2], model: u64, nth: usize) -> bool {
    let list = outfits(g, model);
    if list.is_empty() {
        return false;
    }
    let o = u64::from(list[nth % list.len()]);
    put_on(g, ped, REQUEST_OUTFIT_FROM_PED, 0, move |t| vec![ped[0], ped[1], o, 0, u64::from(t)])
}

/// Model name + outfit count for the selected NPC, nearest ped, or player.
pub fn look_target(g: &Game) -> (String, usize) {
    if let Some(e) = crate::inspector::selected().filter(|&e| crate::people::valid_ped_ptr(e)) {
        let model = model_of(e);
        return (crate::people::name_of(g, model), outfits(g, model).len());
    }
    let Some((e, _, player)) = target(g, true) else {
        return (tr("none").into(), 0);
    };
    let model = model_of(e);
    let name = if player { tr("You").into() } else { crate::people::name_of(g, model) };
    (name, outfits(g, model).len())
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum CrowdAction { All, Next, Restore }

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CrowdPed {
    entity: u64,
    handle: [u64; 2],
    model: u64,
}

impl CrowdPed {
    // Pool slots can be reused while another NPC's outfit streams in.
    fn current(self, g: &Game) -> bool {
        crate::spawn::is_live_ped(g, self.entity)
            && model_of(self.entity) == self.model
            && crate::scriptthread::handle_of(g.base, self.entity) == self.handle
            && ped_exists(self.handle)
    }
}

fn crowd_model(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    !name.is_empty() && !name.starts_with("cs_") && !crate::people::is_minor_name(&name)
}

fn crowd_pieces(worn: &[(u32, u32)], action: CrowdAction) -> Vec<(u32, u32)> {
    worn.iter().rev().copied().take(if action == CrowdAction::Next { 1 } else { worn.len() }).collect()
}

pub(crate) fn crowd(g: &Game, radius: f32, action: CrowdAction) -> String {
    // Keep individual Inspector and bodyguard changes out of the crowd undo list.
    type History = std::collections::HashMap<CrowdPed, Vec<(u32, u32)>>;
    static HISTORY: std::sync::LazyLock<Mutex<History>> = std::sync::LazyLock::new(Mutex::default);
    let Ok(mut history) = HISTORY.try_lock() else { return tr("Crowd Outfits is busy").into() };
    let game = *g;
    let mut count = 0;
    if action == CrowdAction::Restore {
        history.retain(|&ped, pieces| {
            if crate::stopping() {
                return true;
            }
            match crate::scriptthread::call(move || ped.current(&game).then(|| crate::world::ambient_human(ped.handle))) {
                Some(None) => return false,
                Some(Some(true)) => {}
                _ => return true,
            }
            // A partial request can be retried without reapplying successful kits.
            let on = garments(g, ped.entity);
            pieces.retain(|item| !on.contains(item));
            if dress(g, ped.handle, pieces) == pieces.len() {
                count += 1;
                return false;
            }
            true
        });
        return format!("{}: {count}  {}: {}", tr("NPCs restored"), tr("Restore pending"), history.len());
    }

    let Ok(me) = crate::game::player_ped(g) else { return "no player".into() };
    let Some(p) = crate::game::world_position(me) else { return "no player".into() };
    let names: std::collections::HashMap<_, _> = crate::people::models().into_iter().collect();
    let old: Vec<_> = history.keys().copied().collect();
    let Some((stale, targets)) = crate::scriptthread::call(move || {
        let stale: Vec<_> = old.into_iter().filter(|ped| !ped.current(&game)).collect();
        let targets: Vec<_> = crate::people::peds_near(&game, me, p, radius.next_up()).into_iter().filter_map(|entity| {
            let q = crate::game::world_position(entity)?;
            let model = crate::people::ped_model_key(entity)?;
            if (q[0] - p[0]).hypot(q[1] - p[1]).hypot(q[2] - p[2]) > radius
                || !crowd_model(names.get(&model)?) || !crate::people::adult(&game, model)
            {
                return None;
            }
            let handle = crate::scriptthread::handle_of(game.base, entity);
            crate::world::ambient_human(handle).then_some(CrowdPed { entity, handle, model })
        }).collect();
        (stale, targets)
    }) else { return tr("Crowd Outfits is busy").into() };
    for ped in stale {
        history.remove(&ped);
    }
    for ped in targets {
        if crate::stopping() {
            break;
        }
        let pieces = crowd_pieces(&garments(g, ped.entity), action);
        if pieces.is_empty() {
            continue;
        }
        let Some(removed) = crate::scriptthread::call(move || {
            if !ped.current(&game) || !crate::world::ambient_human(ped.handle) {
                return Vec::new();
            }
            let [a, b] = ped.handle;
            pieces.into_iter().filter(|&(kit, _)| native(REMOVE_OUTFIT_KIT_FROM_PED, &[a, b, u64::from(kit)]).is_some()).collect()
        }) else { continue };
        if !removed.is_empty() {
            let saved = history.entry(ped).or_default();
            for item in removed {
                if !saved.contains(&item) {
                    saved.push(item);
                }
            }
            count += 1;
        }
    }
    format!("{}: {count} ({radius:.0} m)", tr("NPCs changed"))
}

#[test]
fn crowd_removal_order_and_exclusions() {
    let worn = [(1, 10), (2, 20), (3, 30)];
    assert_eq!(crowd_pieces(&worn, CrowdAction::Next), [(3, 30)]);
    assert_eq!(crowd_pieces(&worn, CrowdAction::All), [(3, 30), (2, 20), (1, 10)]);
    assert!(crowd_pieces(&[], CrowdAction::Next).is_empty());
    assert!(crowd_model("a_m_m_tourist"));
    assert!(["?", "CS_actor", "a_f_Teen", "child"].iter().all(|n| !crowd_model(n)));
}

pub fn remove_piece(g: &Game) -> String {
    let Some((e, ped, player)) = target(g, false) else { return "nobody".into() };
    if player {
        return NOBODY.into();
    }
    let who = label(g, e, false);
    if !crate::people::adult(g, model_of(e)) {
        return format!("{who}: not for this model");
    }
    let worn = garments(g, e);
    let Some(&(kit, var)) = worn.last() else { return format!("{who}: no clothes left") };
    take_off(ped, kit);
    lock(&OFF).push((ped, kit, var));
    format!("{who}: {} pieces left", worn.len() - 1)
}

const NOBODY: &str = "clothes: spawn a person or stand within 3 m of one";

fn take_off(ped: [u64; 2], kit: u32) {
    crate::scriptthread::call(move || {
        if ped_exists(ped) {
            native(REMOVE_OUTFIT_KIT_FROM_PED, &[ped[0], ped[1], u64::from(kit)]);
        }
    });
}

fn dress(g: &Game, ped: [u64; 2], kits: &[(u32, u32)]) -> usize {
    if kits.is_empty() {
        return 0;
    }
    let want = || crate::scriptspawn::owns(OUTFIT_TASK);
    let reqs = kits.iter().copied().rev().map(|(kit, var)| Box::new(move |t: u32| vec![ped[0], ped[1], u64::from(kit), u64::from(var), 0, u64::from(t)]) as Box<dyn FnOnce(u32) -> Vec<u64> + Send>).collect();
    let (made, thread) = crate::scriptspawn::run_tasks(g, want, OUTFIT_TASK, REQUEST_OUTFIT_FOR_PED_FROM_KIT, reqs);
    let own: Vec<[u64; 2]> = made.into_iter().flatten().filter(|o| o[0] as u32 != 0).collect();
    if own.is_empty() {
        return 0;
    }
    let apply = own.clone();
    let applied = crate::scriptthread::call_in(thread, want, std::time::Duration::from_secs(5), move || {
        let mut n = 0;
        if ped_exists(ped) {
            for x in &apply {
                if native(APPLY_INVENTORY_ITEM_TO_PED, &[ped[0], ped[1], x[0], x[1], 1]).is_some_and(|r| r[0] & 0xff != 0) {
                    n += 1;
                }
            }
        }
        for x in &apply {
            native(RELEASE_OUTFIT, &[x[0], x[1]]);
        }
        n
    });
    match applied {
        Some((n, _)) => n,
        None => {
            release_all(own);
            0
        }
    }
}

pub fn put_back(g: &Game) -> String {
    let Some((e, ped, player)) = target(g, false) else { return "nobody".into() };
    if player {
        return NOBODY.into();
    }
    let mine: Vec<(u32, u32)> = {
        let mut off = lock(&OFF);
        let (mine, rest): (Vec<_>, Vec<_>) = off.drain(..).partition(|x| x.0 == ped);
        *off = rest;
        mine.into_iter().map(|x| (x.1, x.2)).collect()
    };
    let n = dress(g, ped, &mine);
    format!("{}: {n}/{} pieces back on", label(g, e, false), mine.len())
}

fn recovery_file(m: u64) -> Option<std::path::PathBuf> {
    crate::log::beside(&format!("clothes-off-{m:016x}.txt"))
}

static PLAYER_MODEL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn note_player(g: &Game) {
    let Ok(me) = crate::game::player_ped(g) else { return };
    let m = model_of(me);
    if m != 0 {
        PLAYER_MODEL.store(m, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn active() -> bool {
    recovery_file(PLAYER_MODEL.load(std::sync::atomic::Ordering::Relaxed)).is_some_and(|p| p.exists())
}

fn parse_recovery(text: &str) -> Option<Vec<(u32, u32)>> {
    let mut pieces = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with("outfit ") {
            continue;
        }
        let (a, b) = line.split_once(' ')?;
        if a.len() != 8 || b.len() != 8 {
            return None;
        }
        let kit = u32::from_str_radix(a, 16).ok()?;
        if kit == 0 || pieces.len() >= 256 { return None; }
        pieces.push((kit, u32::from_str_radix(b, 16).ok()?));
    }
    (!pieces.is_empty()).then_some(pieces)
}

fn checkpoint(path: &std::path::Path, pieces: &[(u32, u32)]) -> std::io::Result<()> {
    if pieces.is_empty() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    // Preserve the old removal-order format. dress() replays it in reverse.
    let text = pieces.iter().rev().map(|(k, v)| format!("{k:08x} {v:08x}\n")).collect::<String>();
    crate::settings::replace_text(path, &text)
}

fn finish_recovery(path: &std::path::Path, original: &str, applied: usize, verified: bool) -> std::io::Result<bool> {
    let Some(expected) = parse_recovery(original) else { return Ok(false) };
    if !verified || applied != expected.len() || std::fs::read_to_string(path)? != original {
        return Ok(false);
    }
    std::fs::remove_file(path)?;
    Ok(true)
}

#[cfg(test)]
#[test]
fn partial_restore_keeps_the_entire_checkpoint() {
    let dir = std::env::temp_dir().join(format!("mkt-outfit-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("recovery.txt");
    let pieces = vec![(1, 10), (2, 20)];
    checkpoint(&path, &pieces).unwrap();
    let original = std::fs::read_to_string(&path).unwrap();
    let mut replay = parse_recovery(&original).unwrap();
    replay.reverse();
    assert_eq!(replay, pieces);
    assert!(!finish_recovery(&path, &original, 1, true).unwrap());
    assert!(!finish_recovery(&path, &original, 2, false).unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    checkpoint(&path, &pieces[..1]).unwrap();
    assert!(!finish_recovery(&path, &original, 2, true).unwrap());
    checkpoint(&path, &pieces).unwrap();
    assert!(finish_recovery(&path, &original, 2, true).unwrap());
    std::fs::remove_dir(dir).unwrap();
}

#[cfg(test)]
#[test]
fn recovery_requires_a_complete_nonempty_list() {
    assert_eq!(parse_recovery("outfit old\r\n0000000a 00000001\r\n"), Some(vec![(10, 1)]));
    assert_eq!(parse_recovery("outfit old\n"), None);
    assert_eq!(parse_recovery("0000000a 00000001\ninvalid"), None);
    assert_eq!(parse_recovery("0000000a 0000"), None);
    assert_eq!(parse_recovery(""), None);
}

pub fn undress(g: &Game, e: u64, ped: [u64; 2]) -> usize {
    if !crate::people::adult(g, model_of(e)) {
        return 0;
    }
    let worn = garments(g, e);
    let kits: Vec<u32> = worn.iter().rev().map(|x| x.0).collect();
    crate::scriptthread::call(move || {
        if ped_exists(ped) {
            kits.iter().for_each(|&k| {
                native(REMOVE_OUTFIT_KIT_FROM_PED, &[ped[0], ped[1], u64::from(k)]);
            });
        }
    });
    lock(&OFF).extend(worn.iter().rev().map(|&(kit, var)| (ped, kit, var)));
    add_detail(g, e, ped, false);
    worn.len()
}

pub fn dress_back(g: &Game, ped: [u64; 2]) -> usize {
    let mine: Vec<(u32, u32)> = {
        let mut all = lock(&OFF);
        let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|x| x.0 == ped);
        *all = rest;
        mine.into_iter().map(|x| (x.1, x.2)).collect()
    };
    lock(&JOBS).retain(|j| j.0 != ped);
    remove_detail(ped);
    dress(g, ped, &mine)
}

pub fn dress_default(g: &Game, ped: [u64; 2], model: u64) {
    let now = equipped(ped);
    if let Some(&o) = outfits(g, model).first().filter(|_| now == 0) {
        put_on(g, ped, REQUEST_OUTFIT_FROM_PED, 0, move |t| vec![ped[0], ped[1], u64::from(o), 0, u64::from(t)]);
    }
}

pub fn equipped(ped: [u64; 2]) -> u32 {
    crate::scriptthread::call(move || {
        if !ped_exists(ped) {
            return 0;
        }
        native(GET_EQUIPPED_OUTFIT_FOR_PED, &ped).map_or(0, |r| r[0] as u32)
    })
    .unwrap_or(0)
}

pub fn wear_hash(g: &Game, ped: [u64; 2], o: u32) -> bool {
    o != 0 && put_on(g, ped, REQUEST_OUTFIT_FROM_PED, 0, move |t| vec![ped[0], ped[1], u64::from(o), 0, u64::from(t)])
}

fn entity_of(g: &Game, h: [u64; 2]) -> Option<u64> {
    if h[0] == 0 {
        return None;
    }
    let me = crate::game::player_ped(g).ok()?;
    let at = crate::game::world_position(me)?;
    let g_copy = *g;
    crate::scriptthread::call(move || {
        if !ped_exists(h) {
            return None;
        }
        crate::people::peds_near(&g_copy, me, at, 100.0).into_iter().find(|&e| crate::scriptthread::handle_of(g_copy.base, e) == h)
    })
    .flatten()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum ClothesAction {
    Restore,
    Remove,
}

pub(crate) fn clothes_request(restore_only: bool) -> (ClothesAction, u64) {
    let model = PLAYER_MODEL.load(std::sync::atomic::Ordering::Relaxed);
    let pending = recovery_file(model).is_some_and(|p| p.exists());
    (requested_action(restore_only, pending), model)
}

fn requested_action(restore_only: bool, pending: bool) -> ClothesAction {
    if restore_only || pending { ClothesAction::Restore } else { ClothesAction::Remove }
}

#[test]
fn restoration_never_selects_removal() {
    assert_eq!(requested_action(true, false), ClothesAction::Restore);
    assert_eq!(requested_action(true, true), ClothesAction::Restore);
    assert_eq!(requested_action(false, true), ClothesAction::Restore);
    assert_eq!(requested_action(false, false), ClothesAction::Remove);
}

#[test]
fn recovery_requires_stable_exact_variants() {
    let want = vec![(1, 10), (2, 20)];
    let reversed = vec![(2, 20), (1, 10)];
    for wrong in [vec![(1, 10)], vec![(1, 10), (2, 21)], vec![(1, 10), (2, 20), (3, 30)]] {
        assert!(verify_samples(&want, true, || Some(wrong.clone())).is_none());
    }
    assert!(!same_pieces(&want, &[(1, 10), (1, 10)]));
    let mut delayed = [vec![], want.clone(), vec![], reversed, want.clone()].into_iter();
    assert_eq!(verify_samples(&want, true, || delayed.next()), Some(want.clone()));
    let mut interrupted = [Some(want.clone()), None, Some(want.clone()), Some(want.clone())].into_iter();
    assert!(verify_samples(&want, true, || interrupted.next().flatten()).is_none());
    let extra = vec![(1, 10), (2, 20), (3, 30)];
    assert!(verify_samples(&want, false, || Some(extra.clone())).is_some());
}

pub(crate) fn change_clothes(g: &Game, request: (ClothesAction, u64)) -> String {
    static BUSY: Mutex<()> = Mutex::new(());
    let Ok(_busy) = BUSY.try_lock() else { return "outfit change in progress".into() };
    let Some(player) = Wearer::player(g) else { return "no player".into() };
    let Wearer { e, ped, model } = player;
    let (action, expected_model) = request;
    if model != expected_model { return "player changed; try again".into(); }
    let Some(path) = recovery_file(model) else {
        return "outfit recovery unavailable".into();
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            if action != ClothesAction::Restore { return "recovery pending; restore clothes first".into(); }
            let Some(off) = parse_recovery(&text) else {
                return "invalid outfit recovery file; kept for recovery".into();
            };
            if !player.current(g) { return "player changed; recovery kept".into(); }
            remove_detail(ped);
            if !player.current(g) { return "player changed; recovery kept".into(); }
            let n = dress(g, ped, &off);
            let verified = player.settled(g, &off, true).is_some() && player.current(g);
            crate::log!("outfit: restore pieces {n}/{}, verified={verified}", off.len());
            return match finish_recovery(&path, &text, n, verified) {
                Ok(true) => format!("your clothes: {n}/{} pieces back on", off.len()),
                Ok(false) => format!("recovery kept; restore unconfirmed ({n}/{} applied)", off.len()),
                Err(e) => {
                    crate::log!("outfit: cannot clear {}: {e}", path.display());
                    "clothes restored; could not clear recovery file".into()
                }
            };
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if action == ClothesAction::Restore { return "no outfit recovery file; clothes unchanged".into(); }
        }
        Err(e) => {
            crate::log!("outfit: cannot read {}: {e}", path.display());
            return "could not read outfit recovery file".into();
        }
    }
    let Some(before) = player.snapshot(g) else { return tr("Outfit unavailable").into() };
    if path.exists() || !player.current(g) { return "outfit changed; try again".into(); }
    if let Err(e) = checkpoint(&path, &before) {
        crate::log!("outfit: cannot save {}: {e}", path.display());
        return "stopped changing clothes; could not save recovery".into();
    }
    crate::log!("outfit: recovery baseline {before:08x?}");
    let Some(worn) = strip_me(g, player) else {
        return "clothing removal interrupted; recovery kept".into();
    };
    if !player.current(g) { return "player changed; recovery kept".into(); }
    // Lucia and Jason already wear the detail under the clothes. A borrowed body (Mandy, and the same kind of character) does not: the clothes come off and the detail has to be added.
    if crate::swap::is_borrowed() {
        add_detail(g, e, ped, true);
    }
    crate::log!("outfit: {} pieces off you {worn:08x?}", worn.len());
    format!("your clothes: {} pieces off", worn.len())
}

fn removed(ped: [u64; 2], kit: u32) -> bool {
    crate::scriptthread::call(move || {
        if !ped_exists(ped) {
            return false;
        }
        native(REMOVE_OUTFIT_KIT_FROM_PED, &[ped[0], ped[1], u64::from(kit)]);
        true
    })
    .unwrap_or(false)
}

fn strip_me(g: &Game, player: Wearer) -> Option<Pieces> {
    let Wearer { e, ped, .. } = player;
    // One kit per script tick. Taking the whole outfit off in one burst wedges the script thread, and the menu then sits on "working...".
    let mut off: Vec<(u32, u32)> = Vec::new();
    for pass in 0..2 {
        if pass == 1 && !crate::nap(std::time::Duration::from_millis(400)) {
            return None;
        }
        let mut tried: Vec<(u32, u32)> = Vec::new();
        for _ in 0..48 {
            let worn = player.read(g)?;
            if worn.is_empty() {
                break;
            }
            if pass == 1 && tried.is_empty() {
                crate::log!("outfit: still on you after the first pass: {worn:08x?}");
            }
            let Some(&(kit, var)) = worn.iter().rev().find(|w| !tried.contains(w)) else { break };
            tried.push((kit, var));
            // The baseline stays immutable even if a layer disappears with another.
            if !removed(ped, kit) {
                crate::log!("outfit: could not remove {kit:08x}, stopped");
                return None;
            }
            if !off.contains(&(kit, var)) { off.push((kit, var)); }
            if !crate::nap(std::time::Duration::from_millis(40)) {
                return None;
            }
        }
    }
    let left: Vec<(u32, u32, u32)> = worn(g, e, true).into_iter().filter(|x| x.2 != 0).collect();
    let left_g = player.read(g)?;
    if !left_g.is_empty() {
        crate::log!("outfit: garments still on you after two passes: {left_g:08x?}");
    }
    crate::log!("outfit: kits with an item left on you (body parts): {left:08x?}");
    Some(off)
}

pub fn undress_again(g: &Game) {
    let Some(player) = Wearer::player(g) else { return };
    let Wearer { e, ped, .. } = player;
    let Some(worn) = strip_me(g, player) else { return };
    if crate::swap::is_borrowed() {
        add_detail(g, e, ped, true);
    }
    crate::log!("outfit: {} pieces off you again after the game dressed you", worn.len());
}

static GUARDS_BARE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn guards_bare() -> bool {
    GUARDS_BARE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn toggle_guards(g: &Game) -> String {
    let bare = !GUARDS_BARE.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
    let mut n = 0;
    for h in crate::people::guards() {
        if bare {
            n += entity_of(g, h).map_or(0, |e| undress(g, e, h));
        } else {
            n += dress_back(g, h);
        }
    }
    format!("bodyguards: {n} pieces {}", if bare { "off" } else { "back on" })
}

pub fn new_guard(g: &Game, h: [u64; 2]) {
    if guards_bare() && let Some(e) = entity_of(g, h) {
        undress(g, e, h);
    }
}

pub fn worn_dump(g: &Game, me: bool) -> String {
    let Some((e, _, player)) = target(g, me) else { return "nobody".into() };
    let l = worn(g, e, true);
    format!("{} ({:016x}): {} kits: {}", label(g, e, player), model_of(e), l.len(), l.iter().map(|(k, v, i)| format!("{k:08x}:{v:08x}:{i:08x}")).collect::<Vec<_>>().join(" "))
}

pub fn wear_near(g: &Game, kit: u32, var: u32, flags: u64) -> String {
    let Some((_, ped, player)) = target(g, false) else { return "nobody near".into() };
    if player {
        return "nearest is the player: use wear".into();
    }
    let ok = put_on(g, ped, REQUEST_OUTFIT_FOR_PED_FROM_KIT, flags, move |t| vec![ped[0], ped[1], u64::from(kit), u64::from(var), 0, u64::from(t)]);
    format!("{} on (flags {flags})", u8::from(ok))
}

pub fn near(g: &Game, what: &str, kit: u32) -> String {
    let Some((e, ped, false)) = target(g, false) else { return "nobody near".into() };
    match what {
        "undress" => format!("{} off, detail {:08x?}", undress(g, e, ped), lock(&ADDED).iter().filter(|x| x.0 == ped).map(|x| x.1).collect::<Vec<_>>()),
        "dress" => format!("{} back on", dress_back(g, ped)),
        _ => {
            take_off(ped, kit);
            "ok".into()
        }
    }
}

pub fn guard_entities(g: &Game) -> String {
    crate::people::guards().iter().map(|&h| entity_of(g, h).map_or("?".into(), |e| format!("{e:x} tone {:08x} {} kits", tone(g, e), worn(g, e, true).len()))).collect::<Vec<_>>().join("; ")
}

pub fn reown(g: &Game, i: usize, flags: u64) -> String {
    let Some(&h) = crate::people::guards().get(i) else { return "no such guard".into() };
    let Some(e) = entity_of(g, h) else { return "guard not near".into() };
    let list = outfits(g, model_of(e));
    crate::log!("outfit: guard {i} equipped {:08x}, model outfits {list:08x?}", equipped(h));
    let o = list.first().copied().unwrap_or(0);
    let ok = o != 0 && put_on(g, h, REQUEST_OUTFIT_FROM_PED, flags, move |t| vec![h[0], h[1], u64::from(o), 0, u64::from(t)]);
    format!("guard {i}: outfit {o:08x} flags {flags}: {ok}")
}

pub fn plain_guard(i: usize) -> String {
    let Some(&h) = crate::people::guards().get(i) else { return "no such guard".into() };
    let mut all = lock(&ADDED);
    let mine: Vec<u32> = all.iter().filter(|x| x.0 == h).map(|x| x.1).collect();
    all.retain(|x| x.0 != h);
    drop(all);
    mine.iter().for_each(|&k| take_off(h, k));
    format!("guard {i}: {:08x?} off", mine)
}

pub fn detail_guard(g: &Game, i: usize) -> String {
    let Some(&h) = crate::people::guards().get(i) else { return "no such guard".into() };
    let Some(e) = entity_of(g, h) else { return "guard not near".into() };
    add_detail(g, e, h, false);
    format!("guard {i}: {:08x?}", lock(&ADDED).iter().filter(|x| x.0 == h).map(|x| x.1).collect::<Vec<_>>())
}

pub fn wear_at(g: &Game, e: u64, kit: u32, var: u32, flags: u64) -> String {
    if !crate::people::valid_ped_ptr(e) {
        return "invalid ped".into();
    }
    let base = g.base;
    let Some(ped) = crate::scriptthread::call(move || {
        crate::people::valid_ped_ptr(e).then(|| crate::scriptthread::handle_of(base, e)).filter(|&p| ped_exists(p))
    })
    .flatten() else {
        return "no handle".into();
    };
    if kit == 0 {
        return "usage".into();
    }
    if flags == 0xff {
        take_off(ped, kit);
        return "off".into();
    }
    let ok = put_on(g, ped, REQUEST_OUTFIT_FOR_PED_FROM_KIT, flags, move |t| vec![ped[0], ped[1], u64::from(kit), u64::from(var), 0, u64::from(t)]);
    format!("{} on", u8::from(ok))
}

pub fn strip_at(g: &Game, e: u64, on: bool) -> String {
    if !crate::people::valid_ped_ptr(e) {
        return "invalid ped".into();
    }
    let base = g.base;
    let Some(ped) = crate::scriptthread::call(move || {
        crate::people::valid_ped_ptr(e).then(|| crate::scriptthread::handle_of(base, e)).filter(|&p| ped_exists(p))
    })
    .flatten() else {
        return "no handle".into();
    };
    if on {
        return format!("{} back on", dress_back(g, ped));
    }
    let n = undress(g, e, ped);
    format!("{n} off, detail {:08x?}", lock(&ADDED).iter().filter(|x| x.0 == ped).map(|x| x.1).collect::<Vec<_>>())
}

fn tone(g: &Game, e: u64) -> u32 {
    if !crate::people::valid_ped_ptr(e) {
        return 0;
    }
    let base = g.base;
    crate::gamethread::call(move || {
        if !crate::people::valid_ped_ptr(e) {
            return None;
        }
        let comp = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + APPEARANCE)(u64::from(read::<u32>(e + 0x9c)?), 0) };
        if !crate::mem::ptr_ok(comp) {
            return None;
        }
        let mut out = 0u32;
        unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, *mut u32)>(base + PED_TONE)(comp, &mut out) };
        Some(out)
    })
    .flatten()
    .unwrap_or(0)
}

fn kit_tag(d: u64, key: u32) -> u32 {
    if !crate::mem::ptr_ok(d) {
        return 0;
    }
    let (Some(at), Some(n)) = (read::<u64>(d + 0x30).filter(|&a| crate::mem::ptr_ok(a)), read::<u16>(d + 0x38)) else { return 0 };
    (0..u64::from(n.min(16))).find(|i| read::<u32>(at + i * 0x18) == Some(key)).and_then(|i| read::<u64>(at + i * 0x18 + 0x10)).filter(|&p| crate::mem::ptr_ok(p)).and_then(read::<u32>).unwrap_or(0)
}

pub fn tone_dump(g: &Game, e: u64, kits: &[u32]) -> String {
    let base = g.base;
    let ks = kits.to_vec();
    let kt = crate::gamethread::call(move || ks.iter().map(|&k| {
        let d = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + KIT_DEF)(0, u64::from(k)) };
        (k, if !crate::mem::ptr_ok(d) { u32::MAX } else { kit_tag(d, TONE) })
    }).collect::<Vec<_>>()).unwrap_or_default();
    format!("ped {:08x}; kits {:08x?}", tone(g, e), kt)
}

pub fn wear(g: &Game, kit: u32, var: u32) -> String {
    let Some((_, ped, _)) = target(g, true) else { return "no player".into() };
    format!("{} on", dress(g, ped, &[(kit, var)]))
}

static HELD: Mutex<Vec<(u64, [u64; 2])>> = Mutex::new(Vec::new());

pub fn hold_kits(g: &Game, model: u64) -> bool {
    if lock(&HELD).iter().any(|x| x.0 == model) {
        return true;
    }
    let Some(&o) = outfits(g, model).first() else { return false };
    let want = || crate::scriptspawn::owns(OUTFIT_TASK);
    let Some((h, _)) = crate::scriptspawn::run_task(g, want, OUTFIT_TASK, REQUEST_OUTFIT_FROM_MODEL, move |t| vec![model, u64::from(o), 0, u64::from(t)]).filter(|(h, _)| h[0] as u32 != 0) else { return false };
    lock(&HELD).push((model, h));
    true
}

pub fn release_kits() {
    if !crate::nap(std::time::Duration::ZERO) && let Some(t) = lock(&WORKER).take() {
        let _ = t.join();
    }
    let all: Vec<[u64; 2]> = lock(&HELD).drain(..).map(|x| x.1).collect();
    if !all.is_empty() {
        crate::scriptthread::call_in(0, || crate::scriptspawn::owns(OUTFIT_TASK), std::time::Duration::from_secs(5), move || all.iter().for_each(|o| {
            native(RELEASE_OUTFIT, &[o[0], o[1]]);
        }));
    }
}

const FEMALE_UPPER: u64 = 0x7818_9D04_8620_5147;
const MALE_UPPER: u64 = 0x84f9_e7fa_4e1f_616d;
const BODY_UPPERS: u32 = 0x3817_131d;
const DETAIL: [(u32, u32); 2] = [(0x768f_20fb, 0x560b_fb65), (0xb3ac_d627, 0x0458_b227)];
const BASE: u32 = 0x44e2_1c90;
const DETAIL_MODEL: u64 = 0x0c33_6006_df26_28f4;
type Donors = &'static [(u32, &'static [u64])];
const LOWER: [(u64, u32, Donors); 2] = [
    (FEMALE_UPPER, 0xc8bc_4e01, &[
        (0xbcd9_9747, &[0x7109_55af_aa45_4943, 0x72e5_748e_3c59_fcc6, 0x2c59_73b6_e4bb_3bc7]),
        (0x9311_440f, &[0x7109_55af_aa45_4943, 0x72e5_748e_3c59_fcc6, 0x34f5_b06d_cd02_00dc]),
        (0xa15a_e0a2, &[0x7109_55af_aa45_4943, 0x0c33_6006_df26_28f4, 0xd9db_513d_dd8d_9fab]),
        (0xc68a_aaa9, &[0x0c33_6006_df26_28f4]),
        (0xe9f4_717c, &[0x701b_45ec_e9ee_f895]),
    ]),
    (MALE_UPPER, 0x2a7a_13a4, &[
        (0xbcd9_9747, &[0xeff0_471e_cd97_c00e, 0xa254_0649_56bb_a3ab, 0xb25c_46f6_7532_7090]),
        (0x9311_440f, &[0xeff0_471e_cd97_c00e, 0x1ec7_0c86_25d4_561b, 0x4e94_7d8f_37c7_2613]),
        (0xa15a_e0a2, &[0xeff0_471e_cd97_c00e, 0x1ec7_0c86_25d4_561b, 0x0c33_6006_df26_28f4]),
        (0xe9f4_717c, &[0xeff0_471e_cd97_c00e, 0xa254_0649_56bb_a3ab, 0xaad4_3d8d_f26b_46e4]),
    ]),
];
const BUDGET: std::time::Duration = std::time::Duration::from_secs(3);
static ADDED: Mutex<Vec<([u64; 2], u32)>> = Mutex::new(Vec::new());
static LEARNT: Mutex<Vec<(u64, u32, u32)>> = Mutex::new(Vec::new());

fn parts(g: &Game, e: u64) -> (u64, Vec<(u32, u32, u32, u32)>) {
    if !crate::people::valid_ped_ptr(e) {
        return Default::default();
    }
    let kits: Vec<(u32, u32)> = worn(g, e, true).into_iter().map(|x| (x.0, x.1)).collect();
    let base = g.base;
    crate::gamethread::call(move || {
        let def = |k: u32| unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + KIT_DEF)(0, u64::from(k)) };
        let mut mesh = 0;
        let l = kits.iter().filter_map(|&(k, v)| {
            let d = def(k);
            if !crate::mem::ptr_ok(d) {
                return None;
            }
            let slot = read::<u32>(d + 0x18)?;
            if slot == BODY_UPPERS {
                mesh = read::<u64>(d + 0x10).filter(|&v| crate::mem::ptr_ok(v)).and_then(|v| read::<u64>(v + 8)).unwrap_or(0);
            }
            Some((k, v, slot, kit_tag(d, TONE)))
        }).collect();
        (mesh, l)
    })
    .unwrap_or_default()
}

fn add_detail(g: &Game, e: u64, ped: [u64; 2], lower: bool) {
    let key = model_of(e);
    if !crate::people::adult(g, key) {
        return;
    }
    let (mesh, worn) = parts(g, e);
    let has = |s: u32| worn.iter().any(|x| x.2 == s);
    let female = mesh != MALE_UPPER;
    let mut placed = 0;
    if female && hold_kits(g, DETAIL_MODEL) {
        for (kit, slot) in DETAIL {
            if !has(slot) && dress(g, ped, &[(kit, BASE)]) == 1 {
                lock(&ADDED).push((ped, kit));
                placed += 1;
            }
        }
    }
    // Lucia already has the piece, so this is only reached for a borrowed body. An unmatched mesh uses the female piece.
    let row = LOWER.iter().find(|x| x.0 == mesh).or_else(|| female.then(|| LOWER.iter().find(|x| x.0 == FEMALE_UPPER)).flatten());
    let mut queued = false;
    if lower
        && let Some(&(_, slot, donors)) = row
        && !has(slot)
    {
        mark_bare(ped);
        queue_lower(g, ped, slot, donors);
        queued = true;
    }
    if lower && placed == 0 && !queued && DETAIL.iter().any(|(_, s)| !has(*s)) {
        crate::log!("outfit: could not add body detail, mesh {mesh:016x}");
    }
}

static JOBS: Mutex<Vec<([u64; 2], u32, Donors)>> = Mutex::new(Vec::new());
static WORKER: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
static BARE: Mutex<Vec<[u64; 2]>> = Mutex::new(Vec::new());

fn mark_bare(ped: [u64; 2]) {
    let mut v = lock(&BARE);
    if !v.contains(&ped) {
        v.push(ped);
    }
}

fn still_bare(ped: [u64; 2]) -> bool {
    lock(&BARE).contains(&ped)
}

fn queue_lower(g: &Game, ped: [u64; 2], slot: u32, donors: Donors) {
    {
        let mut jobs = lock(&JOBS);
        jobs.retain(|j| j.0 != ped);
        jobs.push((ped, slot, donors));
    }
    let mut w = lock(&WORKER);
    if w.as_ref().is_some_and(|t| !t.is_finished()) {
        return;
    }
    let g = *g;
    *w = Some(std::thread::spawn(move || {
        loop {
            let job = {
                let mut j = lock(&JOBS);
                if j.is_empty() { None } else { Some(j.remove(0)) }
            };
            let Some((ped, slot, donors)) = job else { break };
            if !crate::nap(std::time::Duration::ZERO) {
                break;
            }
            lower_detail(&g, ped, slot, donors);
        }
    }));
}

fn tags(g: &Game, e: u64) -> Option<(u32, u64, Vec<u8>)> {
    if !crate::people::valid_ped_ptr(e) {
        return None;
    }
    let base = g.base;
    crate::gamethread::call(move || {
        if !crate::people::valid_ped_ptr(e) {
            return None;
        }
        let comp = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + APPEARANCE)(u64::from(read::<u32>(e + 0x9c)?), 0) };
        if !crate::mem::ptr_ok(comp) {
            return None;
        }
        let (n, at) = (read::<u32>(comp + 0x2d0)?, read::<u64>(comp + 0x2d8)?);
        if n == 0 || n > 64 || !crate::mem::ptr_ok(at) {
            return None;
        }
        Some((n, at, crate::mem::read_bytes(at, n as usize * 0x90)?))
    })
    .flatten()
}

fn tag_pairs(t: &(u32, u64, Vec<u8>)) -> Vec<(u32, u32)> {
    let u = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let mut v: Vec<(u32, u32)> = t.2.chunks_exact(0x90).flat_map(|gr| (0..16).filter(|&i| gr[i] < 0x80).map(move |i| (u(gr, 0x10 + i * 8), u(gr, 0x14 + i * 8)))).collect();
    v.sort_unstable();
    v
}

fn set_tags(g: &Game, e: u64, t: &(u32, u64, Vec<u8>)) -> bool {
    if !crate::people::valid_ped_ptr(e) {
        return false;
    }
    let (n, at, bytes) = t.clone();
    let base = g.base;
    crate::gamethread::call(move || {
        if !crate::people::valid_ped_ptr(e) {
            return Some(false);
        }
        let comp = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + APPEARANCE)(u64::from(read::<u32>(e + 0x9c)?), 0) };
        if !crate::mem::ptr_ok(comp) || read::<u32>(comp + 0x2d0)? != n || read::<u64>(comp + 0x2d8)? != at {
            return Some(false);
        }
        if !(1..=64).contains(&n) || bytes.len() != n as usize * 0x90 || !crate::mem::is_writable(at, bytes.len()) {
            return Some(false);
        }
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
        Some(true)
    })
    .flatten()
    .unwrap_or(false)
}

fn lower_detail(g: &Game, ped: [u64; 2], slot: u32, donors: Donors) {
    if !still_bare(ped) {
        return;
    }
    let t0 = std::time::Instant::now();
    let Some(e) = entity_of(g, ped) else { return };
    let tone = tone(g, e);
    let Some(&(_, models)) = donors.iter().find(|d| d.0 == tone) else {
        crate::log!("outfit: no lower piece of tone {tone:08x} known");
        return;
    };
    let before = parts(g, e).1;
    let Some(her_tags) = tags(g, e) else { return };
    if before.is_empty() || before.iter().any(|x| x.2 == slot) {
        return;
    }
    let want = || crate::scriptspawn::owns(OUTFIT_TASK);
    let reqs = before.iter().map(|&(kit, var, _, _)| Box::new(move |t: u32| vec![ped[0], ped[1], u64::from(kit), u64::from(var), 0, u64::from(t)]) as Box<dyn FnOnce(u32) -> Vec<u64> + Send>).collect();
    let mut own: Vec<[u64; 2]> = crate::scriptspawn::run_tasks(g, want, OUTFIT_TASK, REQUEST_OUTFIT_FOR_PED_FROM_KIT, reqs).0.into_iter().flatten().filter(|o| o[0] as u32 != 0).collect();
    let her = equipped(ped);
    let Some((whole, _)) = crate::scriptspawn::run_task(g, want, OUTFIT_TASK, REQUEST_OUTFIT_FROM_PED, move |t| vec![ped[0], ped[1], u64::from(her), 0, u64::from(t)]).filter(|(o, _)| o[0] as u32 != 0) else {
        crate::log!("outfit: lower: her outfit {her:08x} not requested, left out");
        release_all(own);
        return;
    };
    own.insert(0, whole);
    if own.len() < before.len() + 1 {
        crate::log!("outfit: lower: only {}/{} own kits held, left out", own.len(), before.len());
    }
    crate::log!("outfit: lower: {} own kits held in {} ms", own.len(), t0.elapsed().as_millis());
    let t0 = std::time::Instant::now();
    let mut keep = None;
    let mut tries = 0;
    let mut cands: Vec<(u64, u32)> = models.iter().flat_map(|&m| outfits(g, m).into_iter().map(move |o| (m, o))).collect();
    {
        let l = lock(&LEARNT);
        let seen = |c: &(u64, u32), t: u32| l.iter().any(|x| x.0 == c.0 && x.1 == c.1 && x.2 == t);
        cands.retain(|c| seen(c, tone) || !l.iter().any(|x| x.0 == c.0 && x.1 == c.1));
        cands.sort_by_key(|c| !seen(c, tone));
    }
    for (model, o) in cands {
        if !still_bare(ped) || own.len() < before.len() + 1 || t0.elapsed() > BUDGET + std::time::Duration::from_secs(2) || tries > 0 && t0.elapsed() > BUDGET || !crate::nap(std::time::Duration::ZERO) {
            break;
        }
        if entity_of(g, ped) != Some(e) {
            break;
        }
        tries += 1;
        let Some((d, thread)) = crate::scriptspawn::run_task(g, want, OUTFIT_TASK, REQUEST_OUTFIT_FROM_MODEL, move |t| vec![model, u64::from(o), 0, u64::from(t)]).filter(|(d, _)| d[0] as u32 != 0) else { continue };
        let mine = own.clone();
        crate::scriptthread::call_in(thread, want, std::time::Duration::from_secs(5), move || {
            if ped_exists(ped) {
                for x in std::iter::once(d).chain(mine) {
                    native(APPLY_INVENTORY_ITEM_TO_PED, &[ped[0], ped[1], x[0], x[1], 1]);
                }
            }
            native(RELEASE_OUTFIT, &[d[0], d[1]]);
        });
        let mut after = before.clone();
        for _ in 0..12 {
            if entity_of(g, ped) != Some(e) {
                break;
            }
            after = parts(g, e).1;
            if after.iter().any(|x| x.2 == slot) || !crate::nap(std::time::Duration::from_millis(100)) {
                break;
            }
        }
        if entity_of(g, ped) != Some(e) {
            break;
        }
        let piece = after.iter().find(|x| x.2 == slot).copied();
        let got = piece.map_or(0, |x| x.3);
        lock(&LEARNT).push((model, o, got));
        let r = restore(g, e, ped, &before, &her_tags, &own, piece.filter(|x| x.3 == tone).map(|x| x.0));
        crate::log!("outfit: donor {model:016x}/{o:08x} lower {:08x?} tone {got:08x} (hers {tone:08x}), {}", piece.map(|x| x.0), if r.is_some() { "her look kept" } else { "NOT restored" });
        let Some(k) = r else { break };
        keep = k;
        if keep.is_some() {
            break;
        }
    }
    release_all(own);
    crate::log!("outfit: lower {:08x?} after {tries} tries, {} ms", keep, t0.elapsed().as_millis());
    if let Some(k) = keep {
        if still_bare(ped) {
            lock(&ADDED).push((ped, k));
        } else {
            take_off(ped, k);
        }
    }
}

fn release_all(l: Vec<[u64; 2]>) {
    crate::scriptthread::call_in(0, || crate::scriptspawn::owns(OUTFIT_TASK), std::time::Duration::from_secs(5), move || l.iter().for_each(|o| {
        native(RELEASE_OUTFIT, &[o[0], o[1]]);
    }));
}

fn restore(g: &Game, e: u64, ped: [u64; 2], before: &[(u32, u32, u32, u32)], her_tags: &(u32, u64, Vec<u8>), own: &[[u64; 2]], keep: Option<u32>) -> Option<Option<u32>> {
    if !still_bare(ped) {
        return None;
    }
    let mut keep = keep;
    for round in 0..2 {
        if entity_of(g, ped) != Some(e) {
            return None;
        }
        let mine = own.to_vec();
        crate::scriptthread::call_in(0, || crate::scriptspawn::owns(OUTFIT_TASK), std::time::Duration::from_secs(5), move || {
            if ped_exists(ped) {
                mine.iter().for_each(|x| {
                    native(APPLY_INVENTORY_ITEM_TO_PED, &[ped[0], ped[1], x[0], x[1], 1]);
                });
            }
        });
        if !crate::nap(std::time::Duration::from_millis(150)) || entity_of(g, ped) != Some(e) {
            return None;
        }
        let now = parts(g, e).1;
        let new: Vec<u32> = now.iter().map(|x| x.0).filter(|k| Some(*k) != keep && !before.iter().any(|b| b.0 == *k)).collect();
        crate::scriptthread::call(move || {
            if ped_exists(ped) {
                new.iter().for_each(|&k| {
                    native(REMOVE_OUTFIT_KIT_FROM_PED, &[ped[0], ped[1], u64::from(k)]);
                });
            }
        });
        let lost: Vec<(u32, u32)> = before.iter().filter(|b| !now.iter().any(|a| a.0 == b.0 && a.1 == b.1)).map(|b| (b.0, b.1)).collect();
        dress(g, ped, &lost);
        if entity_of(g, ped) != Some(e) {
            return None;
        }
        let tags_back = set_tags(g, e, her_tags);
        if !crate::nap(std::time::Duration::from_millis(150)) || entity_of(g, ped) != Some(e) {
            return None;
        }
        let now = parts(g, e).1;
        let kits_ok = before.iter().all(|b| now.iter().any(|a| a.0 == b.0 && a.1 == b.1)) && now.iter().all(|a| Some(a.0) == keep || before.iter().any(|b| b.0 == a.0));
        let mine = tag_pairs(her_tags);
        let t = tags(g, e).map(|t| tag_pairs(&t)).unwrap_or_default();
        let tags_ok = t == mine;
        if kits_ok && tags_ok {
            return Some(keep);
        }
        crate::log!("outfit: tags now {:08x?} / hers {:08x?}", t.iter().filter(|x| !mine.contains(x)).collect::<Vec<_>>(), mine.iter().filter(|x| !t.contains(x)).collect::<Vec<_>>());
        crate::log!("outfit: lower check failed (round {round}): kits {kits_ok}, tags {tags_ok} (written {tags_back}), {} lost, {} new", lost.len(), now.len());
        keep = None;
    }
    None
}

fn remove_detail(ped: [u64; 2]) {
    lock(&BARE).retain(|p| *p != ped);
    lock(&JOBS).retain(|j| j.0 != ped);
    let mine: Vec<u32> = {
        let mut all = lock(&ADDED);
        let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|x| x.0 == ped);
        *all = rest;
        mine.into_iter().map(|x| x.1).collect()
    };
    for k in mine {
        take_off(ped, k);
    }
    if lock(&ADDED).is_empty() {
        release_kits();
    }
}

// Player only. Never include body parts or modify the inspector target.
pub(crate) fn snapshot_clothes(g: &Game) -> Option<(u64, Vec<(u32, u32)>)> {
    let player = Wearer::player(g)?;
    let model = player.model;
    if recovery_file(model)?.try_exists().ok()? || !crate::people::adult(g, model) { return None; }
    Some((model, player.snapshot(g)?))
}

type SavedClothes = (u64, Vec<(u32, u32)>);
static ORIGINAL: Mutex<Option<SavedClothes>> = Mutex::new(None);

pub(crate) fn restore_original(g: &Game) -> String {
    let Some((model, parts)) = lock(&ORIGINAL).clone() else { return tr("No original outfit saved").into() };
    apply_clothes(g, model, &parts)
}

pub(crate) fn apply_clothes(g: &Game, model: u64, parts: &[(u32,u32)]) -> String {
    let Some(player) = Wearer::player(g) else { return tr("no player").into() };
    if player.model != model || !crate::people::adult(g, model)
        || !recovery_file(model).is_some_and(|p| matches!(p.try_exists(), Ok(false))) {
        return tr("Restore clothes and switch to the saved character first").into();
    }
    let Some(before) = player.snapshot(g) else { return tr("Outfit unavailable").into() };
    {
        let mut original = lock(&ORIGINAL);
        if original.as_ref().is_none_or(|(m, _)| *m != model) {
            *original = Some((model, before.clone()));
        }
    }
    if replace_layers(g, player, &before, parts) {
        return tr("Outfit applied").into();
    }
    // Only undo layers involved in this attempt. Never act on a different player.
    if player.current(g) && replace_layers(g, player, parts, &before) {
        tr("Outfit incomplete, attempted to restore previous clothes").into()
    } else {
        tr("Some clothing layers could not be matched").into()
    }
}

fn replace_layers(g: &Game, player: Wearer, old: &[(u32, u32)], desired: &[(u32, u32)]) -> bool {
    if !player.current(g) { return false; }
    dress(g, player.ped, desired);
    // Verify the replacement before removing any obsolete layers.
    let Some(now) = player.settled(g, desired, false) else { return false };
    if same_pieces(&now, desired) { return true; }
    for &(kit, _) in old {
        if now.iter().any(|p| p.0 == kit) && !desired.iter().any(|p| p.0 == kit) {
            if !player.current(g) { return false; }
            take_off(player.ped, kit);
        }
    }
    player.settled(g, desired, true).is_some()
}
