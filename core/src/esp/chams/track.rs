//! The camera and NPC origin are live every draw. Only the joint offsets
//! and cover results arrive at the slower script-thread sampling rate.
use super::sample::{Bones, Key, Pose, Survey, Vec3, distance2};
use super::{mix_rgb, sub};
use std::time::{Duration, Instant};

// Keep the ray timeout separate from the visual lifetime. At 30 fps the
// six actors take at least 100 ms per round, plus the async result delay.
const HOLD: Duration = Duration::from_millis(280);
const EXPIRE: Duration = Duration::from_millis(420);
// Give the first async results a chance to arrive before using coarser cover.
const PROBE_GRACE: Duration = Duration::from_millis(50);
type Colour = (u32, f32);

#[derive(Clone, Copy)]
struct Region {
    sampled: Instant,
    visible: bool,
    changing: bool,
    weight: f32,
}

impl Region {
    fn observe(slot: &mut Option<Self>, visible: bool, at: Instant) {
        if let Some(r) = slot {
            // A partial survey may be returned several times. It only
            // counts as one observation, even if other rays are still busy.
            if at <= r.sampled {
                return;
            }
            if at - r.sampled < EXPIRE {
                let opposite = visible != r.visible;
                if opposite && r.changing {
                    r.visible = visible;
                }
                r.changing = r.visible != visible;
                r.sampled = at;
                return;
            }
        }
        *slot = Some(Self { sampled: at, visible, changing: false, weight: if visible { 1.0 } else { 0.0 } });
    }

    fn colour(&mut self, now: Instant, step: f32, styles: [Colour; 2]) -> Colour {
        let age = now.saturating_duration_since(self.sampled);
        if age >= EXPIRE {
            return (0, 0.0);
        }
        let fade = 1.0 - age.saturating_sub(HOLD).as_secs_f32() / (EXPIRE - HOLD).as_secs_f32();
        self.weight = if self.visible { (self.weight + step).min(1.0) } else { (self.weight - step).max(0.0) };
        // Blend premultiplied contributions so a hidden (0%) style doesn't
        // darken or tint its visible counterpart during the transition.
        let [(behind, a), (visible, b)] = styles;
        let alpha = a * (1.0 - self.weight) + b * self.weight;
        if alpha == 0.0 {
            return (0, 0.0);
        }
        (mix_rgb(behind, visible, b * self.weight / alpha), alpha * fade)
    }
}

pub(super) struct Track {
    pub(super) key: Key,
    pub(super) bones: Bones,
    pub(super) sampled: Instant,
    origin: Vec3,
    previous_draw: Instant,
    offsets: Pose,
    goal: Pose,
    cover: [Option<Region>; 3],
    entity: Option<Region>,
    first_pose: Instant,
}

impl Track {
    pub(super) fn new(s: &Survey, now: Instant) -> Self {
        let offsets = s.pose.map(|joint| sub(joint, s.origin));
        let mut track = Self {
            key: s.key, bones: s.bones, sampled: s.started, origin: s.origin,
            previous_draw: now, offsets, goal: offsets, cover: [None; 3],
            entity: None, first_pose: s.started,
        };
        track.observe_cover(s);
        track
    }

    pub(super) fn fresh(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.sampled) < EXPIRE
    }

    pub(super) fn needs_visibility(&self, now: Instant) -> bool {
        self.cover.iter().any(|r| r.is_none_or(|r| now.saturating_duration_since(r.sampled) >= HOLD / 2))
    }

    fn follows(&self, pos: Vec3, now: Instant) -> bool {
        // Allow for a passenger moving at driving speed between samples,
        // while still rejecting a discontinuous warp to another location.
        let limit = 1.5 + 90.0 * now.saturating_duration_since(self.sampled).as_secs_f32();
        distance2(pos, self.origin) <= limit * limit
    }

    pub(super) fn observe(&mut self, s: &Survey, now: Instant) {
        if s.started > self.sampled {
            if !self.follows(s.origin, s.started) || self.bones != s.bones {
                *self = Self::new(s, now);
                return;
            }
            self.sampled = s.started;
            self.origin = s.origin;
            self.goal = s.pose.map(|joint| sub(joint, s.origin));
        }
        self.observe_cover(s);
    }

    fn observe_cover(&mut self, s: &Survey) {
        if let Some(visible) = s.entity_visible {
            Region::observe(&mut self.entity, visible, s.started);
        }
        for (region, result) in self.cover.iter_mut().zip(s.visible()) {
            if let Some(visible) = result {
                Region::observe(region, visible, s.started);
            }
        }
    }

    pub(super) fn frame(&mut self, now: Instant, pos: Vec3, styles: [Colour; 2]) -> Option<(Pose, [Colour; 3])> {
        if !self.fresh(now) || !self.follows(pos, now) {
            return None;
        }
        let dt = now.saturating_duration_since(self.previous_draw).as_secs_f32();
        self.previous_draw = now;
        // The fallback is a separate observation. It must never count as
        // confirmation of a head, torso or leg ray, even when a style is 0%.
        let fallback = self.entity.as_mut()
            .filter(|r| now.saturating_duration_since(self.first_pose) >= PROBE_GRACE
                && now.saturating_duration_since(r.sampled) < HOLD)
            .map(|r| r.colour(now, dt / 0.065, styles));
        let colours = self.cover.each_mut().map(|zone| {
            if let Some(colour) = fallback
                && zone.is_none_or(|r| now.saturating_duration_since(r.sampled) >= HOLD)
            {
                return colour;
            }
            zone.as_mut().map_or((0, 0.0), |r| r.colour(now, dt / 0.065, styles))
        });
        let blend = 1.0 - (-dt / 0.026).exp();
        for (offset, goal) in self.offsets.iter_mut().zip(&self.goal) {
            for i in 0..3 {
                offset[i] += (goal[i] - offset[i]) * blend;
            }
        }
        let joints = self.offsets.map(|v| std::array::from_fn(|i| pos[i] + v[i]));
        Some((joints, colours))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Key = (17, 2, 3);
    const STYLES: [Colour; 2] = [(0xff8000, 0.6), (0x00ffff, 0.8)];
    const CLEAR: [Option<bool>; 3] = [Some(true); 3];

    #[test]
    fn pending_pose_uses_entity_cover_until_individual_results_arrive() {
        let now = Instant::now();
        let mut pending = Survey::simulated(KEY, now, [None; 3]);
        pending.entity_visible = Some(false);
        let mut track = Track::new(&pending, now);
        assert!(track.needs_visibility(now));
        assert_eq!(track.frame(now, [0.; 3], STYLES).unwrap().1, [(0, 0.); 3]);
        let later = now + PROBE_GRACE;
        assert_eq!(track.frame(later, [0.; 3], STYLES).unwrap().1, [STYLES[0]; 3]);

        // The same survey gets polled again. A resolved head immediately wins
        // over the whole-body estimate without resetting the other two zones.
        track.observe(&Survey::simulated(KEY, now, [Some(true), None, None]), later);
        let (_, colours) = track.frame(later, [0.; 3], STYLES).unwrap();
        assert_eq!(colours, [STYLES[1], STYLES[0], STYLES[0]]);
        let (_, hidden) = track.frame(later, [0.; 3], [STYLES[0], (0, 0.)]).unwrap();
        assert_eq!(hidden[0], (0, 0.));
        track.observe(&Survey::simulated(KEY, now, CLEAR), later);
        assert!(!track.needs_visibility(later));
        assert_eq!(track.frame(later, [0.; 3], STYLES).unwrap().1, [STYLES[1]; 3]);
    }

    #[test]
    fn continued_ray_failure_keeps_a_live_pose_but_never_a_stale_one() {
        let start = Instant::now();
        let mut track = Track::new(&Survey::simulated(KEY, start, CLEAR), start);
        for i in 1..=8 {
            let now = start + Duration::from_millis(100 * i);
            let mut pending = Survey::simulated(KEY, now, [None; 3]);
            pending.entity_visible = Some(false);
            track.observe(&pending, now);
            let (_, c) = track.frame(now, [0.; 3], STYLES).unwrap();
            let expected = if now - start < HOLD { STYLES[1] } else { STYLES[0] };
            assert_eq!(c, [expected; 3]);
        }
        assert!(track.frame(track.sampled + EXPIRE, [0.; 3], STYLES).is_none());
    }

    #[test]
    fn isolated_colour_errors_and_repeated_polls_do_not_flash() {
        let t = Instant::now();
        let mut track = Track::new(&Survey::simulated(KEY, t, CLEAR), t);
        for i in 1..=10 {
            let now = t + Duration::from_millis(40 * i);
            let s = Survey::simulated(KEY, now, [Some(i % 2 == 0), Some(true), None]);
            track.observe(&s, now);
            track.observe(&s, now);
            let (_, c) = track.frame(now, [0.; 3], STYLES).unwrap();
            assert_eq!(c[0], STYLES[1]);
            assert_eq!(c[1], STYLES[1]);
            if now - t <= HOLD {
                assert_eq!(c[2], STYLES[1]);
            } else {
                assert!(c[2].1 < STYLES[1].1);
            }
        }
    }

    #[test]
    fn changed_cover_blends_only_after_confirmation_and_eventually_settles() {
        let t = Instant::now();
        let mut track = Track::new(&Survey::simulated(KEY, t, CLEAR), t);
        for ms in [30, 60] {
            let now = t + Duration::from_millis(ms);
            track.observe(&Survey::simulated(KEY, now, [Some(false), Some(true), None]), now);
            let (_, c) = track.frame(now, [0.; 3], STYLES).unwrap();
            if ms == 30 {
                assert_eq!(c[0], STYLES[1]);
            } else {
                assert!(c[0].1 > STYLES[0].1 && c[0].1 < STYLES[1].1);
            }
        }
        let (_, c) = track.frame(t + Duration::from_millis(140), [0.; 3], STYLES).unwrap();
        assert_eq!(c, [STYLES[0], STYLES[1], STYLES[1]]);
        for ms in [360, 660] {
            let now = t + Duration::from_millis(ms);
            track.observe(&Survey::simulated(KEY, now, CLEAR), now);
        }
        assert!(track.cover[0].unwrap().visible);
    }

    #[test]
    fn moving_passenger_follows_live_origin_and_smooths_only_the_limbs() {
        let t = Instant::now();
        let mut track = Track::new(&Survey::simulated(KEY, t, CLEAR), t);
        let next = t + Duration::from_millis(100);
        // 40 m/s. The former 1.5 m cutoff hid the passenger after 38 ms.
        let (pose, _) = track.frame(next, [4., 0., 0.], STYLES).unwrap();
        assert_eq!(pose[0], [4., 0., 0.]);
        let mut moving = Survey::simulated(KEY, next, [None; 3]);
        moving.origin = [4., 0., 0.];
        moving.pose = [moving.origin; 13];
        moving.pose[3][2] = 0.3;
        track.observe(&moving, next);
        let (pose, c) = track.frame(next + Duration::from_millis(10), [4.4, 0., 0.], STYLES).unwrap();
        assert_eq!(pose[3][0], 4.4);
        assert!(pose[3][2] > 0.0 && pose[3][2] < 0.3);
        assert_eq!(c, [STYLES[1]; 3]);
        assert!(track.frame(next, [100., 0., 0.], STYLES).is_none());
        assert!(track.frame(next + EXPIRE, moving.origin, STYLES).is_none());
    }
}
