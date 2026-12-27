//! Approximate NPC silhouettes in the existing ESP window. All native work
//! runs on the script thread. The overlay never waits for a pose or a ray.
mod glow;
mod partner;
mod sample;
mod silhouette;
mod track;

use super::{ALLY, ANIMAL, Cam, Classification, DEAD, Ent, HOSTILE, POLICE, Surface, distance_fade, dot, mix_rgb, project, step_opt, sub};
use crate::lang::tr;
use crate::locate::Game;
use crate::scriptthread;
pub(super) use partner::{Partner, PartnerScan};
use sample::{Key, Survey};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};
use track::Track;

// Odd epochs are enabled. A quick off/on must invalidate already queued work.
static EPOCH: AtomicUsize = AtomicUsize::new(0);
// Saved as indices in esp_chams_targets. Keep existing entries in order.
pub(crate) const TARGETS: [&str; 5] = ["All NPCs", "Enemies & Police", "Enemies", "Partner Only", "Partner & Enemies"];
pub(super) const ALL_NPCS: usize = 0;
pub(super) const ENEMIES_POLICE: usize = 1;
pub(super) const PARTNER_ONLY: usize = 3;
const PARTNER_AND_ENEMIES: usize = 4;
pub(crate) const DEFAULT_TARGET: usize = PARTNER_AND_ENEMIES;
static TARGET_MODE: AtomicUsize = AtomicUsize::new(DEFAULT_TARGET);
const DEFAULT_STRENGTH: usize = 6;
static EMISSION: AtomicBool = AtomicBool::new(false);
static STRENGTH: AtomicUsize = AtomicUsize::new(DEFAULT_STRENGTH);
pub(crate) const LABELS: [&str; 4] = ["Visible Colour", "Visible Brightness", "Behind Wall Colour", "Behind Wall Brightness"];
pub(crate) const COLOURS: [(&str, u32); 9] = [
    ("Cyan", 0x28eaff), ("Red", 0xff4056), ("Orange", 0xff852b),
    ("Yellow", 0xffdf40), ("Green", 0x47ef88), ("Blue", 0x508aff),
    ("Violet", 0xb180ff), ("Pink", 0xff69bf), ("White", 0xffffff),
];
const DEFAULTS: [usize; 4] = [0, 10, 2, 7];
static OPTIONS: [AtomicUsize; 4] = [
    AtomicUsize::new(DEFAULTS[0]), AtomicUsize::new(DEFAULTS[1]),
    AtomicUsize::new(DEFAULTS[2]), AtomicUsize::new(DEFAULTS[3]),
];

pub(crate) fn enabled() -> bool {
    EPOCH.load(Ordering::Relaxed) & 1 != 0
}

pub(super) fn showing() -> bool {
    enabled() && (OPTIONS[1].load(Ordering::Relaxed) != 0 || OPTIONS[3].load(Ordering::Relaxed) != 0)
}

pub(crate) fn set_enabled(on: bool) {
    let _ = EPOCH.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
        ((v & 1 != 0) != on).then(|| v.wrapping_add(1))
    });
}

pub(crate) fn reset() {
    set_enabled(false);
    set_target_mode(DEFAULT_TARGET);
    set_emission(false, None);
    for (i, v) in DEFAULTS.into_iter().enumerate() {
        set_option(i, v);
    }
}

pub(crate) fn label() -> String {
    format!("{}: {}", tr("Chams"), tr(if enabled() { "on" } else { "off" }))
}

pub(crate) fn toggle() -> String {
    set_enabled(!enabled());
    label()
}

pub(crate) fn emission_enabled() -> bool {
    EMISSION.load(Ordering::Relaxed)
}

pub(crate) fn emission_strength() -> usize {
    STRENGTH.load(Ordering::Relaxed)
}

pub(crate) fn set_emission(on: bool, strength: Option<usize>) {
    STRENGTH.store(strength.filter(|&v| v <= 10).unwrap_or(DEFAULT_STRENGTH), Ordering::Relaxed);
    EMISSION.store(on, Ordering::Relaxed);
}

pub(crate) fn emission_label() -> String {
    format!("{}: {}", tr("Chams Emission"), tr(if emission_enabled() { "on" } else { "off" }))
}

pub(crate) fn toggle_emission() -> String {
    EMISSION.fetch_xor(true, Ordering::Relaxed);
    emission_label()
}

pub(crate) fn strength_label() -> String {
    format!("{}: {}%", tr("Emission Strength"), emission_strength() * 10)
}

pub(crate) fn step_strength(fwd: bool) -> String {
    step_opt(&STRENGTH, 11, fwd);
    strength_label()
}

pub(crate) fn target_mode() -> usize {
    TARGET_MODE.load(Ordering::Relaxed)
}

pub(crate) fn set_target_mode(mode: usize) {
    let mode = if mode < TARGETS.len() { mode } else { DEFAULT_TARGET };
    if TARGET_MODE.swap(mode, Ordering::Relaxed) != mode {
        // Discard queued poses from the old filter without changing the toggle.
        EPOCH.fetch_add(2, Ordering::Relaxed);
    }
}

pub(crate) fn target_label() -> String {
    format!("{}: {}", tr("Chams Targets"), tr(TARGETS[target_mode()]))
}

pub(crate) fn step_targets(fwd: bool) -> String {
    let n = TARGETS.len();
    set_target_mode((target_mode() + if fwd { 1 } else { n - 1 }) % n);
    target_label()
}

pub(super) fn needs_combat(mode: usize) -> bool {
    matches!(mode, ENEMIES_POLICE | 2 | PARTNER_AND_ENEMIES)
}

pub(super) fn matches_target(mode: usize, Classification { tag, partner }: Classification) -> bool {
    if tag & (ANIMAL | DEAD) != 0 {
        return false;
    }
    if partner.is_some() {
        return matches!(mode, ALL_NPCS | PARTNER_ONLY | PARTNER_AND_ENEMIES);
    }
    match mode {
        ALL_NPCS => true,
        ENEMIES_POLICE => tag & ALLY == 0 && tag & (HOSTILE | POLICE) != 0,
        2 | PARTNER_AND_ENEMIES => tag & ALLY == 0 && tag & HOSTILE != 0,
        _ => false,
    }
}

pub(crate) fn slider(i: usize) -> (usize, usize) {
    (OPTIONS[i].load(Ordering::Relaxed), if i % 2 == 0 { COLOURS.len() } else { 11 })
}

pub(crate) fn set_option(i: usize, value: usize) {
    OPTIONS[i].store(if value < slider(i).1 { value } else { DEFAULTS[i] }, Ordering::Relaxed);
}

pub(crate) fn option_label(i: usize) -> String {
    let name = tr(LABELS[i]);
    let v = slider(i).0;
    if i % 2 == 0 {
        format!("{name}: {}", tr(COLOURS[v].0))
    } else {
        format!("{name}: {}%", v * 10)
    }
}

pub(crate) fn step(i: usize, fwd: bool) -> String {
    step_opt(&OPTIONS[i], slider(i).1, fwd);
    option_label(i)
}

fn style(colour: u32, brightness: usize) -> (u32, f32) {
    // Scale RGB and alpha together so the premultiplied contribution is
    // linear with the slider. Zero hides the region instead of painting black.
    let level = (brightness as f32 / 10.0).sqrt();
    (mix_rgb(0, colour, level), 0.76 * level)
}

fn styles(partner: Option<Partner>) -> [(u32, f32); 2] {
    let (visible, behind) = match partner {
        Some(Partner::Lucia) => (0xff16ca, 0xb32aff), // Neon Magenta to violet
        Some(Partner::Jason) => (0x00f5b8, 0x167aff), // Ocean Teal to blue
        None => (COLOURS[slider(0).0].1, COLOURS[slider(2).0].1),
    };
    [style(behind, slider(3).0), style(visible, slider(1).0)]
}

const MAX_TARGETS: usize = 6;
const PER_UPDATE: usize = 2;

struct Target {
    key: Key,
    partner: Option<Partner>,
    pos: [f32; 3],
    depth2: f32,
    rank: (bool, bool, f32),
    last_request: Option<Instant>,
}

type Batch = (Vec<Survey>, [Option<Key>; PER_UPDATE]);

#[derive(Default)]
pub(super) struct Overlay {
    glow: glow::Glow,
    epoch: usize,
    mode: usize,
    targets: Vec<Target>,
    previous: Vec<Target>,
    tracks: Vec<Track>,
    work: Option<Receiver<Batch>>,
    pending: Vec<Survey>,
    last_submit: Option<Instant>,
}

impl Overlay {
    pub(super) fn clear(&mut self) {
        if self.epoch != 0 {
            *self = Self::default();
        }
    }

    pub(super) fn begin(&mut self) {
        let epoch = EPOCH.load(Ordering::Relaxed);
        if self.epoch != epoch {
            self.clear();
            self.epoch = epoch;
        }
        self.mode = target_mode();
        std::mem::swap(&mut self.targets, &mut self.previous);
        self.targets.clear();
    }

    // Called inside the normal ESP walk. Keep a small nearest-first list, with
    // a margin for enemies peeking in at a screen edge.
    pub(super) fn consider(&mut self, cam: &Cam, e: &Ent, classified: Option<Classification>) {
        let Some(classified) = classified else { return };
        if e.vehicle || !matches_target(self.mode, classified) {
            return;
        }
        let partner = classified.partner;
        let Some((x, y)) = project(cam, e.pos) else { return };
        if !(-0.1..=1.1).contains(&x) || !(-0.2..=1.2).contains(&y) {
            return;
        }
        let d = sub(e.pos, cam.pos);
        let depth2 = dot(d, d);
        let key = (e.ptr, e.generation, e.arch);
        let previous = self.previous.iter().find(|t| t.key == key);
        // A person just outside the frame shouldn't evict someone on screen.
        // Give incumbents a small distance advantage at the six-person cutoff.
        let margin = !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y);
        // Keep the on-screen partner in the existing six-person budget.
        let rank = (margin, partner.is_none(), if previous.is_some() { depth2 * 0.85 } else { depth2 });
        let i = self.targets.partition_point(|t| t.rank <= rank);
        if i < MAX_TARGETS {
            if self.targets.len() == MAX_TARGETS {
                self.targets.pop();
            }
            self.targets.insert(i, Target { key, partner, pos: e.pos, depth2, rank, last_request: previous.and_then(|t| t.last_request) });
        }
    }

    fn observe(&mut self, survey: &Survey, now: Instant) {
        if let Some(track) = self.tracks.iter_mut().find(|t| t.key == survey.key) {
            track.observe(survey, now);
        } else if self.targets.iter().any(|t| t.key == survey.key) {
            // Allow a recent group to return immediately on a reverse pan.
            // Never draw a cached pose without a live selected entity.
            if self.tracks.len() >= 2 * MAX_TARGETS {
                let oldest = self.tracks.iter().enumerate()
                    .filter(|(_, track)| !self.targets.iter().any(|t| t.key == track.key))
                    .min_by_key(|(_, track)| track.sampled);
                if let Some((i, _)) = oldest {
                    self.tracks.swap_remove(i);
                }
            }
            self.tracks.push(Track::new(survey, now));
        }
    }

    pub(super) fn tracking(&self) -> bool {
        self.targets.iter().any(|t| self.tracks.iter().any(|track| track.key == t.key))
    }

    fn update(&mut self, g: Game, now: Instant) {
        self.tracks.retain(|t| t.fresh(now));
        if let Some(rx) = self.work.take() {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    self.work = Some(rx);
                    return;
                }
                Err(TryRecvError::Disconnected) => (),
                Ok((batch, attempted)) => {
                    for target in &mut self.targets {
                        if attempted.contains(&Some(target.key)) {
                            target.last_request = Some(now);
                        }
                    }
                    for survey in batch {
                        if !survey.fresh() {
                            continue;
                        }
                        self.observe(&survey, now);
                        if survey.pending() {
                            self.pending.push(survey);
                        }
                    }
                }
            }
        }
        // Accept replies on any frame. A faster overlay refresh must not
        // increase the rate of submissions to the game script thread.
        if (self.targets.is_empty() && self.pending.is_empty())
            || self.last_submit.is_some_and(|t| now.duration_since(t) < Duration::from_millis(14))
        {
            return;
        }
        let mut pending = std::mem::take(&mut self.pending);
        let epoch = self.epoch;
        // Follow identities, not indices in a list that reorders during a pan.
        self.targets.sort_by_key(|t| t.last_request);
        let requests = std::array::from_fn::<_, PER_UPDATE, _>(|i| {
            let target = self.targets.get(i)?;
            let key = target.key;
            let track = self.tracks.iter().find(|s| s.key == key);
            let need_visibility = track.is_none_or(|s| s.needs_visibility(now));
            Some((key, track.map(|s| s.bones), target.partner.is_some(), need_visibility))
        });
        let queued = now;
        self.last_submit = Some(now);
        self.work = scriptthread::submit(move || {
            let mut attempted = [None; PER_UPDATE];
            if !active(epoch) || queued.elapsed() > sample::MAX_AGE || !crate::game_focused() {
                return (Vec::new(), attempted);
            }
            // Poll each handle at most once per update, never busy-wait. A
            // slow shape test keeps its slot until completion or expiry.
            pending.retain(Survey::fresh);
            for survey in &mut pending {
                survey.poll();
            }
            let mut slots = PER_UPDATE - pending.iter().filter(|s| s.pending()).count();
            for (slot, (key, bones, partner, need_visibility)) in attempted.iter_mut().zip(requests.into_iter().flatten()) {
                if slots == 0 {
                    break;
                }
                *slot = Some(key);
                if !pending.iter().any(|s| s.key == key && s.pending())
                    && let Some(survey) = Survey::start(&g, key, bones, partner, need_visibility)
                {
                    pending.push(survey);
                    slots -= 1;
                }
            }
            (pending, attempted)
        });
    }

    pub(super) fn paint(&mut self, g: &Game, surface: &mut Surface, cam: &Cam, range: f32) {
        if !active(self.epoch) {
            return;
        }
        let now = Instant::now();
        self.update(*g, now);
        if self.tracks.is_empty() {
            return;
        }
        self.targets.sort_unstable_by(|a, b| a.depth2.total_cmp(&b.depth2));
        let npc_styles = styles(None);
        let emission = if emission_enabled() { emission_strength() as f32 / 10.0 } else { 0.0 };
        for target in self.targets.iter().rev() {
            let Some(track) = self.tracks.iter_mut().find(|s| s.key == target.key) else { continue };
            let palette = target.partner.map_or(npc_styles, |who| styles(Some(who)));
            let Some((joints, colours)) = track.frame(now, target.pos, palette) else { continue };
            let fade = distance_fade(target.depth2.sqrt(), range, true, false);
            let colours = colours.map(|(col, alpha)| (col, alpha * fade));
            if colours.iter().any(|&(_, a)| a > 0.0) {
                let glow = (emission > 0.0).then_some((&mut self.glow, emission));
                silhouette::draw(surface, cam, &joints, colours, glow);
            }
        }
    }
}

fn active(epoch: usize) -> bool {
    showing() && EPOCH.load(Ordering::Relaxed) == epoch && !crate::director::clean_on() && !crate::stopping()
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{ARMED, PEOPLE, VEHICLES, scan_mask};

    fn npc(tag: u8) -> Option<Classification> {
        Some(Classification { tag, partner: None })
    }

    #[test]
    fn partner_colours_follow_the_other_lead_and_share_only_brightness() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        reset();
        let lucia = Partner::for_lead(0);
        let jason = Partner::for_lead(1);
        assert_eq!(lucia, Some(Partner::Lucia));
        assert_eq!(jason, Some(Partner::Jason));
        assert_eq!(Partner::for_lead(2), None);
        set_option(3, 10);
        let pink = styles(lucia);
        let teal = styles(jason);
        assert_eq!(pink.map(|c| c.0), [0xb32aff, 0xff16ca]);
        assert_eq!(teal.map(|c| c.0), [0x167aff, 0x00f5b8]);
        for (rgb, _) in pink.into_iter().chain(teal) {
            assert!(COLOURS.iter().all(|&(_, choice)| choice != rgb));
        }
        set_option(0, 7);
        set_option(2, 5);
        assert_eq!(styles(None).map(|c| c.0), [COLOURS[5].1, COLOURS[7].1]);
        assert_eq!(styles(lucia), pink);
        assert_eq!(styles(jason), teal);
        set_option(3, 0);
        for partner in [lucia, jason, None] {
            let [wall, visible] = styles(partner);
            assert_eq!(wall, (0, 0.0));
            assert!(visible.1 > 0.0);
        }
        reset();
    }

    #[test]
    fn emission_is_optional_and_remembers_its_strength() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        reset();
        assert!(!emission_enabled());
        toggle_emission();
        assert!(emission_enabled() && !showing());
        set_emission(true, Some(10));
        step_strength(true);
        assert_eq!(emission_strength(), 0);
        step_strength(false);
        toggle_emission();
        assert!(!emission_enabled());
        assert_eq!(emission_strength(), 10);
        set_emission(true, Some(11));
        assert_eq!(emission_strength(), DEFAULT_STRENGTH);
        reset();
    }

    #[test]
    fn independent_of_box_filter_and_unchanged_when_disabled() {
        for (_, display) in super::super::MODES {
            assert_eq!(scan_mask(display, false), display);
            assert_eq!(scan_mask(display, true), display | PEOPLE);
        }
        assert_eq!(scan_mask(VEHICLES, true), VEHICLES | PEOPLE);
        assert_eq!(scan_mask(0, false), 0);
    }

    #[test]
    fn unused_ped_queries_cannot_change_chams_targeting() {
        for mode in 0..TARGETS.len() {
            let mut needed = ANIMAL | DEAD | ALLY;
            if needs_combat(mode) { needed |= HOSTILE; }
            if mode == ENEMIES_POLICE { needed |= POLICE; }
            for partner in [None, Some(Partner::Jason), Some(Partner::Lucia)] {
                for tag in 0..=u8::MAX {
                    assert_eq!(matches_target(mode, Classification { tag, partner }),
                        matches_target(mode, Classification { tag: tag & needed, partner }));
                }
            }
        }
    }

    #[test]
    fn target_modes_filter_neutral_pedestrians_and_police() {
        for (tag, expected) in [
            (0, [true, false, false, false, false]),
            (ARMED, [true, false, false, false, false]),
            (ALLY, [true, false, false, false, false]),
            (ALLY | HOSTILE, [true, false, false, false, false]),
            (POLICE, [true, true, false, false, false]),
            (HOSTILE, [true, true, true, false, true]),
            (HOSTILE | POLICE, [true, true, true, false, true]),
            (HOSTILE | DEAD, [false; 5]),
            (HOSTILE | ANIMAL, [false; 5]),
        ] {
            assert_eq!(std::array::from_fn(|mode| matches_target(mode, Classification { tag, partner: None })), expected);
        }
    }

    #[test]
    fn partner_and_enemies_combines_both_filters_for_either_lead() {
        for partner in [None, Some(Partner::Lucia), Some(Partner::Jason)] {
            for tag in 0..=u8::MAX {
                let c = Classification { tag, partner };
                assert_eq!(matches_target(PARTNER_AND_ENEMIES, c),
                    matches_target(PARTNER_ONLY, c) || matches_target(2, c),
                    "partner {partner:?}, tag {tag}");
            }
        }
    }

    #[test]
    fn partner_only_follows_the_other_lead_and_never_falls_back_to_allies() {
        for active in [0, 1] {
            let partner = Partner::for_lead(active);
            for tag in [0, ALLY, HOSTILE] {
                let c = Classification { tag, partner };
                assert!(matches_target(PARTNER_ONLY, c));
                assert!(!matches_target(PARTNER_ONLY, Classification { tag, partner: None }));
                assert!(!matches_target(PARTNER_ONLY, Classification { tag: tag | DEAD, partner }));
            }
        }
    }

    #[test]
    fn nearest_classified_npcs_only() {
        let cam = Cam { pos: [0.; 3], right: [1., 0., 0.], up: [0., 0., 1.], fwd: [0., 1., 0.], t: 1., aspect: 1. };
        let mut overlay = Overlay::default();
        let mut e = Ent { ptr: 123, generation: 2, arch: 99, pos: [0., 10., 0.], vehicle: false, rows: [[0.; 3]; 3] };
        overlay.consider(&cam, &e, None);
        e.vehicle = true;
        overlay.consider(&cam, &e, npc(POLICE));
        e.vehicle = false;
        for pos in [[0., -1., 0.], [8., 1., 0.], [f32::NAN, 1., 0.]] {
            e.pos = pos;
            overlay.consider(&cam, &e, npc(HOSTILE));
        }
        assert!(overlay.targets.is_empty());
        for i in (1..=25).rev() {
            e.ptr = i;
            e.pos = [0., i as f32, 0.];
            overlay.consider(&cam, &e, npc(0));
        }
        assert_eq!(overlay.targets.len(), MAX_TARGETS);
        assert!(overlay.targets.iter().enumerate().all(|(i, t)| t.key == (i as u64 + 1, 2, 99)));
    }

    #[test]
    fn partner_can_share_a_crowd_slot_or_be_the_only_target() {
        let cam = Cam { pos: [0.; 3], right: [1., 0., 0.], up: [0., 0., 1.], fwd: [0., 1., 0.], t: 1., aspect: 1. };
        for mode in 0..TARGETS.len() {
            let mut overlay = Overlay { mode, ..Overlay::default() };
            let mut e = Ent { ptr: 0, generation: 1, arch: 9, pos: [0., 5., 0.], vehicle: false, rows: [[0.; 3]; 3] };
            for id in 1..=8 {
                e.ptr = id;
                overlay.consider(&cam, &e, npc(HOSTILE));
            }
            e.ptr = 9;
            e.pos[1] = 25.;
            overlay.consider(&cam, &e, Some(Classification { tag: HOSTILE, partner: Some(Partner::Jason) }));
            assert_eq!(overlay.targets.len(), if mode == PARTNER_ONLY { 1 } else { MAX_TARGETS });
            let has_partner = overlay.targets.iter().any(|t| t.key.0 == 9 && t.partner == Some(Partner::Jason));
            assert_eq!(has_partner, matches!(mode, 0 | PARTNER_ONLY | PARTNER_AND_ENEMIES));
        }
    }

    #[test]
    fn a_selected_pedestrian_reaches_the_overlay_even_if_probes_stall() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        reset();
        set_target_mode(0);
        set_enabled(true);
        // Off-screen DIB only. No game window or live native calls.
        let mut surface = unsafe { Surface::new(240, 240) }.unwrap();
        surface.fill(&super::super::RECT { left: 0, top: 0, right: 240, bottom: 240 }, 0);
        let mut overlay = Overlay::default();
        let cam = Cam { pos: [0.; 3], right: [1., 0., 0.], up: [0., 0., 1.], fwd: [0., 1., 0.], t: 1., aspect: 1. };
        let e = Ent { ptr: 99, generation: 1, arch: 8, pos: [0., 2., 0.], vehicle: false, rows: [[0.; 3]; 3] };
        overlay.begin();
        overlay.consider(&cam, &e, npc(0));
        let key = overlay.targets[0].key;
        let mut pending = Survey::simulated(key, Instant::now() - Duration::from_millis(70), [None; 3]);
        pending.entity_visible = Some(true);
        pending.origin = e.pos;
        pending.pose = [
            [0., 2., 0.74], [-0.18, 2., 0.5], [-0.3, 2., 0.25], [-0.3, 2., 0.],
            [0.18, 2., 0.5], [0.3, 2., 0.25], [0.3, 2., 0.],
            [-0.1, 2., 0.], [-0.16, 2., -0.4], [-0.18, 2., -0.8],
            [0.1, 2., 0.], [0.16, 2., -0.4], [0.18, 2., -0.8],
        ];
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send((vec![pending], [Some(key), None])).unwrap();
        overlay.work = Some(rx);
        let game = Game { base: 0, build: &crate::build::BUILDS[0] };
        overlay.last_submit = Some(Instant::now());
        overlay.paint(&game, &mut surface, &cam, 100.);
        assert_eq!(surface.drawn.len(), 1);
        assert_ne!(surface.pixel_row(100)[120] >> 24, 0);
        set_target_mode(PARTNER_ONLY);
        overlay.begin();
        overlay.consider(&cam, &e, npc(0));
        assert!(overlay.targets.is_empty() && overlay.tracks.is_empty());
        reset();
    }

    #[test]
    fn six_stationary_npcs_survive_a_skipped_round_and_camera_pan() {
        let start = Instant::now();
        let mut overlay = Overlay::default();
        let cam = Cam { pos: [0.; 3], right: [1., 0., 0.], up: [0., 0., 1.], fwd: [0., 1., 0.], t: 1., aspect: 1. };
        let mut e = Ent { ptr: 0, generation: 1, arch: 9, pos: [0., 10., 0.], vehicle: false, rows: [[0.; 3]; 3] };
        for id in 1..=6 {
            e.ptr = id;
            overlay.consider(&cam, &e, npc(0));
            let mut sample = Survey::simulated((id, 1, 9), start, [Some(true); 3]);
            sample.origin = e.pos;
            sample.pose = [e.pos; 13];
            overlay.observe(&sample, start);
        }
        std::mem::swap(&mut overlay.targets, &mut overlay.previous);
        // Orbit the camera over two metres. A seventh bystander now edges
        // closer by 10 cm, which shouldn't repeatedly switch the last slot.
        let view = Cam { pos: [2.1, 0., 0.], ..cam };
        for id in (1..=7).rev() {
            e.ptr = id;
            e.pos[1] = if id == 7 { 9.9 } else { 10.0 };
            overlay.consider(&view, &e, npc(0));
        }
        assert_eq!(overlay.targets.len(), MAX_TARGETS);
        for target in &overlay.targets {
            let track = overlay.tracks.iter_mut().find(|s| s.key == target.key).unwrap();
            for ms in (8..=256).step_by(8) {
                let (pose, colours) = track.frame(start + Duration::from_millis(ms), target.pos, [(0, 0.5), (0xffffff, 1.0)]).unwrap();
                assert_eq!(pose[0], target.pos);
                assert!(project(&view, pose[0]).unwrap().0 < 0.5);
                assert_eq!(colours, [(0xffffff, 1.0); 3]);
            }
        }
        // Recycled pool slots must not inherit a previous NPC's silhouette.
        for target in &mut overlay.targets {
            target.key.1 += 1;
        }
        assert!(!overlay.tracking());
    }

    #[test]
    fn cycling_targets_keeps_the_toggle_and_invalidates_old_results() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        reset();
        assert_eq!(TARGETS[target_mode()], "Partner & Enemies");
        assert!(!enabled());
        set_enabled(true);
        let old = EPOCH.load(Ordering::Relaxed);
        step_targets(true);
        assert_eq!(TARGETS[target_mode()], "All NPCs");
        assert!(enabled() && !active(old));
        step_targets(true);
        assert_eq!(TARGETS[target_mode()], "Enemies & Police");
        step_targets(true);
        assert_eq!(TARGETS[target_mode()], "Enemies");
        step_targets(true);
        assert_eq!(TARGETS[target_mode()], "Partner Only");
        step_targets(true);
        assert_eq!(target_mode(), PARTNER_AND_ENEMIES);
        step_targets(false);
        assert_eq!(target_mode(), PARTNER_ONLY);
        reset();
        assert_eq!(target_mode(), PARTNER_AND_ENEMIES);
    }

    #[test]
    fn toggle_invalidates_previous_work_and_does_not_change_colours() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        reset();
        set_enabled(true);
        let old = EPOCH.load(Ordering::Relaxed);
        let wall = styles(None)[0];
        step(0, true);
        set_option(1, 0);
        assert_eq!(styles(None)[1].1, 0.0);
        assert_eq!(styles(None)[0], wall);
        assert!(showing());
        set_option(3, 0);
        assert!(!showing());
        set_option(3, DEFAULTS[3]);
        set_enabled(false);
        assert!(!active(old));
        set_enabled(true);
        assert_ne!(old, EPOCH.load(Ordering::Relaxed));
        assert!(!active(old));
        assert_eq!(slider(0).0, 1);
        set_option(0, usize::MAX);
        assert_eq!(slider(0).0, DEFAULTS[0]);
        reset();
    }
}
