//! Ghost Observer and Clean Recording (ported from Kerosene, MIT — adapted).
//!
//! Ghost Observer: freecam + see-through + ignored + police ignore + freeze.
//! Prior toggle bits are restored on off and on unload.
//! Clean Recording: hide trainer drawings (menu/ESP/prompts) for OBS display capture.
//! Distinct from Streamer Mode (exclude-from-capture affinity).

use crate::lang::tr;
use crate::scriptthread::native;
use crate::toggles::{self, FREECAM, IGNORED, SEE_THROUGH, WANTED};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const FREEZE_ENTITY_POSITION: u64 = 0x294E_68AB_8261_0485;

static CLEAN: AtomicBool = AtomicBool::new(false);
/// While observing, keep the player's original choices separate from the
/// forced bits. Settings must see the same snapshot even during a transition.
static SAVED_ON: Mutex<Option<u64>> = Mutex::new(None);

const GHOST_BITS: u64 = (1 << FREECAM) | (1 << SEE_THROUGH) | (1 << IGNORED) | (1 << WANTED);

pub fn clean_on() -> bool {
    CLEAN.load(Ordering::Relaxed)
}

pub fn set_clean(on: bool) -> String {
    CLEAN.store(on, Ordering::Relaxed);
    if on {
        // Close so display capture goes dark; F11 still opens the menu to turn this off.
        crate::menu::force_close();
    }
    format!("{}: {}", tr("Clean Recording Mode"), if on { tr("on") } else { tr("off") })
}

pub fn toggle_clean() -> String {
    set_clean(!clean_on())
}

pub fn ghost_on() -> bool {
    SAVED_ON.lock().unwrap_or_else(|p| p.into_inner()).is_some()
}

pub(crate) fn bits_without_ghost() -> u64 {
    let saved = SAVED_ON.lock().unwrap_or_else(|p| p.into_inner());
    let current = toggles::bits();
    saved.map_or(current, |prior| (current & !GHOST_BITS) | prior)
}

pub fn set_ghost(on: bool) -> String {
    if on == ghost_on() {
        return format!("{}: {}", tr("Ghost Observer"), if on { tr("on") } else { tr("off") });
    }
    if on {
        {
            let mut saved = SAVED_ON.lock().unwrap_or_else(|p| p.into_inner());
            let cur = toggles::bits();
            saved.get_or_insert(cur & GHOST_BITS);
            toggles::force_bits(cur | GHOST_BITS);
        }
        freeze_player(true);
        tr("Ghost Observer on: frozen, see-through, ignored, freecam").into()
    } else {
        restore_ghost();
        tr("Ghost Observer off").into()
    }
}

pub fn toggle_ghost() -> String {
    set_ghost(!ghost_on())
}

fn freeze_player(on: bool) {
    let _ = crate::scriptthread::call(move || {
        let Some(r) = native(crate::scriptthread::PLAYER_PED_ID, &[]) else { return };
        let h = [r[0], r[1]];
        if h[0] == 0 {
            return;
        }
        native(FREEZE_ENTITY_POSITION, &[h[0], h[1], u64::from(on)]);
    });
}

fn restore_ghost() {
    if !ghost_on() {
        return;
    }
    freeze_player(false);
    let mut saved = SAVED_ON.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(prior) = saved.take() {
        toggles::force_bits((toggles::bits() & !GHOST_BITS) | prior);
    }
}

/// Call from unload / Turn Everything Off.
pub fn shutdown() {
    restore_ghost();
    CLEAN.store(false, Ordering::Relaxed);
}

pub fn label_clean() -> String {
    format!("{}: {}", tr("Clean Recording Mode"), if clean_on() { tr("on") } else { tr("off") })
}

pub fn label_ghost() -> String {
    format!("{}: {}", tr("Ghost Observer"), if ghost_on() { tr("on") } else { tr("off") })
}
