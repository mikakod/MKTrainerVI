//! Blur the already shaded silhouette in a small grid around the actor.
//! Each cell sums a 4x4 block of premultiplied pixels. The grid stays aligned
//! to the screen as the actor moves, including fractional coverage at edges.
use super::super::{RECT, Surface, premul_blend_pixel};

#[derive(Default)]
pub(super) struct Glow {
    pub(super) spans: Vec<(RECT, u32, f32)>,
    cells: Vec<u64>,
    scratch: Vec<u64>,
}

// Four 16-bit lanes (A, R, G, B). Each channel is at most 16 * 255.
// Even the unnormalised five-tap filter fits: 16 * 16 * 255 < 65536.
const LANES: u64 = 0x0fff_0fff_0fff_0fff;

fn pixel(rgb: u32, alpha: f32) -> u64 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u64;
    let channel = |shift: u32| (u64::from((rgb >> shift) & 255) * a + 127) / 255;
    a << 48 | channel(16) << 32 | channel(8) << 16 | channel(0)
}

fn blur(data: &[u64], i: usize, step: usize) -> u64 {
    let outer = data[i - 2 * step] + data[i + 2 * step];
    let inner = data[i - step] + data[i + step];
    ((outer + 4 * inner + 6 * data[i]) >> 4) & LANES
}

fn blend(dst: &mut u32, value: u64) {
    // Horizontal interpolation has weights summing to 8. Divide by the
    // additional 16 samples per cell as we pack back into a DIB pixel.
    let a = (value >> 55) as u32;
    if a == 0 { return; }
    let r = (value >> 39) as u32 & 255;
    let g = (value >> 23) as u32 & 255;
    let b = (value >> 7) as u32 & 255;
    *dst = premul_blend_pixel(*dst, 255 - a, a << 24 | r << 16 | g << 8 | b);
}

impl Glow {
    fn prepare(&mut self, r: RECT, strength: f32) -> RECT {
        // Pad the two-cell blur with empty cells for bilinear sampling.
        let x0 = (r.left / 4 - 4) * 4;
        let y0 = (r.top / 4 - 4) * 4;
        let w = ((r.right - x0 + 3) / 4 + 4) as usize;
        let h = ((r.bottom - y0 + 3) / 4 + 4) as usize;
        self.cells.clear();
        self.cells.resize(w * h, 0);
        self.scratch.resize(w * h, 0);
        for &(span, rgb, alpha) in &self.spans {
            let src = pixel(rgb, alpha * strength);
            let row = ((span.top - y0) / 4) as usize * w;
            let left = (span.left - x0) as usize;
            let right = (span.right - x0) as usize;
            let first = row + left / 4;
            let last = row + (right - 1) / 4;
            if first == last {
                self.cells[first] += src * (right - left) as u64;
            } else {
                self.cells[first] += src * (4 - left % 4) as u64;
                for cell in &mut self.cells[first + 1..last] {
                    *cell += src * 4;
                }
                self.cells[last] += src * (1 + (right - 1) % 4) as u64;
            }
        }
        for y in 2..h - 2 {
            for i in y * w + 2..(y + 1) * w - 2 {
                self.scratch[i] = blur(&self.cells, i, w);
            }
        }
        for y in 2..h - 2 {
            let row = &mut self.scratch[y * w..(y + 1) * w];
            row[..2].fill(0);
            row[w - 2..].fill(0);
            for x in 2..w - 2 {
                self.cells[y * w + x] = blur(row, x, 1);
            }
        }
        RECT { left: x0, top: y0, right: x0 + 4 * w as i32, bottom: y0 + 4 * h as i32 }
    }

    fn draw_row(&self, bounds: RECT, y: i32, pixels: &mut [u32]) {
        let w = ((bounds.right - bounds.left) / 4) as usize;
        let offset = y - bounds.top - 2;
        let row = (offset / 4) as usize * w;
        // Interpolate between cell centres at pixel centres (1/8, 3/8, ...).
        let f = (2 * (offset % 4) + 1) as u64;
        let sample = |i| ((self.cells[i] * (8 - f) + self.cells[i + w] * f) >> 3) & LANES;
        let mut a = 0_u64;
        for x in 1..w - 2 {
            let b = sample(row + x + 1);
            // Below 16 in both alpha lanes, all four interpolated
            // contributions round to zero in blend().
            if (a | b) >= 1_u64 << 52 {
                let left = bounds.left + 4 * x as i32 + 2;
                if left >= 0 && let Some(group) = pixels.get_mut(left as usize..left as usize + 4) {
                    blend(&mut group[0], a * 7 + b);
                    blend(&mut group[1], a * 5 + b * 3);
                    blend(&mut group[2], a * 3 + b * 5);
                    blend(&mut group[3], a + b * 7);
                } else {
                    for t in 0..4 {
                        if let Some(dst) = pixels.get_mut((left + t) as usize) {
                            let k = (2 * t + 1) as u64;
                            blend(dst, a * (8 - k) + b * k);
                        }
                    }
                }
            }
            a = b;
        }
    }

    // Keep the optional blur out of the ordinary silhouette drawing loop.
    #[inline(never)]
    pub(super) fn draw(&mut self, s: &mut Surface, r: RECT, strength: f32) {
        let bounds = self.prepare(r, strength);
        s.record(bounds);
        for y in (bounds.top + 6).max(0)..(bounds.bottom - 6).min(s.h) {
            self.draw_row(bounds, y, s.pixel_row(y));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(glow: &mut Glow, r: RECT, rgb: u32, strength: f32) -> [[u32; 64]; 48] {
        glow.spans.clear();
        for top in r.top..r.bottom {
            glow.spans.push((RECT { top, bottom: top + 1, ..r }, rgb, 1.0));
        }
        let bounds = glow.prepare(r, strength);
        let mut pixels = [[0; 64]; 48];
        for y in (bounds.top + 6).max(0)..(bounds.bottom - 6).min(48) {
            glow.draw_row(bounds, y, &mut pixels[y as usize]);
        }
        pixels
    }

    #[test]
    fn partial_cells_and_clipped_edges_match_single_pixel_spans() {
        let mut wide = Glow::default();
        let mut single = Glow::default();
        for left in 0..4 {
            for right in 60..=64 {
                let rect = RECT { left, top: 1, right, bottom: 47 };
                let expected = render(&mut wide, rect, 0xff16ca, 0.65);
                single.spans.clear();
                for y in rect.top..rect.bottom {
                    for x in left..right {
                        single.spans.push((RECT { left: x, top: y, right: x + 1, bottom: y + 1 }, 0xff16ca, 1.0));
                    }
                }
                let bounds = single.prepare(rect, 0.65);
                for y in 0..48 {
                    let mut row = [0; 64];
                    single.draw_row(bounds, y, &mut row);
                    assert_eq!(row, expected[y as usize]);
                }
            }
        }
    }

    #[test]
    fn halo_falls_off_smoothly_and_respects_strength() {
        let mut glow = Glow::default();
        let rect = RECT { left: 16, top: 0, right: 48, bottom: 48 };
        let full = render(&mut glow, rect, 0xffffff, 1.0);
        let half = render(&mut glow, rect, 0xffffff, 0.5);
        assert_eq!(full[24][32], 0xffff_ffff);
        assert!(full[24][6..16].windows(2).all(|p| p[0] <= p[1]));
        assert!(full[24][15] > half[24][15] && half[24][15] > 0);
        assert_eq!(full[24][0], 0);
        assert_eq!(render(&mut glow, rect, 0xffffff, 0.0), [[0; 64]; 48]);
    }

    #[test]
    fn clipped_glow_reuses_storage_without_leaking_another_actors_colour() {
        let mut glow = Glow::default();
        render(&mut glow, RECT { left: 0, top: 0, right: 64, bottom: 48 }, 0xff00ff, 1.0);
        let r = RECT { left: 59, top: 41, right: 64, bottom: 48 };
        let p = render(&mut glow, r, 0x00ff00, 1.0);
        assert_eq!(p, render(&mut Glow::default(), r, 0x00ff00, 1.0));
        assert_eq!(p[47][63] & 0xff00ff, 0);
        assert!(p[47][63] >> 24 > 0);
    }
}
