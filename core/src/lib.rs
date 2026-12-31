#![allow(dead_code)]

pub(crate) fn guard<R: Default>(what: &'static str, f: impl FnOnce() -> R) -> R {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|e| {
        static SEEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
        let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
        if !seen.contains(&what) {
            seen.push(what);
            let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            log!("error: {what} panicked (caught, the game keeps running): {msg}");
        }
        R::default()
    })
}

mod active_effects;
mod body;
mod physique;
mod training;
mod training_presets;
mod build;
mod car;
mod catalog_labels;
mod workshop;
mod character;
mod clothes;
mod condition;
mod custom_radio;
mod director;
mod esp;
mod inspector;
mod jetpack;
mod loadouts;
mod fingerprint;
mod game;
mod garage;
mod gameinput;
mod gamethread;
mod host;
mod hotkey;
mod scriptthread;
mod settings;
mod scriptspawn;
mod jiggle;
mod lang;
mod law;
mod locate;
mod log;
mod loot_ids;
mod mem;
mod menu;
mod mission;
mod model_names;
mod natives;
mod outfit;
mod padmenu;
mod people;
mod places;
mod player;
mod positions;
mod profile;
mod scene;
mod collection;
mod props;
mod radio;
mod runspeed;
mod scenarios;
mod share;
mod shot;
mod spawn;
mod swap;
mod toggles;
mod updater;
mod vehicles;
mod vmhook;
mod wallet;
mod wanted;
mod world;
mod worldtime;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

static STOP: AtomicBool = AtomicBool::new(false);
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

pub(crate) fn pressed(vk: u16) -> bool {
    game_focused() && unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

pub(crate) fn game_focused() -> bool {
    // The folder picker belongs to this process too. Its keystrokes must
    // never reach the trainer, even while the dialog is being created.
    if custom_radio::picking_folder() { return false; }
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    pid == unsafe { GetCurrentProcessId() }
}

pub(crate) fn stopping() -> bool {
    STOP.load(Ordering::Relaxed)
}

pub(crate) fn nap(d: Duration) -> bool {
    let end = std::time::Instant::now() + d;
    while let Some(rem) = end.checked_duration_since(std::time::Instant::now()) {
        if STOP.load(Ordering::Relaxed) {
            return false;
        }
        if rem.is_zero() {
            break;
        }
        std::thread::sleep(rem.min(Duration::from_millis(20)));
    }
    !STOP.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mk_start(dir: *const u16) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if dir.is_null() {
            return 0;
        }
        let len = (0..32768).take_while(|&i| unsafe { *dir.add(i) } != 0).count();
        let dir = PathBuf::from(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(dir, len) }));
        log::init(dir);
        let mut w = WORKER.lock().unwrap_or_else(|p| p.into_inner());
        if w.is_some() {
            return 1;
        }
        STOP.store(false, Ordering::Relaxed);
        *w = Some(std::thread::spawn(run));
        1
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn mk_prepare_unload() -> i32 {
    guard("prepare unload", || match swap::prepare_unload() {
        Ok(()) => 1,
        Err(why) => {
            log!("unload cancelled: {why}");
            0
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn mk_stop() {
    let _ = std::panic::catch_unwind(|| {
        STOP.store(true, Ordering::Relaxed);
        if let Some(worker) = WORKER.lock().unwrap_or_else(|p| p.into_inner()).take() {
            let _ = worker.join();
        }
        wallet::restore();
        toggles::shutdown();
        toggles::vignette_off();
        radio::shutdown();
        world::shutdown();
        law::shutdown();
        worldtime::shutdown();
        condition::shutdown();
        director::shutdown();
        runspeed::shutdown();
        padmenu::stop();
        host::alt_mouse_assist(false);
        updater::shutdown();
        menu::remove();
        esp::remove();
        spawn::cancel();
        spawn::release_all();
        outfit::release_kits();
        workshop::revert_preview_if_pending();
        loadouts::clear_undo();
        positions::cancel_deferred();
        swap::shutdown();
        scriptthread::remove();
        gamethread::remove();
        jiggle::remove();
        vmhook::remove();
    });
}

fn run() {
    log!("core {} started", env!("CARGO_PKG_VERSION"));
    updater::start();
    let g = loop {
        if let Some(g) = locate::find_game() {
            break g;
        }
        if !nap(Duration::from_secs(1)) {
            return;
        }
    };
    log!("MKTrainerVI attached to build {} at {:#x}; F11 = menu, F6 = prompt, F5 = first person, R1/RB + D-pad left = controller menu", g.build.name, g.base);
    padmenu::start(g);
    gamethread::install(&g);
    scriptthread::install(&g);
    menu::install();
    esp::install(&g);
    let mut steady = 0;
    while steady < 10 {
        let in_world = game::player_ped(&g).ok().and_then(game::world_position).is_some_and(|p| p[0] != 0.0);
        if in_world {
            menu::note_world_loading();
            steady += 1;
        } else {
            steady = 0;
        }
        if !nap(Duration::from_secs(1)) {
            return;
        }
    }
    settings::load(&g);
    props::load();
    menu::preload_vehicles(&g);
    menu::preload_people(&g);
    menu::preload_world_models(&g);
    menu::on_session_ready();

    let mut fp = false;
    // Edge state for optional gameplay / radio hotkeys (menu closed only).
    let mut extra_held = [false; 38];
    let mut skip_released = None;
    // While the menu is open the worker wakes every 15 ms so keys and the
    // mouse feel instant; the heavier state ticks still run about every
    // 45-50 ms, as they always did when the menu was closed.
    let mut menu_open = false;
    let mut pass = 0usize;
    while nap(Duration::from_millis(if menu_open { 15 } else { 50 })) {
        let was_open = menu::is_open();
        guard("worker tick", || {
            menu::tick(&g);
            crate::radio::harvest_tick();
            if !was_open || pass % 3 == 0 {
                esp::tick(&g);
                wanted::tick(&g);
                wallet::tick(&g);
                toggles::run_tick(&g);
                car::tick_no_key(&g);
                toggles::hold_bars();
                runspeed::tick();
                world::traffic_tick(&g);
                world::chaos_tick(&g);
                world::ignite_tick(&g);
                player::tick(&g);
                menu::harvest_world_tick(&g);
                settings::save_throttled();
            }
        });
        pass = pass.wrapping_add(1);
        menu_open = menu::is_open();
        let open = was_open || menu_open;
        let paused = menu::PAUSED_KEYS.load(std::sync::atomic::Ordering::Relaxed);
        let now_fp = guard("first person hotkey", || !open && hotkey::down());
        if now_fp && !fp && !paused {
            toggles::toggle(toggles::FIRST_PERSON);
        }
        fp = now_fp;
        guard("extra hotkeys", || {
            if open || !game_focused() {
                extra_held.fill(false);
                // A skip held through menu close or refocus is not a fresh press.
                skip_released = None;
                return;
            }
            let keys: [(&std::sync::atomic::AtomicU32, usize); 38] = [
                (&hotkey::KEY_NOCLIP, 0),
                (&hotkey::KEY_HEAL, 1),
                (&hotkey::KEY_REPAIR, 2),
                (&hotkey::KEY_WAYPOINT, 3),
                (&hotkey::KEY_WANTED, 4),
                (&hotkey::KEY_AUTOPILOT, 5),
                (&hotkey::KEY_GOD, 6),
                (&hotkey::KEY_NEVER_WANTED, 7),
                (&hotkey::KEY_ESCAPE, 8),
                (&hotkey::KEY_WEAPONS, 9),
                (&hotkey::KEY_SUMMON, 10),
                (&hotkey::KEY_ESP, 11),
                (&hotkey::KEY_NEXT_SONG, 12),
                (&hotkey::KEY_PREV_SONG, 13),
                (&hotkey::KEY_BOOST, 14),
                (&hotkey::KEY_FREECAM, 15),
                (&hotkey::KEY_HIDE_HUD, 16),
                (&hotkey::KEY_SLOWMO, 17),
                (&hotkey::KEY_OBJECTIVE, 18),
                (&hotkey::KEY_FORWARD_50, 19),
                (&hotkey::KEY_FLIP, 20),
                (&hotkey::KEY_BRING_VEH, 21),
                (&hotkey::KEY_WARP_LAST, 22),
                (&hotkey::KEY_NEXT_STATION, 23),
                (&hotkey::KEY_PREV_STATION, 24),
                (&hotkey::KEY_RADIO_POWER, 25),
                (&hotkey::KEY_CAPTURE_TRACK, 26),
                (&hotkey::KEY_ARMOR, 27),
                (&hotkey::KEY_INF_AMMO, 28),
                (&hotkey::KEY_NO_RELOAD, 29),
                (&hotkey::KEY_KILL_NEAR, 30),
                (&hotkey::KEY_CLEAR_AREA, 31),
                (&hotkey::KEY_NUKE_WP, 32),
                (&hotkey::KEY_JETPACK, 33),
                (&hotkey::KEY_GHOST_OBS, 34),
                (&hotkey::KEY_SWITCH_LEAD, 35),
                (&hotkey::KEY_SKIP_CP, 36),
                (&hotkey::KEY_IGNITE, 37),
            ];
            for (key, i) in keys {
                let now = hotkey::pressed_opt_focused(key);
                if i == 36 {
                    // The physical down edge falls between polls. Use the last
                    // release as the earliest possible press, including stalls.
                    let vk = key.load(Ordering::Relaxed) as u16;
                    if now {
                        if let Some(at) = skip_released.take() && !paused {
                            menu::skip_hotkey(&g, at);
                        }
                    } else if vk != 0 && !pressed(vk) {
                        skip_released = Some(std::time::Instant::now());
                    }
                    continue;
                }
                if now && !extra_held[i] && !paused {
                    // Evaluate actions even when the public logger is compiled out.
                    let finish = |result: String| log!("{result}");
                    match i {
                        0 => {
                            toggles::toggle(toggles::NOCLIP);
                        }
                        1 => {
                            player::heal_player(&g);
                        }
                        2 => finish(menu::run_action(&g, 30)),
                        3 => finish(menu::run_action(&g, 9)),
                        4 => {
                            let _ = wanted::clear_all();
                        }
                        5 => finish(car::autopilot(&g)),
                        6 => finish(menu::run_action(&g, 26)),
                        7 => finish(menu::run_action(&g, 25)),
                        8 => finish(menu::run_action(&g, 133)),
                        9 => finish(menu::run_action(&g, 49)),
                        10 => finish(menu::run_action(&g, 71)),
                        11 => finish(menu::run_action(&g, 55)),
                        12 => finish(menu::run_action(&g, 124)),
                        13 => finish(menu::run_action(&g, 150)),
                        14 => finish(menu::run_action(&g, 37)),
                        15 => finish(menu::run_action(&g, menu::TOGGLE + 35)),
                        16 => finish(menu::run_action(&g, menu::TOGGLE + 36)),
                        17 => finish(menu::run_action(&g, menu::TOGGLE + 14)),
                        18 => finish(menu::run_action(&g, 53)),
                        19 => finish(menu::run_action(&g, 5)),
                        20 => finish(menu::run_action(&g, 36)),
                        21 => finish(menu::run_action(&g, 3)),
                        22 => finish(menu::run_action(&g, 10)),
                        23 => finish(menu::run_action(&g, 118)),
                        24 => finish(menu::run_action(&g, 119)),
                        25 => finish(menu::run_action(&g, 128)),
                        26 => finish(menu::run_action(&g, 126)),
                        27 => finish(menu::run_action(&g, 51)),
                        28 => finish(menu::run_action(&g, 27)),
                        29 => finish(menu::run_action(&g, menu::TOGGLE)),
                        30 => finish(menu::run_action(&g, 73)),
                        31 => finish(menu::run_action(&g, 75)),
                        32 => finish(menu::run_action(&g, 74)),
                        33 => finish(menu::run_action(&g, menu::TOGGLE + 39)),
                        34 => finish(menu::run_action(&g, 162)),
                        35 => finish(menu::run_action(&g, 76)),
                        37 => finish(menu::run_action(&g, 283)),
                        _ => {}
                    }
                }
                extra_held[i] = now;
            }
        });
    }
    guard("unload restore", || {
        profile::stop_all();
        training::reset();
        mission::restore_now();
        workshop::revert_preview_if_pending();
        loadouts::clear_undo();
        positions::cancel_deferred();
        swap::shutdown();
        scene::shutdown(&g);
        custom_radio::shutdown();
        toggles::clear_transient();
        settings::save();
        settings::pause_saving();
        toggles::set_bits(0);
        if car::AUTOPILOT.load(Ordering::Relaxed) {
            car::autopilot(&g);
        }
        if car::hazards_on() {
            car::hazards_off(&g);
        }
        car::clear_no_key_jobs();
        if player::GOD.swap(false, Ordering::Relaxed) {
            player::release_player_god(&g);
        }
        if let Ok(ped) = game::player_ped(&g) {
            for (f, set) in [
                (&player::AMMO, player::set_ammo as fn(&locate::Game, u64, bool)),
                (&player::STAMINA, player::set_stamina),
            ] {
                if f.swap(false, Ordering::Relaxed) {
                    set(&g, ped, false);
                }
            }
            if wanted::NEVER.load(Ordering::Relaxed) {
                wanted::set_never(&g, ped, false);
            }
        }
        if character::BOND.load(Ordering::Relaxed) != 0 {
            character::pick_bond(0);
        }
        world::traffic_tick(&g);
        world::chaos_tick(&g);
    });
    log!("core stopping");
}
