//! A pose proxy made from tapered, round-ended segments. Union each scanline
//! before blending so shared joints are as translucent as the rest of the body.
use super::super::{Cam, NEAR_PLANE, RECT, Surface, dot, mix_rgb, project_cam_space, sub};
use super::glow::Glow;

// Horizontal coverage in 1/256 pixel units. Keep integer edges for sorting.
const PIXEL: i32 = 256;
type Coverage = [i32; 3];

#[derive(Clone, Copy, Default)]
struct Point {
    x: f32,
    y: f32,
    scale: f32,
}

impl Point {
    fn towards(self, other: Self, t: f32) -> Self {
        Self {
            x: self.x + (other.x - self.x) * t,
            y: self.y + (other.y - self.y) * t,
            scale: self.scale + (other.scale - self.scale) * t,
        }
    }
}

struct Segment {
    ends: [[f32; 3]; 2], // x, y, radius in pixels
    sides: [[f32; 4]; 2], // x at y0, y0, y1, dx/dy
    top: f32,
    bottom: f32,
    zone: usize,
}

fn segment(a: Point, ra: f32, b: Point, rb: f32, zone: usize) -> Segment {
    let (ra, rb) = ((a.scale * ra).max(0.65), (b.scale * rb).max(0.65));
    let (dx, dy, dr) = (b.x - a.x, b.y - a.y, ra - rb);
    let d2 = dx * dx + dy * dy;
    // The two outer tangents join the end circles. A foreshortened
    // segment can collapse to one circle entirely inside the other.
    let mut sides = [[0.0; 4]; 2];
    if d2 > dr * dr {
        let length = (d2 - dr * dr).sqrt();
        for (side, k) in sides.iter_mut().zip([length, -length]) {
            let nx = (dx * dr - dy * k) / d2;
            let ny = (dy * dr + dx * k) / d2;
            let (y0, y1) = (a.y + ny * ra, b.y + ny * rb);
            if y0 != y1 {
                *side = [a.x + nx * ra, y0, y1, (dx - nx * dr) / (y1 - y0)];
            }
        }
    }
    Segment {
        ends: [[a.x, a.y, ra], [b.x, b.y, rb]],
        sides,
        top: (a.y - ra).min(b.y - rb),
        bottom: (a.y + ra).max(b.y + rb),
        zone,
    }
}

impl Segment {
    fn span(&self, y: f32, w: i32) -> Option<(i32, i32)> {
        if y < self.top || y > self.bottom {
            return None;
        }
        let (mut l, mut r) = (w as f32, 0.0_f32);
        for [x, cy, radius] in self.ends {
            let dx2 = radius * radius - (y - cy) * (y - cy);
            if dx2 >= 0.0 {
                let dx = dx2.sqrt();
                l = l.min(x - dx);
                r = r.max(x + dx);
            }
        }
        for [x, y0, y1, slope] in self.sides {
            if y >= y0.min(y1) && y <= y0.max(y1) {
                let edge = x + (y - y0) * slope;
                l = l.min(edge);
                r = r.max(edge);
            }
        }
        let fixed = |x: f32| (x * PIXEL as f32 + 0.5) as i32;
        let (left, right) = (fixed(l.max(0.0)), fixed(r.min(w as f32)));
        (left < right).then_some((left, right))
    }
}

fn project_pose(cam: &Cam, joints: &[[f32; 3]; 13], w: i32, h: i32) -> Option<[Point; 13]> {
    let (w, h) = (w as f32, h as f32);
    let mut pose = [Point::default(); 13];
    for (p, &joint) in pose.iter_mut().zip(joints) {
        let d = sub(joint, cam.pos);
        let depth = dot(d, cam.fwd);
        let scale = 0.5 * h / (depth * cam.t);
        if !depth.is_finite() || depth <= NEAR_PLANE || !(0.0 < scale && scale <= 2.5 * h) {
            return None;
        }
        let (x, y) = project_cam_space(cam, dot(d, cam.right), dot(d, cam.up), depth, w, h)?;
        *p = Point { x, y, scale };
    }
    Some(pose)
}

fn body(p: [Point; 13]) -> [Segment; 18] {
    let shoulders = p[1].towards(p[4], 0.5);
    let hips = p[7].towards(p[10], 0.5);
    let chest = shoulders.towards(hips, 0.22);
    let waist = shoulders.towards(hips, 0.70);
    // Radii are in metres. The hands and ankles mark the last tracked
    // joints, so extend the forearms and shins slightly past them.
    [
        segment(p[0], 0.098, shoulders.towards(p[0], 1.25), 0.103, 0),
        segment(p[0], 0.060, shoulders, 0.080, 1),
        segment(p[1], 0.078, p[4], 0.078, 1),
        segment(chest, 0.175, waist, 0.135, 1),
        segment(waist, 0.135, hips, 0.155, 2),
        segment(p[7], 0.098, p[10], 0.098, 2),
        segment(p[1], 0.078, p[2], 0.055, 1),
        segment(p[2], 0.059, p[3], 0.040, 1),
        segment(p[3], 0.046, p[2].towards(p[3], 1.34), 0.040, 1),
        segment(p[4], 0.078, p[5], 0.055, 1),
        segment(p[5], 0.059, p[6], 0.040, 1),
        segment(p[6], 0.046, p[5].towards(p[6], 1.34), 0.040, 1),
        segment(p[7], 0.098, p[8], 0.068, 2),
        segment(p[8], 0.075, p[9], 0.051, 2),
        segment(p[9], 0.051, p[8].towards(p[9], 1.08), 0.063, 2),
        segment(p[10], 0.098, p[11], 0.068, 2),
        segment(p[11], 0.075, p[12], 0.051, 2),
        segment(p[12], 0.051, p[11].towards(p[12], 1.08), 0.063, 2),
    ]
}

fn scanline(row: &[(i32, usize, i8)], y: i32, paint: &mut impl FnMut(RECT, Coverage)) {
    let strip = |left, right| RECT { left, right, top: y, bottom: y + 1 };
    let mut active = [0_i8; 3];
    let (mut start, mut zone) = (0_i32, None::<usize>);
    let mut edge = [0; 3];
    for &(x, z, delta) in row {
        active[z] += delta;
        // Head takes precedence over chest, then legs.
        let next = active.iter().position(|&count| count > 0);
        if next == zone {
            continue;
        }
        // The preceding span [start, x) can share either endpoint pixel
        // with other zones. Only emit a pixel once the sweep has passed it.
        let (first, last) = (start / PIXEL, x / PIXEL);
        if first == last {
            if let Some(id) = zone {
                edge[id] += x - start;
            }
        } else {
            let partial = start % PIXEL != 0;
            if partial && let Some(id) = zone {
                edge[id] += PIXEL - start % PIXEL;
            }
            if edge != [0; 3] {
                paint(strip(first, first + 1), edge);
                edge = [0; 3];
            }
            if let Some(id) = zone {
                let left = first + i32::from(partial);
                if left < last {
                    let mut full = [0; 3];
                    full[id] = PIXEL;
                    paint(strip(left, last), full);
                }
                edge[id] = x % PIXEL;
            }
        }
        (start, zone) = (x, next);
    }
    if edge != [0; 3] {
        paint(strip(start / PIXEL, start / PIXEL + 1), edge);
    }
}

fn raster<const N: usize>(parts: &[Segment; N], w: i32, h: i32, mut paint: impl FnMut(RECT, Coverage)) -> Option<RECT> {
    let mut bounds = RECT { left: w, top: h, right: 0, bottom: 0 };
    for part in parts {
        for [x, _, r] in part.ends {
            bounds.left = bounds.left.min((x - r).floor() as i32).max(0);
            bounds.right = bounds.right.max((x + r).ceil() as i32).min(w);
        }
        bounds.top = bounds.top.min(part.top.floor() as i32).max(0);
        bounds.bottom = bounds.bottom.max(part.bottom.ceil() as i32).min(h);
    }
    if bounds.left >= bounds.right || bounds.top >= bounds.bottom {
        return None;
    }
    let mut edges = [[(0, 0, 0_i8); 2]; N];
    for y in bounds.top..bounds.bottom {
        let mut n = 0;
        for part in parts {
            if let Some((l, r)) = part.span(y as f32 + 0.5, w) {
                edges[n] = [(l, part.zone, 1), (r, part.zone, -1)];
                n += 1;
            }
        }
        let row = edges[..n].as_flattened_mut();
        row.sort_unstable();
        scanline(row, y, &mut paint);
    }
    Some(bounds)
}

fn shade(coverage: Coverage, colours: [(u32, f32); 3]) -> (u32, f32) {
    let (mut rgb, mut alpha) = (0, 0.0);
    for (units, (colour, opacity)) in coverage.into_iter().zip(colours) {
        if units == PIXEL {
            return (colour, opacity);
        }
        if units == 0 || opacity == 0.0 {
            continue;
        }
        let a = opacity * (units as f32 / PIXEL as f32);
        if alpha == 0.0 {
            rgb = colour;
        } else if rgb != colour {
            rgb = mix_rgb(rgb, colour, a / (alpha + a));
        }
        alpha += a;
    }
    (rgb, alpha)
}

fn paint(s: &mut Surface, r: RECT, rgb: u32, alpha: f32) {
    if r.right == r.left + 1 {
        s.blend_premul(r.left, r.top, rgb, alpha);
    } else {
        s.fill_alpha_raw(&r, rgb, alpha);
    }
}

pub(super) fn draw(s: &mut Surface, cam: &Cam, joints: &[[f32; 3]; 13], colours: [(u32, f32); 3], glow: Option<(&mut Glow, f32)>) {
    let Some(pose) = project_pose(cam, joints, s.w, s.h) else { return };
    let parts = body(pose);
    if let Some((glow, strength)) = glow {
        // Retain this one scan conversion to draw the sharp core over its halo.
        glow.spans.clear();
        let dirty = raster(&parts, s.w, s.h, |r, coverage| {
            let (rgb, alpha) = shade(coverage, colours);
            if alpha > 0.0 {
                glow.spans.push((r, rgb, alpha));
            }
        });
        if let Some(r) = dirty {
            glow.draw(s, r, strength);
            for &(r, rgb, alpha) in &glow.spans {
                paint(s, r, rgb, alpha);
            }
        }
    } else if let Some(r) = raster(&parts, s.w, s.h, |r, coverage| {
        let (rgb, alpha) = shade(coverage, colours);
        paint(s, r, rgb, alpha);
    }) {
        s.record(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_motion_transfers_coverage_without_brightness_steps() {
        for i in 0..=4 {
            let p = Point { x: 2.0 + i as f32 * 0.25, y: 0.5, scale: 1.0 };
            let mut row = [0; 5];
            let dirty = raster(&[segment(p, 1.0, p, 1.0, 1)], 5, 1, |r, coverage| {
                row[r.left as usize..r.right as usize].fill(coverage[1]);
            }).unwrap();
            let shift = i * PIXEL / 4;
            assert_eq!(row, [0, PIXEL - shift, PIXEL, shift, 0]);
            assert_eq!((dirty.left, dirty.right), (1 + i32::from(i == 4), 3 + i32::from(i > 0)));
        }
    }

    #[test]
    fn touching_zones_share_one_pixel_even_over_another_segment() {
        let disc = |x, zone| {
            let p = Point { x, y: 0.5, scale: 1.0 };
            segment(p, 1.0, p, 1.0, zone)
        };
        let mut row = [None; 5];
        raster(&[disc(1.25, 1), disc(3.25, 0), disc(2.5, 2)], 5, 1, |r, coverage| {
            for pixel in &mut row[r.left as usize..r.right as usize] {
                assert!(pixel.replace(coverage).is_none());
            }
        }).unwrap();
        let shared = row[2].unwrap();
        assert_eq!(shared, [192, 64, 0]);
        assert_eq!(shade(shared, [(0xff0000, 1.0), (0x0000ff, 0.5), (0, 0.0)]), (0xdb0024, 0.875));
        assert_eq!(shade(shared, [(0x28eaff, 0.75); 3]), (0x28eaff, 0.75));
    }

    #[test]
    fn clipped_overlaps_preserve_gaps_and_blend_once() {
        let point = |x| Point { x, y: 4.5, scale: 1.0 };
        let parts = [
            segment(point(-4.0), 2.0, point(6.0), 2.0, 2),
            segment(point(2.0), 2.0, point(5.0), 2.0, 1),
            segment(point(4.0), 1.0, point(4.0), 1.0, 0),
            segment(point(11.0), 1.0, point(14.0), 2.0, 2),
        ];
        let mut pixels = [[None; 12]; 8];
        let dirty = raster(&parts, 12, 8, |r, coverage| {
            assert!(coverage.iter().sum::<i32>() <= PIXEL);
            let zone = coverage.iter().position(|&amount| amount > 0).unwrap();
            for x in r.left..r.right {
                assert!(pixels[r.top as usize][x as usize].replace(zone).is_none());
            }
        }).unwrap();
        assert_eq!((dirty.left, dirty.right), (0, 12));
        assert_eq!(pixels[4], [Some(1), Some(1), Some(1), Some(0), Some(0), Some(1), Some(1), Some(2), None, None, Some(2), Some(2)]);
    }

    #[test]
    fn upper_body_above_cover_keeps_separate_leg_colour() {
        let joint = |x: f32, z: f32| Point { x: 80.0 + x * 80.0, y: 80.0 - z * 80.0, scale: 80.0 };
        let parts = body([
            joint(0.0, 0.74),
            joint(-0.18, 0.50), joint(-0.36, 0.25), joint(-0.32, 0.05),
            joint(0.18, 0.50), joint(0.36, 0.25), joint(0.32, 0.05),
            joint(-0.10, 0.0), joint(-0.16, -0.4), joint(-0.18, -0.8),
            joint(0.10, 0.0), joint(0.16, -0.4), joint(0.18, -0.8),
        ]);
        let mut pixels = [[3_u8; 160]; 160];
        raster(&parts, 160, 160, |r, coverage| {
            let zone = coverage.iter().position(|&amount| amount > 0).unwrap();
            pixels[r.top as usize][r.left as usize..r.right as usize].fill(zone as u8);
        }).unwrap();
        assert_eq!([pixels[20][80], pixels[56][80], pixels[80][80]], [0, 1, 2]);
        assert_eq!([pixels[112][67], pixels[112][80], pixels[112][93]], [2, 3, 2]);
    }

    #[test]
    fn perspective_and_invalid_poses() {
        let cam = Cam { pos: [0.0; 3], right: [1., 0., 0.], up: [0., 0., 1.], fwd: [0., 1., 0.], t: 1., aspect: 1. };
        let mut joints = [[0., 2., 0.]; 13];
        joints[1] = [0., 4., 0.];
        let pose = project_pose(&cam, &joints, 100, 100).unwrap();
        assert_eq!(pose[0].scale, pose[1].scale * 2.);
        for depth in [f32::NAN, -1., 0.11] {
            joints[2][1] = depth;
            assert!(project_pose(&cam, &joints, 100, 100).is_none());
        }
    }
}
