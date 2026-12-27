//! All sliders and presets edit a local preview. Only a fresh second Select
//! on an unchanged, named target can dispatch a script-thread request.
use super::{Menu, Row, Tail, rebuild, tr};
use crate::body::{Stats, Track, top};
use crate::physique::Live;
use crate::profile::NAMES;
use crate::training_presets as saved;
use crate::training::{self, Mode, Request, View};
use std::time::{Duration, Instant};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    #[default]
    Overview,
    Progress,
    Skill(usize),
    Tracking(usize),
    Tools,
    Attributes,
    Snapshots,
    Library,
    Checks,
    History,
    Review,
    Compare,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Progress, Skill(usize), Tracking(usize), Tools, Level(usize), Points, Workouts, NextWorkout, Prepare,
    Library, LevelSlot, SaveLevels, LoadLevels, Factor, Measure, Earned, Bonus, LastWorkout,
    Control(Mode), Stop, Preset, Max, Weight, Muscle, BodyType,
    Attributes, Meter(usize), Cap(usize), Derived, Looks,
    Checks, CheckRow(usize), History, Entry, Difference(usize), Snapshots, Slot, Save, Scope, Load, Original, Undo, Apply, Discard,
    Compare(usize), FocusCap, Review, Change(usize), Commit,
}
use Item::*;

fn skill(i: usize) -> &'static str { [tr("Strength"), tr("Cardio"), tr("Focus")][i] }
fn presets() -> [&'static str; 7] {
    [tr("Beginner"), tr("Balanced"), tr("Athletic"), tr("Endurance"),
        tr("Powerhouse"), tr("Focus Specialist"), tr("Peak Condition")]
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Natural => tr("Natural"),
        Mode::PreventDecay => tr("Prevent Decay"),
        Mode::LockLevel => tr("Lock Level"),
        Mode::Freeze => tr("Freeze Progress"),
    }
}

const FACTORS: [u32;4] = [1,2,5,10];

fn summary(s: Stats) -> String { levels(s.tracks.map(|v| v.tier)) }

fn levels(tiers: [u32;3]) -> String {
    let [a,b,c] = tiers.map(|tier| tier+1);
    format!("{a} / {b} / {c}")
}

pub(super) fn lead_label(who: usize) -> String {
    training::views()[who].live.map_or_else(|| training::unavailable().into(), |l| summary(l.stats))
}

pub(super) fn body_item(i: usize) -> Item { [Weight, Muscle, BodyType, Apply][i - 94] }

#[derive(Default)]
pub(super) struct Editor {
    page: Page,
    parents: Vec<(Page, usize)>,
    draft: Option<(Live, Stats)>,
    preset: Option<usize>,
    pub(super) slot: usize,
    pub(super) level_slot: usize,
    factor: usize,
    scope: usize,
    entry: usize,
    confirm: Option<(Live, Request, Instant)>,
}

impl Editor {
    pub(super) fn cancel(&mut self) -> bool { self.confirm.take().is_some() }
    pub(super) fn clear(&mut self) {
        self.draft = None;
        self.preset = None;
        self.cancel();
    }

    pub(super) fn open(&mut self, compare: bool) {
        *self = Self::default();
        if compare { self.page = Page::Compare; }
    }

    pub(super) fn back(&mut self) -> Option<usize> {
        self.cancel();
        let (page, row) = self.parents.pop()?;
        self.page = page;
        Some(row)
    }

    fn enter(&mut self, page: Page, row: usize) {
        self.cancel();
        self.parents.push((self.page, row));
        self.page = page;
    }

    pub(super) fn rows(&self) -> Vec<Row> {
        let items = match self.page {
            Page::Overview => vec![Level(0), Level(1), Level(2), Preset, Max, Commit, Review, Discard,
                Progress, Attributes, Library, Tools],
            Page::Progress => vec![Skill(0), Skill(1), Skill(2), Stop, Tracking(0), Tracking(1)],
            Page::Skill(k) => {
                let mut v = vec![Level(k), Points];
                if k != 2 { v.extend([Workouts, NextWorkout, Prepare]); }
                v.extend([Commit, Review, Discard, Control(Mode::Natural), Control(Mode::PreventDecay),
                    Control(Mode::LockLevel), Control(Mode::Freeze)]);
                v
            }
            Page::Tracking(_) => vec![Factor, Measure, Earned, Bonus, LastWorkout, Review, Discard],
            Page::Attributes => vec![Meter(0), Cap(0), Meter(1), Cap(1), FocusCap,
                Weight, Muscle, BodyType, Looks, Derived, Commit, Review, Discard],
            Page::Tools => vec![Snapshots, History, Checks],
            Page::Library => vec![LevelSlot, SaveLevels, LoadLevels, Review, Discard],
            Page::Snapshots => vec![Slot, Save, Scope, Load, Original, Review, Discard],
            Page::Checks => (0..14).map(CheckRow).collect(),
            Page::History => [Entry, Scope, Undo].into_iter()
                .chain((0..14).filter(|i| !matches!(i,10|12)).map(Difference)).collect(),
            Page::Compare => [0,8,11,1,9,12,2,10,13,3,4,14,5,6,7].into_iter().map(Compare).collect(),
            Page::Review => {
                let mut v = vec![Commit];
                if let Some((before, after)) = self.draft {
                    v.extend(changes(before.stats, after).map(Change));
                }
                v
            }
        };
        items.into_iter().map(Row::Training).collect()
    }

    pub(super) fn title(&self, who: usize) -> String {
        let page = match self.page {
            Page::Overview => tr("Fitness & Stats"),
            Page::Progress => tr("Progress & Locks"),
            Page::Skill(k) => skill(k),
            Page::Tracking(k) => Tracking(k).name(),
            Page::Tools => tr("Session Tools"),
            Page::Attributes => tr("Physical Attributes"),
            Page::Checks => tr("Consistency Check"),
            Page::History => tr("Edit History"),
            Page::Library => Library.name(),
            Page::Snapshots => tr("Snapshots & Restore"),
            Page::Review => tr("Review Changes"),
            Page::Compare => return "Jason  /  Lucia".into(),
        };
        format!("{} · {page}", NAMES[who])
    }

    fn confirmed(&mut self, live: Live, req: Request) -> bool {
        if self.confirm.take().is_some_and(|(prev, op, t)| prev == live && op == req && t.elapsed() < Duration::from_secs(5)) {
            return true;
        }
        self.confirm = Some((live, req, Instant::now()));
        false
    }

    fn preview(&self, live: Live) -> Option<Stats> {
        match self.draft {
            None => Some(live.stats),
            Some((original, target)) => (original == live).then_some(target),
        }
    }

    fn track(&self) -> usize {
        match self.page { Page::Skill(i) | Page::Tracking(i) => i, _ => 0 }
    }

    fn adjust(&mut self, item: Item, live: Live, mut s: Stats, v: View, forward: bool) -> Option<Stats> {
        let who = live.who();
        let k = self.track();
        let t = s.tracks[k];
        let step = |at: u32, max: u32| if forward { (at + 1).min(max) } else { at.saturating_sub(1) };
        let cycle = |at: usize, n: usize| (at + if forward { 1 } else { n - 1 }) % n;
        if item != Preset { self.preset = None; }
        match item {
            Level(_) | Muscle => {
                let i = if let Level(i) = item { i } else { 0 };
                let prev = s.tracks[i].tier;
                let tier = step(prev, top(who, i));
                s.level(who, i, tier)?;
                if tier != prev && tier == live.stats.tracks[i].tier { s.tracks[i] = live.stats.tracks[i]; }
            }
            Weight => s.weight(who, step(s.weight, 3)),
            BodyType => {
                let prev = s.tracks[0].tier;
                s.body(who, step(s.shape, 15 + who as u32))?;
                if prev != s.tracks[0].tier && s.tracks[0].tier == live.stats.tracks[0].tier { s.tracks[0] = live.stats.tracks[0]; }
            }
            Points => s.tracks[k].points = step(t.points, t.editable_points(k)),
            Workouts => s.tracks[k].workouts = step(t.workouts, 3),
            NextWorkout if t.tier < 3 && t.workouts < 3 => {
                if t.workouts == 2 { s.level(who, k, t.tier + 1)?; }
                else { s.tracks[k] = Track::new(t.tier, 0, t.workouts + 1); }
            }
            Prepare => s.tracks[k] = Track::new(t.tier, t.threshold(k)? - 1, 2),
            Preset => {
                let next = cycle(self.preset.unwrap_or(if forward { 6 } else { 0 }), 7);
                s = live.stats.preset(who, next)?;
                self.preset = Some(next);
            }
            Max => s = live.stats.preset(who, 6)?,
            LoadLevels => s = saved::get(who,self.level_slot)?.preview(who,live.stats)?,
            Bonus if s == live.stats => s = v.effort.filter(|e| e.skill == k)?.preview(live.stats)?,
            Cap(i) => {
                let low = v.base?[i];
                let cur = s.ranks[i];
                if !(low..=low + 30).contains(&cur) { return None; }
                s.ranks[i] = low + step(cur - low, 30);
            }
            Derived => {
                let base = v.base?;
                for i in 0..2 { s.ranks[i] = base[i] + 10 * s.tracks[i].tier.min(3); }
                s.ranks[4] = base[2] + 10 * s.tracks[2].tier.min(3);
                let appearance = s.appearance(who);
                s.ranks[2..4].copy_from_slice(&appearance);
            }
            Load | Original => {
                let old = if item == Load { v.slots[self.slot]? } else { v.original? };
                match self.scope {
                    0 => s = old,
                    1..=3 => {
                        let i = self.scope - 1;
                        s.level(who, i, old.tracks[i].tier)?;
                        s.tracks[i] = old.tracks[i];
                        if i < 2 { s.ranks[i] = old.ranks[i]; }
                        if i == 2 { s.ranks[4] = old.ranks[4]; }
                    }
                    _ => s.weight(who, old.weight),
                }
            }
            Undo => {
                s = v.history[self.entry]?.undo(who,live.stats,self.scope)?;
            }
            _ => return None,
        }
        // Don't stack a second full set of rewards on top of a hand-edited
        // capacity. The player can restore training values before levelling.
        if !matches!(item, Original | Load | Undo) && let Some(base) = v.base {
            for (rank, base) in [(0, base[0]), (1, base[1]), (4, base[2])] {
                if s.ranks[rank] != live.stats.ranks[rank] && !(base..=base+30).contains(&s.ranks[rank]) {
                    self.preset = None;
                    return None;
                }
            }
        }
        s.valid(who).then_some(s)
    }
}

impl Item {
    pub(super) fn adjustable(self) -> bool { matches!(self, Level(_) | Points | Workouts | Weight | Muscle | BodyType | Cap(_) | Preset | Scope | Slot | Entry | LevelSlot | Factor) }
    pub(super) fn repeats(self) -> bool { matches!(self, Points | Cap(_)) }

    pub(super) fn name(self) -> &'static str {
        match self {
            Skill(k) | Level(k) | Compare(k @ 0..=2) => skill(k),
            Progress => tr("Points, Workouts & Locks"),
            Tools => tr("Snapshots, History & Checks"),
            Tracking(0) => tr("Strength Tracking"), Tracking(_) => tr("Cardio Tracking"),
            Library => tr("Saved Level Presets"), LevelSlot => tr("Preset Slot"),
            SaveLevels => tr("Save Levels"), LoadLevels => tr("Preview Levels"),
            Factor => tr("Effort Multiplier"), Measure => tr("Track New Points"),
            Earned => tr("New Points"),
            Bonus => tr("Review Bonus"), LastWorkout => tr("Last Workout"),
            Compare(8) => tr("Strength Pts / Workouts"), Compare(9) => tr("Cardio Pts / Workouts"),
            Compare(10) => tr("Focus Points"), Compare(11) => tr("Strength Control"),
            Compare(12) => tr("Cardio Control"), Compare(13) => tr("Focus Control"),
            FocusCap | Compare(14) => tr("Maximum Focus"),
            Points => tr("Training Points"),
            Workouts => tr("Workouts"), NextWorkout => tr("Add One Workout"),
            Prepare => tr("Prepare Next Promotion"), Control(mode) => mode_name(mode),
            Stop => tr("Resume Natural Training"), Preset => tr("Quick Preset"),
            Max => tr("Preview Max Levels"), Weight | Compare(5) => tr("Weight"),
            Muscle | Compare(6) => tr("Muscle"), BodyType | Compare(7) => tr("Body Type"),
            Attributes => tr("Physical Attributes"), Meter(0) => tr("Current Health"),
            Meter(_) => tr("Current Stamina"), Cap(0) | Compare(3) => tr("Maximum Health"),
            Cap(_) | Compare(_) => tr("Maximum Stamina"), Derived => tr("Use Training Values"),
            Looks => tr("Muscle / Weight"), Snapshots => tr("Snapshots & Restore"),
            Slot => tr("Session Slot"), Save => tr("Capture Live Values"), Scope => tr("Restore Scope"),
            Load => tr("Preview Snapshot"), Original => tr("Preview Original"), Undo => tr("Preview Undo"),
            Checks => tr("Consistency Check"), History => tr("Edit History"),
            Entry => tr("Recent Edit"), Difference(9) => tr("Strength Pts / Workouts"),
            Difference(11) => tr("Cardio Pts / Workouts"),
            Difference(i) => change_name(i),
            CheckRow(i) => [
                tr("Story Body Type"), tr("Recorded Strength"), tr("Recorded Cardio"), tr("Recorded Focus"),
                tr("Character Health"), tr("Character Stamina"), tr("Character Muscle"), tr("Character Weight"),
                tr("Player Health"), tr("Player Stamina"), tr("Player Muscle"), tr("Player Weight"), tr("Body Mapping"),
                tr("Maximum Focus"),
            ][i],
            Review => tr("Review Changes"), Change(i) => change_name(i),
            Apply | Commit => tr("Apply Changes"), Discard => tr("Discard Preview"),
        }
    }

    pub(super) fn help(self) -> &'static str {
        match self {
            Library | LevelSlot => tr("Five saved level presets per character. Press Tab on a saved slot to rename it."),
            SaveLevels => tr("Confirm twice to store the three preview levels in this slot. Overwrites its previous levels."),
            LoadLevels => tr("Preview saved levels against current progress. Changed skills reset their counters."),
            Progress => tr("Edit points or workouts, choose a lock for each skill, or track gains from training."),
            Tools => tr("Save a snapshot, undo a recent edit or check why editing is unavailable."),
            Tracking(_) => tr("Track points earned by your active character. A bonus only applies if you approve it."),
            Factor => tr("1× only tracks gains. Higher values preview extra points up to one short of a workout."),
            Measure => tr("Use Natural for all skills. Select twice to start tracking new points, once to stop."),
            Earned => tr("Points gained since tracking started, before any bonus. Other sources of points may be included."),
            Bonus => tr("Preview a bonus on points earned since tracking began. Apply only gains you earned."),
            LastWorkout => tr("Real time since the last observed workout credit this session. Cooldown duration is unknown."),
            Skill(_) => tr("Edit this skill's progress or choose how the game handles gains and losses."),
            Level(0) | Muscle => tr("Use Left / Right to preview Strength, muscle and max health. Changing level resets points and workouts."),
            Level(1) => tr("Use Left / Right to preview Cardio and max stamina. Changing level resets points and workouts."),
            Level(_) => tr("Use Left / Right to preview Focus and its maximum. Changing level resets Focus points."),
            Points => tr("Points measure progress toward a workout. Focus tracks points without workouts."),
            Workouts => tr("Edit the count only. Use Add One Workout to include the level increase on the third workout."),
            NextWorkout => tr("Preview a session credit. The third advances one regular level."),
            Prepare => tr("Preview two sessions and one point short of the next workout."),
            Control(Mode::PreventDecay) => tr("Keep new gains and block losses. Workouts still spend points. Select twice to enable."),
            Control(Mode::LockLevel) => tr("Keep this level but let points and workouts change. Select twice to enable."),
            Control(Mode::Freeze) => tr("Keep level, points and workouts exactly as they are. Select twice to enable."),
            Control(Mode::Natural) => tr("Let the game manage this skill again. Stops its lock or tracking and keeps current progress."),
            Stop => tr("Stop all locks and point tracking for this character. Current progress stays the same."),
            Preset => tr("Use Left / Right to try all three levels together. Each preset replaces the entire preview."),
            Max => tr("Preview level 4 in all three skills. Lucia keeps Strength 5 if she already has it."),
            Weight => tr("Adjust weight without changing strength or workout progress."),
            BodyType => tr("Preview a valid body type and its associated strength and weight."),
            Attributes => tr("Review capacities and body grades. Changes are previews until applied."),
            Meter(_) => tr("Live attribute rank. Training never refills this meter directly."),
            FocusCap => tr("Each regular Focus level adds 10 to maximum Focus. Adjust Focus on the main training page."),
            Cap(_) => tr("Adjust within the regular range inferred from this session's starting training values."),
            Derived => tr("Recalculate caps from starting values and restore the trained appearance."),
            Looks => tr("Muscle and weight ranks for the proposed appearance."),
            Snapshots => tr("Three temporary slots per character. Cleared on transition, reset or unload."),
            Slot => tr("Left or Right selects a slot. Press Tab on a captured slot to name it."),
            Save => tr("Confirm twice to capture live values in this slot. Excludes preview changes."),
            Scope | Original | Load => tr("Preview all values, a single skill or weight. Review before applying."),
            Undo => tr("Preview undo for the selected scope. Changed progress cannot be undone."),
            Checks | CheckRow(_) => tr("Read only. Compares live records against this session. Player ranks require the active lead."),
            History | Entry | Difference(_) => tr("Last five manual edits this session. Newest first. Rows show before and after."),
            Review => tr("See only the values that will change. Back returns to your preview."),
            Change(_) => tr("Current value → proposed value. Go back to keep editing."),
            Apply | Commit => tr("Select twice to apply. This stops tracking and releases locks on edited skills. Keep a separate save."),
            Discard => tr("Clear all pending edits for this character without changing the game."),
            Compare(8|9) => tr("Points and completed workouts for Jason on the left and Lucia on the right."),
            Compare(_) => tr("Live values for Jason on the left and Lucia on the right."),
        }
    }
}

fn compare(s: Stats, k: usize) -> String {
    match k {
        0..=2 => format!("{}", s.tracks[k].tier + 1),
        3..=4 => s.ranks[k - 3].to_string(),
        5 => format!("{}%", s.ranks[3]),
        6 => format!("{}%", s.ranks[2]),
        14 => s.ranks[4].to_string(),
        _ => s.shape.to_string(),
    }
}

fn dashboard(v: View, k: usize) -> String {
    if v.blocked { return tr("Reload before saving").into(); }
    let Some(live) = v.live else { return "—".into(); };
    let s = live.stats;
    match k {
        8|9 => {
            let t = s.tracks[k-8];
            format!("{} · {}",t.points,t.workouts)
        }
        10 => s.tracks[2].points.to_string(),
        11..=13 => control_label(v,k-11),
        _ => compare(s,k),
    }
}

fn control_label(v: View, i: usize) -> String {
    if let Some(e) = v.effort.filter(|e| e.skill == i) { return format!("{}×",e.factor); }
    mode_name(v.modes[i]).into()
}

fn change_name(k: usize) -> &'static str {
    match k {
        0..=7 => Compare(k).name(),
        8 => tr("Maximum Focus"),
        9 => tr("Strength Points"),
        10 => tr("Strength Workouts"),
        11 => tr("Cardio Points"),
        12 => tr("Cardio Workouts"),
        _ => tr("Focus Points"),
    }
}

fn change_value(s: Stats, k: usize) -> String {
    match k {
        5 => format!("{} ({}%)", s.weight + 1, s.ranks[3]),
        0..=7 => compare(s,k),
        8 => s.ranks[4].to_string(),
        9 | 11 | 13 => s.tracks[(k - 9) / 2].points.to_string(),
        _ => s.tracks[(k - 10) / 2].workouts.to_string(),
    }
}

// Include every stored value, grouping weight grade with its appearance rank.
fn changes(a: Stats, b: Stats) -> impl Iterator<Item = usize> {
    // Rows request a count every frame. Compare values before formatting text.
    let fields = |s: Stats| {
        let [strength, cardio, focus] = s.tracks;
        [strength.tier, cardio.tier, focus.tier, s.ranks[0], s.ranks[1], s.ranks[3],
            s.ranks[2], s.shape, s.ranks[4], strength.points, strength.workouts,
            cardio.points, cardio.workouts, focus.points]
    };
    fields(a).into_iter().zip(fields(b)).enumerate().filter_map(move |(i,(x,y))| {
        (x != y || (i == 5 && a.weight != b.weight)).then_some(i)
    })
}

fn edit_summary(a: Stats, b: Stats) -> String {
    let mut fields = changes(a, b);
    let Some(first) = fields.next() else { return tr("No changes").into() };
    let count = fields.count();
    let more = match count {
        0 => String::new(),
        1 => format!(" · {}", tr("1 more change")),
        n => format!(" · {n} {}", tr("more changes")),
    };
    format!("{} {} → {}{more}", change_name(first), change_value(a, first), change_value(b, first))
}

fn delta(a: String, b: String) -> String {
    if a == b { a } else { format!("{a} → {b}") }
}

fn confirming(ed: &Editor, item: Item, live: Live) -> bool {
    let Some((before, op, at)) = ed.confirm else { return false };
    if before != live || at.elapsed() >= Duration::from_secs(5) { return false; }
    match (item, op) {
        (Commit | Apply, Request::Apply(target)) => ed.preview(live) == Some(target),
        (Control(mode), Request::Control(k, requested)) => mode == requested && ed.track() == k,
        (Measure, Request::Measure(k, _)) => ed.track() == k,
        (Save, Request::Save(slot)) => ed.slot == slot,
        (SaveLevels, Request::SaveLevels(slot, _)) => ed.level_slot == slot,
        _ => false,
    }
}

pub(super) fn hint(m: &Menu, item: Item) -> &'static str {
    let Some(who @ 3..=4) = m.pick else { return item.help() };
    let v = training::views()[who - 3];
    let ed = &m.training;
    if v.blocked { return tr("Partial edit possible. Do not save. Reload a known good save."); }
    let Some(live) = v.live else { return training::unavailable() };
    let k = ed.track();
    let tracking = v.effort.filter(|e| e.skill == k);
    match item {
        _ if v.ready() && confirming(ed, item, live) && item == Commit =>
            tr("Select again within 5 seconds to apply. Move away to cancel. Changes can carry into autosaves."),
        _ if v.ready() && confirming(ed, item, live) =>
            tr("Select again within 5 seconds to confirm. Move away to cancel."),
        Commit if !v.ready() => tr("Open Snapshots, History & Checks and select Consistency Check before editing."),
        Commit | Review | Discard if ed.draft.is_none() => tr("Use Left / Right to preview a change first."),
        Commit | Review | Change(_) if ed.preview(live).is_none() =>
            tr("Your live values changed. Discard this preview and start again."),
        Measure if tracking.is_some() => tr("Select once to stop tracking. Any unused bonus will be lost."),
        Factor if tracking.is_some() => tr("Stop tracking before changing the multiplier."),
        Measure if live.ctx.active != who - 3 => tr("Switch to this character in free roam to track new points."),
        Measure if v.modes != [Mode::Natural;3] => tr("Choose Resume Natural Training before tracking new points."),
        Measure if v.effort.is_some() => tr("Starting here will stop tracking the other skill and clear its unused bonus."),
        Bonus if tracking.is_none() => tr("Choose a multiplier above 1×, start tracking and earn points before reviewing a bonus."),
        Bonus if tracking.is_some_and(|e| e.factor == 1) => tr("1× only tracks gains. Stop tracking to choose a higher multiplier."),
        Control(mode) if mode != Mode::Natural && mode == v.modes[k] =>
            tr("This lock is active. Select once to return this skill to Natural."),
        Control(mode) if mode != Mode::Natural && ed.draft.is_some() =>
            tr("Apply or discard the preview first."),
        _ => item.help(),
    }
}

pub(super) fn view(m: &Menu, item: Item, body: bool) -> (Tail, bool) {
    let views = training::views();
    if let Compare(k) = item {
        let [a,b] = views.map(|v| dashboard(v,k));
        return (Tail::Aside(format!("{a}   /   {b}")), false);
    }
    let who = if body { training::active() } else { m.pick.and_then(|n| n.checked_sub(3)) };
    let Some(v) = who.and_then(|w| views.get(w)).copied() else { return (Tail::Aside(training::unavailable().into()), true) };
    row_view(&m.training, item, v)
}

fn row_view(ed: &Editor, item: Item, v: View) -> (Tail, bool) {
    if v.blocked { return (Tail::Aside(tr("Reload before saving").into()), true); }
    if let CheckRow(i) = item {
        use training::Check;
        let label = match v.checks[i] {
            Check::Unknown if matches!(i,4|5|13) => tr("Unknown baseline"),
            Check::Unknown => tr("Unavailable"), Check::Pending => tr("Pending update"),
            Check::Match => tr("Match"), Check::Mismatch => tr("Verified mismatch"),
            Check::Override => tr("Manual override"), Check::Inactive => tr("Inactive"),
        };
        return (Tail::Aside(label.into()),false);
    }
    let Some(live) = v.live else { return (Tail::None, true) };
    if !live.stats.valid(live.who()) && !matches!(item, Checks | Tools) {
        return (Tail::Aside(tr("Story Body Type").into()),true);
    }
    let a = live.stats;
    let s = ed.preview(live).unwrap_or(a);
    let k = ed.track();
    let t = s.tracks[k];
    let slider = |value: String, at: u32, count: u32| Tail::Slider(value, Some(at as usize), count as usize);
    let aside = |value| (Tail::Aside(value), false);
    if v.ready() && confirming(ed, item, live) {
        return aside(tr("Press again to confirm").into());
    }
    let tail = match item {
        FocusCap => return aside(delta(change_value(a,8), change_value(s,8))),
        Tracking(i) => {
            if let Some(e) = v.effort.filter(|e| e.skill == i) {
                return aside(format!("{}×  ▸", e.factor));
            }
            Tail::More(None)
        }
        Skill(i) => {
            let lvl = s.tracks[i].tier + 1;
            let number = if i == 0 && live.who() == 1 && lvl == 5 {
                tr("Special 5").to_string()
            } else { format!("{lvl} / 4") };
            return aside(format!("{number} · {}  ▸", control_label(v,i)));
        }
        Level(_) | Muscle => {
            let i = if let Level(i) = item { i } else { 0 };
            let at = s.tracks[i].tier;
            let value = delta(compare(a,i), compare(s,i));
            let label = if at == 4 { format!("{} {value}", tr("Special")) }
                else { format!("{} {value} / 4", tr("Level")) };
            slider(label, at, top(live.who(), i) + 1)
        }
        Points => {
            let value = delta(a.tracks[k].points.to_string(), t.points.to_string());
            let label = if let Some(n) = t.threshold(k) { format!("{value} / {n}") } else { value };
            slider(label, t.points, t.editable_points(k) + 1)
        }
        Workouts => {
            let value = delta(a.tracks[k].workouts.to_string(), t.workouts.to_string());
            slider(format!("{value} / 3"), t.workouts, 4)
        }
        LevelSlot => {
            let n = ed.level_slot+1;
            let label = match saved::get(live.who(), ed.level_slot) {
                None => format!("{n} · {}", tr("Empty")),
                Some(p) if p.name.is_empty() => format!("{n} · {}", levels(p.levels)),
                Some(p) => format!("{n} · {}", p.name),
            };
            slider(label,ed.level_slot as u32,saved::COUNT as u32)
        }
        SaveLevels => return aside(summary(s)),
        LoadLevels => {
            let p = saved::get(live.who(),ed.level_slot);
            return (Tail::Aside(p.as_ref().map_or_else(|| "—".into(),|p| levels(p.levels))),p.is_none());
        }
        Factor => {
            if let Some(e) = v.effort.filter(|e| e.skill == k) { return aside(format!("{}×",e.factor)); }
            slider(format!("{}×",FACTORS[ed.factor]),ed.factor as u32,FACTORS.len() as u32)
        }
        Measure => Tail::Toggle(v.effort.is_some_and(|e| e.skill == k)),
        Earned => {
            let earned = v.effort.filter(|e| e.skill == k).and_then(|e| e.earned(a));
            return (Tail::Aside(earned.map_or_else(|| "—".into(), |n| n.to_string())), earned.is_none());
        }
        Bonus => {
            if v.effort.is_some_and(|e| e.skill == k && e.factor == 1) {
                return (Tail::Aside(tr("Tracking only").into()), true);
            }
            let target = v.effort.filter(|e| e.skill == k).and_then(|e| e.preview(a));
            return (Tail::Aside(target.map_or_else(|| "—".into(),|b|
                delta(a.tracks[k].points.to_string(),b.tracks[k].points.to_string()))),target.is_none());
        }
        LastWorkout => return aside(v.last_workout[k].map_or_else(|| "—".into(),|result| {
            let secs = result.when.elapsed().as_secs();
            let credit = if result.promoted { tr("Level +1") } else { tr("Workout +1") };
            format!("{credit} · {}:{:02}",secs/60,secs%60)
        })),
        Control(mode) => Tail::Toggle(v.modes[k] == mode),
        Stop | Progress => {
            let count = v.modes.iter().filter(|&&m| m != Mode::Natural).count() + usize::from(v.effort.is_some());
            if item == Progress && count == 0 { Tail::More(None) }
            else {
                let suffix = if item == Progress { "  ▸" } else { "" };
                return (Tail::Aside(format!("{count} {}{suffix}", tr("active"))), count == 0);
            }
        }
        Preset => Tail::Slider(ed.preset.map_or(tr("Custom"), |p| presets()[p]).into(), ed.preset, 7),
        Weight => slider(format!("{} / 4", delta((a.weight + 1).to_string(), (s.weight + 1).to_string())), s.weight, 4),
        BodyType => slider(if s.shape == 16 { tr("bodybuilder").into() } else { delta(a.shape.to_string(),s.shape.to_string()) }, s.shape, 16 + live.who() as u32),
        Tools if !v.ready() => return aside(format!("{}  ▸", tr("Check values"))),
        History if v.history[0].is_none() => return (Tail::Aside(tr("No edits yet").into()), true),
        Tools | Attributes | Snapshots | History | Library => Tail::More(None),
        Checks => return aside(format!("{}  ▸", if v.ready() { tr("Ready") } else { tr("Check values") })),
        Entry => {
            let n = v.history.iter().flatten().count();
            if ed.entry >= n { return (Tail::Aside(tr("No edits yet").into()), true); }
            slider(format!("{} / {n}", ed.entry + 1), ed.entry as u32, n as u32)
        }
        Difference(i) => {
            let Some(edit) = v.history[ed.entry] else { return (Tail::None,true) };
            let value = |s| if matches!(i,9|11) {
                format!("{} / {}",change_value(s,i),change_value(s,i+1))
            } else { change_value(s,i) };
            let (a,b) = (value(edit.before),value(edit.after));
            let dim = a == b;
            return (Tail::Aside(delta(a,b)),dim);
        }
        Meter(i) => return aside(v.meters[i].map_or_else(|| "—".into(), |n| n.to_string())),
        Cap(i) => {
            let value = delta(a.ranks[i].to_string(), s.ranks[i].to_string());
            let Some(base) = v.base else { return (Tail::Aside(value), true) };
            slider(value, s.ranks[i].saturating_sub(base[i]).min(30), 31)
        }
        Looks => return aside(format!("{}% / {}%", s.ranks[2], s.ranks[3])),
        Slot => {
            let name = training::slot_name(live.who(),ed.slot);
            let label = match v.slots[ed.slot] {
                None => format!("{} · {}", ed.slot + 1, tr("Empty")),
                Some(saved) if name.is_empty() => format!("{} · {}", ed.slot + 1, summary(saved)),
                Some(_) => format!("{} · {name}", ed.slot + 1),
            };
            slider(label, ed.slot as u32, 3)
        }
        Scope => slider([tr("All"), skill(0), skill(1), skill(2), tr("Weight")][ed.scope].into(), ed.scope as u32, 5),
        Load | Original | Undo => {
            let saved = match item { Load => v.slots[ed.slot], Original => v.original, _ => v.history[ed.entry].and_then(|e| e.undo(live.who(),a,ed.scope)) };
            let value = saved.map_or_else(|| "—".into(), |stats| match ed.scope {
                0 => summary(stats),
                1..=3 => format!("{} {}", tr("Level"), stats.tracks[ed.scope - 1].tier + 1),
                _ => change_value(stats, 5),
            });
            return (Tail::Aside(value), saved.is_none());
        }
        Change(_) if ed.preview(live).is_none() => return (Tail::None, true),
        Change(i) => {
            let (old,new) = (change_value(a,i),change_value(s,i));
            let dim = old == new;
            return (Tail::Aside(delta(old,new)),dim);
        }
        Review | Apply | Commit if ed.preview(live).is_none() => return (Tail::Aside(tr("Preview expired").into()), true),
        Apply | Commit if !v.ready() => return (Tail::Aside(tr("Check values").into()), true),
        Apply | Commit if a == s => return (Tail::Aside(tr("No changes").into()), true),
        Review | Discard if ed.draft.is_none() => return (Tail::None, true),
        Review => Tail::More(Some(changes(a,s).count())),
        Apply | Commit => {
            let n = changes(a,s).count();
            let label = if n == 1 { tr("change") } else { tr("changes") };
            return aside(format!("{} · {n} {label}", NAMES[live.who()]));
        }
        NextWorkout if t.workouts >= 3 => return (Tail::None, true),
        NextWorkout | Prepare if t.tier >= 3 => return (Tail::None, true),
        _ => Tail::None,
    };
    (tail, false)
}

fn enter_page(m: &mut Menu, page: Page) {
    let Some(row) = m.sel.last_mut() else { return };
    m.training.enter(page, *row);
    *row = 0;
    m.status.clear();
    rebuild(m);
}

pub(super) fn clear_preview(m: &mut Menu) {
    super::cancel_editor_confirmation(m);
    m.training.clear();
    if m.training.page == Page::Review {
        super::go_back(m);
    }
}

pub(super) fn activate(m: &mut Menu, item: Item, forward: bool, right: bool, body: bool) -> Option<Box<dyn FnOnce() -> String>> {
    if matches!(item, Compare(_) | CheckRow(_) | Difference(_)) { return None; }
    let page = match item {
        Progress => Some(Page::Progress),
        Skill(i) => Some(Page::Skill(i)),
        Tracking(i) => Some(Page::Tracking(i)),
        Attributes => Some(Page::Attributes),
        Library => Some(Page::Library),
        Tools => Some(Page::Tools),
        Checks => Some(Page::Checks),
        History => Some(Page::History),
        Snapshots => Some(Page::Snapshots),
        _ => None,
    };
    if let Some(page) = page {
        if page == Page::History {
            let who = m.pick?.checked_sub(3)?;
            if training::views().get(who)?.history[0].is_none() {
                m.status = tr("No edits yet").into();
                return None;
            }
            m.training.entry = 0;
        }
        enter_page(m, page);
        return None;
    }
    if right && !item.adjustable() && item != Review {
        super::cancel_editor_confirmation(m);
        m.status = tr("Use Enter or the select button to confirm.").into();
        return None;
    }
    if item == Discard {
        clear_preview(m);
        m.status = tr("Preview discarded.").into();
        return None;
    }
    let who = if body { training::active() } else { m.pick.and_then(|i| i.checked_sub(3)) };
    let Some(who @ 0..=1) = who else { m.status = tr("Unavailable").into(); return None };
    edit(m, item, forward, who, training::views()[who])
}

fn edit(m: &mut Menu, item: Item, forward: bool, who: usize, v: View) -> Option<Box<dyn FnOnce() -> String>> {
    let ed = &mut m.training;
    let k = ed.track();
    if item == Stop || (item == Measure && v.effort.is_some_and(|e| e.skill == k)) || matches!(item, Control(mode) if mode == Mode::Natural || mode == v.modes[k]) {
        training::stop(who, (item != Stop).then_some(k));
        ed.cancel();
        m.status = tr("Natural progression resumed.").into();
        return None;
    }
    if v.blocked {
        m.status = tr("Partial edit possible. Do not save. Reload a known good save.").into();
        return None;
    }
    let Some(live) = v.live else {
        clear_preview(m);
        m.status = tr("Training unavailable. Try again in free roam.").into();
        return None;
    };
    if !v.ready() {
        clear_preview(m);
        m.status = tr("Open Snapshots, History & Checks and select Consistency Check before editing.").into();
        return None;
    }
    let Some(s) = ed.preview(live) else {
        clear_preview(m);
        m.status = tr("Player or training changed. Review again in free roam.").into();
        return None;
    };
    let op = match item {
        Review if s != live.stats => {
            enter_page(m, Page::Review);
            return None;
        }
        Apply | Commit if s != live.stats => Request::Apply(s),
        Apply | Commit | Review => { m.status = tr("No changes to apply.").into(); return None; }
        Save => Request::Save(ed.slot),
        SaveLevels => Request::SaveLevels(ed.level_slot,s.tracks.map(|t| t.tier)),
        Measure if s != live.stats || v.modes != [Mode::Natural;3]
            || training::Effort::begin(live,k,FACTORS[ed.factor]).is_none() => {
            ed.cancel();
            m.status = tr("Use the active lead in Natural mode with no preview and room for more points.").into();
            return None;
        }
        Measure => Request::Measure(k,FACTORS[ed.factor]),
        Control(mode) if s == live.stats => Request::Control(k, mode),
        Control(_) => { m.status = tr("Apply or discard the preview first.").into(); return None; }
        Factor if v.effort.is_some_and(|e| e.skill == k) => {
            ed.cancel();
            m.status = tr("Stop tracking before changing the multiplier.").into();
            return None;
        }
        Scope | Slot | Entry | Factor | LevelSlot => {
            ed.cancel();
            if item == Scope { ed.scope = super::step1(ed.scope + 1, 5, forward) - 1; }
            else if item == Factor { ed.factor = super::step1(ed.factor + 1, FACTORS.len(), forward) - 1; }
            else if item == LevelSlot { ed.level_slot = super::step1(ed.level_slot + 1, saved::COUNT, forward) - 1; }
            else if item == Entry {
                let n = v.history.iter().flatten().count().max(1);
                ed.entry = super::step1((ed.entry + 1).min(n), n, forward) - 1;
            }
            else { ed.slot = super::step1(ed.slot + 1, 3, forward) - 1; }
            return None;
        }
        LastWorkout | Earned | Change(_) | FocusCap | Meter(_) | Looks => { ed.cancel(); m.status = item.help().into(); return None; }
        _ => {
            ed.cancel();
            let Some(target) = ed.adjust(item, live, s, v, forward) else {
                m.status = if item == Undo {
                    tr("No matching edit. Check the scope and current progress.").into()
                } else if matches!(item, Level(_) | BodyType | Muscle | Preset | Max | Cap(_)) {
                    tr("Outside the training range. Try Use Training Values first.").into()
                } else { tr("No valid change available.").into() };
                return None;
            };
            ed.draft = (target != live.stats).then_some((live, target));
            if matches!(item, Undo | Bonus | LoadLevels | Load | Original) && target != live.stats {
                enter_page(m, Page::Review);
                return None;
            }
            m.status = if target == live.stats {
                tr("No changes to apply.").into()
            } else {
                format!("{} · {} · {}", tr("Preview"), NAMES[who], edit_summary(s, target))
            };
            return None;
        }
    };
    if !ed.confirmed(live, op) {
        let target = match op {
            Request::Apply(t) => edit_summary(live.stats, t),
            Request::SaveLevels(i,tiers) => format!("{} {} · {}",tr("Preset Slot"),i+1,levels(tiers)),
            Request::Measure(i,factor) => format!("{} · {factor}×",skill(i)),
            Request::Save(i) => format!("{} {}", tr("Session Slot"), i + 1),
            Request::Control(i, mode) => format!("{} · {}", skill(i), mode_name(mode)),
        };
        m.status = format!("{} · {} · {target}", tr("Press again to confirm"), NAMES[who]);
        *super::TOAST.lock().unwrap_or_else(|p| p.into_inner()) = None;
        return None;
    }
    if matches!(op, Request::Apply(_)) {
        clear_preview(m);
    }
    Some(Box::new(move || training::submit(live, op)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physique::fixture;
    use super::super::{Key, activation_key, go_back};

    fn editor() -> (Menu, View) {
        let s = Stats::sample();
        let mut m = Menu { pick: Some(3), sel: vec![0,0,0,0], ..Menu::default() };
        rebuild(&mut m);
        let v = View { live: Some(fixture(0,s)), base: s.base_caps(),
            checks: [training::Check::Match;14], ..View::default() };
        (m, v)
    }

    #[test]
    fn overview_edits_each_skill_and_only_fresh_selects_can_apply() {
        for k in 0..3 {
            let (mut m, v) = editor();
            assert!(matches!(m.rows[k], Row::Training(Level(i)) if i == k));
            assert!(m.rows.iter().any(|r| matches!(r, Row::Training(Commit))));
            assert!(!m.rows.iter().any(|r| matches!(r, Row::Training(Control(_) | Measure | Points))));
            assert!(edit(&mut m, Level(k), true, 0, v).is_none());
            let (live, target) = m.training.draft.unwrap();
            let mut expected = live.stats;
            expected.level(0, k, 2).unwrap();
            assert_eq!(target, expected);
            assert!(matches!(row_view(&m.training, Level(k), v).0, Tail::Slider(s, ..) if s.contains("2 → 3")));
            assert!(edit(&mut m, Commit, true, 0, v).is_none());
            assert!(m.training.confirm.is_some());
            assert!(activate(&mut m, Commit, true, true, false).is_none());
            assert!(m.training.confirm.is_none());
            assert!(edit(&mut m, Commit, true, 0, v).is_none());
            assert!(edit(&mut m, Commit, true, 0, v).is_some());
            assert!(m.training.draft.is_none());
        }
    }

    #[test]
    fn review_lists_only_real_differences_and_back_restores_the_exact_row() {
        let (mut m, v) = editor();
        let s = v.live.unwrap().stats;
        enter_page(&mut m, Page::Progress);
        m.sel[3] = 1;
        enter_page(&mut m, Page::Skill(1));
        assert!(edit(&mut m, Points, true, 0, v).is_none());
        assert!(m.status.contains("42 → 43"));
        let row = m.rows.iter().position(|r| matches!(r, Row::Training(Review))).unwrap();
        m.sel[3] = row;
        assert!(edit(&mut m, Review, true, 0, v).is_none());
        assert!(matches!(m.rows.as_slice(), [Row::Training(Commit), Row::Training(Change(11))]));
        go_back(&mut m);
        assert_eq!((m.training.page, m.sel[3]), (Page::Skill(1), row));
        assert_eq!(m.training.draft.unwrap().1.tracks[1].points, 43);
        go_back(&mut m);
        assert_eq!((m.training.page, m.sel[3]), (Page::Progress, 1));
        assert!(activate(&mut m, Tracking(1), true, false, false).is_none());
        assert_eq!(m.training.track(), 1);
        let mut target = s;
        target.level(0,2,2).unwrap();
        assert_eq!(changes(s,target).collect::<Vec<_>>(), [2,8,13]);
        assert_eq!(change_value(target,8), "130");
        assert_eq!(dashboard(v,14), "120");
        target = s;
        target.weight(0,2);
        assert!(edit_summary(s,target).contains("60%"));
        assert!(edit_summary(s,target).contains("80%"));
    }

    #[test]
    fn tracking_shows_earned_points_separately_from_the_capped_bonus() {
        let (mut m, mut v) = editor();
        enter_page(&mut m, Page::Tracking(1));
        let start = v.live.unwrap();
        v.live.as_mut().unwrap().stats.tracks[1].points += 2;
        for factor in [1, 10] {
            v.effort = training::Effort::begin(start, 1, factor);
            assert!(matches!(row_view(&m.training, Earned, v), (Tail::Aside(n), false) if n == "2"));
            let (tail, dim) = row_view(&m.training, Bonus, v);
            if factor == 1 {
                assert!(dim);
                assert!(matches!(tail, Tail::Aside(text) if text == tr("Tracking only")));
            } else {
                assert!(!dim);
                assert!(matches!(tail, Tail::Aside(text) if text == "44 → 59"));
            }
            assert!(m.training.draft.is_none());
        }
        assert!(edit(&mut m, Bonus, true, 0, v).is_none());
        assert!(matches!(m.rows.as_slice(), [Row::Training(Commit), Row::Training(Change(11))]));
        assert!(m.training.confirm.is_none());
        go_back(&mut m);
        assert_eq!(m.training.page, Page::Tracking(1));
    }

    #[test]
    fn history_stays_on_recorded_edits_and_restore_labels_follow_the_scope() {
        let (mut m, mut v) = editor();
        let before = v.live.unwrap().stats;
        let after = before.preset(0, 6).unwrap();
        v.history[0] = Some(training::Edit::new(before, after));
        v.slots[0] = Some(after);
        assert!(edit(&mut m, Entry, true, 0, v).is_none());
        assert_eq!(m.training.entry, 0);
        m.training.scope = 4;
        assert!(matches!(row_view(&m.training, Load, v), (Tail::Aside(text), false) if text == "2 (60%)"));
        m.training.scope = 2;
        assert!(matches!(row_view(&m.training, Load, v), (Tail::Aside(text), false) if text.ends_with(" 4")));
    }

    #[test]
    fn storing_levels_or_snapshots_preserves_the_preview_and_expired_reviews_cannot_apply() {
        let (mut m, mut v) = editor();
        assert!(edit(&mut m, Max, true, 0, v).is_none());
        let draft = m.training.draft;
        assert!(draft.is_some());
        for item in [SaveLevels, Save] {
            assert!(edit(&mut m, item, true, 0, v).is_none());
            assert!(edit(&mut m, item, true, 0, v).is_some());
            assert_eq!(m.training.draft, draft);
        }
        assert!(edit(&mut m, Review, true, 0, v).is_none());
        assert!(edit(&mut m, Commit, true, 0, v).is_none());
        v.live.as_mut().unwrap().revision += 1;
        assert!(edit(&mut m, Commit, true, 0, v).is_none());
        assert!(m.training.draft.is_none() && m.training.confirm.is_none());
        assert_eq!(m.training.page, Page::Overview);
    }

    #[test]
    fn dashboard_includes_live_progress_and_controls_without_a_draft() {
        let s = Stats::sample();
        let v = View { live: Some(fixture(0,s)), modes: [Mode::Freeze,Mode::Natural,Mode::LockLevel],
            ..Default::default() };
        assert_eq!(dashboard(v,8),"21 · 1");
        assert_eq!(dashboard(v,9),"42 · 1");
        assert_eq!(dashboard(v,10),"32");
        assert_eq!(dashboard(v,11),mode_name(Mode::Freeze));
        assert_eq!(dashboard(v,13),mode_name(Mode::LockLevel));
        assert_eq!(dashboard(View::default(),0),"—");
    }

    #[test]
    fn confirmations_require_the_same_live_values_player_and_request() {
        let s = Stats::sample();
        let a = fixture(0,s);
        let b = fixture(1,s);
        let op = Request::Apply(s.preset(0,6).unwrap());
        let mut ed = Editor::default();
        assert!(!ed.confirmed(a,op));
        assert!(!ed.confirmed(b,op));
        assert!(!ed.confirmed(a,op));
        assert!(!ed.confirmed(a,Request::Save(0)));
        assert!(!ed.confirmed(a,Request::Save(1)));
        assert!(!ed.confirmed(a,op));
        ed.confirm.as_mut().unwrap().2 -= Duration::from_secs(6);
        assert!(!ed.confirmed(a,op));
        assert!(ed.confirmed(a,op));
        ed.draft = Some((a,s));
        assert_eq!(ed.preview(b),None);
        let mut changed = a;
        changed.stats.tracks[0].points += 1;
        assert_eq!(ed.preview(changed),None);
        changed = a;
        changed.session += 1;
        assert_eq!(ed.preview(changed),None);
    }

    #[test]
    fn workout_actions_preserve_unrelated_values_and_never_award_special_tiers() {
        let mut ed = Editor { page: Page::Skill(1), ..Default::default() };
        let s = Stats::sample();
        let live = fixture(1,s);
        let mut adjust = |item, stats| ed.adjust(item,live,stats,View::default(),true);
        let ready = adjust(Prepare,s).unwrap();
        assert_eq!(ready.tracks[1], Track::new(1,59,2));
        let next = adjust(NextWorkout,ready).unwrap();
        assert_eq!(next.tracks[1], Track::new(2,0,0));
        assert_eq!(next.ranks,[117,120,60,60,120]);
        assert_eq!(next.tracks[0],s.tracks[0]);
        assert_eq!(next.tracks[2],s.tracks[2]);
        let max = adjust(Max,s).unwrap();
        assert_eq!(adjust(Prepare,max),None);
        assert_eq!(adjust(NextWorkout,max),None);
        assert_eq!(max.tracks[0].tier,3);
    }

    #[test]
    fn body_adjustments_preserve_pending_points_and_refuse_stale_strength() {
        let a = Stats::sample();
        let live = fixture(0,a);
        let mut ed = Editor::default();
        let mut staged = a;
        staged.tracks[0].points = 27;
        for item in [Weight,BodyType] {
            let next = ed.adjust(item,live,staged,View::default(),true).unwrap();
            assert_eq!(next.tracks,staged.tracks);
            assert_eq!(next.ranks[..3],a.ranks[..3]);
            ed.draft = Some((live,next));
            let mut earned = a;
            earned.level(0,0,2).unwrap();
            assert_eq!(ed.preview(fixture(0,earned)),None);
        }
    }

    #[test]
    fn snapshots_restore_only_selected_track_and_undo_rejects_new_progress() {
        let s = Stats::sample();
        let max = s.preset(0,6).unwrap();
        let mut v = View { base: s.base_caps(), slots: [Some(max),None,None], history: [Some(training::Edit::new(s,max));5], ..Default::default() };
        let mut ed = Editor { scope: 2, ..Default::default() };
        let a = fixture(0,s);
        let b = ed.adjust(Load,a,s,v,true).unwrap();
        assert_eq!(b.tracks,[s.tracks[0],max.tracks[1],s.tracks[2]]);
        assert_eq!(b.ranks,[117,130,60,60,120]);
        assert_eq!(ed.adjust(Undo,a,s,v,true),None);
        let mut scoped = max;
        scoped.tracks[1] = s.tracks[1];
        scoped.ranks[1] = s.ranks[1];
        assert_eq!(ed.adjust(Undo,fixture(0,max),max,v,true),Some(scoped));
        ed.scope = 0;
        assert_eq!(ed.adjust(Undo,fixture(0,max),max,v,true),Some(s));
        let mut c = s;
        for _ in 0..50 { c = ed.adjust(Cap(0),a,c,v,true).unwrap(); }
        assert_eq!(c.ranks[0],137);
        assert_eq!(ed.adjust(Muscle,a,c,v,true),None);
        assert_eq!(ed.adjust(Derived,a,c,v,true),Some(s));
        v.base = None;
        assert_eq!(ed.adjust(Cap(0),a,s,v,true),None);
    }

    #[test]
    fn review_covers_all_state_and_held_inputs_do_not_apply_edits() {
        let mut m = Menu::default();
        m.sel = vec![0,0,0,0];
        m.pick = Some(3);
        let s = Stats::sample();
        let max = s.preset(0,6).unwrap();
        m.training.draft = Some((fixture(0,s), max));
        for page in [Page::Overview,Page::Skill(0),Page::Skill(1),Page::Skill(2),
            Page::Progress,Page::Tools,Page::Tracking(0),Page::Tracking(1),
            Page::Library,Page::Checks,Page::History,Page::Snapshots,Page::Attributes,Page::Compare,Page::Review] {
            m.training.page = page;
            rebuild(&mut m);
            assert!(m.rows.len() <= super::super::MAX_ROWS);
            for (i,r) in m.rows.iter().enumerate() {
                let Row::Training(item) = *r else { panic!() };
                m.sel[3] = i;
                assert!(!item.name().is_empty() && !item.help().is_empty());
                assert_eq!(activation_key(&m,Some(Key::RunRepeat(5))),None);
                assert_eq!(activation_key(&m,Some(Key::RunRepeat(4))).is_some(), item.repeats());
                if page == Page::Skill(2) { assert!(!matches!(item,Workouts | Prepare | NextWorkout)); }
            }
        }
        assert_eq!(changes(s,max).count(),13);
        m.training.page = Page::Overview;
        enter_page(&mut m, Page::Review);
        go_back(&mut m);
        assert_eq!(m.training.page,Page::Overview);
        assert_eq!(m.pick,Some(3));
        go_back(&mut m);
        assert_eq!(m.pick,None);
    }
}
