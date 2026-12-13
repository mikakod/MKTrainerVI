
use crate::lang::tr;
use crate::locate::Game;
use std::sync::Mutex;

pub const COUNT: usize = 10;
const GET_ENTITY_HEADING: u64 = 0x91D0_AAF8_3DCF_226A;
const SET_ENTITY_HEADING: u64 = 0xBA3B_9AE4_30D4_63F9;

#[derive(Clone, PartialEq)]
struct Slot {
    p: [f32; 3],
    heading: f32,
    car: bool,
    pub name: String,
}

static SLOTS: Mutex<[Option<Slot>; COUNT]> = Mutex::new([const { None }; COUNT]);

fn clean_name(name: &str) -> String {
    name.replace(['\r', '\n'], " ").trim().to_string()
}

pub fn has_slot(slot: usize) -> bool {
    slot < COUNT && SLOTS.lock().unwrap_or_else(|p| p.into_inner())[slot].is_some()
}

pub fn rename(slot: usize, name: &str) -> String {
    let mut slots = SLOTS.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(Some(s)) = slots.get_mut(slot) {
        s.name = clean_name(name);
        format!("Slot {} renamed", slot + 1)
    } else {
        "empty slot".into()
    }
}

pub fn to_settings() -> String {
    SLOTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .enumerate()
        .filter_map(|(k, s)| {
            s.as_ref().map(|s| {
                let mut out = format!("slot{}={},{},{},{},{}\n", k + 1, s.p[0], s.p[1], s.p[2], s.heading, u8::from(s.car));
                if !s.name.is_empty() {
                    out.push_str(&format!("slot{}_name={}\n", k + 1, s.name));
                }
                out
            })
        })
        .collect()
}

pub fn from_settings(get: &dyn Fn(&str) -> Option<String>) {
    let mut slots = SLOTS.lock().unwrap_or_else(|p| p.into_inner());
    for (k, s) in slots.iter_mut().enumerate() {
        *s = get(&format!("slot{}", k + 1)).and_then(|v| parse(&v)).map(|mut slot| {
            if let Some(name) = get(&format!("slot{}_name", k + 1)) {
                slot.name = clean_name(&name);
            }
            slot
        });
    }
    if slots.iter().all(Option::is_none)
        && let Some(t) = crate::log::beside("positions.txt").and_then(|p| std::fs::read_to_string(p).ok())
    {
        slots[0] = t.lines().last().and_then(|l| parse(&l.replace(' ', ",")));
    }
}

fn parse(v: &str) -> Option<Slot> {
    let n: Vec<f32> = v.split(',').map(|x| x.trim().parse()).collect::<Result<_, _>>().ok()?;
    (n.len() >= 3 && n.iter().all(|x| x.is_finite())).then(|| Slot { p: [n[0], n[1], n[2]], heading: n.get(3).copied().unwrap_or(0.0), car: n.get(4).is_some_and(|&c| c != 0.0), name: String::new() })
}

pub fn label(slot: usize) -> String {
    match SLOTS.lock().unwrap_or_else(|p| p.into_inner()).get(slot).and_then(|s| s.as_ref()) {
        Some(s) if !s.name.is_empty() => format!("{}  ({:.0}, {:.0})", s.name, s.p[0], s.p[1]),
        Some(s) => format!("{} {}: {:.0}, {:.0}{}", tr("Slot"), slot + 1, s.p[0], s.p[1], if s.car { format!(" {}", tr("(car)")) } else { String::new() }),
        None => format!("{} {}: {}", tr("Slot"), slot + 1, tr("empty")),
    }
}

pub fn activate(g: &Game, k: usize, over: bool) -> String {
    if k >= COUNT {
        return "invalid slot".into();
    }
    let Ok(ped) = crate::game::player_ped(g) else { return "no player".into() };
    let (e, car) = crate::menu::carried(g, ped);
    let live = if car { crate::spawn::is_live_vehicle(g, e) } else { crate::spawn::is_live_ped(g, e) };
    if !live {
        return "no player".into();
    }
    let saved = SLOTS.lock().unwrap_or_else(|p| p.into_inner()).get(k).cloned().flatten();
    match saved {
        Some(s) if !over => {
            if !crate::spawn::teleport(g, e, s.p) {
                return "teleport failed".into();
            }
            let g2 = *g;
            let heading = s.heading;
            crate::scriptthread::call(move || {
                let live = if car { crate::spawn::is_live_vehicle(&g2, e) } else { crate::spawn::is_live_ped(&g2, e) };
                if !live {
                    return;
                }
                let h = crate::scriptthread::handle_of(g2.base, e);
                if h[0] == 0 {
                    return;
                }
                if heading.is_finite() {
                    crate::scriptthread::native(SET_ENTITY_HEADING, &[h[0], h[1], u64::from(heading.to_bits())]);
                }
                if car {
                    crate::scriptthread::native(crate::scriptthread::SET_VEHICLE_ON_GROUND_PROPERLY, &[h[0], h[1], 0, 0, 0]);
                }
            });
            format!("at slot {}{}", k + 1, if car { ", with your car" } else { "" })
        }
        _ => {
            let Some(p) = crate::game::world_position(e) else { return "no position".into() };
            if !p.iter().all(|x| x.is_finite()) {
                return "no position".into();
            }
            let g2 = *g;
            let heading = crate::scriptthread::call(move || {
                let live = if car { crate::spawn::is_live_vehicle(&g2, e) } else { crate::spawn::is_live_ped(&g2, e) };
                if !live {
                    return None;
                }
                let h = crate::scriptthread::handle_of(g2.base, e);
                if h[0] == 0 {
                    return None;
                }
                crate::scriptthread::native(GET_ENTITY_HEADING, &h)
            })
            .flatten()
            .map_or(0.0, |r| f32::from_bits(r[0] as u32));
            let heading = if heading.is_finite() { heading } else { 0.0 };
            SLOTS.lock().unwrap_or_else(|p| p.into_inner())[k] = Some(Slot { p, heading, car, name: String::new() });
            format!("saved slot {}: {:.0}, {:.0}, {:.0}", k + 1, p[0], p[1], p[2])
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn parse_old_and_new() {
        let s = super::parse("1.5,-2,3").unwrap();
        assert_eq!((s.p, s.heading, s.car), ([1.5, -2.0, 3.0], 0.0, false));
        let s = super::parse("1,2,3,90,1").unwrap();
        assert!(s.car && s.heading == 90.0);
        assert!(super::parse("1,2").is_none() && super::parse("a,b,c").is_none() && super::parse("NaN,1,2").is_none());
    }

    #[test]
    fn named_slots_roundtrip() {
        assert!(!super::has_slot(0));
        assert_eq!(super::rename(0, "Test"), "empty slot");
        {
            let mut slots = super::SLOTS.lock().unwrap();
            slots[0] = Some(super::Slot { p: [10.0, 20.0, 30.0], heading: 45.0, car: false, name: String::new() });
        }
        assert!(super::has_slot(0));
        assert_eq!(super::rename(0, "  Safe\nhouse\r "), "Slot 1 renamed");
        assert_eq!(super::label(0), "Safe house  (10, 20)");
        let saved = super::to_settings();
        assert!(saved.contains("slot1=10,20,30,45,0\n"));
        assert!(saved.contains("slot1_name=Safe house\n"));
        {
            *super::SLOTS.lock().unwrap() = [const { None }; super::COUNT];
        }
        super::from_settings(&|k| saved.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(str::to_string));
        assert_eq!(super::label(0), "Safe house  (10, 20)");
        *super::SLOTS.lock().unwrap() = [const { None }; super::COUNT];
    }
}
