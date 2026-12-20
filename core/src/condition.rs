
// Character condition: the physical state VI simulates on every ped — sweat,
// wetness, the face's mood, the diving breath, and battle dirt. One-shot
// setters on the player's ped handle, plus one tick (breath) while it is on.
//
// Natives and semantics from the openrage merged table for build 1.0.2.1
// (research/FEATURES.md §4; hashes in research/GUIDE.md). The mood hashes are the game's own
// literals from the mood setter's handler (moodhappy, moodscared, moodpanic,
// MoodTired, moodsleeping); scripts pair hair wetness with sweat, and the
// breath setter tops the meter up at 100 percent.

use crate::lang::tr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const SET_PED_SWEAT: u64 = 0xA69C_82E0_D84F_BFA0; // (ped, 0..1)
const _CLEAR_PED_SWEAT: u64 = 0xEBD9_4156_96AC_CF5C;
const _SET_PED_WETNESS_AMOUNT: u64 = 0x8F17_5D34_0630_0A44; // (ped, 0..1)
const SET_PED_WETNESS_HEIGHT: u64 = 0x2DA8_E55F_BB34_9BB8; // (ped, metres)
const _SET_PED_HAIR_WETNESS: u64 = 0x1012_8FD6_A87E_E4A5; // (ped, 0..1)
const CLEAR_PED_WETNESS: u64 = 0x255B_C181_638D_F889;
const _SET_PLAYER_FACIAL_MOOD: u64 = 0x5979_1CA1_1BEA_E9E6; // (ped, mood hash, priority)
const _CLEAR_PLAYER_FACIAL_MOOD: u64 = 0xCFD4_D778_F92C_407C;
const _PLAYER_SET_BREATH_PERCENT_REMAINING: u64 = 0x16CA_1E25_4AE0_61BD; // (player, 0..100)
const GET_PLAYER_INDEX: u64 = 0x26A8_372B_B81C_7A4F;
const CLEAR_PED_BLOOD_DAMAGE: u64 = 0x5A5B_A7E8_701D_D98A;
const CLEAR_PED_ENV_DIRT: u64 = 0x597B_AD5A_9A7A_26AA;
const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;

/// Sweat on the character. Game hands it back to the game.
pub const SWEATS: [(&str, f32); 4] = [("Game", -1.0), ("Dry", 0.0), ("Light", 0.4), ("Drenched", 1.0)];
pub static SWEAT: AtomicUsize = AtomicUsize::new(0);

/// Wetness: (name, amount, height in metres, hair). Game clears it all.
pub const SOAKS: [(&str, f32, f32, f32); 4] = [
    ("Game", -1.0, 0.0, 0.0),
    ("Damp", 0.4, 0.6, 0.4),
    ("Soaked", 0.8, 1.1, 0.8),
    ("Drenched", 1.0, 1.3, 1.0),
];
pub static SOAK: AtomicUsize = AtomicUsize::new(0);

/// The face's mood. Game clears whatever the trainer set.
pub const MOODS: [(&str, u32); 6] = [
    ("Game", 0),
    ("Happy", 0x2C82_3F84),
    ("Scared", 0xDD86_AA56),
    ("Panic", 0xDE53_3BC6),
    ("Tired", 0x8F43_E955),
    ("Sleeping", 0x0B41_6790),
];
pub static MOOD: AtomicUsize = AtomicUsize::new(0);
const MOOD_NORMAL: u32 = 0xD4C4_0235;
const MOOD_PRIORITY: u64 = 3; // 0..6; mid so cutscenes can still take over

pub static BREATH: AtomicBool = AtomicBool::new(false);

fn player() -> Option<[u64; 2]> {
    crate::scriptthread::call(|| {
        crate::scriptthread::native(PLAYER_PED_ID, &[]).filter(|r| r[0] != 0).map(|r| [r[0], r[1]])
    })
    .flatten()
}

fn step(at: &AtomicUsize, n: usize, fwd: bool) -> usize {
    let v = at.load(Ordering::Relaxed);
    let k = if fwd { (v + 1) % n } else { (v + n - 1) % n };
    at.store(k, Ordering::Relaxed);
    k
}

/// Left / Right on the Sweat row.
pub fn step_sweat(fwd: bool) -> String {
    let k = step(&SWEAT, SWEATS.len(), fwd);
    let f = SWEATS[k].1;
    if f < 0.0 {
        let _ = crate::scriptthread::call(|| {
            use crate::scriptthread::native;
            let Some(p) = player() else { return };
            native(_CLEAR_PED_SWEAT, &[p[0], p[1]]);
        });
    } else {
        let _ = crate::scriptthread::call(move || {
            use crate::scriptthread::native;
            let Some(p) = player() else { return };
            native(SET_PED_SWEAT, &[p[0], p[1], u64::from(f.to_bits())]);
        });
    }
    format!("{}: {}", tr("Sweat"), tr(SWEATS[k].0))
}

/// Left / Right on the Soak row: wetness amount, the waterline on the body,
/// and the hair, together.
pub fn step_soak(fwd: bool) -> String {
    let k = step(&SOAK, SOAKS.len(), fwd);
    let (f, height, hair) = (SOAKS[k].1, SOAKS[k].2, SOAKS[k].3);
    if f < 0.0 {
        let _ = crate::scriptthread::call(|| {
            use crate::scriptthread::native;
            let Some(p) = player() else { return };
            native(CLEAR_PED_WETNESS, &[p[0], p[1]]);
            native(_SET_PED_HAIR_WETNESS, &[p[0], p[1], u64::from(0.0f32.to_bits())]);
        });
    } else {
        let _ = crate::scriptthread::call(move || {
            use crate::scriptthread::native;
            let Some(p) = player() else { return };
            native(_SET_PED_WETNESS_AMOUNT, &[p[0], p[1], u64::from(f.to_bits())]);
            native(SET_PED_WETNESS_HEIGHT, &[p[0], p[1], u64::from(height.to_bits())]);
            native(_SET_PED_HAIR_WETNESS, &[p[0], p[1], u64::from(hair.to_bits())]);
        });
    }
    format!("{}: {}", tr("Soak"), tr(SOAKS[k].0))
}

fn clear_mood() {
    let _ = crate::scriptthread::call(|| {
        use crate::scriptthread::native;
        let Some(p) = player() else { return };
        // Reset to moodnormal on the current script thread before clearing so
        // _CLEAR_PLAYER_FACIAL_MOOD's owner-thread check always matches (even
        // if the elected script thread changed) and the face relaxes right away.
        native(_SET_PLAYER_FACIAL_MOOD, &[p[0], p[1], u64::from(MOOD_NORMAL), MOOD_PRIORITY]);
        native(_CLEAR_PLAYER_FACIAL_MOOD, &[p[0], p[1]]);
    });
}

/// Left / Right on the Facial Mood row.
pub fn step_mood(fwd: bool) -> String {
    let k = step(&MOOD, MOODS.len(), fwd);
    let hash = MOODS[k].1;
    if hash != 0 {
        let _ = crate::scriptthread::call(move || {
            use crate::scriptthread::native;
            let Some(p) = player() else { return };
            native(_SET_PLAYER_FACIAL_MOOD, &[p[0], p[1], u64::from(hash), MOOD_PRIORITY]);
        });
    } else {
        clear_mood();
    }
    format!("{}: {}", tr("Facial Mood"), tr(MOODS[k].0))
}

pub fn set_breath(on: bool) -> String {
    BREATH.store(on, Ordering::Relaxed);
    if on {
        top_up_breath();
    }
    format!("{} {}", tr("Infinite Breath"), if on { tr("on") } else { tr("off") })
}

pub fn toggle_breath() -> String {
    set_breath(!BREATH.load(Ordering::Relaxed))
}

pub fn reset_sweat() -> String {
    if SWEAT.swap(0, Ordering::Relaxed) != 0 {
        let _ = crate::scriptthread::call(|| {
            use crate::scriptthread::native;
            let Some(p) = player() else { return };
            native(_CLEAR_PED_SWEAT, &[p[0], p[1]]);
        });
    }
    format!("{}: {}", tr("Sweat"), tr(SWEATS[0].0))
}

pub fn reset_soak() -> String {
    if SOAK.swap(0, Ordering::Relaxed) != 0 {
        let _ = crate::scriptthread::call(|| {
            use crate::scriptthread::native;
            let Some(p) = player() else { return };
            native(CLEAR_PED_WETNESS, &[p[0], p[1]]);
            native(_SET_PED_HAIR_WETNESS, &[p[0], p[1], u64::from(0.0f32.to_bits())]);
        });
    }
    format!("{}: {}", tr("Soak"), tr(SOAKS[0].0))
}

pub fn reset_mood() -> String {
    if MOOD.swap(0, Ordering::Relaxed) != 0 {
        clear_mood();
    }
    format!("{}: {}", tr("Facial Mood"), tr(MOODS[0].0))
}

fn top_up_breath() {
    let _ = crate::scriptthread::call(|| {
        use crate::scriptthread::native;
        let idx = native(GET_PLAYER_INDEX, &[])?[0];
        native(_PLAYER_SET_BREATH_PERCENT_REMAINING, &[idx, u64::from(100.0f32.to_bits())]);
        Some(())
    });
}

/// Runs on the game script thread: keeps the diving breath full while the
/// toggle is on. One cheap command per tick, nothing when the toggle is off.
pub fn tick() {
    if BREATH.load(Ordering::Relaxed) {
        top_up_breath();
    }
}

/// Blood and environment dirt off the character you play.
pub fn cleanup() -> String {
    let Some(p) = player() else { return tr("no player").into() };
    let clean = crate::scriptthread::call(move || {
        use crate::scriptthread::native;
        native(CLEAR_PED_BLOOD_DAMAGE, &[p[0], p[1]]);
        native(CLEAR_PED_ENV_DIRT, &[p[0], p[1]]);
    })
    .is_some();
    if clean { tr("cleaned up: blood and dirt gone").into() } else { tr("script thread not ready").into() }
}

/// Settings restore: saved Condition rows. Index 0 (Game) applies nothing.
pub fn restore(sweat: Option<usize>, soak: Option<usize>, mood: Option<usize>) {
    if let Some(k) = sweat.filter(|&k| k != 0 && k < SWEATS.len()) {
        SWEAT.store(k, Ordering::Relaxed);
        let f = SWEATS[k].1;
        let _ = crate::scriptthread::call(move || {
            use crate::scriptthread::native;
            let Some(p) = player() else { return };
            native(SET_PED_SWEAT, &[p[0], p[1], u64::from(f.to_bits())]);
        });
    }
    if let Some(k) = soak.filter(|&k| k != 0 && k < SOAKS.len()) {
        SOAK.store(k, Ordering::Relaxed);
        let (f, height, hair) = (SOAKS[k].1, SOAKS[k].2, SOAKS[k].3);
        let _ = crate::scriptthread::call(move || {
            use crate::scriptthread::native;
            let Some(p) = player() else { return };
            native(_SET_PED_WETNESS_AMOUNT, &[p[0], p[1], u64::from(f.to_bits())]);
            native(SET_PED_WETNESS_HEIGHT, &[p[0], p[1], u64::from(height.to_bits())]);
            native(_SET_PED_HAIR_WETNESS, &[p[0], p[1], u64::from(hair.to_bits())]);
        });
    }
    if let Some(k) = mood.filter(|&k| k != 0 && k < MOODS.len()) {
        MOOD.store(k, Ordering::Relaxed);
        let hash = MOODS[k].1;
        let _ = crate::scriptthread::call(move || {
            use crate::scriptthread::native;
            let Some(p) = player() else { return };
            native(_SET_PLAYER_FACIAL_MOOD, &[p[0], p[1], u64::from(hash), MOOD_PRIORITY]);
        });
    }
}

/// Before the hook goes away: the game's own face back. Sweat, wetness and
/// the breath meter are state the engine re-derives on its own.
pub fn shutdown() {
    if MOOD.load(Ordering::Relaxed) != 0 {
        MOOD.store(0, Ordering::Relaxed);
        clear_mood();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_sane() {
        assert_eq!(SWEATS[0].0, "Game");
        assert!(SWEATS[1..].iter().all(|&(_, f)| (0.0..=1.0).contains(&f)));
        assert!(SOAKS[1..].iter().all(|&(_, f, h, g)| (0.0..=1.0).contains(&f) && h > 0.0 && (0.0..=1.0).contains(&g)));
        assert_eq!(MOODS[0].0, "Game");
        assert!(MOODS[1..].iter().all(|&(name, h)| !name.is_empty() && h != 0));
        assert_eq!(MOODS[1].1, 0x2C82_3F84);
        assert!((0..=6).contains(&MOOD_PRIORITY));
    }

    #[test]
    fn steps_wrap_both_ways() {
        let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        assert_eq!(step(&SWEAT, SWEATS.len(), true), 1);
        assert_eq!(step(&SWEAT, SWEATS.len(), false), 0);
        assert_eq!(SWEAT.load(Ordering::Relaxed), 0);
    }
}
