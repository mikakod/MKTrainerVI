//! Ghost Observer and Clean Recording (ported from Kerosene, MIT — adapted).
//!
//! Ghost Observer: freecam + see-through + ignored + police ignore + freeze.
//! Prior toggle bits are restored on off and on unload.
//! Clean Recording: hide trainer drawings (menu/ESP/prompts) for OBS display capture.
//! Distinct from Streamer Mode (exclude-from-capture affinity).

use crate::lang::tr;
use crate::scriptthread::native;
use crate::toggles::{self, FREECAM, IGNORED, SEE_THROUGH, WANTED};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const FREEZE_ENTITY_POSITION: u64 = 0x294E_68AB_8261_0485;

static CLEAN: AtomicBool = AtomicBool::new(false);
static GHOST_ON: AtomicBool = AtomicBool::new(false);
/// Bits of `toggles::ON` we forced on for Ghost Observer (restored on exit).
static SAVED_ON: AtomicU64 = AtomicU64::new(0);
static HAD_BITS: AtomicBool = AtomicBool::new(false);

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
    GHOST_ON.load(Ordering::Relaxed)
}

pub fn set_ghost(on: bool) -> String {
    if on == ghost_on() {
        return format!("{}: {}", tr("Ghost Observer"), if on { tr("on") } else { tr("off") });
    }
    if on {
        let cur = toggles::bits();
        SAVED_ON.store(cur & GHOST_BITS, Ordering::Relaxed);
        HAD_BITS.store(true, Ordering::Relaxed);
        crate::toggles::force_bits(cur | GHOST_BITS);
        GHOST_ON.store(true, Ordering::Relaxed);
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
    if !GHOST_ON.swap(false, Ordering::Relaxed) && !HAD_BITS.load(Ordering::Relaxed) {
        return;
    }
    freeze_player(false);
    if HAD_BITS.swap(false, Ordering::Relaxed) {
        let saved = SAVED_ON.swap(0, Ordering::Relaxed);
        let cur = toggles::bits();
        let cleared = cur & !GHOST_BITS;
        crate::toggles::force_bits(cleared | saved);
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
