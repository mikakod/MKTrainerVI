//! Session-local fitness state. No snapshots, drafts or locks in settings.
//! Script-thread operations re-check their source at commit time, including
//! a generation to distinguish reuse of a handle after a load.
use crate::body::Stats;
use crate::lang::tr;
use crate::physique::{self, Binding, Context, Failure, Live, Mirrors, Search};
use std::sync::{Mutex, LazyLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Natural,
    PreventDecay,
    LockLevel,
    Freeze,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct View {
    pub live: Option<Live>,
    pub meters: [Option<u32>; 2],
    pub base: Option<[u32; 3]>,
    pub original: Option<Stats>,
    pub history: [Option<Edit>; 5],
    pub checks: [Check; 14],
    pub(crate) mirrors: Option<Mirrors>,
    // Expected base after a verified manual override, independent of the
    // starting values used by Use Training Values.
    pub(crate) expected: Option<[u32; 3]>,
    pub slots: [Option<Stats>; 3],
    pub modes: [Mode; 3],
    pub blocked: bool,
    pub effort: Option<Effort>,
    pub last_workout: [Option<Workout>; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Check {
    #[default]
    Unknown, Pending, Match, Override, Mismatch, Inactive,
}

#[derive(Clone, Copy, Debug)]
pub struct Edit {
    pub before: Stats,
    pub after: Stats,
    stale: u8,
}

impl Edit {
    pub fn new(before: Stats, after: Stats) -> Self { Self { before, after, stale: 0 } }

    // Strength and weight share shape. Recompute it for a scoped undo
    // and reject any incompatible appearance at the special tier.
    fn changed(a: Stats, b: Stats) -> u8 {
        let mut mask = 0;
        for i in 0..3 {
            if a.tracks[i] != b.tracks[i] || (i < 2 && a.ranks[i] != b.ranks[i])
                || (i == 0 && a.ranks[2] != b.ranks[2])
                || (i == 2 && a.ranks[4] != b.ranks[4]) { mask |= 1 << i; }
        }
        if a.weight != b.weight || a.ranks[3] != b.ranks[3] { mask |= 8; }
        mask
    }

    pub fn undo(self, who: usize, current: Stats, scope: usize) -> Option<Stats> {
        let mask = if scope == 0 { 15 } else { 1 << (scope - 1) };
        if (self.stale | Self::changed(current, self.after)) & mask != 0
            || Self::changed(self.before,self.after) & mask == 0 { return None; }
        let mut s = current;
        if scope == 0 { s = self.before; }
        else if scope == 4 { s.weight(who,self.before.weight); }
        else {
            let i = scope - 1;
            s.tracks[i] = self.before.tracks[i];
            if i < 2 { s.ranks[i] = self.before.ranks[i]; }
            if i == 0 { s.shape = s.body_type(); s.ranks[2] = self.before.ranks[2]; }
            if i == 2 { s.ranks[4] = self.before.ranks[4]; }
        }
        (s.valid(who) && s.ranks[2..4] == s.appearance(who)).then_some(s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Workout {
    pub when: Instant,
    pub promoted: bool,
}

// A measurement window never writes. Only the player can accept a bonus,
// through the normal live review. No Focus or guessed promotion thresholds.
#[derive(Clone, Copy, Debug)]
pub struct Effort {
    pub skill: usize,
    pub factor: u32,
    start: Stats,
}

impl Effort {
    pub fn begin(live: Live, skill: usize, factor: u32) -> Option<Self> {
        if live.who() != live.ctx.active || skill >= 2 || !matches!(factor,1|2|5|10) { return None; }
        let t = live.stats.tracks[skill];
        let threshold = t.threshold(skill)?;
        if t.workouts >= 3 || t.points >= threshold - u32::from(factor > 1) { return None; }
        Some(Self { skill, factor, start: live.stats })
    }

    fn accepts(self, previous: Stats, now: Stats) -> bool {
        let t = now.tracks[self.skill];
        let mut allowed = self.start;
        allowed.tracks[self.skill].points = t.points;
        now == allowed && t.points >= previous.tracks[self.skill].points
            && t.threshold(self.skill).is_some_and(|n| t.points < n || (self.factor == 1 && t.points == n))
    }

    pub fn earned(self, now: Stats) -> Option<u32> {
        if !self.accepts(self.start, now) { return None; }
        now.tracks[self.skill].points.checked_sub(self.start.tracks[self.skill].points)
    }

    pub fn preview(self, mut now: Stats) -> Option<Stats> {
        if self.factor <= 1 { return None; }
        let earned = self.earned(now)?;
        let t = &mut now.tracks[self.skill];
        let points = (t.points + earned * (self.factor - 1)).min(t.threshold(self.skill)? - 1);
        if points <= t.points { return None; }
        t.points = points;
        Some(now)
    }
}

impl View {
    fn observe_workout(&mut self, previous: Stats, current: Stats, now: Instant) {
        if !self.ready() {
            self.effort = None;
            self.last_workout = [None;2];
            return;
        }
        if self.effort.is_some_and(|e| !e.accepts(previous,current)) { self.effort = None; }
        for i in 0..2 {
            let (a,b) = (previous.tracks[i],current.tracks[i]);
            if a.tier == b.tier && a.workouts == b.workouts { continue; }
            let session = a.tier == b.tier && b.workouts == a.workouts + 1
                && previous.ranks[i] == current.ranks[i];
            let promotion = b.tier == a.tier + 1 && b.tier <= 3 && a.workouts >= 2
                && b.workouts == 0 && current.ranks[i] == previous.ranks[i] + 10;
            self.last_workout[i] = (self.modes[i] == Mode::Natural && b.points == 0
                && (session || promotion)).then_some(Workout { when: now, promoted: promotion });
        }
    }

    fn stop_effort(&mut self) {
        if self.effort.take().is_some() && let Some(live) = &mut self.live {
            live.revision = live.revision.wrapping_add(1);
        }
    }

    fn record(&mut self, before: Stats, after: Stats) {
        self.original.get_or_insert(before);
        self.history.rotate_right(1);
        self.history[0] = Some(Edit::new(before,after));
        self.expected = after.base_caps();
    }

    pub fn ready(&self) -> bool {
        // CurrentLevel stats and ped ranks are mirrors. The physique record and
        // character attributes are the values that have to match before an edit.
        !self.blocked && self.checks.iter().enumerate().all(|(i, c)| {
            matches!(i, 1..=3 | 8..=11) || matches!(c, Check::Match | Check::Override | Check::Inactive)
        })
    }

    fn observe(&mut self, mut live: Live, mirrors: Mirrors) {
        use Check::*;
        let s = live.stats;
        let who = live.who();
        let same = self.live.is_some_and(|l| l.stats == s) && self.mirrors == Some(mirrors);
        if let Some(old) = self.live && !same {
            live.revision = old.revision.wrapping_add(1);
            for edit in self.history.iter_mut().flatten() {
                edit.stale |= Edit::changed(old.stats,s);
            }
        }
        self.live = Some(live);
        self.mirrors = Some(mirrors);
        let bad = if same { Mismatch } else { Pending };
        let compare = |value: Option<u32>, expected| match value {
            None => Unknown, Some(v) if v == expected => Match, _ => bad,
        };
        let mut checks = [Unknown; 14];
        checks[0] = if s.valid(who) { Match } else { bad };
        for i in 0..3 { checks[1+i] = compare(mirrors.levels[i],s.tracks[i].tier); }
        let looks = s.appearance(who);
        for i in 0..2 { checks[6+i] = compare(Some(s.ranks[2+i]),looks[i]); }
        for i in 0..4 {
            checks[8+i] = mirrors.ped.map_or(Inactive, |p| compare(p[i],s.ranks[i]));
        }
        checks[12] = match mirrors.body {
            None => Unknown, Some(v) if v == looks => Match, _ => bad,
        };
        // A single read cannot establish a reference. This only establishes
        // session consistency, never the original values of a saved game.
        if self.base.is_none() && same && checks.iter().enumerate().all(|(i,c)|
            matches!(i, 1..=5 | 8..=11 | 13) || matches!(c,Match|Inactive)) {
            self.base = s.base_caps();
            self.expected = self.base;
        }
        if let (Some(base),Some(expected)) = (self.base,self.expected) {
            for i in 0..2 {
                checks[4+i] = if s.ranks[i] != expected[i] + 10*s.tracks[i].tier.min(3) { bad }
                    else if expected[i] != base[i] { Override } else { Match };
            }
            checks[13] = if s.ranks[4] != expected[2] + 10*s.tracks[2].tier.min(3) { bad }
                else if expected[2] != base[2] { Override } else { Match };
        }
        self.checks = checks;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Apply(Stats),
    Save(usize),
    SaveLevels(usize, [u32;3]),
    Measure(usize, u32),
    Control(usize, Mode),
}

#[derive(Default)]
struct State {
    generation: u64,
    ctx: Option<Context>,
    bound: [Option<Binding>; 2],
    views: [View; 2],
    names: [[String; 3]; 2],
    search: Option<Search>,
    retry: Option<Instant>,
    last_tick: Option<Instant>,
    sampled: Option<Instant>,
    warning: Option<&'static str>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
static VISIBLE: AtomicBool = AtomicBool::new(false);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn show(open: bool) { VISIBLE.store(open, Ordering::Relaxed); }

pub fn views() -> [View; 2] { state().views }

// Active Effects refreshes even on the main menu. Copy only each skill's
// mode and optional workout multiplier, leaving snapshots and history alone.
pub(crate) fn controls() -> [[(Mode, Option<u32>); 3]; 2] {
    state().views.each_ref().map(|v| std::array::from_fn(|i| {
        (v.modes[i], v.effort.filter(|e| e.skill == i).map(|e| e.factor))
    }))
}

#[cfg(test)]
pub(crate) fn set_test_view(who: usize, view: View) {
    state().views[who] = view;
}

#[cfg(test)]
pub(crate) fn set_test_modes(modes: [[Mode; 3]; 2]) {
    for (view, modes) in state().views.iter_mut().zip(modes) {
        view.modes = modes;
    }
}

pub fn slot_name(who: usize, slot: usize) -> String {
    state().names[who][slot].clone()
}

pub fn rename(who: usize, slot: usize, name: String) -> &'static str {
    let mut s = state();
    if s.views[who].slots.get(slot).is_none_or(Option::is_none) { return tr("Record unavailable"); }
    s.names[who][slot] = name.trim().chars().filter(|c| !c.is_control()).take(24).collect();
    tr("Session slot renamed.")
}

pub fn active() -> Option<usize> { state().ctx.map(|c| c.active) }

pub fn unavailable() -> &'static str {
    let s = state();
    if s.search.is_some() { tr("Reading training records...") }
    else if s.ctx.is_none() { tr("Free roam required") }
    else { tr("Record unavailable") }
}

pub fn warning() -> Option<&'static str> { state().warning.take() }

pub fn stop(who: usize, k: Option<usize>) {
    let mut s = state();
    if let Some(v) = s.views.get_mut(who) {
        if v.effort.is_some_and(|e| k.is_none_or(|i| e.skill == i)) { v.stop_effort(); }
        if let Some(i) = k { v.modes[i] = Mode::Natural; } else { v.modes = [Mode::Natural; 3]; }
    }
}

pub(crate) fn stop_all() {
    for v in &mut state().views {
        v.stop_effort();
        v.modes = [Mode::Natural; 3];
    }
}

pub fn reset() { state().invalidate(); }

impl State {
    fn invalidate(&mut self) {
        let generation = self.generation.wrapping_add(1);
        let warning = self.warning;
        *self = Self { generation, warning, ..Self::default() };
    }

    fn quarantine(&mut self) {
        self.warning = Some(message(Failure::Unverified));
        for v in &mut self.views {
            v.stop_effort();
            v.blocked = true;
            v.modes = [Mode::Natural; 3];
        }
    }

    fn discover(&mut self, ctx: Context, now: Instant) -> bool {
        if self.search.is_none() && self.bound.contains(&None) && self.retry.is_none_or(|t| now >= t) {
            self.search = Some(Search::default());
        }
        let Some(search) = &mut self.search else { return true };
        match search.advance(ctx.arena) {
            Ok(None) => return self.bound.iter().any(Option::is_some),
            Err(()) => {
                self.invalidate();
                self.ctx = Some(ctx);
                self.retry = Some(now + Duration::from_secs(8));
                return false;
            }
            Ok(Some(bindings)) => {
                if self.bound.iter().zip(bindings).any(|(old, new)| old.is_some() && *old != new) {
                    self.invalidate();
                    return false;
                }
                self.bound = bindings;
                self.search = None;
                self.retry = Some(now + Duration::from_secs(8));
            }
        }
        true
    }

    fn sample(&mut self, ctx: Context, now: Instant) {
        if self.ctx != Some(ctx) {
            self.invalidate();
            self.ctx = Some(ctx);
        }
        if self.bound.iter().flatten().any(|b| !b.attached()) {
            self.invalidate();
            return;
        }
        if VISIBLE.load(Ordering::Relaxed) && !self.discover(ctx, now) { return; }
        if self.sampled.is_some_and(|t| now.duration_since(t) < Duration::from_millis(300)) { return; }
        self.sampled = Some(now);
        let mut pending = [None; 2];
        for who in 0..2 {
            let Some(b) = self.bound[who] else { continue };
            let Some(live) = Live::read(self.generation, self.views[who].live.map_or(0, |l| l.revision), ctx, b) else {
                // One unloaded or inconsistent partner must not prevent
                // inspection of the other lead. Expire any prior authority.
                if self.views[who].live.is_some() {
                    self.invalidate();
                    return;
                }
                continue;
            };
            let v = &mut self.views[who];
            let old = v.live;
            v.observe(live,live.mirrors());
            if let Some(previous) = old { v.observe_workout(previous.stats,live.stats,now); }
            if VISIBLE.load(Ordering::Relaxed) { v.meters = live.meters(); }
            if v.blocked || v.modes == [Mode::Natural; 3] { continue; }
            let Some(previous) = old else { continue };
            let live = v.live.unwrap();
            let target = correction(who, previous.stats, live.stats, v.modes);
            if !v.ready() || target.is_none() {
                for view in &mut self.views { view.stop_effort(); view.modes = [Mode::Natural; 3]; }
                self.warning = Some(tr("Training changed unexpectedly. Controls stopped."));
                return;
            }
            if target != Some(live.stats) { pending[who] = Some((live,target.unwrap())); }
        }
        for (v, job) in self.views.iter_mut().zip(pending) {
            let Some((live,target)) = job else { continue };
            if let Err(failure) = apply(v, live, target) {
                if failure == Failure::Unverified { self.quarantine(); return; }
                self.warning = Some(message(failure));
            }
        }
    }

    fn submit(&mut self, before: Live, request: Request) -> Result<&'static str, Failure> {
        let who = before.who();
        let v = &mut self.views[who];
        if v.blocked || v.live != Some(before) || self.generation != before.session
            || self.last_tick.is_none_or(|t| t.elapsed() > Duration::from_secs(2))
            || Context::current() != Some(before.ctx)
            || Live::read(before.session, before.revision, before.ctx, before.binding) != Some(before)
            || !v.ready() || v.mirrors != Some(before.mirrors()) {
            return Err(Failure::Changed);
        }
        match request {
            Request::SaveLevels(i,levels) => {
                crate::training_presets::store(who,i,levels).ok_or(Failure::Unavailable)?;
                Ok(tr("Level preset saved."))
            }
            Request::Measure(i,factor) => {
                if v.modes != [Mode::Natural;3] { return Err(Failure::Unavailable); }
                let effort = Effort::begin(before,i,factor).ok_or(Failure::Unavailable)?;
                v.stop_effort();
                v.effort = Some(effort);
                Ok(if factor == 1 { tr("Watching for a workout credit. No bonus will be added.") }
                    else { tr("Tracking new points. Review the bonus after training.") })
            }
            Request::Save(i) => {
                *v.slots.get_mut(i).ok_or(Failure::Unavailable)? = Some(before.stats);
                Ok(tr("Snapshot saved for this session."))
            }
            Request::Control(i, mode) => {
                v.stop_effort();
                *v.modes.get_mut(i).ok_or(Failure::Unavailable)? = mode;
                Ok(tr("Training control enabled for this session."))
            }
            Request::Apply(target) => {
                if before.stats == target { return Ok(tr("No changes to apply.")); }
                if let Err(failure) = apply(v, before, target) {
                    if failure == Failure::Unverified { self.quarantine(); }
                    return Err(failure);
                }
                for i in 0..2 {
                    if before.stats.tracks[i] != target.tracks[i] { v.last_workout[i] = None; }
                }
                v.record(before.stats,target);
                for i in 0..3 {
                    if before.stats.tracks[i] != target.tracks[i] { v.modes[i] = Mode::Natural; }
                }
                Ok(if before.stats.shape != target.shape {
                    tr("Verified. Appearance may update after sleep. Save separately.")
                } else { tr("Training verified. Save in a separate slot.") })
            }
        }
    }
}

fn apply(v: &mut View, live: Live, target: Stats) -> Result<(), Failure> {
    v.stop_effort();
    if !v.ready() || !target.valid(live.who()) || target.base_caps().is_none()
        || v.mirrors != Some(live.mirrors())
        || target.ranks[2..4] != target.appearance(live.who()) {
        v.modes = [Mode::Natural; 3];
        return Err(Failure::Unavailable);
    }
    if let Err(err) = physique::commit(live, target) {
        v.modes = [Mode::Natural; 3];
        v.blocked = err == Failure::Unverified;
        return Err(err);
    }
    let after = Live { stats: target, revision: live.revision.wrapping_add(1), ..live };
    // Verify even unchanged mirrors for unexpected native side effects.
    let mirrors = after.mirrors();
    let mut verified = *v;
    verified.live = None;
    verified.expected = target.base_caps();
    verified.observe(after, mirrors);
    if !verified.ready() { return Err(Failure::Unverified); }
    *v = verified;
    Ok(())
}

fn message(err: Failure) -> &'static str {
    match err {
        Failure::Changed => tr("Player or training changed. Review again in free roam."),
        Failure::Unavailable => tr("Training values could not be verified. No changes made."),
        Failure::Reverted => tr("Training edit failed. Previous values verified. Controls stopped."),
        Failure::Unverified => tr("Partial edit possible. Do not save. Reload a known good save."),
    }
}

pub fn submit(live: Live, request: Request) -> String {
    let result = crate::swap::switch_call(move || state().submit(live, request))
        .unwrap_or(Err(Failure::Changed));
    format!("{} · {}", crate::profile::NAMES[live.who()], result.unwrap_or_else(message))
}

// The immediately preceding verified sample is the high-water mark. A
// promotion resets effort; never carry old points into the next tier.
// Reject an unsettled reward, a jump, or a special/story transition.
fn correction(who: usize, old: Stats, now: Stats, modes: [Mode; 3]) -> Option<Stats> {
    let mut target = now;
    for (i, mode) in modes.into_iter().enumerate() {
        if mode == Mode::Natural { continue; }
        let (a, b) = (old.tracks[i], now.tracks[i]);
        let cap = if i < 2 { i } else { 4 };
        if old.ranks[cap] + 10 * b.tier.min(3) != now.ranks[cap] + 10 * a.tier.min(3) { return None; }
        if a == b { continue; }
        if a.tier != b.tier {
            if a.tier.abs_diff(b.tier) != 1 || a.tier.max(b.tier) > 3 { return None; }
            // Only a settled single step is safe to reverse.
            if b.tier > a.tier && (b.workouts != 0 || b.points != 0) { return None; }
            if mode == Mode::PreventDecay && b.tier > a.tier { continue; }
            target.level(who, i, a.tier)?;
            target.tracks[i] = a;
        } else {
            // A completed session consumes effort. Never refill it from
            // the old sample. A backwards count with new effort is ambiguous.
            if a.workouts.abs_diff(b.workouts) > 1
                || (b.workouts < a.workouts && b.points > a.points)
                || (b.workouts > a.workouts && b.points != 0)
                || (a.threshold(i).is_some_and(|n| b.points >= n || a.points >= n)) {
                return None;
            }
            let recovery = b.workouts > a.workouts;
            let loss = !recovery && (b.workouts < a.workouts || b.points < a.points);
            if mode == Mode::Freeze || (mode == Mode::PreventDecay && loss) {
                target.tracks[i] = a;
            }
        }
    }
    Some(target)
}

pub fn tick() {
    let Ok(mut s) = STATE.try_lock() else { return };
    let visible = VISIBLE.load(Ordering::Relaxed);
    if !visible && s.ctx.is_none() { return; }
    let now = Instant::now();
    if let Some(t) = s.last_tick {
        if now.duration_since(t) > Duration::from_secs(2) { s.invalidate(); }
        else if now.duration_since(t) < Duration::from_millis(if s.search.is_some() && visible { 30 } else { 100 }) { return; }
    }
    if !visible && s.views.iter().all(|v| !v.blocked && v.effort.is_none()
        && v.original.is_none() && v.slots == [None; 3] && v.modes == [Mode::Natural; 3]) {
        // Keep an observed result available after the window ends, without
        // searching or polling ranks in the background just for a timestamp.
        if s.views.iter().any(|v| v.last_workout != [None;2])
            && s.ctx.is_some() && Context::current() == s.ctx
            && s.bound.iter().flatten().all(|b| b.attached()) {
            s.last_tick = Some(now);
        } else {
            s.invalidate();
        }
        return;
    }
    if let Some(ctx) = Context::current() {
        s.sample(ctx, now);
        s.last_tick = Some(now);
    } else if s.ctx.is_some() {
        s.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Mode::*;

    fn mirrors(s: Stats) -> Mirrors {
        Mirrors { levels: s.tracks.map(|t| Some(t.tier)), ped: Some(s.ranks.map(Some)),
            body: Some(s.appearance(0)) }
    }

    #[test]
    fn audit_needs_stable_evidence_and_recognizes_only_recorded_overrides() {
        use Check::*;
        let s = Stats::sample();
        let mut v = View::default();
        let live = physique::fixture(0,s);
        v.observe(live,mirrors(s));
        assert_eq!(v.checks[4],Unknown);
        v.observe(live,mirrors(s));
        assert!(v.ready());
        let mut lagged = mirrors(s);
        lagged.ped.as_mut().unwrap()[1] = Some(0);
        v.observe(live,lagged);
        v.observe(v.live.unwrap(),lagged);
        assert_eq!(v.checks[9],Mismatch);
        assert!(v.ready());
        let mut levels = mirrors(s);
        levels.levels[0] = Some(3);
        v.observe(live,levels);
        v.observe(v.live.unwrap(),levels);
        assert_eq!(v.checks[1],Mismatch);
        assert!(v.ready());
        let mut m = mirrors(s);
        m.levels[0] = Some(3);
        m.levels[2] = None;
        m.body = Some([40,40]);
        m.ped.as_mut().unwrap()[1] = Some(0);
        v.observe(live,m);
        assert_eq!(v.checks[1],Pending);
        v.observe(v.live.unwrap(),m);
        assert_eq!(v.checks[3],Unknown);
        for i in [1,9,12] { assert_eq!(v.checks[i],Mismatch); }
        assert!(!v.ready());
        let mut new = s;
        new.ranks[0] += 5;
        let next = physique::fixture(0,new);
        v.observe(next,mirrors(new));
        assert_eq!(v.checks[4],Pending);
        v.observe(v.live.unwrap(),mirrors(new));
        assert_eq!(v.checks[4],Mismatch);
        v.record(s,new);
        v.observe(v.live.unwrap(),mirrors(new));
        assert_eq!(v.checks[4],Override);
        assert!(v.ready());
        let mut bad = new;
        bad.shape = 16;
        v.observe(physique::fixture(0,bad),mirrors(bad));
        assert_eq!(v.checks[0],Pending);
        assert!(!v.ready());
    }

    #[test]
    fn history_rotates_and_natural_progress_expires_only_affected_scopes() {
        let mut v = View::default();
        let mut s = Stats::sample();
        for _ in 0..6 {
            let prev = s;
            s.tracks[0].points += 1;
            s.tracks[2].points += 1;
            v.record(prev,s);
        }
        assert_eq!(v.history[4].unwrap().before.tracks[0].points,22);
        v.observe(physique::fixture(0,s),mirrors(s));
        let before = v.live.unwrap();
        let mut gain = s;
        gain.tracks[2].points += 1;
        v.observe(Live { stats: gain,..before },mirrors(gain));
        let edit = v.history[0].unwrap();
        assert_eq!(edit.undo(0,gain,0),None);
        let scoped = edit.undo(0,gain,1).unwrap();
        assert_eq!(scoped.tracks[2],gain.tracks[2]);
        assert_eq!(scoped.tracks[0].points,26);
        v.observe(Live { stats: s,..v.live.unwrap() },mirrors(s));
        assert_ne!(before,v.live.unwrap());
        assert_eq!(v.history[0].unwrap().undo(0,s,3),None);
    }

    #[test]
    fn workout_recovery_becomes_the_next_floor_and_mixed_changes_stop() {
        let old = Stats::sample();
        let mut reset = old;
        reset.tracks[0].workouts += 1;
        reset.tracks[0].points = 0;
        let floor = [PreventDecay,Natural,Natural];
        assert_eq!(correction(0,old,reset,floor),Some(reset));
        assert_eq!(correction(0,old,reset,[Freeze;3]),Some(old));
        let mut earned = reset;
        earned.tracks[0].points = 4;
        assert_eq!(correction(0,reset,earned,floor),Some(earned));
        assert_eq!(correction(0,earned,reset,floor),Some(earned));
        assert_eq!(correction(0,reset,old,floor),None);
        earned.ranks[0] += 10;
        assert_eq!(correction(0,reset,earned,floor),None);
    }

    #[test]
    #[ignore = "synthetic release timing, run with --ignored --nocapture"]
    fn fitness_cost_frames() {
        use std::hint::black_box;
        const FRAMES: u32 = 180000;
        for (label, leads, controls) in [("closed",0,false),("open",2,false),
            ("missing",1,false),("controlled",2,true)] {
            let mut views = [View::default();2];
            let start = Instant::now();
            for frame in 0..FRAMES {
                if leads == 0 { tick(); continue; }
                // Synthetic 60 Hz. Include copying visible row data and
                // the 300 ms sampling path, excluding game natives/drawing.
                if !controls { for _ in 0..14 { black_box(views); } }
                if frame % 18 != 0 { continue; }
                for (who,v) in views.iter_mut().take(leads).enumerate() {
                    let s = black_box(Stats::sample());
                    let live = physique::fixture(who,s);
                    let prev = v.live;
                    v.observe(live,mirrors(s));
                    if controls && let Some(old) = prev {
                        black_box(correction(who,old.stats,s,[Freeze;3]));
                    }
                    black_box(&*v);
                }
            }
            eprintln!("{label} mean CPU/frame {:?}",start.elapsed()/FRAMES);
        }
    }

    #[test]
    fn effort_only_scales_new_active_lead_points_below_the_next_workout() {
        let s = Stats::sample();
        let live = physique::fixture(0,s);
        assert!(Effort::begin(physique::fixture(1,s),0,2).is_none());
        assert!(Effort::begin(live,2,2).is_none());
        assert!(Effort::begin(live,1,3).is_none());
        for factor in [2,5,10] {
            let e = Effort::begin(live,1,factor).unwrap();
            assert_eq!(e.preview(s),None);
            let mut gain = s;
            gain.tracks[1].points += 2;
            let mut expected = s;
            expected.tracks[1].points = (42+2*factor).min(59);
            assert_eq!(e.preview(gain),Some(expected));
            assert!(!e.accepts(gain,s));
            gain.tracks[0].points += 1;
            assert_eq!(e.preview(gain),None);
            gain = s;
            gain.level(0,1,2).unwrap();
            assert!(!e.accepts(s,gain));
        }
    }

    #[test]
    fn watch_only_accepts_a_single_promotion_with_matching_reward() {
        let mut s = Stats::sample();
        s.tracks[0].workouts = 2;
        s.tracks[0].points = 59;
        let live = physique::fixture(0,s);
        assert!(Effort::begin(live,0,2).is_none());
        let watch = Effort::begin(live,0,1).unwrap();
        let mut threshold = s;
        threshold.tracks[0].points += 1;
        assert!(watch.accepts(s,threshold));
        assert_eq!(watch.preview(threshold),None);
        let mut v = View::default();
        for _ in 0..2 { v.observe(live,mirrors(s)); }
        v.effort = Some(watch);
        let now = Instant::now();
        let mut promoted = s;
        promoted.level(0,0,2).unwrap();
        v.observe_workout(threshold,promoted,now);
        assert!(v.effort.is_none());
        assert_eq!(v.last_workout[0],Some(Workout { when: now, promoted: true }));
        promoted.ranks[0] += 10;
        v.observe_workout(threshold,promoted,now);
        assert!(v.last_workout[0].is_none());
    }

    #[test]
    fn observed_workout_ends_measurement_and_never_credits_a_reset() {
        let s = Stats::sample();
        let live = physique::fixture(0,s);
        let mut v = View::default();
        for _ in 0..2 { v.observe(live,mirrors(s)); }
        v.effort = Effort::begin(live,0,2);
        let now = Instant::now();
        let mut next = s;
        next.tracks[0].points = 0;
        next.tracks[0].workouts += 1;
        v.observe_workout(s,next,now);
        assert!(v.effort.is_none());
        assert_eq!(v.last_workout,[Some(Workout { when: now, promoted: false }),None]);
        v.effort = Effort::begin(live,0,5);
        v.stop_effort();
        assert_ne!(v.live,Some(live));
        assert!(v.effort.is_none());
    }

    #[test]
    fn natural_floor_lock_and_freeze_are_distinct() {
        let old = Stats::sample();
        let run = |new, mode| correction(0,old,new,[Natural,mode,Natural]);
        let mut changed = old;
        changed.tracks[1].points += 1;
        assert_eq!(run(changed,PreventDecay),Some(changed));
        assert_eq!(run(changed,LockLevel),Some(changed));
        assert_eq!(run(changed,Freeze),Some(old));
        changed.tracks[1].points = 0;
        assert_eq!(run(changed,Natural),Some(changed));
        assert_eq!(run(changed,LockLevel),Some(changed));
        assert_eq!(run(changed,PreventDecay),Some(old));
        changed.tracks[1].workouts += 1;
        assert_eq!(run(changed,PreventDecay),Some(changed));
        changed.level(0,1,2).unwrap();
        assert_eq!(run(changed,PreventDecay),Some(changed));
        assert_eq!(run(changed,LockLevel),Some(old));
        changed.level(0,1,0).unwrap();
        assert_eq!(run(changed,PreventDecay),Some(old));
        changed.ranks[1] += 10;
        assert_eq!(run(changed,Freeze),None);
        changed.level(0,1,3).unwrap();
        assert_eq!(run(changed,LockLevel),None);
    }

    #[test]
    fn controls_never_undo_special_strength_or_other_tracks() {
        let mut old = Stats::sample();
        old.level(1,0,3).unwrap();
        let mut new = old;
        new.level(1,0,4).unwrap();
        assert_eq!(correction(1,old,new,[Freeze;3]),None);
        new.tracks[2].points += 1;
        let corrected = correction(1,old,new,[Natural,Natural,Freeze]).unwrap();
        assert_eq!(corrected.tracks[0],new.tracks[0]);
        assert_eq!(corrected.ranks,new.ranks);
        assert_eq!(corrected.tracks[2],old.tracks[2]);
    }

    #[test]
    fn uncertain_results_suspend_both_characters() {
        let mut state = State::default();
        for v in &mut state.views { v.modes = [Freeze,LockLevel,PreventDecay]; }
        state.quarantine();
        assert!(state.warning.is_some());
        assert!(state.views.iter().all(|v| v.blocked && v.modes == [Natural;3]));
    }

    #[test]
    fn transition_invalidates_drafts_undo_slots_and_modes_even_if_addresses_repeat() {
        let s = Stats::sample();
        let live = physique::fixture(0,s);
        let mut state = State { generation: 1, ..Default::default() };
        state.views[0] = View { live: Some(live), original: Some(s), slots: [Some(s);3],
            history: [Some(Edit::new(s,s));5], modes: [Freeze;3], ..Default::default() };
        state.invalidate();
        assert_ne!(state.generation,live.session);
        assert!(state.views.iter().all(|v| v.original.is_none() && v.slots == [None;3] && v.history.iter().all(Option::is_none) && v.modes == [Natural;3]));
        assert_eq!(state.submit(live, Request::Apply(s)),Err(Failure::Changed));
    }
}
