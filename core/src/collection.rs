use crate::{lang::tr, locate::Game};
use std::sync::{Mutex, MutexGuard};

pub const COUNT: usize = 10;
pub const CARS: usize = 229;
pub const OUTFITS: usize = 230;

#[derive(Clone, Debug, PartialEq)]
struct Build {
    name: String,
    model: u64,
    parts: Vec<(u32, u32)>,
    colour: Option<u32>,
    finish: Option<u32>,
}
#[derive(Default)]
struct Library {
    slots: [[Option<Build>; COUNT]; 2],
    pins: Vec<usize>,
    cached: Option<String>,
}
static DATA: std::sync::LazyLock<Mutex<Library>> = std::sync::LazyLock::new(Default::default);
fn data() -> MutexGuard<'static, Library> {
    DATA.lock().unwrap_or_else(|p| p.into_inner())
}

fn parse(s: &str, car: bool) -> Option<Build> {
    let (model, rest) = s.split_once('|')?;
    let (parts, name) = rest.split_once('|')?;
    let model = u64::from_str_radix(model, 16).ok().filter(|&v| v != 0)?;
    let limit = if car { 512 } else { 256 };
    let mut items = Vec::new();
    for pair in parts.split(',') {
        let (kit, var) = pair.split_once(':')?;
        let k = u32::from_str_radix(kit, 16).ok()?;
        let v = u32::from_str_radix(var, 16).ok()?;
        if k == 0 || (car && v != 0) || items.len() >= limit {
            return None;
        }
        items.push((k, v));
    }
    Some(Build {
        name: name.chars().filter(|c| !c.is_control()).take(48).collect(),
        model,
        parts: items,
        colour: None,
        finish: None,
    })
}
fn parse_paint(s: &str) -> (Option<u32>, Option<u32>) {
    let Some((colour, finish)) = s.split_once(',') else {
        return (None, None);
    };
    let hex = |t: &str| -> Result<Option<u32>, ()> {
        if t.is_empty() {
            Ok(None)
        } else {
            u32::from_str_radix(t, 16).ok().filter(|&v| v != 0).map(Some).ok_or(())
        }
    };
    match (hex(colour), hex(finish)) {
        (Ok(c), Ok(f)) => (c, f),
        _ => (None, None),
    }
}
impl Library {
    fn encode(&self) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        if !self.pins.is_empty() {
            let _ = writeln!(
                s,
                "quick_v2={}",
                self.pins
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
        for (i, b) in self.slots.iter().flatten().enumerate() {
            if let Some(b) = b {
                let parts = b
                    .parts
                    .iter()
                    .map(|(k, v)| format!("{k:x}:{v:x}"))
                    .collect::<Vec<_>>()
                    .join(",");
                let _ = writeln!(s, "build_v1_{i}={:x}|{parts}|{}", b.model, b.name);
                if i < COUNT && (b.colour.is_some() || b.finish.is_some()) {
                    let c = b.colour.map_or(String::new(), |v| format!("{v:x}"));
                    let f = b.finish.map_or(String::new(), |v| format!("{v:x}"));
                    let _ = writeln!(s, "build_paint_v1_{i}={c},{f}");
                }
            }
        }
        s
    }
}
pub fn serialize() -> String {
    let mut d = data();
    if d.cached.is_none() {
        d.cached = Some(d.encode());
    }
    d.cached.clone().unwrap_or_default()
}
fn decode<'a>(get: &dyn Fn(&str) -> Option<&'a str>) -> Library {
    let mut d = Library::default();
    for (i, b) in d.slots.iter_mut().flatten().enumerate() {
        *b = get(&format!("build_v1_{i}")).and_then(|s| parse(s, i < COUNT));
        if i < COUNT
            && let Some(build) = b.as_mut()
            && let Some(paint) = get(&format!("build_paint_v1_{i}"))
        {
            (build.colour, build.finish) = parse_paint(paint);
        }
    }
    let current = get("quick_v2");
    for id in current.or_else(|| get("quick_v1"))
        .unwrap_or("")
        .split(',')
        .take(32)
        .filter_map(|s| s.parse().ok())
    {
        // Before the editor, section 44 was the last, optional section.
        let id = if current.is_none() && id == 944 { 947 } else { id };
        if crate::menu::valid_pin(id) && !d.pins.contains(&id) {
            d.pins.push(id);
        }
    }
    d
}
pub fn load<'a>(get: &dyn Fn(&str) -> Option<&'a str>) {
    *data() = decode(get);
}
pub fn pins() -> Vec<usize> {
    data().pins.clone()
}
pub fn toggle(id: usize) -> &'static str {
    let mut d = data();
    d.cached = None;
    if let Some(i) = d.pins.iter().position(|&x| x == id) {
        d.pins.remove(i);
        tr("Removed from Favourites")
    } else if d.pins.len() >= 32 {
        tr("Favourites full")
    } else {
        d.pins.push(id);
        tr("Added to Favourites")
    }
}
pub fn reorder(id: usize, delta: i32) {
    let mut d = data();
    if let Some(i) = d.pins.iter().position(|&x| x == id) {
        let j = i
            .saturating_add_signed(delta as isize)
            .min(d.pins.len() - 1);
        d.pins.swap(i, j);
        d.cached = None;
    }
}
pub fn has(page: usize, k: usize) -> bool {
    data().slots[page - CARS][k].is_some()
}
pub fn label(page: usize, k: usize) -> String {
    let d = data();
    let name = d.slots[page - CARS][k]
        .as_ref()
        .map_or(tr("empty"), |b| b.name.as_str());
    format!("{} {}: {name}", tr("Slot"), k + 1)
}
pub fn rename(page: usize, k: usize, text: &str) -> String {
    let mut d = data();
    if !text.trim().is_empty()
        && let Some(b) = &mut d.slots[page - CARS][k]
    {
        b.name = text
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(24)
            .collect();
        d.cached = None;
        return tr("Slot renamed").into();
    }
    tr("Name unchanged").into()
}
pub fn delete(page: usize, k: usize) -> String {
    let mut d = data();
    d.slots[page - CARS][k] = None;
    d.cached = None;
    tr("Saved slot deleted").into()
}
fn snapshot(g: &Game, car: bool) -> Option<Build> {
    if car {
        let pos = crate::game::world_position(crate::game::player_ped(g).ok()?)?;
        let nearby = crate::spawn::vehicles_near(g, [pos[0], pos[1]], 25.);
        let v = crate::toggles::current_vehicle(g, nearby)?;
        let generation = crate::spawn::entity_generation(g, 2, v)?;
        let model = crate::spawn::vehicle_model_hash(v)?;
        let parts: Vec<_> = crate::garage::look_of(g, v)
            .into_iter()
            .filter(|&h| h != 0)
            .map(|h| (h, 0))
            .collect();
        let colour = crate::spawn::workshop_palette(g, v, generation, 0x38).fitted;
        let finish = crate::spawn::workshop_palette(g, v, generation, 0x20).fitted;
        if parts.is_empty()
            || model == 0
            || crate::spawn::entity_generation(g, 2, v) != Some(generation)
            || crate::toggles::current_vehicle(g, vec![v]) != Some(v)
        {
            return None;
        }
        let name = crate::vehicles::name_by_hash(model)
            .unwrap_or_else(|| format!("{model:016x}"))
            .replace(['\r', '\n'], " ");
        Some(Build { name, model, parts, colour, finish })
    } else {
        let (model, parts) = crate::outfit::snapshot_clothes(g)?;
        Some(Build {
            name: format!("{} ({})", tr("Outfit"), parts.len()),
            model,
            parts,
            colour: None,
            finish: None,
        })
    }
}
pub fn activate(g: &Game, page: usize, k: usize, replace: bool) -> String {
    let car = page == CARS;
    let old = data().slots[page - CARS][k].clone();
    if !replace && let Some(b) = old {
        return if car {
            crate::menu::spawn_saved(
                g,
                b.model,
                &b.parts.iter().map(|p| p.0).collect::<Vec<_>>(),
                b.colour,
                b.finish,
            )
        } else {
            crate::outfit::apply_clothes(g, b.model, &b.parts)
        };
    }
    let Some(mut b) = snapshot(g, car) else {
        return if car {
            tr("Enter a vehicle with readable parts first")
        } else {
            tr("Outfit unavailable")
        }
        .into();
    };
    if let Some(old) = old {
        b.name = old.name;
    }
    let mut d = data();
    d.slots[page - CARS][k] = Some(b);
    d.cached = None;
    tr("Slot saved").into()
}

fn encode_build(car: bool, b: &Build) -> Result<String, crate::share::ShareError> {
    if car {
        crate::share::encode_vehicle(&crate::share::SharedVehicle {
            name: b.name.clone(),
            model: b.model,
            parts: b.parts.iter().map(|p| p.0).collect(),
            colour: b.colour,
            finish: b.finish,
        })
    } else {
        crate::share::encode_outfit(&crate::share::SharedOutfit {
            name: b.name.clone(),
            model: b.model,
            items: b.parts.clone(),
        })
    }
}

fn decode_build(car: bool, code: &str) -> Result<Build, crate::share::ShareError> {
    if car {
        let sv = crate::share::decode_vehicle(code)?;
        let name = if sv.name.is_empty() {
            crate::vehicles::name_by_hash(sv.model)
                .unwrap_or_else(|| format!("{:016x}", sv.model))
                .replace(['\r', '\n'], " ")
        } else {
            sv.name
        };
        Ok(Build {
            name,
            model: sv.model,
            parts: sv.parts.into_iter().map(|h| (h, 0)).collect(),
            colour: sv.colour,
            finish: sv.finish,
        })
    } else {
        let so = crate::share::decode_outfit(code)?;
        let name = if so.name.is_empty() {
            format!("{} ({})", tr("Outfit"), so.items.len())
        } else {
            so.name
        };
        Ok(Build {
            name,
            model: so.model,
            parts: so.items,
            colour: None,
            finish: None,
        })
    }
}

pub fn copy_code(g: &Game, page: usize) -> String {
    let car = page == CARS;
    let build = snapshot(g, car).or_else(|| {
        data().slots[page - CARS].iter().find_map(|s| s.clone())
    });
    let Some(b) = build else {
        return if car {
            tr("Enter a vehicle with readable parts first")
        } else {
            tr("Outfit unavailable")
        }
        .into();
    };
    let code = match encode_build(car, &b) {
        Ok(c) => c,
        Err(e) => return e.message().into(),
    };
    match crate::share::copy_to_clipboard(&code) {
        Ok(()) => tr("Share code copied to clipboard").into(),
        Err(e) => e.message().into(),
    }
}

pub fn import_code(page: usize) -> String {
    let raw = match crate::share::read_from_clipboard() {
        Ok(s) => s,
        Err(e) => return e.message().into(),
    };
    import_from_str(page, &raw)
}

fn import_from_str(page: usize, raw: &str) -> String {
    let car = page == CARS;
    let build = match decode_build(car, raw) {
        Ok(b) => b,
        Err(e) => return e.message().into(),
    };
    let slot = {
        let mut d = data();
        let Some(k) = d.slots[page - CARS].iter().position(Option::is_none) else {
            return tr("All saved slots are full").into();
        };
        d.slots[page - CARS][k] = Some(build);
        d.cached = None;
        k
    };
    crate::settings::save();
    let msg = if car {
        tr("Vehicle code imported")
    } else {
        tr("Outfit code imported")
    };
    format!("{msg} ({} {})", tr("Slot"), slot + 1)
}

#[test]
fn build_round_trip_and_limits() {
    let mut d = Library::default();
    for (i, s) in [(0, "fe|a:0,ff:0|Custom"), (1, "bb|ab:2|Look | 1")] {
        let b = parse(s, i == 0).unwrap();
        d.slots[i][0] = Some(b.clone());
        let text = d.encode();
        assert_eq!(
            parse(
                text.lines().last().unwrap().split_once('=').unwrap().1,
                i == 0
            ),
            Some(b)
        );
    }
    for s in ["0|a:0|x", "f||x", "a|d:1|x", "a|0:0|x", "f|a:0,invalid|x"] {
        assert!(parse(s, true).is_none());
    }
    assert!(parse(&format!("a|{}a:0|x", "a:0,".repeat(256)), false).is_none());
}

#[test]
fn settings_restore_only_known_pins_and_preserve_slot_types() {
    let source = "quick_v1=26,26,invalid,999,1010,1020,233\nbuild_v1_0=fe|a:0,ff:0|Custom\nbuild_v1_10=bb|ab:2|Look";
    let read = |s: &str| decode(&|key| s.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('=')));
    let library = read(source);
    assert_eq!(library.pins, [26,1010,1020]);
    let restored = read(&library.encode());
    assert_eq!(restored.pins, library.pins);
    assert_eq!(restored.slots, library.slots);
    assert_eq!(restored.slots[0][0].as_ref().unwrap().model, 0xfe);
    assert_eq!(restored.slots[1][0].as_ref().unwrap().parts, [(0xab,2)]);
}

#[test]
fn vehicle_paint_round_trips_and_ignores_invalid_or_outfit_paint() {
    let source = concat!(
        "build_v1_0=fe|a:0,ff:0|Both | Car\n",
        "build_paint_v1_0=1a2b3c4d,5e6f7080\n",
        "build_v1_1=fe|a:0|Colour Only\n",
        "build_paint_v1_1=deadbeef,\n",
        "build_v1_2=fe|a:0|Finish Only\n",
        "build_paint_v1_2=,cafe0001\n",
        "build_v1_3=fe|a:0|Legacy\n",
        "build_v1_4=fe|a:0|Bad Paint\n",
        "build_paint_v1_4=0,zzzz\n",
        "build_v1_10=bb|ab:2|Outfit\n",
        "build_paint_v1_10=1234,5678\n",
    );
    let read = |s: &str| decode(&|key| s.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('=')));
    let library = read(source);
    let restored = read(&library.encode());
    assert_eq!(restored.slots, library.slots);
    let car = |i: usize| restored.slots[0][i].as_ref().unwrap();
    assert_eq!((car(0).colour, car(0).finish), (Some(0x1a2b_3c4d), Some(0x5e6f_7080)));
    assert_eq!((car(1).colour, car(1).finish), (Some(0xdead_beef), None));
    assert_eq!((car(2).colour, car(2).finish), (None, Some(0xcafe_0001)));
    assert_eq!((car(3).colour, car(3).finish), (None, None));
    assert_eq!((car(4).colour, car(4).finish), (None, None));
    let outfit = restored.slots[1][0].as_ref().unwrap();
    assert_eq!((outfit.colour, outfit.finish), (None, None));
}

#[test]
fn share_code_round_trip_for_vehicle_and_outfit_builds() {
    let veh = Build {
        name: "Night Cruiser".into(),
        model: 0x1234_5678_9abc_def0,
        parts: vec![(0xaaaa, 0), (0xbbbb, 0)],
        colour: Some(0x1122_3344),
        finish: Some(0x5566_7788),
    };
    let code = encode_build(true, &veh).unwrap();
    assert!(code.starts_with(crate::share::PREFIX_VEHICLE));
    assert_eq!(decode_build(true, &code).unwrap(), veh);

    let outfit = Build {
        name: "Street Look".into(),
        model: 0xfeed_face_cafe_babe,
        parts: vec![(0x101, 2), (0x202, 5)],
        colour: None,
        finish: None,
    };
    let code = encode_build(false, &outfit).unwrap();
    assert!(code.starts_with(crate::share::PREFIX_OUTFIT));
    assert_eq!(decode_build(false, &code).unwrap(), outfit);
}
