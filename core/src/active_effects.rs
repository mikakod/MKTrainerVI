//! Active Effects overview, selective disable, and "Turn Off All Cheats".
//!
//! Tracks every non-default gameplay toggle or override across the trainer
//! without touching UI, control, recording, hotkey, or saved-item preferences.

use crate::lang::tr;
use crate::locate::Game;
use crate::training::{self, Mode};
use std::sync::atomic::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Effect {
    GodMode,
    InfiniteAmmo,
    InfiniteStamina,
    NeverWanted,
    RunSpeed,
    GhostObserver,
    Toggle(usize),
    Weather,
    TimeFlow,
    SyncPcClock,
    Rain,
    VisualMood,
    Blackout,
    SeaState,
    WantedDifficulty,
    RandomCopsOff,
    Esp,
    Chams,
    Autopilot,
    Hazards,
    Sweat,
    Soak,
    FacialMood,
    InfiniteBreath,
    Relationship,
    ChestPhysics,
    ButtPhysics,
    ClothesRemoved,
    GuardsNoClothes,
    ProfileControl(usize),
    TrainingControl(usize, usize),
    HeadphonesMode,
    Equalizer,
}

const QOL_MASK: u64 = (1 << crate::toggles::SKIP)
    | (1 << crate::toggles::FAIL_SKIP)
    | (1 << crate::toggles::SPEEDO)
    | (1 << crate::toggles::NO_BARS)
    | (1 << crate::toggles::VIGNETTE_BIT)
    | (1 << crate::toggles::AUTO_FPP);

/// Pure UI / quality-of-life toggles that remain listed in Active Effects for
/// inspection, but are kept intact by "Turn Off All Cheats" (cleared by Reset Everything).
pub(crate) fn is_qol(effect: Effect) -> bool {
    matches!(effect, Effect::HeadphonesMode | Effect::Equalizer)
        || matches!(effect, Effect::Toggle(i) if i < 64 && QOL_MASK & (1 << i) != 0)
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum DisplayTail {
    ToggleOn,
    Aside(String),
}

/// Retired toggle slots in `toggles::NAMES` that should never be listed.
fn is_retired_toggle(i: usize) -> bool {
    matches!(
        i,
        crate::toggles::POWER
            | crate::toggles::NO_RAIN
            | crate::toggles::BOND
            | crate::toggles::FAST_RUN
    )
}

/// Toggle bits forced on by Ghost Observer while it is active.
fn owned_by_ghost(i: usize) -> bool {
    matches!(
        i,
        crate::toggles::FREECAM
            | crate::toggles::SEE_THROUGH
            | crate::toggles::IGNORED
            | crate::toggles::WANTED
    )
}

/// Collects every currently non-default gameplay toggle or override in a stable,
/// easy-to-scan order.
pub(crate) fn collect() -> Vec<Effect> {
    let mut out = Vec::new();
    let ghost = crate::director::ghost_on();

    // Player
    if crate::player::GOD.load(Ordering::Relaxed) {
        out.push(Effect::GodMode);
    }
    if crate::player::STAMINA.load(Ordering::Relaxed) {
        out.push(Effect::InfiniteStamina);
    }
    if crate::condition::BREATH.load(Ordering::Relaxed) {
        out.push(Effect::InfiniteBreath);
    }
    if crate::runspeed::STEP.load(Ordering::Relaxed) != 0 {
        out.push(Effect::RunSpeed);
    }
    if ghost {
        out.push(Effect::GhostObserver);
    }

    // Weapons & Police (direct atomics)
    if crate::player::AMMO.load(Ordering::Relaxed) {
        out.push(Effect::InfiniteAmmo);
    }
    if crate::wanted::NEVER.load(Ordering::Relaxed) {
        out.push(Effect::NeverWanted);
    }
    if crate::law::DIFFICULTY.load(Ordering::Relaxed) != 0 {
        out.push(Effect::WantedDifficulty);
    }
    if !crate::law::COPS.load(Ordering::Relaxed) {
        out.push(Effect::RandomCopsOff);
    }

    // Toggles bitmask (including People/Traffic density & Vignette)
    let bits = crate::toggles::bits();
    for i in 0..crate::toggles::NAMES.len() {
        if is_retired_toggle(i) {
            continue;
        }
        if ghost && owned_by_ghost(i) {
            continue;
        }
        if i == crate::toggles::FIRST_PERSON && crate::toggles::auto_fpp_held() {
            continue;
        }
        let active = match i {
            5 => crate::toggles::LEVEL[0].load(Ordering::Relaxed) != 0,
            6 => crate::toggles::LEVEL[1].load(Ordering::Relaxed) != 0,
            _ => (bits >> i) & 1 == 1,
        };
        if active {
            out.push(Effect::Toggle(i));
        }
    }

    // Vehicles
    if crate::car::AUTOPILOT.load(Ordering::Relaxed) {
        out.push(Effect::Autopilot);
    }
    if crate::car::hazards_on() {
        out.push(Effect::Hazards);
    }

    // World & Weather
    if crate::esp::MODE.load(Ordering::Relaxed) != 0 {
        out.push(Effect::Esp);
    }
    if crate::esp::chams::enabled() {
        out.push(Effect::Chams);
    }
    if crate::toggles::WEATHER.load(Ordering::Relaxed) != 0 {
        out.push(Effect::Weather);
    }
    if crate::worldtime::FLOW.load(Ordering::Relaxed) != 0 {
        out.push(Effect::TimeFlow);
    }
    if crate::worldtime::sync_pc_clock() {
        out.push(Effect::SyncPcClock);
    }
    if crate::worldtime::rain_index() != 0 {
        out.push(Effect::Rain);
    }
    if crate::worldtime::mood_index() != 0 {
        out.push(Effect::VisualMood);
    }
    if crate::worldtime::blackout() {
        out.push(Effect::Blackout);
    }
    if crate::worldtime::SEA.load(Ordering::Relaxed) != 0 {
        out.push(Effect::SeaState);
    }

    // Character & NPCs
    if crate::character::BOND.load(Ordering::Relaxed) != 0 {
        out.push(Effect::Relationship);
    }
    if crate::condition::SWEAT.load(Ordering::Relaxed) != 0 {
        out.push(Effect::Sweat);
    }
    if crate::condition::SOAK.load(Ordering::Relaxed) != 0 {
        out.push(Effect::Soak);
    }
    if crate::condition::MOOD.load(Ordering::Relaxed) != 0 {
        out.push(Effect::FacialMood);
    }
    if crate::jiggle::LEVEL[0].load(Ordering::Relaxed) != 2 {
        out.push(Effect::ChestPhysics);
    }
    if crate::jiggle::LEVEL[1].load(Ordering::Relaxed) != 2 {
        out.push(Effect::ButtPhysics);
    }
    if crate::outfit::active() {
        out.push(Effect::ClothesRemoved);
    }
    if crate::outfit::guards_bare() {
        out.push(Effect::GuardsNoClothes);
    }
    for (who, skills) in training::controls().into_iter().enumerate() {
        if matches!(
            crate::profile::mode(who),
            Some(crate::profile::Action::Block | crate::profile::Action::Hold)
        ) {
            out.push(Effect::ProfileControl(who));
        }
        for (skill, (mode, multiplier)) in skills.into_iter().enumerate() {
            if mode != Mode::Natural || multiplier.is_some() {
                out.push(Effect::TrainingControl(who, skill));
            }
        }
    }

    // Radio & Audio
    if crate::custom_radio::headphones_mode() {
        out.push(Effect::HeadphonesMode);
    }
    if crate::custom_radio::eq_is_active() {
        out.push(Effect::Equalizer);
    }

    out
}

pub(crate) fn count() -> usize {
    collect().len()
}

pub(crate) fn cheat_count() -> usize {
    collect().into_iter().filter(|&e| !is_qol(e)).count()
}

fn training_label(who: usize, skill: usize) -> String {
    let name = [tr("Strength"), tr("Cardio"), tr("Focus")][skill];
    format!("{} · {name}", crate::profile::NAMES[who])
}

pub(crate) fn view(effect: Effect) -> (String, DisplayTail) {
    match effect {
        Effect::GodMode => (tr("God Mode").into(), DisplayTail::ToggleOn),
        Effect::InfiniteAmmo => (tr("Infinite Ammo").into(), DisplayTail::ToggleOn),
        Effect::InfiniteStamina => (tr("Infinite Stamina").into(), DisplayTail::ToggleOn),
        Effect::NeverWanted => (tr("Never Wanted").into(), DisplayTail::ToggleOn),
        Effect::InfiniteBreath => (tr("Infinite Breath").into(), DisplayTail::ToggleOn),
        Effect::GhostObserver => (tr("Ghost Observer").into(), DisplayTail::ToggleOn),
        Effect::Autopilot => (tr("Autopilot to Waypoint").into(), DisplayTail::ToggleOn),
        Effect::Hazards => (tr("Hazard Lights").into(), DisplayTail::ToggleOn),
        Effect::ClothesRemoved => (tr("Remove All Clothes").into(), DisplayTail::ToggleOn),
        Effect::GuardsNoClothes => (tr("Bodyguards: No Clothes").into(), DisplayTail::ToggleOn),
        Effect::RunSpeed => (
            tr("Run Speed").into(),
            DisplayTail::Aside(format!("{:.2}x", crate::runspeed::mult())),
        ),
        Effect::Toggle(5) => {
            let k = crate::toggles::LEVEL[0].load(Ordering::Relaxed) as usize % crate::toggles::LEVELS.len();
            (
                tr(crate::toggles::NAMES[5]).into(),
                DisplayTail::Aside(format!("{:.0}%", crate::toggles::LEVELS[k] * 100.0)),
            )
        }
        Effect::Toggle(6) => {
            let k = crate::toggles::LEVEL[1].load(Ordering::Relaxed) as usize % crate::toggles::LEVELS.len();
            (
                tr(crate::toggles::NAMES[6]).into(),
                DisplayTail::Aside(format!("{:.0}%", crate::toggles::LEVELS[k] * 100.0)),
            )
        }
        Effect::Toggle(43) => {
            let v = crate::toggles::VIGNETTE.load(Ordering::Relaxed) as usize % crate::toggles::VIGNETTES.len();
            (
                tr(crate::toggles::NAMES[43]).into(),
                DisplayTail::Aside(tr(crate::toggles::VIGNETTES[v].0).into()),
            )
        }
        Effect::Toggle(i) => (
            crate::toggles::NAMES.get(i).map_or_else(String::new, |&n| tr(n).into()),
            DisplayTail::ToggleOn,
        ),
        Effect::Weather => {
            let w = crate::toggles::WEATHER.load(Ordering::Relaxed) as usize % crate::toggles::WEATHERS.len();
            (
                tr("Weather").into(),
                DisplayTail::Aside(tr(crate::toggles::WEATHERS[w].0).into()),
            )
        }
        Effect::TimeFlow => {
            let k = crate::worldtime::FLOW.load(Ordering::Relaxed) % crate::worldtime::FLOWS.len();
            (
                tr("Time Flow").into(),
                DisplayTail::Aside(tr(crate::worldtime::FLOWS[k].0).into()),
            )
        }
        Effect::SyncPcClock => (tr("Sync to PC Clock").into(), DisplayTail::ToggleOn),
        Effect::Rain => {
            let k = crate::worldtime::rain_index();
            (
                tr("Rain").into(),
                DisplayTail::Aside(tr(crate::worldtime::RAINS[k].0).into()),
            )
        }
        Effect::VisualMood => {
            let k = crate::worldtime::mood_index() % crate::worldtime::MOODS.len();
            (
                tr("Visual Mood").into(),
                DisplayTail::Aside(tr(crate::worldtime::MOODS[k].0).into()),
            )
        }
        Effect::Blackout => (tr("Distant Lights Blackout").into(), DisplayTail::ToggleOn),
        Effect::SeaState => {
            let k = crate::worldtime::SEA.load(Ordering::Relaxed) % crate::worldtime::SEAS.len();
            (
                tr("Sea State").into(),
                DisplayTail::Aside(tr(crate::worldtime::SEAS[k].0).into()),
            )
        }
        Effect::WantedDifficulty => {
            let k = crate::law::DIFFICULTY.load(Ordering::Relaxed) % crate::law::DIFFS.len();
            (
                tr("Wanted Difficulty").into(),
                DisplayTail::Aside(tr(crate::law::DIFFS[k].0).into()),
            )
        }
        Effect::RandomCopsOff => (tr("Random Cops").into(), DisplayTail::Aside(tr("off").into())),
        Effect::Esp => {
            let m = crate::esp::MODE.load(Ordering::Relaxed) % crate::esp::MODES.len();
            (tr("ESP").into(), DisplayTail::Aside(tr(crate::esp::MODES[m].0).into()))
        }
        Effect::Chams => (tr("Chams").into(), DisplayTail::ToggleOn),
        Effect::Sweat => {
            let k = crate::condition::SWEAT.load(Ordering::Relaxed) % crate::condition::SWEATS.len();
            (
                tr("Sweat").into(),
                DisplayTail::Aside(tr(crate::condition::SWEATS[k].0).into()),
            )
        }
        Effect::Soak => {
            let k = crate::condition::SOAK.load(Ordering::Relaxed) % crate::condition::SOAKS.len();
            (
                tr("Soak").into(),
                DisplayTail::Aside(tr(crate::condition::SOAKS[k].0).into()),
            )
        }
        Effect::FacialMood => {
            let k = crate::condition::MOOD.load(Ordering::Relaxed) % crate::condition::MOODS.len();
            (
                tr("Facial Mood").into(),
                DisplayTail::Aside(tr(crate::condition::MOODS[k].0).into()),
            )
        }
        Effect::Relationship => {
            let b = crate::character::BOND.load(Ordering::Relaxed);
            let val = b
                .checked_sub(1)
                .and_then(|s| crate::character::STATES.get(s).copied())
                .unwrap_or("Natural (game decides)");
            (tr("Relationship Status").into(), DisplayTail::Aside(tr(val).into()))
        }
        Effect::ChestPhysics => {
            let k = crate::jiggle::LEVEL[0].load(Ordering::Relaxed) % crate::jiggle::NAMES.len();
            (
                tr("Chest Physics").into(),
                DisplayTail::Aside(tr(crate::jiggle::NAMES[k]).into()),
            )
        }
        Effect::ButtPhysics => {
            let k = crate::jiggle::LEVEL[1].load(Ordering::Relaxed) % crate::jiggle::NAMES.len();
            (
                tr("Butt Physics").into(),
                DisplayTail::Aside(tr(crate::jiggle::NAMES[k]).into()),
            )
        }
        Effect::ProfileControl(who) => {
            let label = if who == 0 { "Jason's Profile" } else { "Lucia's Profile" };
            let mode = match crate::profile::mode(who) {
                Some(crate::profile::Action::Block) => "Block Irredeemable",
                Some(crate::profile::Action::Hold) => "Hold current tier",
                _ => "Natural",
            };
            (tr(label).into(), DisplayTail::Aside(tr(mode).into()))
        }
        Effect::TrainingControl(who, skill) => {
            let value = match training::controls()[who][skill] {
                (_, Some(factor)) => format!("{} {factor}×", tr("Track New Points")),
                (Mode::PreventDecay, _) => tr("Prevent Decay").into(),
                (Mode::LockLevel, _) => tr("Lock Level").into(),
                (Mode::Freeze, _) => tr("Freeze Progress").into(),
                (Mode::Natural, _) => tr("Natural").into(),
            };
            (training_label(who, skill), DisplayTail::Aside(value))
        }
        Effect::HeadphonesMode => (tr("Headphones Mode").into(), DisplayTail::ToggleOn),
        Effect::Equalizer => (tr("Equalizer").into(), DisplayTail::Aside(crate::custom_radio::eq_summary())),
    }
}

pub(crate) fn disable(g: &Game, effect: Effect) -> String {
    match effect {
        Effect::GodMode => {
            crate::player::GOD.store(false, Ordering::Relaxed);
            crate::player::release_player_god(g);
            format!("{} {}", tr("God Mode"), tr("off"))
        }
        Effect::InfiniteAmmo => {
            crate::player::AMMO.store(false, Ordering::Relaxed);
            if let Ok(ped) = crate::game::player_ped(g) {
                crate::player::set_ammo(g, ped, false);
            }
            format!("{} {}", tr("Infinite Ammo"), tr("off"))
        }
        Effect::InfiniteStamina => {
            crate::player::STAMINA.store(false, Ordering::Relaxed);
            if let Ok(ped) = crate::game::player_ped(g) {
                crate::player::set_stamina(g, ped, false);
            }
            format!("{} {}", tr("Infinite Stamina"), tr("off"))
        }
        Effect::NeverWanted => {
            crate::wanted::NEVER.store(false, Ordering::Relaxed);
            if let Ok(ped) = crate::game::player_ped(g) {
                crate::wanted::set_never(g, ped, false);
            }
            format!("{} {}", tr("Never Wanted"), tr("off"))
        }
        Effect::RunSpeed => {
            crate::runspeed::shutdown();
            crate::runspeed::label()
        }
        Effect::GhostObserver => crate::director::set_ghost(false),
        Effect::Toggle(5) => {
            crate::toggles::set_level(0, 0);
            crate::toggles::level_label(0)
        }
        Effect::Toggle(6) => {
            crate::toggles::set_level(1, 0);
            crate::toggles::level_label(1)
        }
        Effect::Toggle(43) => {
            crate::toggles::set_vignette(0);
            crate::toggles::vignette_label()
        }
        Effect::Toggle(26) => {
            if crate::toggles::is_on(26) {
                crate::toggles::toggle(26);
            }
            crate::wanted::CRIME_LOCK.store(0, Ordering::Relaxed);
            format!("{} {}", tr(crate::toggles::NAMES[26]), tr("off"))
        }
        Effect::Toggle(i) => {
            if crate::toggles::is_on(i) {
                crate::toggles::toggle(i);
            }
            let name = crate::toggles::NAMES.get(i).copied().unwrap_or("");
            format!("{} {}", tr(name), tr("off"))
        }
        Effect::Weather => {
            if crate::toggles::WEATHER.swap(0, Ordering::Relaxed) != 0 {
                crate::toggles::set_weather(0)
            } else {
                format!("{}: {}", tr("Weather"), tr(crate::toggles::WEATHERS[0].0))
            }
        }
        Effect::TimeFlow => crate::worldtime::reset_flow(),
        Effect::SyncPcClock => {
            crate::worldtime::set_sync_pc_clock(false);
            format!("{} {}", tr("Sync to PC Clock"), tr("off"))
        }
        Effect::Rain => crate::worldtime::reset_rain(),
        Effect::VisualMood => crate::worldtime::reset_mood(),
        Effect::Blackout => crate::worldtime::reset_blackout(),
        Effect::SeaState => crate::worldtime::reset_sea(),
        Effect::WantedDifficulty => {
            crate::law::reset_difficulty();
            format!("{}: {}", tr("Wanted Difficulty"), tr(crate::law::DIFFS[0].0))
        }
        Effect::RandomCopsOff => {
            crate::law::set_cops(true);
            format!("{}: {}", tr("Random Cops"), tr("on"))
        }
        Effect::Esp => {
            crate::esp::MODE.store(0, Ordering::Relaxed);
            crate::esp::label()
        }
        Effect::Chams => {
            crate::esp::chams::set_enabled(false);
            crate::esp::chams::label()
        }
        Effect::Autopilot => {
            if crate::car::AUTOPILOT.load(Ordering::Relaxed) {
                crate::car::autopilot(g)
            } else {
                format!("{} {}", tr("Autopilot to Waypoint"), tr("off"))
            }
        }
        Effect::Hazards => crate::car::hazards_off(g),
        Effect::Sweat => crate::condition::reset_sweat(),
        Effect::Soak => crate::condition::reset_soak(),
        Effect::FacialMood => crate::condition::reset_mood(),
        Effect::InfiniteBreath => crate::condition::set_breath(false),
        Effect::Relationship => crate::character::pick_bond(0),
        Effect::ChestPhysics => {
            crate::jiggle::set(g, 0, 2);
            crate::jiggle::label(0)
        }
        Effect::ButtPhysics => {
            crate::jiggle::set(g, 1, 2);
            crate::jiggle::label(1)
        }
        Effect::ClothesRemoved => {
            if crate::outfit::active() {
                crate::outfit::change_clothes(g, crate::outfit::clothes_request(true))
            } else {
                tr("Restore All Clothes").into()
            }
        }
        Effect::GuardsNoClothes => {
            if crate::outfit::guards_bare() {
                crate::outfit::toggle_guards(g)
            } else {
                format!("{} {}", tr("Bodyguards: No Clothes"), tr("off"))
            }
        }
        Effect::ProfileControl(who) => {
            crate::profile::stop(who);
            let label = if who == 0 { "Jason's Profile" } else { "Lucia's Profile" };
            format!("{}: {}", tr(label), tr("Natural"))
        }
        Effect::TrainingControl(who, skill) => {
            training::stop(who, Some(skill));
            format!("{}: {}", training_label(who, skill), tr("Natural"))
        }
        Effect::HeadphonesMode => {
            crate::custom_radio::set_headphones_mode(false);
            crate::custom_radio::headphones_line()
        }
        Effect::Equalizer => crate::custom_radio::reset_eq(),
    }
}

/// Turns off every active gameplay cheat/override while preserving themes,
/// hotkeys, UI/QoL/control/recording preferences, saved items, and Favourites.
/// Returns `(cleared_count, optional_clothes_note)`.
pub(crate) fn turn_off_all_cheats(g: &Game) -> (usize, Option<String>) {
    let had = cheat_count();
    training::stop_all();
    // Release Ghost Observer first so it unfreezes the player and drops its
    // saved toggle bits before we zero the cheat toggle bits.
    if crate::director::ghost_on() {
        crate::director::set_ghost(false);
    }
    let mut kept = crate::toggles::bits() & QOL_MASK;
    if crate::toggles::auto_fpp_held() && crate::toggles::is_on(crate::toggles::AUTO_FPP) {
        kept |= 1 << crate::toggles::FIRST_PERSON;
    }
    crate::toggles::set_bits(kept);
    for k in 0..2 {
        crate::toggles::set_level(k, 0);
    }
    if crate::toggles::WEATHER.swap(0, Ordering::Relaxed) != 0 {
        crate::toggles::set_weather(0);
    }
    let ped = crate::game::player_ped(g).ok();
    if crate::player::GOD.swap(false, Ordering::Relaxed) {
        crate::player::release_player_god(g);
    }
    for (f, set) in [
        (&crate::player::AMMO, crate::player::set_ammo as fn(&Game, u64, bool)),
        (&crate::player::STAMINA, crate::player::set_stamina),
    ] {
        if f.swap(false, Ordering::Relaxed)
            && let Some(p) = ped
        {
            set(g, p, false);
        }
    }
    if crate::wanted::NEVER.swap(false, Ordering::Relaxed)
        && let Some(p) = ped
    {
        crate::wanted::set_never(g, p, false);
    }
    crate::runspeed::shutdown();
    crate::wanted::CRIME_LOCK.store(0, Ordering::Relaxed);
    if crate::law::DIFFICULTY.load(Ordering::Relaxed) != 0 {
        crate::law::reset_difficulty();
    }
    if !crate::law::COPS.load(Ordering::Relaxed) {
        crate::law::set_cops(true);
    }
    crate::esp::MODE.store(0, Ordering::Relaxed);
    crate::esp::chams::set_enabled(false);
    if crate::car::AUTOPILOT.load(Ordering::Relaxed) {
        crate::car::autopilot(g);
    }
    if crate::car::hazards_on() {
        crate::car::hazards_off(g);
    }
    crate::worldtime::shutdown();
    let _ = crate::condition::reset_sweat();
    let _ = crate::condition::reset_soak();
    let _ = crate::condition::reset_mood();
    let _ = crate::condition::set_breath(false);
    crate::character::pick_bond(0);
    crate::profile::stop_all();
    crate::jiggle::set(g, 0, 2);
    crate::jiggle::set(g, 1, 2);
    if crate::outfit::guards_bare() {
        crate::outfit::toggle_guards(g);
    }
    let clothes_note = crate::outfit::active().then(|| crate::outfit::change_clothes(g, crate::outfit::clothes_request(true)));
    (had.saturating_sub(cheat_count()), clothes_note)
}

// A bulk reset touches global state also exercised by individual effect
// and menu tests. Share the guard across those tests, even in parallel runs.
#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_game() -> Game {
        Game { base: 0, build: &crate::build::BUILDS[0] }
    }

    #[test]
    fn training_controls_are_individual_effects_and_stop_for_both_leads() {
        use Mode::{Freeze, LockLevel, Natural, PreventDecay};
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let g = dummy_game();
        let _ = turn_off_all_cheats(&g);
        training::set_test_modes([[Natural, Freeze, Natural], [Natural; 3]]);
        assert_eq!(cheat_count(), 1);
        assert!(collect().contains(&Effect::TrainingControl(0, 1)));
        assert_eq!(turn_off_all_cheats(&g).0, 1);
        assert_eq!(cheat_count(), 0);

        training::set_test_modes([[PreventDecay, Freeze, Natural], [Natural, Natural, LockLevel]]);
        crate::player::GOD.store(true, Ordering::Relaxed);
        let _ = disable(&g, Effect::TrainingControl(0, 1));
        assert_eq!(training::controls()[0][1].0, Natural);
        assert!(collect().contains(&Effect::TrainingControl(0, 0)));
        assert!(collect().contains(&Effect::TrainingControl(1, 2)));
        assert_eq!(turn_off_all_cheats(&g).0, 3);
        assert_eq!(training::controls(), [[(Natural, None); 3]; 2]);
    }

    #[test]
    fn observer_settings_keep_only_prior_choices_and_unrelated_changes() {
        use crate::toggles::{self, FREECAM, IGNORED, SPEEDO};
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let original = toggles::bits();
        for prior in [0, 1 << IGNORED] {
            toggles::force_bits(prior | (1 << FREECAM));
            let _ = crate::director::set_ghost(true);
            toggles::toggle(SPEEDO);
            let expected = prior | (1 << SPEEDO);
            assert_eq!(toggles::saved_bits(), expected);
            toggles::clear_transient(); // Worker saves after this step on unload.
            assert_eq!(toggles::saved_bits(), expected);
            let _ = crate::director::set_ghost(false);
            assert_eq!(toggles::bits(), expected | (1 << FREECAM));
            toggles::set_bits(toggles::saved_bits());
            assert_eq!(toggles::bits(), expected);
        }
        toggles::force_bits(original);
    }

    #[test]
    fn chams_can_run_alone_and_turn_off_without_changing_esp() {
        use crate::esp::{self, chams};
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let g = dummy_game();
        let _ = turn_off_all_cheats(&g);
        chams::set_enabled(true);
        assert!(collect().contains(&Effect::Chams));
        assert!(!collect().contains(&Effect::Esp));
        assert_eq!(view(Effect::Chams).1, DisplayTail::ToggleOn);
        esp::MODE.store(1, Ordering::Relaxed);
        let _ = disable(&g, Effect::Chams);
        assert!(!chams::enabled());
        assert!(collect().contains(&Effect::Esp));
        chams::set_enabled(true);
        let _ = turn_off_all_cheats(&g);
        assert!(!chams::enabled());
        assert!(!collect().contains(&Effect::Esp));
    }

    #[test]
    fn collect_disable_and_turn_off_all_preserve_preferences() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let g = dummy_game();

        // Save preferences we expect Turn Off All Cheats to keep untouched.
        let prev_theme = crate::menu::THEME.swap(3, Ordering::Relaxed);
        let prev_range = crate::esp::RANGE.swap(2, Ordering::Relaxed);

        // Start clean.
        let _ = turn_off_all_cheats(&g);
        assert_eq!(count(), 0);
        assert!(collect().is_empty());

        // Enable a mix of toggles and overrides.
        crate::toggles::toggle(crate::toggles::WANTED);
        crate::toggles::set_level(0, 1);
        crate::player::GOD.store(true, Ordering::Relaxed);
        crate::esp::MODE.store(1, Ordering::Relaxed);
        crate::runspeed::STEP.store(2, Ordering::Relaxed);
        crate::law::COPS.store(false, Ordering::Relaxed);

        let list = collect();
        assert!(list.contains(&Effect::Toggle(crate::toggles::WANTED)));
        assert!(list.contains(&Effect::Toggle(5)));
        assert!(list.contains(&Effect::GodMode));
        assert!(list.contains(&Effect::Esp));
        assert!(list.contains(&Effect::RunSpeed));
        assert!(list.contains(&Effect::RandomCopsOff));
        assert_eq!(list.len(), 6);

        // Selective disable turns off only the chosen effect.
        let _ = disable(&g, Effect::Toggle(crate::toggles::WANTED));
        assert!(!crate::toggles::is_on(crate::toggles::WANTED));
        assert_eq!(count(), 5);

        // Ghost Observer suppresses its 4 owned toggle bits while active.
        let _ = crate::director::set_ghost(true);
        let ghost_list = collect();
        assert!(ghost_list.contains(&Effect::GhostObserver));
        assert!(!ghost_list.contains(&Effect::Toggle(crate::toggles::FREECAM)));
        assert!(!ghost_list.contains(&Effect::Toggle(crate::toggles::SEE_THROUGH)));
        assert!(!ghost_list.contains(&Effect::Toggle(crate::toggles::IGNORED)));
        assert!(!ghost_list.contains(&Effect::Toggle(crate::toggles::WANTED)));

        // Turn Off All Cheats clears everything but keeps preferences intact.
        let (cleared, _) = turn_off_all_cheats(&g);
        assert!(cleared >= 6);
        assert_eq!(count(), 0);
        assert!(!crate::director::ghost_on());
        assert_eq!(crate::menu::THEME.load(Ordering::Relaxed), 3);
        assert_eq!(crate::esp::RANGE.load(Ordering::Relaxed), 2);

        // Restore preferences.
        crate::menu::THEME.store(prev_theme, Ordering::Relaxed);
        crate::esp::RANGE.store(prev_range, Ordering::Relaxed);
    }

    #[test]
    fn turn_off_all_cheats_keeps_qol_toggles() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let g = dummy_game();
        crate::toggles::set_bits(0);
        crate::toggles::set_vignette(0);

        crate::toggles::toggle(crate::toggles::SPEEDO);
        crate::toggles::toggle(crate::toggles::SKIP);
        crate::toggles::set_vignette(1);
        crate::player::GOD.store(true, Ordering::Relaxed);

        assert_eq!(count(), 4);
        assert_eq!(cheat_count(), 1);
        let (cleared, _) = turn_off_all_cheats(&g);
        assert_eq!(cleared, 1);
        assert!(!crate::player::GOD.load(Ordering::Relaxed));
        assert!(crate::toggles::is_on(crate::toggles::SPEEDO));
        assert!(crate::toggles::is_on(crate::toggles::SKIP));
        assert_eq!(crate::toggles::VIGNETTE.load(Ordering::Relaxed), 1);
        assert!(crate::toggles::is_on(crate::toggles::VIGNETTE_BIT));
        assert_eq!(cheat_count(), 0);
        assert_eq!(count(), 3);

        // A remembered style alone cannot make an inactive effect live.
        crate::toggles::toggle(crate::toggles::VIGNETTE_BIT);
        assert_eq!(crate::toggles::VIGNETTE.load(Ordering::Relaxed), 1);
        assert!(!collect().contains(&Effect::Toggle(crate::toggles::VIGNETTE_BIT)));

        // Clean up global state for sibling tests.
        crate::toggles::set_bits(0);
        crate::toggles::set_vignette(0);
    }
}
