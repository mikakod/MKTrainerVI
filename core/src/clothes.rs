//! Clothes catalog browse + Character Look (model outfits) on you or selected NPC.
//! Item IDs based on Kerosene wardrobe research (MIT). Equip uses MetaPed kit paths on nearby NPCs.

use crate::lang::tr;
use crate::locate::Game;
use crate::log;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Item {
    id: u32,
    cat: usize,
    name: String,
    variant: String,
    gender: u8,
}

/// 0 = Any, 1 = Male, 2 = Female (catalog: 0 any, 1 male, 2 female).
pub const GENDERS: [&str; 3] = ["Any", "Male", "Female"];
pub static GENDER: AtomicUsize = AtomicUsize::new(0);
static CAT: AtomicUsize = AtomicUsize::new(0);
static ITEM: AtomicUsize = AtomicUsize::new(0);
static LOOK: AtomicUsize = AtomicUsize::new(0);
static LOOK_LEN: AtomicUsize = AtomicUsize::new(0);
static LOOK_WHO: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn catalog() -> &'static (Vec<String>, Vec<Item>) {
    static DATA: OnceLock<(Vec<String>, Vec<Item>)> = OnceLock::new();
    DATA.get_or_init(|| {
        let text = crate::props::data_text("clothes.catalog.txt").unwrap_or_default();
        let mut cats = Vec::new();
        let mut names = Vec::new();
        let mut items = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("# CATS ") {
                cats = rest.split('|').map(|s| s.to_string()).collect();
                continue;
            }
            if line.starts_with('#') {
                continue;
            }
            // The empty string has a real index (normally zero). Trimming
            // the line turns its "N " marker into "N", which must still count.
            if let Some(n) = line.strip_prefix("N ").or_else(|| (line == "N").then_some("")) {
                names.push(n.to_string());
                continue;
            }
            let mut p = line.split_whitespace();
            let Some(id) = p.next().and_then(|s| u32::from_str_radix(s, 16).ok()) else { continue };
            let Some(cat) = p.next().and_then(|s| s.parse::<usize>().ok()) else { continue };
            let Some(ni) = p.next().and_then(|s| s.parse::<usize>().ok()) else { continue };
            let Some(vi) = p.next().and_then(|s| s.parse::<usize>().ok()) else { continue };
            let gender = p.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
            let name = names.get(ni).cloned().unwrap_or_else(|| format!("{id:08x}"));
            let variant = names.get(vi).cloned().unwrap_or_default();
            items.push(Item { id, cat, name, variant, gender });
        }
        log!("clothes: {} items in {} categories", items.len(), cats.len());
        (cats, items)
    })
}

#[cfg(all(test, feature = "shipped"))]
#[test]
fn wardrobe_preserves_empty_name_index_and_uses_valid_categories() {
    let (categories, items) = catalog();
    assert!(!items.is_empty());
    assert!(items.iter().all(|i| i.id != 0 && i.cat < categories.len()));
    assert!(items[0].variant.is_empty());
    #[cfg(not(bundled_lists))]
    {
        assert_eq!(items[0].name, "White printed tee");
        assert_eq!(items.last().unwrap().name, "Red motocross guard");
        assert!(items.iter().all(|item| item.variant.is_empty()));
    }
}

fn cats() -> &'static [String] {
    &catalog().0
}

fn gender_ok(it: &Item) -> bool {
    let g = GENDER.load(Ordering::Relaxed) % GENDERS.len();
    g == 0 || it.gender == 0 || it.gender as usize == g
}

fn in_cat(c: usize) -> Vec<usize> {
    catalog()
        .1
        .iter()
        .enumerate()
        .filter(|(_, it)| it.cat == c && gender_ok(it))
        .map(|(i, _)| i)
        .collect()
}

pub fn gender_label() -> String {
    let g = GENDER.load(Ordering::Relaxed) % GENDERS.len();
    format!("{}: {}", tr("Gender Filter"), tr(GENDERS[g]))
}

pub fn step_gender(fwd: bool) -> String {
    let n = GENDERS.len();
    let cur = GENDER.load(Ordering::Relaxed) % n;
    let next = if fwd { (cur + 1) % n } else { (cur + n - 1) % n };
    GENDER.store(next, Ordering::Relaxed);
    ITEM.store(0, Ordering::Relaxed);
    gender_label()
}

pub fn cat_label() -> String {
    let c = cats();
    if c.is_empty() {
        return format!("{}: {}", tr("Category"), tr("none"));
    }
    let i = CAT.load(Ordering::Relaxed) % c.len();
    let n = in_cat(i).len();
    format!("{}: {} ({n})", tr("Category"), c[i])
}

pub fn cat_slider() -> (Option<usize>, usize) {
    let n = cats().len();
    if n == 0 {
        (None, 0)
    } else {
        (Some(CAT.load(Ordering::Relaxed) % n), n)
    }
}

pub fn step_cat(fwd: bool) -> String {
    let c = cats();
    if c.is_empty() {
        return cat_label();
    }
    let n = c.len();
    let cur = CAT.load(Ordering::Relaxed) % n;
    let next = if fwd { (cur + 1) % n } else { (cur + n - 1) % n };
    CAT.store(next, Ordering::Relaxed);
    ITEM.store(0, Ordering::Relaxed);
    cat_label()
}

pub fn item_count() -> usize {
    let c = cats();
    if c.is_empty() {
        return 0;
    }
    let ci = CAT.load(Ordering::Relaxed) % c.len();
    in_cat(ci).len()
}

pub fn item_index() -> usize {
    let n = item_count();
    if n == 0 {
        0
    } else {
        ITEM.load(Ordering::Relaxed) % n
    }
}

pub fn item_label() -> String {
    let c = cats();
    if c.is_empty() {
        return format!("{}: {}", tr("Clothing Item"), tr("none"));
    }
    let ci = CAT.load(Ordering::Relaxed) % c.len();
    let idx = in_cat(ci);
    if idx.is_empty() {
        return format!("{}: {}", tr("Clothing Item"), tr("none"));
    }
    let i = ITEM.load(Ordering::Relaxed) % idx.len();
    let it = &catalog().1[idx[i]];
    let label = if it.variant.is_empty() {
        it.name.clone()
    } else {
        format!("{} ({})", it.name, it.variant)
    };
    format!("{}: {} ({}/{})", tr("Clothing Item"), label, i + 1, idx.len())
}

pub fn step_item(fwd: bool) -> String {
    step_item_by(if fwd { 1 } else { -1 })
}

pub fn step_item_by(delta: i32) -> String {
    let c = cats();
    if c.is_empty() {
        return item_label();
    }
    let ci = CAT.load(Ordering::Relaxed) % c.len();
    let idx = in_cat(ci);
    if idx.is_empty() {
        return item_label();
    }
    let n = idx.len() as i32;
    let cur = (ITEM.load(Ordering::Relaxed) % idx.len()) as i32;
    let next = if delta == i32::MIN {
        0
    } else if delta == i32::MAX {
        n - 1
    } else {
        (cur + delta).rem_euclid(n)
    };
    ITEM.store(next as usize, Ordering::Relaxed);
    item_label()
}

/// Wear the selected catalog piece on the nearest / selected NPC (MetaPed kit path).
pub fn wear_on_npc(g: &Game) -> String {
    let c = cats();
    if c.is_empty() {
        return tr("no clothes catalog").into();
    }
    let ci = CAT.load(Ordering::Relaxed) % c.len();
    let idx = in_cat(ci);
    if idx.is_empty() {
        return tr("empty category").into();
    }
    let i = ITEM.load(Ordering::Relaxed) % idx.len();
    let it = &catalog().1[idx[i]];
    // Prefer inspector selection, else nearest within 3 m (outfit::wear_near).
    if let Some(e) = crate::inspector::selected().filter(|&e| crate::people::valid_ped_ptr(e)) {
        let msg = crate::outfit::wear_at(g, e, it.id, 0, 0);
        return format!("{}: {msg}", it.name);
    }
    let msg = crate::outfit::wear_near(g, it.id, 0, 0);
    format!("{}: {msg}", it.name)
}

fn refresh_look_meta(g: &Game) {
    let (who, n) = crate::outfit::look_target(g);
    LOOK_LEN.store(n, Ordering::Relaxed);
    *LOOK_WHO.lock().unwrap_or_else(|e| e.into_inner()) = who;
    if n > 0 {
        LOOK.store(LOOK.load(Ordering::Relaxed) % n, Ordering::Relaxed);
    }
}

/// Cycle a model look (outfit hash list) on you or the selected / nearest NPC.
pub fn look_label() -> String {
    let i = LOOK.load(Ordering::Relaxed);
    let n = LOOK_LEN.load(Ordering::Relaxed);
    let who = LOOK_WHO.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if n > 0 {
        let name = if who.is_empty() { tr("look").to_string() } else { who };
        format!("{}: {name} · {}/{n}", tr("Character Look"), (i % n) + 1)
    } else if who.is_empty() {
        format!("{}: #{}", tr("Character Look"), i + 1)
    } else {
        format!("{}: {who} · #{}", tr("Character Look"), i + 1)
    }
}

pub fn look_slider() -> (usize, usize) {
    let n = LOOK_LEN.load(Ordering::Relaxed).max(1);
    (LOOK.load(Ordering::Relaxed) % n, n)
}

pub fn step_look(fwd: bool) -> String {
    step_look_by(if fwd { 1 } else { -1 })
}

pub fn step_look_by(delta: i32) -> String {
    let n = LOOK_LEN.load(Ordering::Relaxed);
    if n > 0 {
        let cur = LOOK.load(Ordering::Relaxed) % n;
        let next = if delta == i32::MIN {
            0
        } else if delta == i32::MAX {
            n - 1
        } else {
            (cur as i32 + delta).rem_euclid(n as i32) as usize
        };
        LOOK.store(next, Ordering::Relaxed);
    } else {
        let cur = LOOK.load(Ordering::Relaxed);
        let next = if delta == i32::MIN {
            0
        } else if delta <= 0 {
            cur.saturating_sub((-delta) as usize)
        } else {
            cur.wrapping_add(delta as usize)
        };
        LOOK.store(next, Ordering::Relaxed);
    }
    look_label()
}

pub fn apply_look(g: &Game) -> String {
    refresh_look_meta(g);
    // Prefer selected NPC; otherwise next_outfit's nearest-or-refuse-player path.
    if let Some(e) = crate::inspector::selected().filter(|&e| crate::people::valid_ped_ptr(e)) {
        let g2 = *g;
        let nth = LOOK.load(Ordering::Relaxed);
        if let Some(h) = crate::scriptthread::call(move || {
            if !crate::spawn::is_live_ped(&g2, e) || !crate::people::valid_ped_ptr(e) {
                return None;
            }
            let h = crate::scriptthread::handle_of(g2.base, e);
            (h[0] != 0).then_some(h)
        })
        .flatten()
        {
            *crate::people::LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
            let model = crate::people::ped_model_key(e).unwrap_or(0);
            let ok = crate::outfit::wear_outfit(g, h, model, nth);
            let n = LOOK_LEN.load(Ordering::Relaxed).max(1);
            let who = crate::people::name_of(g, model);
            return if ok {
                format!("{}: {who} · {}/{n}", tr("Character Look"), (nth % n) + 1)
            } else {
                format!("{}: {who} · {}/{n} ({})", tr("Character Look"), (nth % n) + 1, tr("not applied"))
            };
        }
    }
    // On player: try model outfit list via next_outfit-style request.
    crate::outfit::player_look(g, LOOK.load(Ordering::Relaxed))
}

/// Refresh look metadata when the Character Look row is shown / stepped with a live game.
pub fn sync_look(g: &Game) -> String {
    refresh_look_meta(g);
    look_label()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    #[test]
    fn module_loads() {
        assert_eq!(super::LOOK.load(Ordering::Relaxed), 0);
        assert_eq!(super::GENDERS.len(), 3);
    }

    #[test]
    fn gender_filter_shrinks_category() {
        let _ = super::catalog();
        if super::cats().is_empty() {
            return;
        }
        super::GENDER.store(0, Ordering::Relaxed);
        let any = super::in_cat(0).len();
        super::GENDER.store(1, Ordering::Relaxed);
        let male = super::in_cat(0).len();
        super::GENDER.store(2, Ordering::Relaxed);
        let female = super::in_cat(0).len();
        super::GENDER.store(0, Ordering::Relaxed);
        assert!(any >= male && any >= female);
    }

    #[test]
    fn step_item_by_wraps() {
        let _ = super::catalog();
        if super::item_count() < 3 {
            return;
        }
        super::ITEM.store(0, Ordering::Relaxed);
        super::step_item_by(2);
        assert_eq!(super::item_index(), 2);
        super::step_item_by(i32::MIN);
        assert_eq!(super::item_index(), 0);
    }
}
