use super::{HERE, Menu, Tail, tr};
use crate::profile::{self, Action, Live, NAMES, PRESETS, TIERS, tier};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Item {
    Current, Base, Preset, Score, Apply, Clear, Block, Hold, Natural,
}

use Item::*;
pub(super) const ROWS: [Item; 9] = [Current, Base, Preset, Score, Apply, Clear, Block, Hold, Natural];

#[derive(Default)]
pub(super) struct Editor {
    draft: Option<i32>,
    pub(super) confirm: Option<(Live, Action, Instant)>,
}

impl Editor {
    fn score(&self, live: Live) -> i32 {
        // Ceiling keeps fractional scores on the correct side of each boundary.
        self.draft.unwrap_or_else(|| live.score.ceil() as i32)
    }

    fn step(&mut self, live: Live, item: Item, forward: bool) {
        self.confirm = None;
        let v = self.score(live);
        self.draft = Some(if item == Preset {
            let k = tier(v as f32);
            PRESETS[(k + if forward { 1 } else { 3 }) % PRESETS.len()]
        } else {
            (v + if forward { 1 } else { -1 }).clamp(-100, 10)
        });
    }

    fn confirmed(&mut self, live: Live, action: Action) -> bool {
        if self.confirm.take().is_some_and(|(prev, a, t)| {
            prev == live && a == action && t.elapsed() < Duration::from_secs(5)
        }) {
            return true;
        }
        self.confirm = Some((live, action, Instant::now()));
        false
    }
}

impl Item {
    pub(super) fn help(self) -> &'static str {
        match self {
            Current => "Live profile. Irredeemable overrides the underlying score.",
            Base => "Score and underlying tier before any breaking point condition.",
            Preset => "Use Left / Right to preview a tier. Select Apply Profile twice to set it.",
            Score => "Left / Right adjusts the preview from -100 to +10.",
            Apply => "Select twice to set the score, clear the condition and end any tier hold. Save separately in game.",
            Clear => "Remove Irredeemable once and keep the exact score. Save separately in game.",
            Block => "Clear future locks without changing scores. Stops on a player change or loading break.",
            Hold => "Keep the current tier while playing. Stops on a player change or loading break.",
            Natural => "Stop both controls. Keep the current score and condition.",
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Current => tr("Current profile"),
            Base => tr("Underlying score"),
            Preset => tr("Target profile"),
            Score => tr("Target score"),
            Apply => tr("Apply Profile"),
            Clear => tr("Clear Irredeemable"),
            Block => tr("Block Irredeemable"),
            Hold => tr("Hold current tier"),
            Natural => tr("Natural"),
        }
    }

    pub(super) fn view(self, editor: &Editor, who: usize, live: Option<Live>) -> (Tail, bool) {
        if let Some((before, action, armed)) = editor.confirm
            && live == Some(before) && armed.elapsed() < Duration::from_secs(5)
            && matches!((self, action), (Apply, Action::Apply(_)) | (Clear, Action::Clear)
                | (Block, Action::Block) | (Hold, Action::Hold))
        {
            return (Tail::Aside(tr("Press again to confirm").into()), false);
        }
        let mode = profile::mode(who);
        match self {
            Block => return (Tail::Toggle(mode == Some(Action::Block)), false),
            Hold => return (Tail::Toggle(mode == Some(Action::Hold)), false),
            Natural => return (Tail::Toggle(mode.is_none()), false),
            _ => {}
        }
        let Some(p) = live else { return (Tail::Aside(tr("Unavailable").into()), true) };
        let v = editor.score(p);
        let k = tier(v as f32);
        let tail = match self {
            Current => Tail::Aside(p.label().into()),
            Base => Tail::Aside(format!("{:+.2} · {}", p.score, TIERS[tier(p.score)])),
            Preset => Tail::Slider(TIERS[k].into(), Some(k), 4),
            Score => Tail::Slider(format!("{v:+}"), Some((v + 100) as usize), 111),
            Apply if editor.draft.is_none() => return (Tail::Aside(tr("Choose a target").into()), true),
            Apply => Tail::Aside(format!("{} ({v:+})", TIERS[k])),
            Clear if p.condition != 3 => return (Tail::Aside(tr("Already unlocked").into()), true),
            Clear => Tail::Aside(TIERS[tier(p.score)].into()),
            _ => unreachable!(),
        };
        (tail, false)
    }
}

pub(super) fn activate(m: &mut Menu, who: usize, item: Item, forward: bool) -> Option<Box<dyn FnOnce() -> String>> {
    let editor = &mut m.profile;
    let mode = profile::mode(who);
    if item == Natural || (item == Block && mode == Some(Action::Block)) || (item == Hold && mode == Some(Action::Hold)) {
        profile::stop(who);
        *editor = Editor::default();
        m.status = tr("Natural progression resumed.").into();
        return None;
    }
    let Some(live) = HERE.lock().unwrap_or_else(|p| p.into_inner()).tempers[who] else {
        *editor = Editor::default();
        m.status = tr("Profile controls unavailable").into();
        return None;
    };
    let name = NAMES[who];
    let action = match item {
        Current | Base => {
            *editor = Editor::default();
            m.status = format!("{name} · {} ({:+})", live.label(), live.score);
            return None;
        }
        Preset | Score => {
            editor.step(live, item, forward);
            m.status = tr("Preview only. Select Apply Profile twice to confirm.").into();
            return None;
        }
        Apply => {
            let Some(v) = editor.draft else {
                m.status = tr("Choose a target").into();
                return None;
            };
            Action::Apply(v)
        }
        Clear if live.condition != 3 => {
            editor.confirm = None;
            m.status = tr("Already unlocked").into();
            return None;
        }
        Clear => Action::Clear,
        Block | Hold if live.condition == 3 => {
            editor.confirm = None;
            m.status = tr("Clear Irredeemable first.").into();
            return None;
        }
        Hold if live.condition != 0 => {
            editor.confirm = None;
            m.status = tr("Apply a tier first to clear the cracked condition.").into();
            return None;
        }
        Block => Action::Block,
        Hold => Action::Hold,
        Natural => unreachable!(),
    };
    if !editor.confirmed(live, action) {
        let target = match action {
            Action::Apply(v) => format!("{} ({v:+})", TIERS[tier(v as f32)]),
            Action::Clear => format!("{} ({:+})", TIERS[tier(live.score)], live.score),
            _ => item.name().into(),
        };
        m.status = format!("{} · {name} · {target}", tr("Press again to confirm"));
        *super::TOAST.lock().unwrap_or_else(|p| p.into_inner()) = None;
        return None;
    }
    *editor = Editor::default();
    Some(Box::new(move || profile::submit(live, action)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live() -> Live {
        Live { who: 0, ped: [7, 0], score: -40.99, condition: 0 }
    }

    #[test]
    fn draft_wraps_presets_but_clamps_score() {
        let mut editor = Editor::default();
        let p = live();
        assert_eq!(editor.score(p), -40);
        for expected in [4, -86, -56, -26] {
            editor.step(p, Preset, true);
            assert_eq!(editor.draft, Some(expected));
        }
        for expected in [-56, -86, 4, -26] {
            editor.step(p, Preset, false);
            assert_eq!(editor.draft, Some(expected));
        }
        for _ in 0..150 { editor.step(p, Score, false); }
        assert_eq!(editor.draft, Some(-100));
        for _ in 0..150 { editor.step(p, Score, true); }
        assert_eq!(editor.draft, Some(10));
    }

    #[test]
    fn only_the_armed_profile_action_shows_the_second_press() {
        let p = live();
        let mut e = Editor { draft: Some(4), confirm: None };
        let prompt = |item: Item, e: &Editor| crate::lang::english(|| {
            matches!(item.view(e, 0, Some(p)),
                (Tail::Aside(label), false) if label == "Press again to confirm")
        });
        assert!(!e.confirmed(p, Action::Apply(4)));
        assert!(prompt(Apply, &e));
        assert!(!prompt(Clear, &e));
        e.confirm.as_mut().unwrap().2 -= Duration::from_secs(6);
        assert!(!prompt(Apply, &e));
    }

    #[test]
    fn confirm_requires_same_player_snapshot_action_and_target_before_expiry() {
        let p = live();
        let mut e = Editor::default();
        let a = Action::Apply(4);
        assert!(!e.confirmed(p, a));
        assert!(!e.confirmed(Live { who: 1, ..p }, a));
        assert!(!e.confirmed(p, a));
        assert!(!e.confirmed(Live { condition: 3, ..p }, a));
        assert!(!e.confirmed(p, Action::Clear));
        assert!(!e.confirmed(p, Action::Apply(-86)));
        assert!(!e.confirmed(p, a));
        e.confirm.as_mut().unwrap().2 -= Duration::from_secs(6);
        assert!(!e.confirmed(p, a));
        e.step(p, Score, true);
        assert!(!e.confirmed(p, a));
        assert!(e.confirmed(p, a));
        assert!(!e.confirmed(p, a));
    }
}
