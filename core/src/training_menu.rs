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
    Skill(usize),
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
    Skill(usize), Level, Points, Workouts, NextWorkout, Prepare,
    Library, LevelSlot, SaveLevels, LoadLevels, Factor, Measure, Bonus, LastWorkout,
    Control(Mode), Stop, Preset, Max, Weight, Muscle, BodyType,
    Attributes, Meter(usize), Cap(usize), Derived, Looks,
    Checks, CheckRow(usize), History, Entry, Difference(usize), Snapshots, Slot, Save, Scope, Load, Original, Undo, Apply, Discard,
    Compare(usize), Summary, Capacity, Review, Change(usize), Commit,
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
    parent: usize,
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
    pub(super) fn cancel(&mut self) { self.confirm = None; }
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
        if matches!(self.page, Page::Overview | Page::Compare) { return None; }
        self.page = Page::Overview;
        Some(self.parent)
    }

    pub(super) fn rows(&self) -> Vec<Row> {
        let mut items = match self.page {
            Page::Overview => vec![Summary, Skill(0), Skill(1), Skill(2), Capacity, Attributes,
                Preset, Max, Checks, Snapshots, History, Library, Stop],
            Page::Skill(k) => {
                let mut v = vec![Level, Points];
                if k != 2 { v.extend([Workouts, NextWorkout, Prepare, LastWorkout, Factor, Measure, Bonus]); }
                v.extend([Control(Mode::PreventDecay), Control(Mode::LockLevel),
                    Control(Mode::Freeze), Control(Mode::Natural)]);
                v
            }
            Page::Attributes => vec![Meter(0), Cap(0), Meter(1), Cap(1), Weight, Muscle, BodyType, Looks, Derived],
            Page::Library => vec![LevelSlot, SaveLevels, LoadLevels],
            Page::Snapshots => vec![Slot, Save, Scope, Load, Original],
            Page::Checks => return (0..14).map(|i| Row::Training(CheckRow(i))).collect(),
            Page::History => return [Entry,Scope,Undo].into_iter()
                .chain((0..14).filter(|i| !matches!(i,10|12)).map(Difference))
                .map(Row::Training).collect(),
            Page::Compare => return [0,8,11,1,9,12,2,10,13,3,4,5,6,7].into_iter()
                .map(|k| Row::Training(Compare(k))).collect(),
            Page::Review => return (0..14).map(Change).chain([Commit]).map(Row::Training).collect(),
        };
        items.extend([Review, Discard]);
        items.into_iter().map(Row::Training).collect()
    }

    pub(super) fn title(&self, who: usize) -> String {
        let page = match self.page {
            Page::Overview => tr("Fitness & Stats"),
            Page::Skill(k) => skill(k),
            Page::Attributes => tr("Physical Attributes"),
            Page::Checks => tr("Consistency Check"),
            Page::History => tr("Edit History"),
            Page::Library => tr("Level Presets"),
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
        if let Page::Skill(i) = self.page { i } else { 0 }
    }

    fn adjust(&mut self, item: Item, live: Live, mut s: Stats, v: View, forward: bool) -> Option<Stats> {
        let who = live.who();
        let k = self.track();
        let t = s.tracks[k];
        let step = |at: u32, max: u32| if forward { (at + 1).min(max) } else { at.saturating_sub(1) };
        let cycle = |at: usize, n: usize| (at + if forward { 1 } else { n - 1 }) % n;
        if item != Preset { self.preset = None; }
        match item {
            Level | Muscle => {
                let i = if item == Muscle { 0 } else { k };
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
    pub(super) fn adjustable(self) -> bool { matches!(self, Level | Points | Workouts | Weight | Muscle | BodyType | Cap(_) | Preset | Scope | Slot | Entry | LevelSlot | Factor) }
    pub(super) fn repeats(self) -> bool { matches!(self, Points | Cap(_)) }

    pub(super) fn name(self) -> &'static str {
        match self {
            Skill(k) | Compare(k @ 0..=2) => skill(k),
            Library => tr("Level Presets"), LevelSlot => tr("Preset Slot"),
            SaveLevels => tr("Save Levels"), LoadLevels => tr("Preview Levels"),
            Factor => tr("Effort Multiplier"), Measure => tr("Track New Points"),
            Bonus => tr("Review Bonus"), LastWorkout => tr("Last Workout"),
            Compare(8) => tr("Strength Pts / Workouts"), Compare(9) => tr("Cardio Pts / Workouts"),
            Compare(10) => tr("Focus Points"), Compare(11) => tr("Strength Control"),
            Compare(12) => tr("Cardio Control"), Compare(13) => tr("Focus Control"),
            Level => tr("Training Level"), Points => tr("Training Points"),
            Workouts => tr("Completed Workouts"), NextWorkout => tr("Add One Workout"),
            Prepare => tr("Prepare Next Promotion"), Control(mode) => mode_name(mode),
            Stop => tr("Resume Natural Training"), Preset => tr("Training Preset"),
            Max => tr("Max Regular Training"), Weight | Compare(5) => tr("Weight"),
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
            Apply | Commit => tr("Apply Changes"), Discard => tr("Discard Preview"), Summary => tr("Strength / Cardio / Focus"),
            Capacity => tr("Max Health / Stamina"),
        }
    }

    pub(super) fn help(self) -> &'static str {
        match self {
            Library | LevelSlot => tr("Five saved level presets per character. Press Tab on a saved slot to rename it."),
            SaveLevels => tr("Confirm twice to store the three preview levels in this slot. Overwrites its previous levels."),
            LoadLevels => tr("Preview saved levels against current progress. Changed skills reset their counters."),
            Factor => tr("Choose 1× to observe or 2×, 5× or 10× to preview a bonus below the workout threshold."),
            Measure => tr("Track one active skill in Natural mode. Select again to stop. No automatic changes."),
            Bonus => tr("Review only gains you earned. Other point sources cannot be identified. Confirm twice to apply."),
            LastWorkout => tr("Real time since the last observed workout credit this session. Cooldown duration is unknown."),
            Skill(_) => tr("Edit the level, points and training controls for this skill."),
            Level | Muscle => tr("Changing level resets this skill's progress. Only Lucia has a special fifth strength tier."),
            Points => tr("Adjust effort within this level. Focus has no known workout threshold."),
            Workouts => tr("Completed sessions only. Changing the count does not simulate a workout."),
            NextWorkout => tr("Preview a session credit. The third advances one regular level."),
            Prepare => tr("Preview two sessions and one point short of the next workout."),
            Control(Mode::PreventDecay) => tr("Keep gains and prevent progress loss. Confirm twice. Stops on transitions."),
            Control(Mode::LockLevel) => tr("Keep this tier while allowing progress within it. Confirm twice."),
            Control(Mode::Freeze) => tr("Hold the exact level, points and workout count. Confirm twice."),
            Control(Mode::Natural) => tr("Release this skill without restoring old progress."),
            Stop => tr("Release all three controls for this character. Keep current progress."),
            Preset | Max => tr("Replace the preview with regular levels. Peak Condition preserves special strength."),
            Weight => tr("Adjust weight without changing strength or workout progress."),
            BodyType => tr("Preview a valid body type and its associated strength and weight."),
            Attributes => tr("Review capacities and body grades. Changes are previews until applied."),
            Meter(_) => tr("Live attribute rank. Training never refills this meter directly."),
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
            Review => tr("Review every proposed change before applying. Keep a separate save first."),
            Change(_) => tr("Live value and proposed value. Unchanged rows stay as they are."),
            Apply | Commit => tr("Confirm twice. Edits can persist in saves. Keep a separate save first."),
            Discard => tr("Clear all pending edits for this character without changing the game."),
            Compare(8|9) => tr("Points and completed workouts for Jason on the left and Lucia on the right."),
            Compare(_) => tr("Live values for Jason on the left and Lucia on the right."),
            Summary | Capacity => tr("Live values followed by proposed values. Training edits can persist in saves."),
        }
    }
}

fn compare(s: Stats, k: usize) -> String {
    match k {
        0..=2 => format!("{}", s.tracks[k].tier + 1),
        3..=4 => s.ranks[k - 3].to_string(),
        5 => format!("{}%", s.ranks[3]),
        6 => format!("{}%", s.ranks[2]),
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
        8 => tr("Weight Grade"),
        9 => tr("Strength Points"),
        10 => tr("Strength Workouts"),
        11 => tr("Cardio Points"),
        12 => tr("Cardio Workouts"),
        _ => tr("Focus Points"),
    }
}

fn change_value(s: Stats, k: usize) -> String {
    match k {
        0..=7 => compare(s,k),
        8 => (s.weight + 1).to_string(),
        9 | 11 | 13 => s.tracks[(k - 9) / 2].points.to_string(),
        _ => s.tracks[(k - 10) / 2].workouts.to_string(),
    }
}

fn delta(a: String, b: String) -> String {
    if a == b { a } else { format!("{a} → {b}") }
}

pub(super) fn view(m: &Menu, item: Item, body: bool) -> (Tail, bool) {
    let ed = &m.training;
    let views = training::views();
    if let Compare(k) = item {
        let [a,b] = views.map(|v| dashboard(v,k));
        return (Tail::Aside(format!("{a}   /   {b}")), false);
    }
    let who = if body { training::active() } else { m.pick.and_then(|n| n.checked_sub(3)) };
    let Some(v) = who.and_then(|w| views.get(w)).copied() else { return (Tail::Aside(training::unavailable().into()), true) };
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
    let Some(live) = v.live else { return (Tail::Aside(training::unavailable().into()), true) };
    if !live.stats.valid(live.who()) && item != Checks {
        return (Tail::Aside(tr("Story Body Type").into()),true);
    }
    let a = live.stats;
    let s = ed.preview(live).unwrap_or(a);
    let k = ed.track();
    let t = s.tracks[k];
    let slider = |value: String, at: u32, count: u32| Tail::Slider(value, Some(at as usize), count as usize);
    let aside = |value| (Tail::Aside(value), false);
    let cap = |s: Stats| format!("{} / {}", s.ranks[0], s.ranks[1]);
    let tail = match item {
        Summary => return aside(delta(summary(a), summary(s))),
        Capacity => return aside(delta(cap(a), cap(s))),
        Skill(i) => {
            let lvl = s.tracks[i].tier + 1;
            let number = if i == 0 && live.who() == 1 && lvl == 5 {
                tr("Special 5").to_string()
            } else { format!("{lvl} / 4") };
            return aside(format!("{number} · {}  ▸", control_label(v,i)));
        }
        Level | Muscle => {
            let i = if item == Muscle { 0 } else { k };
            let max = top(live.who(), i) + 1;
            let at = s.tracks[i].tier;
            let label = if at == 4 { tr("Special 5").to_string() } else { format!("{} / 4", at + 1) };
            slider(label, at, max)
        }
        Points => slider(t.threshold(k).map_or_else(|| t.points.to_string(), |n| format!("{} / {n}", t.points)),
            t.points, t.editable_points(k) + 1),
        Workouts => slider(format!("{} / 3", t.workouts), t.workouts, 4),
        LevelSlot => {
            let n = ed.level_slot+1;
            let name = saved::get(live.who(),ed.level_slot).map(|p| p.name).unwrap_or_default();
            let label = if name.is_empty() { format!("{n} / {}",saved::COUNT) } else { format!("{n} · {name}") };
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
        Bonus => {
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
        Stop => return aside(format!("{} / 3", v.modes.iter().filter(|&&m| m != Mode::Natural).count() + usize::from(v.effort.is_some()))),
        Preset => Tail::Slider(ed.preset.map_or(tr("Custom"), |p| presets()[p]).into(), ed.preset, 7),
        Weight => slider(format!("{} / 4", s.weight + 1), s.weight, 4),
        BodyType => slider(if s.shape == 16 { tr("bodybuilder").into() } else { s.shape.to_string() }, s.shape, 16 + live.who() as u32),
        Attributes | Snapshots | History | Library => Tail::More(None),
        Checks => {
            use training::Check;
            let status = [Check::Mismatch,Check::Pending,Check::Unknown,Check::Override].into_iter()
                .find_map(|c| v.checks.iter().position(|x| *x == c));
            return aside(format!("{}  ▸",status.map_or(tr("Match"),|i| CheckRow(i).name())));
        }
        Entry => slider(format!("{} / 5",ed.entry+1),ed.entry as u32,5),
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
            let label = if name.is_empty() { format!("{} / 3", ed.slot + 1) } else { format!("{} · {name}", ed.slot + 1) };
            slider(label, ed.slot as u32, 3)
        }
        Scope => slider([tr("All"), skill(0), skill(1), skill(2), tr("Weight")][ed.scope].into(), ed.scope as u32, 5),
        Load | Original | Undo => {
            let saved = match item { Load => v.slots[ed.slot], Original => v.original, _ => v.history[ed.entry].and_then(|e| e.undo(live.who(),a,ed.scope)) };
            return (Tail::Aside(saved.map_or_else(|| "—".into(), summary)), saved.is_none());
        }
        Change(i) => {
            let (old,new) = (change_value(a,i),change_value(s,i));
            let dim = old == new;
            return (Tail::Aside(delta(old,new)),dim);
        }
        Review | Apply | Commit if ed.preview(live).is_none() => return (Tail::Aside(tr("Preview expired").into()), true),
        Review | Apply | Commit if a == s => return (Tail::None, true),
        Review => Tail::More(None),
        Apply => return aside(format!("{} · {} {} → {}", NAMES[live.who()], tr("HP"), a.ranks[0], s.ranks[0])),
        Commit => return aside(format!("{} · {}", NAMES[live.who()], summary(s))),
        NextWorkout | Prepare if t.tier >= 3 => return (Tail::None, true),
        _ => Tail::None,
    };
    (tail, false)
}

pub(super) fn activate(m: &mut Menu, item: Item, forward: bool, right: bool, body: bool) -> Option<Box<dyn FnOnce() -> String>> {
    if matches!(item, Compare(_) | CheckRow(_) | Difference(_)) { return None; }
    if let Skill(_) | Attributes | Snapshots | Checks | History | Library = item {
        m.training.cancel();
        m.training.page = match item { Skill(i) => Page::Skill(i), Attributes => Page::Attributes, Library => Page::Library, Checks => Page::Checks, History => Page::History, _ => Page::Snapshots };
        m.training.parent = *m.sel.last()?;
        *m.sel.last_mut()? = 0;
        rebuild(m);
        return None;
    }
    let ed = &mut m.training;
    if right && !item.adjustable() {
        ed.cancel();
        m.status = tr("Use Enter or the select button to confirm.").into();
        return None;
    }
    if item == Discard {
        ed.clear();
        m.status = tr("Preview discarded.").into();
        return None;
    }
    let who = if body { training::active() } else { m.pick.and_then(|i| i.checked_sub(3)) };
    let Some(who @ 0..=1) = who else { m.status = tr("Unavailable").into(); return None };
    let v = training::views()[who];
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
        ed.clear();
        m.status = tr("Training unavailable. Try again in free roam.").into();
        return None;
    };
    if !v.ready() {
        ed.clear();
        m.status = tr("Check live values under Consistency Check before editing.").into();
        return None;
    }
    let Some(s) = ed.preview(live) else {
        ed.clear();
        m.status = tr("Player or training changed. Review again in free roam.").into();
        return None;
    };
    let op = match item {
        Review if s != live.stats => {
            ed.cancel();
            if ed.page != Page::Overview { ed.parent = 0; } else { ed.parent = *m.sel.last()?; }
            ed.page = Page::Review;
            *m.sel.last_mut()? = 0;
            rebuild(m);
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
            else if item == Entry { ed.entry = super::step1(ed.entry + 1, 5, forward) - 1; }
            else { ed.slot = super::step1(ed.slot + 1, 3, forward) - 1; }
            return None;
        }
        LastWorkout | Change(_) | Summary | Meter(_) | Looks | Capacity => { ed.cancel(); m.status = item.help().into(); return None; }
        _ => {
            ed.cancel();
            let Some(target) = ed.adjust(item, live, s, v, forward) else {
                m.status = if item == Undo {
                    tr("No matching edit. Check the scope and current progress.").into()
                } else if matches!(item, Level | BodyType | Muscle | Preset | Max | Cap(_)) {
                    tr("Outside the training range. Try Use Training Values first.").into()
                } else { tr("No valid change available.").into() };
                return None;
            };
            ed.draft = (target != live.stats).then_some((live, target));
            if matches!(item,Undo|Bonus|LoadLevels) && target != live.stats {
                ed.page = Page::Review;
                *m.sel.last_mut()? = 0;
                rebuild(m);
                return None;
            }
            m.status = format!("{} · {} · {} → {}", NAMES[who], tr("Preview"), summary(live.stats), summary(target));
            return None;
        }
    };
    if !ed.confirmed(live, op) {
        let target = match op {
            Request::Apply(t) => format!("{} · {} / {}", summary(t), t.ranks[0], t.ranks[1]),
            Request::SaveLevels(i,tiers) => format!("{} {} · {}",tr("Preset Slot"),i+1,levels(tiers)),
            Request::Measure(i,factor) => format!("{} · {factor}×",skill(i)),
            Request::Save(i) => format!("{} {}", tr("Session Slot"), i + 1),
            Request::Control(i, mode) => format!("{} · {}", skill(i), mode_name(mode)),
        };
        m.status = format!("{} · {target} · {}", NAMES[who], tr("Press again to confirm"));
        return None;
    }
    ed.clear();
    Some(Box::new(move || training::submit(live, op)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physique::fixture;
    use super::super::{Key, activation_key, go_back};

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
        for page in [Page::Overview,Page::Skill(0),Page::Skill(1),Page::Skill(2),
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
        let s = Stats::sample();
        let max = s.preset(0,6).unwrap();
        assert_eq!((0..14).filter(|&i| change_value(s,i) != change_value(max,i)).count(),12);
        go_back(&mut m);
        assert_eq!(m.training.page,Page::Overview);
        assert_eq!(m.pick,Some(3));
        go_back(&mut m);
        assert_eq!(m.pick,None);
    }
}
