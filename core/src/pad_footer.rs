//! Face buttons in physical order: bottom, right, left, top.
use super::*;
use crate::padmenu::Family;

pub(super) fn override_family(style: &str, detected: Family) -> Option<Family> {
    match style {
        "PC" => None,
        "PlayStation" => Some(Family::Ps),
        "Xbox" => Some(Family::XInput),
        _ => Some(detected),
    }
}

#[derive(Hash)]
pub(super) struct Prompts {
    family: Family,
    pub(super) labels: [&'static str; 4],
}

impl Prompts {
    pub(super) fn new(family: Family, m: &Menu, pins: &[usize]) -> Self {
        let row = m.rows.get(m.sel.last().copied().unwrap_or(0));
        let labels = if let Some(search) = &m.search {
            let (add, del) = if m.pad_picker.is_some() { ("Add", "Delete") } else { ("", "") };
            [if search.hits.is_empty() { "" } else { "Select" }, "Cancel", add, del]
        } else if m.renaming.is_some() {
            let (add, del) = if m.pad_picker.is_some() { ("Add", "Delete") } else { ("", "") };
            ["Select", "Cancel", add, del]
        } else {
            let pin = match row.and_then(pin_id).filter(|&id| valid_pin(id)) {
                Some(id) if pins.contains(&id) => "Unpin",
                Some(_) => "Favourite",
                None => "",
            };
            let top = if rename_target(m, row).is_some() { "Rename" } else { "Search" };
            [if matches!(row, None | Some(Row::Empty)) { "" } else { "Select" }, "Back", pin, top]
        };
        Self { family, labels }
    }

    pub(super) fn letters(&self) -> [&'static str; 4] {
        match self.family {
            Family::Ps => [""; 4],
            Family::XInput => ["A", "B", "X", "Y"],
            Family::Nintendo => ["B", "A", "Y", "X"],
        }
    }

    // Measure localized labels and share spare space between actions. Cap only
    // the longest labels if necessary, leaving short ones intact.
    pub(super) fn layout(&self, area: RECT, size: i32, measure: impl Fn(&str) -> i32) -> Vec<(usize, RECT, RECT)> {
        let mut widths = self.labels.map(|key| if key.is_empty() { 0 } else { measure(tr(key)).max(1) });
        let count = widths.iter().filter(|&&w| w > 0).count() as i32;
        let gap = size / 4;
        let budget = area.right - area.left - count * (size + gap) - (count - 1) * gap;
        let mut sorted = widths;
        sorted.sort_unstable();
        let mut remaining = budget;
        for (i, width) in sorted.into_iter().enumerate() {
            let cap = remaining / (4 - i as i32);
            if width > cap {
                widths = widths.map(|w| w.min(cap));
                break;
            }
            remaining -= width;
        }
        let spare = budget - widths.iter().sum::<i32>();
        let step = gap + spare / count;
        let mut x = area.left + (spare / count) / 2;
        let mut items = Vec::with_capacity(count as usize);
        for (i, width) in widths.into_iter().enumerate() {
            if width == 0 { continue; }
            let icon = RECT { left: x, right: x + size, ..area };
            let left = icon.right + gap;
            let label = RECT { left, right: left + width, ..area };
            items.push((i, icon, label));
            x = label.right + step;
        }
        items
    }
}

// Draw PlayStation shapes directly so all locale fonts get the same symbols.
pub(super) fn badge(px: &mut [u32], alpha: &mut [u8], stride: i32, r: RECT, shape: Option<usize>, pal: &Palette) {
    let size = r.right - r.left;
    let radius = size as f32 * 0.5;
    let top = (r.top + r.bottom - size) / 2;
    let h = px.len() as i32 / stride;
    let cx = r.left as f32 + radius;
    let cy = top as f32 + radius;
    paint_circle(px, alpha, stride, h, cx, cy, radius, pal.accent, 0.15);
    let Some(shape) = shape else { return };
    let stroke = (radius * 0.085).max(0.65);
    for y in top..top + size {
        for x in r.left..r.right {
            let u = (x as f32 + 0.5 - cx).abs();
            let v = y as f32 + 0.5 - cy;
            let d = match shape {
                0 => ((u - v.abs()).abs() * 0.707).max(u.max(v.abs()) - radius * 0.43),
                1 => (u.hypot(v) - radius * 0.54).abs(),
                2 => (u.max(v.abs()) - radius * 0.45).abs(),
                _ => (0.866 * u - 0.5 * v - radius * 0.31).max(v - radius * 0.38).abs(),
            };
            let coverage = (stroke + 0.5 - d).clamp(0.0, 1.0);
            if coverage > 0.0 {
                blend_px(px, alpha, (y * stride + x) as usize, pal.accent, coverage);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_follow_buttons_and_selection() {
        let mut m = Menu { rows: vec![Row::Section(0), Row::Action(FAVOURITES)], ..Default::default() };
        let ps = Prompts::new(Family::Ps, &m, &[]);
        assert_eq!(ps.labels, ["Select", "Back", "Favourite", "Search"]);
        assert_eq!(ps.letters(), [""; 4]);
        let xbox = Prompts::new(Family::XInput, &m, &[SUB]);
        assert_eq!(xbox.letters(), ["A", "B", "X", "Y"]);
        assert_eq!(xbox.labels[2], "Unpin");
        m.sel = vec![1];
        let switch = Prompts::new(Family::Nintendo, &m, &[]);
        assert_eq!(switch.letters(), ["B", "A", "Y", "X"]);
        assert_eq!(switch.labels[2], "");
        m.renaming = Some((0, String::new()));
        assert_eq!(Prompts::new(Family::Ps, &m, &[]).labels, ["Select", "Cancel", "", ""]);
        m.pad_picker = Some(0);
        assert_eq!(Prompts::new(Family::Ps, &m, &[]).labels, ["Select", "Cancel", "Add", "Delete"]);
        m.renaming = None;
        m.search = Some(Search { text: String::new(), hits: vec![], sel: 0, cat: None });
        assert_eq!(Prompts::new(Family::Ps, &m, &[]).labels, ["", "Cancel", "Add", "Delete"]);
        m.search.as_mut().unwrap().hits.push(0);
        assert_eq!(Prompts::new(Family::Ps, &m, &[]).labels, ["Select", "Cancel", "Add", "Delete"]);
        m.pad_picker = None;
        assert_eq!(Prompts::new(Family::Ps, &m, &[]).labels, ["Select", "Cancel", "", ""]);
    }

    #[test]
    fn long_labels_fit_without_hiding_buttons() {
        let p = Prompts { family: Family::Ps, labels: ["Select", "Back", "Favourite", "Search"] };
        for height in [720, 1080, 1440, 2160] {
            let s = menu_scale(height);
            let area = RECT { left: s(24), top: 0, right: s(376), bottom: s(28) };
            let items = p.layout(area, s(20), |label| s(label.len() as i32 * 24));
            assert_eq!(items.len(), 4);
            let mut end = area.left;
            for (_, icon, text) in items {
                assert!(icon.left >= end && text.left > icon.right && text.right > text.left);
                end = text.right;
            }
            assert!(end <= area.right);
        }
    }
}
