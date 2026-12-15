//! Named locations from shipped locations.txt (gtadb CC BY 4.0 via Kerosene).

use crate::lang::tr;
use crate::locate::Game;
use crate::log;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Place {
    x: f32,
    y: f32,
    z: f32,
    region: String,
    district: String,
    category: String,
    name: String,
}

pub struct PlaceEntry {
    pub index: usize,
    pub name: String,
    pub region: String,
}

static REGION: AtomicUsize = AtomicUsize::new(0);
static PLACE: AtomicUsize = AtomicUsize::new(0);

fn catalog() -> &'static (Vec<String>, Vec<Place>) {
    static CAT: OnceLock<(Vec<String>, Vec<Place>)> = OnceLock::new();
    CAT.get_or_init(|| {
        let text = crate::props::data_text("locations.txt").unwrap_or_default();
        let mut places = Vec::new();
        let mut regions = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            // id|x|y|z|region|district|category|flags|name|area
            let parts: Vec<&str> = line.split('|').collect();
            if parts.len() < 9 {
                continue;
            }
            let Ok(x) = parts[1].parse::<f32>() else { continue };
            let Ok(y) = parts[2].parse::<f32>() else { continue };
            let z = parts[3].parse::<f32>().unwrap_or(0.0);
            let region = parts[4].trim().to_string();
            if region.is_empty() {
                continue;
            }
            let district = parts[5].trim().to_string();
            let category = parts[6].trim().to_string();
            let mut name = parts[8].trim().to_string();
            if name.starts_with('"') && name.ends_with('"') && name.len() >= 2 {
                name = name[1..name.len() - 1].to_string();
            }
            if name.is_empty() {
                continue;
            }
            if !regions.iter().any(|r| r == &region) {
                regions.push(region.clone());
            }
            places.push(Place { x, y, z, region, district, category, name });
        }
        log!("places: {} locations in {} regions", places.len(), regions.len());
        (regions, places)
    })
}

fn regions() -> &'static [String] {
    &catalog().0
}

fn in_region(r: &str) -> Vec<usize> {
    catalog().1.iter().enumerate().filter(|(_, p)| p.region == r).map(|(i, _)| i).collect()
}

pub fn region_label() -> String {
    let regs = regions();
    if regs.is_empty() {
        return format!("{}: {}", tr("Location Region"), tr("none"));
    }
    let i = REGION.load(Ordering::Relaxed) % regs.len();
    let n = in_region(&regs[i]).len();
    format!("{}: {} ({n})", tr("Location Region"), regs[i])
}

pub fn region_slider() -> (Option<usize>, usize) {
    let n = regions().len();
    if n == 0 {
        (None, 0)
    } else {
        (Some(REGION.load(Ordering::Relaxed) % n), n)
    }
}

pub fn step_region(fwd: bool) -> String {
    let regs = regions();
    if regs.is_empty() {
        return region_label();
    }
    let n = regs.len();
    let cur = REGION.load(Ordering::Relaxed) % n;
    let next = if fwd { (cur + 1) % n } else { (cur + n - 1) % n };
    REGION.store(next, Ordering::Relaxed);
    PLACE.store(0, Ordering::Relaxed);
    region_label()
}

pub fn place_label() -> String {
    let regs = regions();
    if regs.is_empty() {
        return format!("{}: {}", tr("Named Location"), tr("none"));
    }
    let ri = REGION.load(Ordering::Relaxed) % regs.len();
    let idx = in_region(&regs[ri]);
    if idx.is_empty() {
        return format!("{}: {}", tr("Named Location"), tr("none"));
    }
    let i = PLACE.load(Ordering::Relaxed) % idx.len();
    let p = &catalog().1[idx[i]];
    format!("{}: {} ({}/{})", tr("Named Location"), p.name, i + 1, idx.len())
}

pub fn place_count() -> usize {
    let regs = regions();
    if regs.is_empty() {
        return 0;
    }
    let ri = REGION.load(Ordering::Relaxed) % regs.len();
    in_region(&regs[ri]).len()
}

pub fn place_index() -> usize {
    let n = place_count();
    if n == 0 {
        0
    } else {
        PLACE.load(Ordering::Relaxed) % n
    }
}

pub fn step_place(fwd: bool) -> String {
    step_place_by(if fwd { 1 } else { -1 })
}

pub fn step_place_by(delta: i32) -> String {
    let regs = regions();
    if regs.is_empty() {
        return place_label();
    }
    let ri = REGION.load(Ordering::Relaxed) % regs.len();
    let idx = in_region(&regs[ri]);
    if idx.is_empty() {
        return place_label();
    }
    let n = idx.len() as i32;
    let cur = (PLACE.load(Ordering::Relaxed) % idx.len()) as i32;
    let next = if delta == i32::MIN {
        0
    } else if delta == i32::MAX {
        n - 1
    } else {
        (cur + delta).rem_euclid(n)
    };
    PLACE.store(next as usize, Ordering::Relaxed);
    place_label()
}

pub fn entries() -> Vec<PlaceEntry> {
    let (regs, places) = catalog();
    let mut out = Vec::with_capacity(places.len());
    for reg in regs {
        let mut group: Vec<(usize, &Place)> = places
            .iter()
            .enumerate()
            .filter(|(_, p)| p.region == *reg)
            .collect();
        group.sort_by(|a, b| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()));
        for (index, p) in group {
            out.push(PlaceEntry {
                index,
                name: p.name.clone(),
                region: p.region.clone(),
            });
        }
    }
    out
}

pub fn search_meta(idx: usize) -> Option<(&'static str, &'static str)> {
    catalog().1.get(idx).map(|p| (p.district.as_str(), p.category.as_str()))
}

fn teleport_to(g: &Game, p: &Place) -> String {
    let Ok(ped) = crate::game::player_ped(g) else { return tr("no player").into() };
    let (x, y) = (p.x, p.y);
    let z_hint = if p.z.abs() > 0.01 { p.z } else { 200.0 };
    let mut z = crate::spawn::ground_z(g, x, y, z_hint.max(200.0) + 800.0).unwrap_or(z_hint);
    let e = if crate::toggles::in_vehicle() {
        crate::spawn::nearest_vehicle(g, 3.0).unwrap_or(ped)
    } else {
        ped
    };
    if !crate::positions::teleport(g, e, e != ped, [x, y, z + 2.0]) {
        return format!("{}: {}", tr("teleport failed"), p.name);
    }
    let _ = crate::nap(std::time::Duration::from_millis(200));
    if let Some(z2) = crate::spawn::ground_z(g, x, y, z + 80.0) {
        z = z2;
        crate::spawn::teleport(g, e, [x, y, z + 1.2]);
    }
    if e != ped {
        crate::scriptthread::entity_cmd(g.base, e, crate::scriptthread::SET_VEHICLE_ON_GROUND_PROPERLY, &[0, 0, 0]);
    }
    log!("places: went to {} ({x:.0},{y:.0})", p.name);
    format!("{} {}", tr("teleported to"), p.name)
}

pub fn go_index(g: &Game, idx: usize) -> String {
    let Some(p) = catalog().1.get(idx) else {
        return tr("no locations loaded").into();
    };
    teleport_to(g, p)
}

pub fn go(g: &Game) -> String {
    let regs = regions();
    if regs.is_empty() {
        return tr("no locations loaded").into();
    }
    let ri = REGION.load(Ordering::Relaxed) % regs.len();
    let idx = in_region(&regs[ri]);
    if idx.is_empty() {
        return tr("no places in this region").into();
    }
    let i = PLACE.load(Ordering::Relaxed) % idx.len();
    teleport_to(g, &catalog().1[idx[i]])
}

#[cfg(test)]
mod tests {
    #[test]
    fn parse_pipe_line() {
        let line = r#"L1848|-3450.3|5626.2|0|Counties & Wilderness|Kelly County|Nature & Landmarks||"Ambrosia Hill"|Kelly County"#;
        let parts: Vec<&str> = line.split('|').collect();
        assert_eq!(parts[4], "Counties & Wilderness");
        assert!(parts[8].contains("Ambrosia"));
    }
}
