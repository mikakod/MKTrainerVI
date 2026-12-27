//! Catalog diagrams drawn in the menu's layered window. All coordinates used by
//! menu input stay relative to the original panel, including on the right edge.
use super::*;
use std::cell::{Cell, RefCell};

#[path = "vehicle_icons.rs"]
mod icons;

#[derive(Hash)]
pub(super) struct Vehicle {
    hash: u64,
    name: String,
    class: String,
    kind: Option<icons::Icon>,
    pub(super) hover: Option<usize>,
}

impl Vehicle {
    fn has_art(&self) -> bool {
        self.kind.is_some()
    }
}

pub(super) fn selected(
    m: &Menu,
    pointer: Option<(i32, i32)>,
    height: i32,
    first: usize,
    win: usize,
    rows: usize,
) -> Option<Vehicle> {
    let search = m.search.is_some();
    if m.search.as_ref().map_or(m.at, |s| s.cat) != Some(Kind::Vehicle) {
        return None;
    }
    // Use this frame's scroll position, even on the first frame after a search.
    let s = menu_scale(height);
    let hover = pointer.and_then(|(x, y)| {
        let top = s(12) + s(46) + s(8) + s(8);
        let rh = row_height(win, s(38));
        if x < s(12) || x >= s(12) + s(420) || y < top {
            return None;
        }
        let row = ((y - top) / rh) as usize;
        (row < rows).then_some(row)
    });
    let spot = hover.map(|i| row_index(i, first, search));
    let idx = preview_vehicle(m, spot)?;
    let vehicles = &m.cats[Kind::Vehicle as usize];
    let e = vehicles.get(idx)?;
    let class = e.path.first().map_or("", String::as_str);
    // A police preset can be a boat or helicopter. Prefer the base class
    // when the session already knows it, keeping the original menu label.
    let base = if class == "Police" {
        vehicles
            .iter()
            .filter(|v| v.hash == e.hash)
            .filter_map(|v| v.path.first().map(String::as_str))
            .find(|&v| v != "Police" && v != "Other")
            .or_else(|| {
                crate::vehicles::police_versions()
                    .iter()
                    .find(|v| v.hash == e.hash)
                    .and_then(|v| v.preview.as_deref())
            })
            .unwrap_or(class)
    } else {
        class
    };
    let kind = crate::vehicles::preview_info(e.hash)
        .and_then(|(_, hint)| icons::group(hint))
        .or_else(|| icons::group(base));
    Some(Vehicle {
        hash: e.hash,
        name: e.name.clone(),
        class: class.to_owned(),
        kind,
        hover: hover.filter(|_| m.var.is_none()),
    })
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub width: i32,
    height: i32,
    top: i32,
    on_left: bool,
}

pub(super) fn layout(
    frame: &MenuFrame,
    client_w: i32,
    menu_w: i32,
    menu_h: i32,
    corner: usize,
) -> Option<Layout> {
    let vehicle = frame.preview.as_ref()?;
    let s = menu_scale_at(frame.client_h, frame.scale_pct);
    let margin = (frame.client_h as f32 / 1080. * 28.) as i32;
    let width = s(346).min(client_w - menu_w - 2 * margin);
    if width < s(226) {
        return None;
    }
    let available = menu_h - 2 * s(12);
    if available < s(120) {
        return None;
    }
    let height = if vehicle.has_art() {
        s(246).min(available)
    } else {
        s(68)
    };
    let top = if corner & 2 == 0 {
        0
    } else {
        available - height
    };
    Some(Layout {
        width,
        height,
        top,
        on_left: corner & 1 != 0,
    })
}

// Keep one size/theme at a time. At 4K the six finished cards use under 9 MiB.
// Large DIBs and the shaded panel are shared by all vehicles at that size.
const RECENT: usize = 6;
struct Canvas {
    key: u64,
    panel: Dib,
    supersample: Option<Dib>,
    background: Vec<u32>,
    alpha: Vec<u8>,
    work_alpha: Vec<u8>,
    cards: std::collections::VecDeque<(u64, Vec<u32>)>,
}
thread_local! {
    static MENU_X: Cell<i32> = const { Cell::new(0) };
    static CARD: RefCell<Option<Canvas>> = const { RefCell::new(None) };
}

pub(super) fn menu_point(x: i32, y: i32) -> (i32, i32) {
    (x - MENU_X.get(), y)
}
pub(super) fn set_input_origin(w: i32, height: i32, scale_pct: u32, corner: usize) {
    let s = menu_scale_at(height, scale_pct);
    MENU_X.set(if corner & 1 == 0 {
        0
    } else {
        w - s(420) - 2 * s(12)
    });
}
pub(super) fn reset() {
    MENU_X.set(0);
    CARD.with(|a| *a.borrow_mut() = None);
}

fn bgr(c: u32) -> u32 {
    ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255)
}
fn mix(a: u32, b: u32, t: u32) -> u32 {
    let c =
        |shift: u32| ((((a >> shift) & 255) * (100 - t) + ((b >> shift) & 255) * t) / 100) << shift;
    c(16) | c(8) | c(0)
}

// Supersample the diagram on a separate DC, leaving menu fonts and pixels intact.
unsafe fn illustration(
    dib: &Dib,
    theme: usize,
    w: i32,
    h: i32,
    kind: icons::Icon,
    seed: u64,
    police: bool,
    dest: &mut [u32],
    alpha: &mut [u8],
    pitch: usize,
) -> Option<()> {
    let pal = &THEMES[theme];
    let colors = [
        0x080d15,
        0x263346,
        mix(0x304056, pal.accent, 24),
        mix(0x60748a, pal.accent, 56),
        mix(0xb9cddd, pal.accent, 58),
        pal.text_hi,
    ];
    let aa = dib.w / w;
    let stride = w * aa;
    if (dib.w, dib.h) != (stride, h * aa) {
        return None;
    }
    unsafe {
        let len = (stride * h * aa) as usize;
        std::slice::from_raw_parts_mut(dib.bits.cast::<u32>(), len).fill(0);
        SelectObject(dib.dc, GetStockObject(NULL_PEN));
        SelectObject(dib.dc, GetStockObject(DC_BRUSH));
        let mut scaled = Vec::with_capacity(32);
        let mut ok = true;
        icons::draw(kind, seed, police, |tone, points| {
            scaled.clear();
            scaled.extend(points.iter().map(|&(x, y)| POINT {
                x: (x * stride + 320) / 640,
                y: (y * h * aa + 160) / 320,
            }));
            SetDCBrushColor(dib.dc, bgr(colors[tone]));
            ok &= Polygon(dib.dc, scaled.as_ptr(), scaled.len() as i32) != 0;
        });
        if !ok {
            return None;
        }
        GdiFlush();
        let src = std::slice::from_raw_parts(dib.bits.cast::<u32>(), len);
        match aa {
            2 => resolve::<2>(src, stride as usize, dest, alpha, pitch),
            3 => resolve::<3>(src, stride as usize, dest, alpha, pitch),
            _ => return None,
        }
        Some(())
    }
}

// Most supersample blocks are either empty or a single flat tone. Only
// silhouette edges need alpha blending. Retain the original integer rounding.
fn resolve<const N: usize>(
    src: &[u32],
    stride: usize,
    dest: &mut [u32],
    alpha: &mut [u8],
    pitch: usize,
) {
    for (y, band) in src.chunks_exact(stride * N).enumerate() {
        for x in 0..stride / N {
            let at = y * pitch + x;
            let block = &band[x * N..];
            let first = block[0];
            let mut same = true;
            for dy in 0..N {
                for dx in 0..N {
                    same &= block[dy * stride + dx] == first;
                }
            }
            if same {
                if first != 0 {
                    dest[at] = first;
                    alpha[at] = 255;
                }
                continue;
            }
            let (mut r, mut g, mut b, mut n) = (0, 0, 0, 0u32);
            for dy in 0..N {
                for &v in &block[dy * stride..dy * stride + N] {
                    if v != 0 {
                        r += (v >> 16) & 255;
                        g += (v >> 8) & 255;
                        b += v & 255;
                        n += 1;
                    }
                }
            }
            let color = (r / n) << 16 | (g / n) << 8 | b / n;
            if n == (N * N) as u32 {
                dest[at] = color;
                alpha[at] = 255;
            } else {
                blend_px(
                    dest,
                    alpha,
                    at,
                    color,
                    (n * 255 / (N * N) as u32) as f32 / 255.,
                );
            }
        }
    }
}

pub(super) unsafe fn attach(
    screen: HDC,
    frame: &MenuFrame,
    card: Layout,
    px: &mut [u32],
    w: i32,
    fonts: MenuFontHandles,
) {
    let Some(vehicle) = &frame.preview else {
        return;
    };
    let has_art = vehicle.has_art();
    let key = hash_val(&(
        frame.client_h,
        frame.scale_pct,
        frame.opacity_pct,
        frame.theme_idx,
        frame.lang_code,
        has_art,
        card.width,
        card.height,
        card.on_left,
    ));
    let width = card.width as usize;
    let stride = w as usize;
    let base = if card.on_left { 0 } else { stride - width };
    if card.on_left {
        for row in px.chunks_exact_mut(stride) {
            row.copy_within(..stride - width, width);
            row[..width].fill(0);
        }
    }
    // A pointer move, marquee tick or toast must not rebuild vehicle artwork.
    CARD.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.as_ref().is_none_or(|c| c.key != key) {
            *cache = unsafe { Canvas::new(screen, frame, card, key, has_art) };
        }
        let Some(canvas) = cache.as_mut() else { return };
        let id = hash_val(&(vehicle.hash, &vehicle.name, &vehicle.class, vehicle.kind));
        if let Some(i) = canvas.cards.iter().position(|(k, _)| *k == id) {
            canvas.cards.make_contiguous()[..=i].rotate_right(1);
        } else {
            let mut pixels = if canvas.cards.len() == RECENT {
                canvas.cards.pop_back().unwrap().1
            } else {
                Vec::new()
            };
            if unsafe { canvas.paint(frame, vehicle, card, fonts, &mut pixels) }.is_none() {
                return;
            }
            canvas.cards.push_front((id, pixels));
        }
        if let Some((_, pixels)) = canvas.cards.front() {
            let first = card.top as usize;
            for (dst, src) in px
                .chunks_exact_mut(stride)
                .skip(first)
                .zip(pixels.chunks_exact(width))
            {
                dst[base..base + width].copy_from_slice(src);
            }
        }
    });
}

impl Canvas {
    unsafe fn new(
        screen: HDC,
        frame: &MenuFrame,
        card: Layout,
        key: u64,
        has_art: bool,
    ) -> Option<Self> {
        let s = menu_scale_at(frame.client_h, frame.scale_pct);
        let pal = &THEMES[frame.theme_idx];
        let Layout {
            width,
            height,
            on_left,
            ..
        } = card;
        let left = if on_left { s(12) } else { 0 };
        let right = left + width - s(12);
        let dib = unsafe { new_dib(screen, width, height + 2 * s(12))? };
        let h = dib.h;
        let y0 = s(12);
        let y1 = y0 + height;
        let divider = y1 - s(64);
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let len = (width * h) as usize;
        let mut alpha = vec![0; len];
        let mut supersample = None;
        {
            let buf = unsafe { std::slice::from_raw_parts_mut(dib.bits.cast::<u32>(), len) };
            buf.fill(0);
            let alpha_cfg = menu_alphas(frame.opacity_pct);
            paint_card(
                buf,
                &mut alpha,
                width,
                h,
                rect(left, y0, right, y1),
                s(14) as f32,
                pal.header_bg,
                alpha_cfg.preview,
                pal.border,
                0.95 * alpha_cfg.border_scale,
                s(10) as f32,
            );
            if has_art {
                let ah = ((right - left - s(32)) / 2).min(divider - y0 - s(22));
                let aw = ah * 2;
                let aa = if aw <= 400 { 3 } else { 2 };
                supersample = Some(unsafe { new_dib(screen, aw * aa, ah * aa)? });

                // Soft pool of light behind the silhouette.
                for j in y0 + s(9)..divider {
                    for i in left + s(9)..right - s(9) {
                        let dx = (i - (left + right) / 2) as f32 / ((right - left) / 2) as f32;
                        let dy = (j - (y0 + divider) / 2) as f32 / ((divider - y0) / 2) as f32;
                        let light = (1. - dx * dx - dy * dy).max(0.);
                        blend_px(
                            buf,
                            &mut alpha,
                            (j * width + i) as usize,
                            pal.accent,
                            0.16 * light * light,
                        );
                    }
                }
                paint_rrect(
                    buf,
                    &mut alpha,
                    width,
                    h,
                    rect(left + s(16), divider, right - s(16), divider + 1),
                    0.,
                    pal.border,
                    1.,
                );
            }
            paint_rrect(
                buf,
                &mut alpha,
                width,
                h,
                rect(left + s(17), divider + s(14), left + s(20), y1 - s(14)),
                s(2) as f32,
                pal.accent,
                1.,
            );
        }
        let background =
            unsafe { std::slice::from_raw_parts(dib.bits.cast::<u32>(), len) }.to_vec();
        Some(Self {
            key,
            panel: dib,
            supersample,
            background,
            work_alpha: alpha.clone(),
            alpha,
            cards: std::collections::VecDeque::with_capacity(RECENT),
        })
    }

    unsafe fn paint(
        &mut self,
        frame: &MenuFrame,
        vehicle: &Vehicle,
        card: Layout,
        fonts: MenuFontHandles,
        out: &mut Vec<u32>,
    ) -> Option<()> {
        let s = menu_scale_at(frame.client_h, frame.scale_pct);
        let pal = &THEMES[frame.theme_idx];
        let Layout {
            width,
            height,
            on_left,
            ..
        } = card;
        let left = if on_left { s(12) } else { 0 };
        let right = left + width - s(12);
        let dib = &self.panel;
        let y0 = s(12);
        let y1 = y0 + height;
        let divider = y1 - s(64);
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let len = self.background.len();
        let alpha = &mut self.work_alpha;
        alpha.copy_from_slice(&self.alpha);
        let buf = unsafe { std::slice::from_raw_parts_mut(dib.bits.cast::<u32>(), len) };
        buf.copy_from_slice(&self.background);
        if let Some(art) = self.supersample.as_ref() {
            let ah = ((right - left - s(32)) / 2).min(divider - y0 - s(22));
            let aw = ah * 2;
            let start = (((y0 + divider - ah) / 2) * width + (left + right - aw) / 2) as usize;
            unsafe {
                illustration(
                    art,
                    frame.theme_idx,
                    aw,
                    ah,
                    vehicle.kind?,
                    vehicle.hash,
                    vehicle.class == "Police",
                    &mut buf[start..],
                    &mut alpha[start..],
                    width as usize,
                )?;
            }
        }
        unsafe {
            let dc = dib.dc;
            SetBkMode(dc, TRANSPARENT as i32);
            let old = SelectObject(dc, fonts.f_row);
            let text = |value: &str, mut area: RECT, color: u32| {
                let t = wide(value);
                SetTextColor(dc, bgr(color));
                DrawTextW(
                    dc,
                    t.as_ptr(),
                    (t.len() - 1) as i32,
                    &mut area,
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | DT_LEFT,
                );
            };
            let model = crate::vehicles::preview_info(vehicle.hash).map_or("", |p| p.0);
            let raw = vehicle.name.starts_with("veh_") && !model.is_empty();
            let name = if raw { model } else { &vehicle.name };
            let sub = if raw { &vehicle.name } else { &vehicle.class };
            let x = left + s(32);
            text(
                name,
                rect(x, divider + s(5), right - s(14), divider + s(36)),
                pal.text_hi,
            );
            SelectObject(dc, fonts.f_small);
            text(
                sub,
                rect(x, divider + s(33), right - s(14), y1 - s(6)),
                pal.text_mid,
            );
            GdiFlush();
            SelectObject(dc, old);
            let buf = std::slice::from_raw_parts(dib.bits.cast::<u32>(), len);
            out.clear();
            out.extend(buf.iter().zip(alpha.iter()).map(|(&p, &a)| {
                let m = |sh: u32| (((p >> sh) & 255) * a as u32 / 255) << sh;
                ((a as u32) << 24) | m(16) | m(8) | m(0)
            }));
            Some(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fingerprint(kind: icons::Icon, id: u64, police: bool) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut signature = std::collections::hash_map::DefaultHasher::new();
        let mut faces = 0;
        icons::draw(kind, id, police, |tone, points| {
            assert!(tone < 6 && points.len() >= 3);
            for &(x, y) in points {
                assert!(
                    (0..640).contains(&x) && (0..320).contains(&y),
                    "{kind:?} {id} ({x},{y})"
                );
            }
            (tone, points).hash(&mut signature);
            faces += 1;
        });
        assert!(faces > 4);
        signature.finish()
    }

    const TYPES: &[&str] = &[
        "Super",
        "Sports",
        "Coupe",
        "Classic",
        "Muscle",
        "Sedan",
        "Compact",
        "SUV",
        "Off-road",
        "Pickup",
        "Van",
        "Police",
        "Medic",
        "Armored",
        "Commercial",
        "Bus",
        "Train",
        "Trailer",
        "Tractor",
        "Cart",
        "Motorcycle",
        "Bicycle",
        "Boat",
        "Sail",
        "Watercraft",
        "Plane",
        "Jet",
        "Helicopter",
        "Tank",
        "Other",
    ];

    #[test]
    fn stable_class_art_stays_in_the_viewport() {
        for &class in TYPES {
            let kind = icons::group(class).unwrap();
            let a = fingerprint(kind, 317, false);
            assert_eq!(a, fingerprint(kind, 317, false));
            assert_ne!(a, fingerprint(kind, 502, false), "{class}");
            for id in (0..128).chain([u64::MAX, u64::MAX - 1]) {
                fingerprint(kind, id, id % 2 == 0);
            }
        }
        for class in [
            "Supercars",
            "Sedans",
            "SUVs",
            "Motorcycles",
            "Boats",
            "Aircraft",
            "Emergency",
            "Service",
            "Utility",
            "Industrial",
            "Military",
            "Weaponized",
        ] {
            assert!(icons::group(class).is_some(), "{class}");
        }
        for version in crate::vehicles::police_versions() {
            if let Some(kind) = &version.preview {
                assert!(icons::group(kind).is_some(), "{kind}");
            }
        }
        assert!(icons::group("").is_none());
    }

    #[cfg(bundled_lists)]
    #[test]
    fn every_catalog_entry_has_a_label_and_distinct_art() {
        let catalog = include_str!("../../resources/shipped/vehicles.cache.txt");
        let mut drawings = std::collections::HashSet::new();
        for row in catalog
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let hash = u64::from_str_radix(row.split_once('\t').unwrap().0, 16).unwrap();
            let (token, kind) =
                crate::vehicles::preview_info(hash).unwrap_or_else(|| panic!("Missing {row}"));
            assert!(!token.is_empty());
            let kind = icons::group(kind).unwrap();
            assert!(
                drawings.insert(fingerprint(kind, hash, false)),
                "duplicate {token}"
            );
        }
        assert!(!drawings.is_empty());
        assert!(crate::vehicles::preview_info(0).is_none());
    }

    // Render the actual GDI art and palette offscreen for review at menu size.
    #[test]
    #[ignore = "set MK_SHOT_DIR to a local output directory"]
    fn illustration_sheet() {
        let dir = std::path::PathBuf::from(std::env::var_os("MK_SHOT_DIR").unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (302, 151);
        let (cols, rows) = (4, 3);
        let (cw, ch) = (w + 8, h + 8);
        let width = cols * cw;
        let height = rows * ch;
        let mut examples = vec!["Super"; 4];
        examples.extend(["Sports", "Sports"]);
        examples.extend_from_slice(TYPES);
        unsafe {
            let dc = GetDC(std::ptr::null_mut());
            let art = new_dib(dc, w * 3, h * 3).unwrap();
            for (page, group) in examples.chunks((rows * cols) as usize).enumerate() {
                let mut buf = vec![0x151e29; (width * height) as usize];
                let mut alpha = vec![255; buf.len()];
                for (i, &class) in group.iter().enumerate() {
                    let i = i as i32;
                    let origin = ((ch * (i / cols) + 4) * width + cw * (i % cols) + 4) as usize;
                    illustration(
                        &art,
                        0,
                        w,
                        h,
                        icons::group(class).unwrap(),
                        (i + 17) as u64,
                        class == "Police",
                        &mut buf[origin..],
                        &mut alpha[origin..],
                        width as usize,
                    )
                    .unwrap();
                }
                let rgb: Vec<u8> = buf
                    .into_iter()
                    .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, p as u8])
                    .collect();
                assert!(crate::shot::save(
                    &dir.join(format!("art-{page}.png")),
                    width as usize,
                    height as usize,
                    &rgb
                ));
            }
            #[cfg(bundled_lists)]
            {
                let mut unique = std::collections::HashSet::new();
                let mut pixels = vec![0; (w * h) as usize];
                let mut alpha = vec![0; pixels.len()];
                let catalog = include_str!("../../resources/shipped/vehicles.cache.txt");
                let start = std::time::Instant::now();
                for row in catalog
                    .lines()
                    .filter(|s| !s.starts_with('#') && !s.is_empty())
                {
                    let id = u64::from_str_radix(row.split_once('\t').unwrap().0, 16).unwrap();
                    let (_, class) = crate::vehicles::preview_info(id).unwrap();
                    let icon = icons::group(class).unwrap();
                    pixels.fill(0);
                    alpha.fill(0);
                    illustration(
                        &art,
                        0,
                        w,
                        h,
                        icon,
                        id,
                        false,
                        &mut pixels,
                        &mut alpha,
                        w as usize,
                    )
                    .unwrap();
                    assert!(alpha.iter().filter(|&&a| a > 0).count() > 1000, "{row}");
                    assert!(
                        unique.insert(hash_val(&pixels)),
                        "identical preview for {row}"
                    );
                }
                eprintln!(
                    "{} distinct menu images rendered in {:?}",
                    unique.len(),
                    start.elapsed()
                );
            }
            ReleaseDC(std::ptr::null_mut(), dc);
        }
    }

    #[test]
    fn hover_uses_visible_page_without_changing_activation() {
        let mut menu = Menu {
            at: Some(Kind::Vehicle),
            sel: vec![2],
            ..Default::default()
        };
        menu.cats[Kind::Vehicle as usize] = (1..=15)
            .map(|hash| Entry {
                hash,
                name: hash.to_string(),
                path: vec![],
                size: 4.,
            })
            .collect();
        menu.rows = (0..15).map(Row::Leaf).collect();
        let target = |m: &Menu, x, y| selected(m, Some((x, y)), 1080, 2, 11, 12).map(|v| v.hash);
        assert_eq!(target(&menu, 30, 74 + 38), Some(4));
        assert_eq!(target(&menu, 10, 74 + 38), Some(3));
        assert_eq!(menu.sel, vec![2]);
        menu.search = Some(Search {
            text: String::new(),
            hits: (0..15).rev().collect(),
            sel: 4,
            cat: menu.at,
        });
        assert_eq!(target(&menu, 30, 74), None);
        assert_eq!(target(&menu, 30, 74 + 38), Some(13));
        assert_eq!(target(&menu, 30, 74 + 38 * 11), Some(3));
        assert_eq!(target(&menu, 30, 74 + 38 * 12), Some(11));
        assert_eq!(menu.search.unwrap().sel, 4);
    }

    #[test]
    fn card_tracks_window_and_preserves_input_origin() {
        let _lock = super::super::tests::STATE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for height in [720, 900, 1080, 1440, 2160] {
            let s = menu_scale(height);
            let mut frame = prepare_menu_frame(height);
            frame.preview = Some(Vehicle {
                hash: 0x1234,
                name: "Test Coupe".into(),
                class: "Supercars".into(),
                kind: Some(icons::Icon::Super),
                hover: None,
            });
            let menu_w = s(420) + 2 * s(12);
            let menu_h = s(440);
            assert!(layout(&frame, menu_w + s(150), menu_w, menu_h, 0).is_none());
            for corner in 0..4 {
                let c = layout(&frame, height * 16 / 9, menu_w, menu_h, corner).unwrap();
                assert_eq!(c.on_left, corner & 1 != 0);
                assert!(c.top >= 0 && c.top + c.height + 2 * s(12) <= menu_h);
                assert_eq!(c.top == 0, corner & 2 == 0);
                set_input_origin(menu_w + c.width, height, 100, corner);
                let x = if c.on_left { c.width } else { 0 };
                assert_eq!(menu_point(x + 40, 85), (40, 85));
                set_input_origin(menu_w, height, 100, corner);
                assert_eq!(menu_point(40, 85), (40, 85));
            }
        }
        reset();
    }

    #[test]
    fn attaching_card_keeps_every_menu_pixel_and_reuses_cached_art() {
        let _lock = super::super::tests::STATE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut frame = prepare_menu_frame(1080);
        frame.lines.truncate(1);
        frame.pointer = None;
        frame.preview = None;
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let render = |frame: &MenuFrame, corner| {
                let (_, bits, w, h, _) = paint_menu_into(screen, frame, 1920, corner).unwrap();
                (
                    w as usize,
                    h,
                    std::slice::from_raw_parts(bits, (w * h) as usize).to_vec(),
                )
            };
            let (mw, mh, menu) = render(&frame, 0);
            frame.preview = Some(Vehicle {
                hash: 0x1234,
                name: "Test Coupe".into(),
                class: "Supercars".into(),
                kind: Some(icons::Icon::Super),
                hover: None,
            });
            for corner in 0..4 {
                let (w, h, with_card) = render(&frame, corner);
                assert!(w > mw);
                assert_eq!(h, mh);
                let x = if corner & 1 == 0 { 0 } else { w - mw };
                for (row, orig) in with_card.chunks_exact(w).zip(menu.chunks_exact(mw)) {
                    assert_eq!(&row[x..x + mw], orig);
                }
                let cached = || {
                    CARD.with(|c| {
                        c.borrow()
                            .as_ref()
                            .unwrap()
                            .cards
                            .front()
                            .unwrap()
                            .1
                            .as_ptr()
                    })
                };
                let prior = cached();
                assert_eq!(render(&frame, corner).2, with_card);
                assert_eq!(cached(), prior);
            }
            ReleaseDC(std::ptr::null_mut(), screen);
            ui_cache_release();
            assert!(CARD.with(|c| c.borrow().is_none()));
        }
    }
    #[test]
    fn cursor_motion_matches_fresh_render_and_recent_cards_are_bounded() {
        let _lock = super::super::tests::STATE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut frame = prepare_menu_frame(720);
        frame.lines.clear();
        frame.toast = None;
        frame.preview = Some(Vehicle {
            hash: 0x1234,
            name: "Test Coupe".into(),
            class: "Supercars".into(),
            kind: Some(icons::Icon::Super),
            hover: None,
        });
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let render = |frame: &MenuFrame, corner| {
                let (_, bits, w, h, _) = paint_menu_into(screen, frame, 1280, corner).unwrap();
                std::slice::from_raw_parts(bits, (w * h) as usize).to_vec()
            };
            for corner in [0, 3] {
                frame.pointer = Some((20, 56));
                render(&frame, corner);
                assert!(CURSOR_PATCH.with(|p| p.borrow().is_some()));
                for pos in [(21, 57), (110, 8), (-4, 30), (310, 24), (20, 56)] {
                    frame.pointer = Some(pos);
                    let moved = render(&frame, corner);
                    CURSOR_PATCH.set(None);
                    assert_eq!(moved, render(&frame, corner));
                }
            }
            frame.pointer = None;
            let ids: Vec<u64> = (1..=RECENT as u64 + 1).collect();
            let set = |frame: &mut MenuFrame, id| {
                frame.preview.as_mut().unwrap().hash = id;
                render(frame, 3)
            };
            reset();
            let first = set(&mut frame, ids[0]);
            for &id in &ids[1..RECENT] {
                set(&mut frame, id);
            }
            let keys = || {
                CARD.with(|c| {
                    c.borrow()
                        .as_ref()
                        .unwrap()
                        .cards
                        .iter()
                        .map(|(k, _)| *k)
                        .collect::<Vec<_>>()
                })
            };
            let original = keys();
            assert_eq!(original.len(), RECENT);
            assert_eq!(first, set(&mut frame, ids[0]));
            assert_eq!(keys()[0], original[RECENT - 1]);
            set(&mut frame, ids[RECENT]);
            assert_eq!(keys().len(), RECENT);
            assert!(!keys().contains(&original[RECENT - 2]));
            frame.theme_idx = (frame.theme_idx + 1) % THEMES.len();
            assert_ne!(first, set(&mut frame, ids[0]));
            assert_eq!(keys().len(), 1);
            ReleaseDC(std::ptr::null_mut(), screen);
            ui_cache_release();
        }
    }
}
