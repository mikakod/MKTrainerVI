//! Catalog diagrams drawn in the menu's layered window. All coordinates used by
//! menu input stay relative to the original panel, including on the right edge.
use super::*;
use std::cell::{Cell, RefCell};

#[cfg(any(feature = "shipped", test))]
const PROFILES: &[u8] = include_bytes!("../../resources/shipped/vehicle-profiles.vec");
#[cfg(not(any(feature = "shipped", test)))]
const PROFILES: &[u8] = &[];

#[derive(Hash)]
pub(super) struct Vehicle {
    hash: u64,
    name: String,
    class: String,
    pub(super) hover: Option<usize>,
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
    let e = m.cats[Kind::Vehicle as usize].get(idx)?;
    Some(Vehicle {
        hash: e.hash,
        name: e.name.clone(),
        class: e.path.first().cloned().unwrap_or_default(),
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
    let height = if profile(vehicle.hash).is_some() {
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

// Sorted index of (model hash, relative offset). The drawing following the
// model name has six even-odd polygon layers in a 640 x 320 coordinate space.

fn profile(hash: u64) -> Option<(&'static str, &'static [u8])> {
    let count = u32::from_le_bytes(PROFILES.get(..4)?.try_into().ok()?) as usize;
    let (index, body) = PROFILES.get(4..)?.split_at_checked(count * 12)?;
    let records = index.as_chunks::<12>().0;
    let at = records
        .binary_search_by_key(&hash, |r| u64::from_le_bytes(r[..8].try_into().unwrap()))
        .ok()?;
    let offset = |r: &[u8; 12]| u32::from_le_bytes(r[8..].try_into().unwrap()) as usize;
    let entry = body.get(offset(&records[at])..records.get(at + 1).map_or(body.len(), offset))?;
    let end = entry.iter().position(|&b| b == 0)?;
    Some((std::str::from_utf8(&entry[..end]).ok()?, &entry[end + 1..]))
}

fn paths(
    mut data: &[u8],
    mut layer: impl FnMut(usize, &[POINT], &[i32]) -> Option<()>,
) -> Option<()> {
    fn count(data: &mut &[u8]) -> Option<usize> {
        Some(u16::from_le_bytes(data.split_off(..2)?.try_into().ok()?) as usize)
    }
    let mut pts = Vec::new();
    let mut sizes = Vec::new();
    for tone in 0..6 {
        pts.clear();
        sizes.clear();
        for _ in 0..count(&mut data)? {
            let n = count(&mut data)?;
            sizes.push(n as i32);
            let (mut x, mut y) = (0, 0);
            for _ in 0..n {
                let b = i32::from(*data.split_off_first()?);
                // Small steps share a byte. A longer step starts an absolute point.
                if b < 225 {
                    x += b / 15 - 7;
                    y += b % 15 - 7;
                } else {
                    let [hi, lo]: [u8; 2] = data.split_off(..2)?.try_into().ok()?;
                    x = i32::from(hi % 4) * 256 + i32::from(lo);
                    y = (b - 225) * 16 + i32::from(hi / 4);
                }
                if !(0..640).contains(&x) || !(0..320).contains(&y) {
                    return None;
                }
                pts.push(POINT { x, y });
            }
        }
        if !sizes.is_empty() {
            layer(tone, &pts, &sizes)?;
        }
    }
    data.is_empty().then_some(())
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
    data: &[u8],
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
        let mut scaled = Vec::new();
        paths(data, |tone, points, counts| {
            scaled.clear();
            scaled.extend(points.iter().map(|p| POINT {
                x: (p.x * stride + 320) / 640,
                y: (p.y * h * aa + 160) / 320,
            }));
            SetDCBrushColor(dib.dc, bgr(colors[tone]));
            (PolyPolygon(
                dib.dc,
                scaled.as_ptr(),
                counts.as_ptr(),
                counts.len() as i32,
            ) != 0)
                .then_some(())
        })?;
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
    let has_art = profile(vehicle.hash).is_some();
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
        let id = hash_val(&(vehicle.hash, &vehicle.name, &vehicle.class));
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
        let data = profile(vehicle.hash);
        let len = self.background.len();
        let alpha = &mut self.work_alpha;
        alpha.copy_from_slice(&self.alpha);
        let buf = unsafe { std::slice::from_raw_parts_mut(dib.bits.cast::<u32>(), len) };
        buf.copy_from_slice(&self.background);
        if let (Some((_, drawing)), Some(art)) = (data, self.supersample.as_ref()) {
            let ah = ((right - left - s(32)) / 2).min(divider - y0 - s(22));
            let aw = ah * 2;
            let start = (((y0 + divider - ah) / 2) * width + (left + right - aw) / 2) as usize;
            unsafe {
                illustration(
                    art,
                    frame.theme_idx,
                    aw,
                    ah,
                    drawing,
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
            let model = data.map_or("", |p| p.0);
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
    #[test]
    fn catalog_has_complete_drawings() {
        let catalog = include_str!("../../resources/shipped/vehicles.cache.txt");
        let mut keys = std::collections::HashSet::new();
        for row in catalog
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let hash = u64::from_str_radix(row.split_once('\t').unwrap().0, 16).unwrap();
            let (model, art) = profile(hash).unwrap_or_else(|| panic!("Missing {row}"));
            assert!(keys.insert(hash));
            assert!(!model.is_empty());
            let mut outline = false;
            paths(art, |tone, points, counts| {
                outline |= tone == 0;
                assert!(counts.iter().all(|n| *n >= 3));
                assert_eq!(counts.iter().sum::<i32>() as usize, points.len());
                Some(())
            })
            .unwrap_or_else(|| panic!("Invalid drawing for {model}"));
            assert!(outline, "Blank drawing for {model}");
        }
        assert_eq!(
            keys.len(),
            u32::from_le_bytes(PROFILES[..4].try_into().unwrap()) as usize
        );
        assert!(profile(0).is_none());
        assert!(paths(&[1, 0, 3, 0], |_, _, _| Some(())).is_none());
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
                hash: 0x9132b1fa6b156c7c,
                name: "Progen Emerus".into(),
                class: "Supercars".into(),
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
                hash: 0x9132b1fa6b156c7c,
                name: "Progen Emerus".into(),
                class: "Supercars".into(),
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
            hash: 0x9132b1fa6b156c7c,
            name: "Progen Emerus".into(),
            class: "Supercars".into(),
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
            let ids: Vec<_> = include_str!("../../resources/shipped/vehicles.cache.txt")
                .lines()
                .skip(1)
                .take(RECENT + 1)
                .map(|r| u64::from_str_radix(r.split_once('\t').unwrap().0, 16).unwrap())
                .collect();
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
