
use crate::esp::chams;
use crate::locate::Game;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static LOADED: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<String> = Mutex::new(String::new());

fn current() -> String {
    let b = |f: &AtomicBool| u8::from(f.load(Ordering::Relaxed));
    format!(
        "toggles={:x}\npeople={}\ntraffic={}\nweather={}\nesp_mode={}\nesp_range={}\nesp_box={}\nesp_loot={}\nesp_theme={}\nesp_shape={}\nesp_labels={}\ncrime_lock={}\ngod={}\nammo={}\nstamina={}\nnever_wanted={}\nmenu_corner={}\nmenu_theme={}\nfly_speed={}\nguards={}\nbody_physics={}\nbody_physics2={}\nkey_open={:x}\nkey_act={:x}\nvignette={}\nlang={}\nlang_chosen=1\nwelcome_seen={}\nkey_fp={:x}\nkey_noclip={:x}\nkey_heal={:x}\nkey_repair={:x}\nkey_waypoint={:x}\nkey_wanted={:x}\nkey_autopilot={:x}\nkey_god={:x}\nkey_never_wanted={:x}\nkey_escape={:x}\nkey_weapons={:x}\nkey_summon={:x}\nkey_esp={:x}\nkey_next_song={:x}\nkey_prev_song={:x}\nkey_boost={:x}\nkey_freecam={:x}\nkey_hide_hud={:x}\nkey_slowmo={:x}\nkey_objective={:x}\nkey_forward_50={:x}\nkey_flip={:x}\nkey_bring_veh={:x}\nkey_warp_last={:x}\nkey_next_station={:x}\nkey_prev_station={:x}\nkey_radio_power={:x}\nkey_capture_track={:x}\nkey_armor={:x}\nkey_inf_ammo={:x}\nkey_no_reload={:x}\nkey_kill_near={:x}\nkey_clear_area={:x}\nkey_nuke_wp={:x}\nkey_jetpack={:x}\nkey_ghost_obs={:x}\nkey_switch_lead={:x}\nkey_skip_cp={:x}\npad_on={}\nprompts={}\nalt_mouse={}\nstreamer={}\nlaw_diff={}\nlaw_cops={}\nworld_flow={}\nworld_rain={}\nworld_sea={}\ncondition_sweat={}\ncondition_soak={}\ncondition_mood={}\ncondition_breath={}\nrun_speed={}\nclean_rec={}\n",
        crate::toggles::saved_bits(),
        crate::toggles::LEVEL[0].load(Ordering::Relaxed),
        crate::toggles::LEVEL[1].load(Ordering::Relaxed),
        crate::toggles::WEATHER.load(Ordering::Relaxed),
        crate::esp::MODE.load(Ordering::Relaxed),
        crate::esp::RANGE.load(Ordering::Relaxed),
        crate::esp::BOX_STYLE.load(Ordering::Relaxed),
        crate::esp::LOOT_STYLE.load(Ordering::Relaxed),
        crate::esp::THEME.load(Ordering::Relaxed),
        crate::esp::SHAPE.load(Ordering::Relaxed),
        crate::esp::LABELS.load(Ordering::Relaxed),
        crate::wanted::CRIME_LOCK.load(Ordering::Relaxed),
        b(&crate::player::GOD),
        b(&crate::player::AMMO),
        b(&crate::player::STAMINA),
        b(&crate::wanted::NEVER),
        crate::menu::CORNER.load(Ordering::Relaxed),
        crate::menu::THEME.load(Ordering::Relaxed),
        crate::toggles::FLY_SPEED.load(Ordering::Relaxed),
        crate::people::GUARD_COUNT.load(Ordering::Relaxed),
        crate::jiggle::LEVEL[0].load(Ordering::Relaxed),
        crate::jiggle::LEVEL[1].load(Ordering::Relaxed),
        crate::menu::KEY_OPEN.load(Ordering::Relaxed),
        crate::menu::KEY_ACT.load(Ordering::Relaxed),
        crate::toggles::VIGNETTE.load(Ordering::Relaxed),
        crate::lang::code(),
        u8::from(crate::menu::welcome_seen()),
        crate::hotkey::KEY_FP.load(Ordering::Relaxed),
        crate::hotkey::KEY_NOCLIP.load(Ordering::Relaxed),
        crate::hotkey::KEY_HEAL.load(Ordering::Relaxed),
        crate::hotkey::KEY_REPAIR.load(Ordering::Relaxed),
        crate::hotkey::KEY_WAYPOINT.load(Ordering::Relaxed),
        crate::hotkey::KEY_WANTED.load(Ordering::Relaxed),
        crate::hotkey::KEY_AUTOPILOT.load(Ordering::Relaxed),
        crate::hotkey::KEY_GOD.load(Ordering::Relaxed),
        crate::hotkey::KEY_NEVER_WANTED.load(Ordering::Relaxed),
        crate::hotkey::KEY_ESCAPE.load(Ordering::Relaxed),
        crate::hotkey::KEY_WEAPONS.load(Ordering::Relaxed),
        crate::hotkey::KEY_SUMMON.load(Ordering::Relaxed),
        crate::hotkey::KEY_ESP.load(Ordering::Relaxed),
        crate::hotkey::KEY_NEXT_SONG.load(Ordering::Relaxed),
        crate::hotkey::KEY_PREV_SONG.load(Ordering::Relaxed),
        crate::hotkey::KEY_BOOST.load(Ordering::Relaxed),
        crate::hotkey::KEY_FREECAM.load(Ordering::Relaxed),
        crate::hotkey::KEY_HIDE_HUD.load(Ordering::Relaxed),
        crate::hotkey::KEY_SLOWMO.load(Ordering::Relaxed),
        crate::hotkey::KEY_OBJECTIVE.load(Ordering::Relaxed),
        crate::hotkey::KEY_FORWARD_50.load(Ordering::Relaxed),
        crate::hotkey::KEY_FLIP.load(Ordering::Relaxed),
        crate::hotkey::KEY_BRING_VEH.load(Ordering::Relaxed),
        crate::hotkey::KEY_WARP_LAST.load(Ordering::Relaxed),
        crate::hotkey::KEY_NEXT_STATION.load(Ordering::Relaxed),
        crate::hotkey::KEY_PREV_STATION.load(Ordering::Relaxed),
        crate::hotkey::KEY_RADIO_POWER.load(Ordering::Relaxed),
        crate::hotkey::KEY_CAPTURE_TRACK.load(Ordering::Relaxed),
        crate::hotkey::KEY_ARMOR.load(Ordering::Relaxed),
        crate::hotkey::KEY_INF_AMMO.load(Ordering::Relaxed),
        crate::hotkey::KEY_NO_RELOAD.load(Ordering::Relaxed),
        crate::hotkey::KEY_KILL_NEAR.load(Ordering::Relaxed),
        crate::hotkey::KEY_CLEAR_AREA.load(Ordering::Relaxed),
        crate::hotkey::KEY_NUKE_WP.load(Ordering::Relaxed),
        crate::hotkey::KEY_JETPACK.load(Ordering::Relaxed),
        crate::hotkey::KEY_GHOST_OBS.load(Ordering::Relaxed),
        crate::hotkey::KEY_SWITCH_LEAD.load(Ordering::Relaxed),
        crate::hotkey::KEY_SKIP_CP.load(Ordering::Relaxed),
        u8::from(crate::padmenu::enabled()),
        u8::from(crate::menu::prompts_on()),
        u8::from(crate::menu::alt_mouse_on()),
        u8::from(crate::menu::streamer_on()),
        crate::law::DIFFICULTY.load(Ordering::Relaxed),
        u8::from(crate::law::COPS.load(Ordering::Relaxed)),
        crate::worldtime::FLOW.load(Ordering::Relaxed),
        crate::worldtime::rain_index(),
        crate::worldtime::SEA.load(Ordering::Relaxed),
        crate::condition::SWEAT.load(Ordering::Relaxed),
        crate::condition::SOAK.load(Ordering::Relaxed),
        crate::condition::MOOD.load(Ordering::Relaxed),
        u8::from(crate::condition::BREATH.load(Ordering::Relaxed)),
        crate::runspeed::STEP.load(Ordering::Relaxed),
        u8::from(crate::director::clean_on()),
    ) + &reputation()
        + &chams_settings()
        + &format!("controller_prompts={}\n", crate::menu::prompt_style())
        + &format!(
            "menu_scale={}\nmenu_opacity={}\nrow_descriptions={}\nworkshop_live_preview={}\nhold_saves_while_morphed={}\nworld_sync_pc={}\nworld_mission_safe_weather={}\nworld_mood={}\nworld_mood_strength={}\nworld_blackout={}\n",
            crate::menu::menu_scale_pct(),
            crate::menu::menu_opacity_pct(),
            u8::from(crate::menu::row_descriptions_on()),
            u8::from(crate::workshop::live_preview()),
            u8::from(crate::swap::hold_saves_while_morphed()),
            u8::from(crate::worldtime::sync_pc_clock()),
            u8::from(crate::worldtime::mission_safe_weather()),
            crate::worldtime::mood_index(),
            crate::worldtime::mood_strength_index(),
            u8::from(crate::worldtime::blackout()),
        )
        + &ignite_settings(crate::menu::ignite_metres(), crate::hotkey::KEY_IGNITE.load(Ordering::Relaxed))
        + &format!("forward_metres={}\n", crate::menu::forward_metres())
        + &crate::positions::to_settings()
        + &crate::collection::serialize()
        + &crate::training_presets::serialize()
        + &format!("key_quick={:x}\n", crate::menu::KEY_QUICK.load(Ordering::Relaxed))
        + &crate::people::saved_to_settings()
        + &crate::radio::saved_to_settings()
        + &crate::custom_radio::to_settings()
}

const CHAMS_KEYS: [&str; 4] = [
    "esp_chams_visible_colour",
    "esp_chams_visible_brightness",
    "esp_chams_occluded_colour",
    "esp_chams_occluded_brightness",
];

fn chams_settings() -> String {
    use std::fmt::Write;
    let mut text = format!("esp_chams={}\nesp_chams_targets={}\n", u8::from(chams::enabled()), chams::target_mode());
    let _ = writeln!(text, "esp_chams_emission={}", u8::from(chams::emission_enabled()));
    let _ = writeln!(text, "esp_chams_emission_strength={}", chams::emission_strength());
    for (i, key) in CHAMS_KEYS.iter().enumerate() {
        let _ = writeln!(text, "{key}={}", chams::slider(i).0);
    }
    text
}

fn load_chams<'a>(get: &dyn Fn(&str) -> Option<&'a str>) {
    chams::set_target_mode(get("esp_chams_targets").and_then(|v| v.parse().ok()).unwrap_or(chams::DEFAULT_TARGET));
    chams::set_emission(get("esp_chams_emission") == Some("1"), get("esp_chams_emission_strength").and_then(|v| v.parse().ok()));
    for (i, key) in CHAMS_KEYS.iter().enumerate() {
        if let Some(value) = get(key).and_then(|v| v.parse().ok()) {
            chams::set_option(i, value);
        }
    }
    chams::set_enabled(get("esp_chams") == Some("1"));
}

fn ignite_settings(metres: usize, key: u32) -> String {
    format!("ignite_metres={metres}\nkey_ignite={key:x}\n")
}

fn parse_binding(value: &str, optional: bool) -> Option<u32> {
    let v = u32::from_str_radix(value, 16).ok()?;
    if v == 0 {
        return optional.then_some(0);
    }
    let vk = (v & 0xffff) as u16;
    let mods = v & !0xffff;
    ((1..=0xfe).contains(&vk) && !crate::hotkey::is_modifier(vk) && (mods & !crate::hotkey::MOD_MASK) == 0).then_some(v)
}

#[cfg(test)]
#[test]
fn ignite_binding_survives_settings_round_trip() {
    for key in [0, 0x41, crate::hotkey::MOD_CTRL | crate::hotkey::MOD_SHIFT | 0x4b] {
        let saved = ignite_settings(25, key);
        let value = saved.lines().find_map(|line| line.strip_prefix("key_ignite=")).unwrap();
        assert_eq!(parse_binding(value, true), Some(key));
    }
}

#[test]
fn chams_settings_restore_both_styles_and_default_to_off_for_old_saves() {
    let _guard = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    chams::reset();
    let expected: [usize; 4] = std::array::from_fn(|i| {
        let (value, count) = chams::slider(i);
        let next = (value + 1) % count;
        chams::set_option(i, next);
        next
    });
    chams::set_enabled(true);
    chams::set_target_mode(2);
    chams::set_emission(true, Some(8));
    let saved = current();
    load_chams(&|_| None);
    assert!(!chams::enabled());
    assert!(!chams::emission_enabled());
    assert_eq!(chams::emission_strength(), 6);
    assert_eq!(chams::TARGETS[chams::target_mode()], "Partner & Enemies");
    load_chams(&|k| (k == "esp_chams").then_some("1"));
    assert!(chams::enabled());
    assert_eq!(chams::target_mode(), chams::DEFAULT_TARGET);
    for invalid in ["99", "bad"] {
        chams::set_target_mode(0);
        load_chams(&|k| (k == "esp_chams_targets").then_some(invalid));
        assert_eq!(chams::target_mode(), chams::DEFAULT_TARGET);
    }
    chams::reset();
    load_chams(&|k| saved.lines().find_map(|line| line.strip_prefix(k)?.strip_prefix('=')));
    assert!(chams::enabled());
    assert_eq!(chams::target_mode(), 2);
    assert!(chams::emission_enabled());
    assert_eq!(chams::emission_strength(), 8);
    assert_eq!(std::array::from_fn(|i| chams::slider(i).0), expected);
    for (mode, name) in chams::TARGETS.into_iter().enumerate() {
        chams::set_target_mode(mode);
        let saved_mode = chams_settings();
        chams::reset();
        load_chams(&|k| saved_mode.lines().find_map(|line| line.strip_prefix(k)?.strip_prefix('=')));
        assert_eq!(chams::TARGETS[chams::target_mode()], name);
    }
    chams::reset();
}

#[test]
fn profile_overrides_are_never_saved_across_games() {
    let text = reputation();
    assert!(text.contains("bond=") && text.contains("bond_orig="));
    assert!(!text.contains("temper"));
}

#[test]
fn menu_scale_and_opacity_appear_in_serialized_settings() {
    let text = current();
    assert!(text.lines().any(|l| l.starts_with("menu_scale=")));
    assert!(text.lines().any(|l| l.starts_with("menu_opacity=")));
    assert!(text.lines().any(|l| l.starts_with("row_descriptions=")));
}

fn reputation() -> String {
    use crate::character::BOND;
    format!(
        "bond={}
bond_orig={}
",
        BOND.load(Ordering::Relaxed),
        crate::character::BOND_ORIG.lock().unwrap_or_else(|p| p.into_inner()).map_or("-".to_string(), |v| v.to_string()),
    )
}

pub fn pause_saving() {
    LOADED.store(false, Ordering::Relaxed);
}

// Stage beside the destination so replacement never crosses volumes.
pub(crate) fn replace_text(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let tmp = std::path::PathBuf::from(name);
    let mut file = std::fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

fn read_settings(path: &std::path::Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

pub fn save() {
    if !LOADED.load(Ordering::Relaxed) {
        return;
    }
    let now = {
        current()
    };
    let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
    if *last != now && let Some(p) = crate::log::beside("settings.txt") {
        if let Err(e) = replace_text(&p, &now) {
            crate::log!("settings: could not write {}: {e}", p.display());
        } else {
            *last = now;
        }
    }
}

pub fn save_throttled() {
    if !LOADED.load(Ordering::Relaxed) {
        return;
    }
    static LAST_CHECK: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    {
        let mut last = LAST_CHECK.lock().unwrap_or_else(|p| p.into_inner());
        if last.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1)) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    save();
}

pub fn load(g: &Game) {
    pause_saving();
    let Some(path) = crate::log::beside("settings.txt") else { return };
    let text = match read_settings(&path) {
        Ok(text) => text,
        Err(e) => {
            crate::log!("settings: could not read {}: {e}; saving disabled for this session", path.display());
            return;
        }
    };
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(str::trim);
    let on = |k: &str| get(k) == Some("1");
    let bits = get("toggles").and_then(|v| u64::from_str_radix(v, 16).ok()).unwrap_or(0);
    let old_bond = bits >> crate::toggles::BOND & 1 == 1;
    let old_no_rain = bits >> crate::toggles::NO_RAIN & 1 == 1;
    crate::toggles::set_bits(bits & !(1 << crate::toggles::BOND) & !(1 << crate::toggles::NO_RAIN));
    crate::toggles::set_vignette(get("vignette").and_then(|v| v.parse().ok()).unwrap_or(usize::from(bits >> crate::toggles::VIGNETTE_BIT & 1 == 1)));
    if let Some(k) = get("guards").and_then(|v| v.parse::<usize>().ok()) {
        crate::people::GUARD_COUNT.store(k % crate::people::GUARD_SIZES.len(), Ordering::Relaxed);
    }
    {
        use crate::character::BOND;
        let n = |v: &str| v.parse::<usize>().ok().filter(|&k| k <= 4).unwrap_or(0);
        BOND.store(if old_bond { 4 } else { get("bond").map_or(0, n) }, Ordering::Relaxed);
        *crate::character::BOND_ORIG.lock().unwrap_or_else(|p| p.into_inner()) = get("bond_orig").and_then(|v| v.parse().ok());
        // Legacy temper and temper_orig values can belong to a different save.
        crate::profile::stop_all();
    }
    for (k, key) in ["people", "traffic"].iter().enumerate() {
        crate::toggles::set_level(k, get(key).and_then(|v| v.parse().ok()).unwrap_or(0));
    }
    crate::toggles::FLY_SPEED.store(get("fly_speed").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1) % crate::toggles::FLY.len() as u32, Ordering::Relaxed);
    if let Some(w) = get("weather").and_then(|v| v.parse::<usize>().ok()) {
        let w = w % crate::toggles::WEATHERS.len();
        crate::toggles::WEATHER.store(w as u32, Ordering::Relaxed);
        if w != 0 {
            crate::toggles::set_weather(w);
        }
    }
    if let Some(m) = get("esp_mode").and_then(|v| v.parse::<usize>().ok()) {
        crate::esp::MODE.store(m % crate::esp::MODES.len(), Ordering::Relaxed);
    }
    if let Some(r) = get("esp_range").and_then(|v| v.parse::<usize>().ok()) {
        crate::esp::RANGE.store(r % 4, Ordering::Relaxed);
    }
    if let Some(v) = get("esp_box").and_then(|v| v.parse::<usize>().ok()) {
        crate::esp::BOX_STYLE.store(v % crate::esp::BOX_STYLES.len(), Ordering::Relaxed);
    }
    if let Some(v) = get("esp_loot").and_then(|v| v.parse::<usize>().ok()) {
        crate::esp::LOOT_STYLE.store(v % crate::esp::LOOT_STYLES.len(), Ordering::Relaxed);
    }
    if let Some(v) = get("esp_theme").and_then(|v| v.parse::<usize>().ok()) {
        crate::esp::THEME.store(v % crate::esp::THEMES.len(), Ordering::Relaxed);
    }
    if let Some(v) = get("esp_shape").and_then(|v| v.parse::<usize>().ok()) {
        crate::esp::SHAPE.store(v % crate::esp::SHAPES.len(), Ordering::Relaxed);
    }
    if let Some(v) = get("esp_labels").and_then(|v| v.parse::<usize>().ok()) {
        crate::esp::LABELS.store(v % crate::esp::LABEL_MODES.len(), Ordering::Relaxed);
    }
    load_chams(&get);
    if let Some(c) = get("crime_lock").and_then(|v| v.parse::<usize>().ok()).filter(|&c| c <= 6) {
        crate::wanted::CRIME_LOCK.store(c, Ordering::Relaxed);
    }
    if let Some(k) = get("law_diff").and_then(|v| v.parse::<usize>().ok()) {
        crate::law::restore_difficulty(k);
    }
    if get("law_cops") == Some("0") {
        crate::law::set_cops(false);
    }
    crate::worldtime::restore(
        get("world_flow").and_then(|v| v.parse::<usize>().ok()),
        get("world_rain").and_then(|v| v.parse::<usize>().ok()).or(old_no_rain.then_some(crate::worldtime::RAIN_NONE)),
        get("world_sea").and_then(|v| v.parse::<usize>().ok()),
    );
    crate::worldtime::restore_extra(
        get("world_sync_pc").map(|v| v == "1"),
        get("world_mission_safe_weather").map(|v| v != "0"),
        get("world_mood").and_then(|v| v.parse::<usize>().ok()),
        get("world_mood_strength").and_then(|v| v.parse::<usize>().ok()),
        get("world_blackout").map(|v| v == "1"),
    );
    crate::condition::restore(
        get("condition_sweat").and_then(|v| v.parse::<usize>().ok()),
        get("condition_soak").and_then(|v| v.parse::<usize>().ok()),
        get("condition_mood").and_then(|v| v.parse::<usize>().ok()),
    );
    if on("condition_breath") {
        crate::condition::BREATH.store(true, Ordering::Relaxed);
    }
    for (p, key) in ["body_physics", "body_physics2"].into_iter().enumerate() {
        crate::jiggle::set(g, p, get(key).and_then(|v| v.parse::<usize>().ok()).filter(|&k| k < crate::jiggle::NAMES.len()).unwrap_or(2));
    }
    crate::collection::load(&get);
    crate::training_presets::load(&get);
    crate::positions::from_settings(&|k| get(k).map(str::to_string));
    crate::people::saved_from_settings(&|k| get(k).map(str::to_string));
    crate::radio::saved_from_settings(&|k| get(k).map(str::to_string));
    crate::custom_radio::from_settings(&|k| get(k).map(str::to_string));
    let parse_bind = |k: &str, optional: bool| parse_binding(get(k)?, optional);
    // Fresh installs on layers that keep F5/F6 for themselves start First
    // Person on F3 and Prompt Action on F4; saved binds always win.
    crate::menu::set_ignite_metres(get("ignite_metres").and_then(|v| v.parse().ok()).unwrap_or(50));
    crate::menu::set_forward_metres(get("forward_metres").and_then(|v| v.parse().ok()).unwrap_or(50));
    if get("key_fp").is_none() {
        crate::hotkey::KEY_FP.store(crate::host::default_fp(), Ordering::Relaxed);
    }
    if get("key_act").is_none() {
        crate::menu::KEY_ACT.store(crate::host::default_act(), Ordering::Relaxed);
    }
    let cur_open = crate::menu::KEY_OPEN.load(Ordering::Relaxed);
    let cur_act = crate::menu::KEY_ACT.load(Ordering::Relaxed);
    let o = parse_bind("key_open", false).unwrap_or(cur_open);
    let mut a = parse_bind("key_act", false).unwrap_or(cur_act);
    // The known layers keep F6 for their own cursor-lock toggle. A Prompt
    // Action still on the old shipped F6 default moves to F4 so the trainer
    // and the layer do not both fire; a deliberately chosen bind stays.
    if crate::host::mnk_layer() && a == 0x75 {
        a = 0x73;
        crate::log!("settings: Prompt Action F6 -> F4 (host reserves F6)");
    }
    if o != a {
        crate::menu::KEY_OPEN.store(o, Ordering::Relaxed);
        crate::menu::KEY_ACT.store(a, Ordering::Relaxed);
    }
    let saved = get("lang").filter(|c| get("lang_chosen") == Some("1") || !c.eq_ignore_ascii_case("en"));
    let detected = saved.is_none();
    crate::lang::set_code(saved.unwrap_or_else(|| crate::lang::detect()));
    crate::padmenu::set_enabled(get("pad_on").map(|v| v == "1").unwrap_or(true));
    crate::menu::set_prompt_style(get("controller_prompts").unwrap_or("Auto"));
    crate::menu::set_menu_scale_pct(get("menu_scale").and_then(|v| v.parse().ok()).unwrap_or(100));
    crate::menu::set_menu_opacity_pct(get("menu_opacity").and_then(|v| v.parse().ok()).unwrap_or(90));
    crate::menu::set_row_descriptions(get("row_descriptions").map(|v| v == "1").unwrap_or(true));
    crate::workshop::set_live_preview(get("workshop_live_preview").map(|v| v == "1").unwrap_or(true));
    crate::swap::set_hold_saves_while_morphed(get("hold_saves_while_morphed").is_none_or(|v| v != "0"));
    crate::menu::set_prompts(get("prompts").map(|v| v == "1").unwrap_or(true));
    crate::menu::set_alt_mouse(get("alt_mouse").map(|v| v == "1").unwrap_or(true));
    crate::menu::set_streamer(get("streamer") == Some("1"));
    // Brand-new installs (no settings yet) see First-Time Help once. Existing
    // settings files without the key are treated as already seen so upgrades
    // do not surprise long-time players.
    crate::menu::set_welcome_seen(on("welcome_seen") || (!text.is_empty() && get("welcome_seen").is_none()));
    if let Some(v) = get("run_speed").and_then(|v| v.parse::<u32>().ok()) {
        crate::runspeed::STEP.store(v % crate::runspeed::STEPS.len() as u32, Ordering::Relaxed);
    }
    if on("clean_rec") {
        let _ = crate::director::set_clean(true);
    }
    let mut used = vec![
        crate::menu::KEY_OPEN.load(Ordering::Relaxed),
        crate::menu::KEY_ACT.load(Ordering::Relaxed),
    ];
    let explicit_fp = get("key_fp").is_some();
    let mut need_fp_fallback = false;
    if explicit_fp {
        if let Some(k) = parse_bind("key_fp", true) {
            // F5 is the layer's force-on-foot toggle; move the old default.
            let k = if crate::host::mnk_layer() && k == 0x74 {
                crate::log!("settings: First Person F5 -> F3 (host reserves F5)");
                0x72
            } else {
                k
            };
            if k == 0 {
                crate::hotkey::KEY_FP.store(0, Ordering::Relaxed);
            } else if !used.contains(&k) {
                crate::hotkey::KEY_FP.store(k, Ordering::Relaxed);
                used.push(k);
            } else {
                need_fp_fallback = true;
            }
        }
    }
    for (name, atom) in [
        ("key_noclip", &crate::hotkey::KEY_NOCLIP),
        ("key_heal", &crate::hotkey::KEY_HEAL),
        ("key_repair", &crate::hotkey::KEY_REPAIR),
        ("key_waypoint", &crate::hotkey::KEY_WAYPOINT),
        ("key_wanted", &crate::hotkey::KEY_WANTED),
        ("key_autopilot", &crate::hotkey::KEY_AUTOPILOT),
        ("key_god", &crate::hotkey::KEY_GOD),
        ("key_never_wanted", &crate::hotkey::KEY_NEVER_WANTED),
        ("key_escape", &crate::hotkey::KEY_ESCAPE),
        ("key_weapons", &crate::hotkey::KEY_WEAPONS),
        ("key_summon", &crate::hotkey::KEY_SUMMON),
        ("key_esp", &crate::hotkey::KEY_ESP),
        ("key_next_song", &crate::hotkey::KEY_NEXT_SONG),
        ("key_prev_song", &crate::hotkey::KEY_PREV_SONG),
        ("key_boost", &crate::hotkey::KEY_BOOST),
        ("key_freecam", &crate::hotkey::KEY_FREECAM),
        ("key_hide_hud", &crate::hotkey::KEY_HIDE_HUD),
        ("key_slowmo", &crate::hotkey::KEY_SLOWMO),
        ("key_objective", &crate::hotkey::KEY_OBJECTIVE),
        ("key_forward_50", &crate::hotkey::KEY_FORWARD_50),
        ("key_flip", &crate::hotkey::KEY_FLIP),
        ("key_bring_veh", &crate::hotkey::KEY_BRING_VEH),
        ("key_warp_last", &crate::hotkey::KEY_WARP_LAST),
        ("key_next_station", &crate::hotkey::KEY_NEXT_STATION),
        ("key_prev_station", &crate::hotkey::KEY_PREV_STATION),
        ("key_radio_power", &crate::hotkey::KEY_RADIO_POWER),
        ("key_capture_track", &crate::hotkey::KEY_CAPTURE_TRACK),
        ("key_armor", &crate::hotkey::KEY_ARMOR),
        ("key_inf_ammo", &crate::hotkey::KEY_INF_AMMO),
        ("key_no_reload", &crate::hotkey::KEY_NO_RELOAD),
        ("key_kill_near", &crate::hotkey::KEY_KILL_NEAR),
        ("key_clear_area", &crate::hotkey::KEY_CLEAR_AREA),
        ("key_nuke_wp", &crate::hotkey::KEY_NUKE_WP),
        ("key_jetpack", &crate::hotkey::KEY_JETPACK),
        ("key_ghost_obs", &crate::hotkey::KEY_GHOST_OBS),
        ("key_switch_lead", &crate::hotkey::KEY_SWITCH_LEAD),
        ("key_skip_cp", &crate::hotkey::KEY_SKIP_CP),
        ("key_quick", &crate::menu::KEY_QUICK),
        ("key_ignite", &crate::hotkey::KEY_IGNITE),
    ] {
        if let Some(k) = parse_bind(name, true)
            && (k == 0 || !used.contains(&k))
        {
            atom.store(k, Ordering::Relaxed);
            if k != 0 {
                used.push(k);
            }
        }
    }
    if !explicit_fp {
        let def_fp = crate::hotkey::KEY_FP.load(Ordering::Relaxed);
        if def_fp != 0 && used.contains(&def_fp) {
            need_fp_fallback = true;
        }
    }
    if need_fp_fallback {
        let free = (0x70..=0x7bu32).find(|k| !used.contains(k)).unwrap_or(0);
        crate::hotkey::KEY_FP.store(free, Ordering::Relaxed);
    }
    crate::menu::CORNER.store(get("menu_corner").and_then(|v| v.parse::<usize>().ok()).unwrap_or(2) % 4, Ordering::Relaxed);
    crate::menu::THEME.store(get("menu_theme").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0) % crate::menu::THEMES.len(), Ordering::Relaxed);
    if let Ok(ped) = crate::game::player_ped(g) {
        if on("god") {
            crate::player::GOD.store(true, Ordering::Relaxed);
            crate::player::set_player_god(g, true);
        }
        for (k, f, set) in [("ammo", &crate::player::AMMO, crate::player::set_ammo as fn(&Game, u64, bool)), ("stamina", &crate::player::STAMINA, crate::player::set_stamina)] {
            if on(k) {
                f.store(true, Ordering::Relaxed);
                set(g, ped, true);
            }
        }
        if on("never_wanted") {
            crate::wanted::set_never(g, ped, true);
        }
    }
    *LAST.lock().unwrap_or_else(|p| p.into_inner()) = if detected { String::new() } else { current() };
    LOADED.store(true, Ordering::Relaxed);
    crate::log!("settings: restored ({} toggles on)", crate::toggles::bits().count_ones());
}

pub fn reset_all(g: &Game) -> String {
    crate::training::reset();
    use crate::{esp, people, toggles};
    crate::profile::stop_all();
    crate::menu::set_forward_metres(50);
    crate::menu::set_ignite_metres(50);
    crate::menu::PAUSED_KEYS.store(false, Ordering::Relaxed);
    let (_, clothes_note) = crate::active_effects::turn_off_all_cheats(g);
    toggles::set_bits(0);
    toggles::set_vignette(0);
    toggles::FLY_SPEED.store(1, Ordering::Relaxed);
    if people::has_guards() {
        people::dismiss(g);
    }
    let people_note = if people::spawned_count() > 0 { people::remove_spawned(g) } else { String::new() };
    people::reset_picks();
    esp::RANGE.store(1, Ordering::Relaxed);
    esp::BOX_STYLE.store(0, Ordering::Relaxed);
    esp::LOOT_STYLE.store(0, Ordering::Relaxed);
    esp::THEME.store(0, Ordering::Relaxed);
    esp::SHAPE.store(0, Ordering::Relaxed);
    esp::LABELS.store(0, Ordering::Relaxed);
    chams::reset();
    crate::menu::reset_time(g);
    crate::worldtime::shutdown();
    crate::worldtime::reset_preferences();
    crate::positions::set_pause_safe_teleport(true);
    crate::swap::set_hold_saves_while_morphed(true);
    crate::custom_radio::set_headphones_mode(false);
    crate::custom_radio::set_spotify_alt_tab_pause(false);
    let _ = crate::custom_radio::reset_eq();
    crate::padmenu::set_enabled(true);
    crate::menu::set_prompt_style("Auto");
    crate::menu::set_menu_scale_pct(100);
    crate::menu::set_menu_opacity_pct(90);
    crate::menu::set_row_descriptions(true);
    crate::workshop::set_live_preview(true);
    crate::loadouts::clear_undo();
    crate::menu::set_prompts(true);
    crate::menu::set_alt_mouse(true);
    crate::menu::set_streamer(false);
    save();
    let remaining = crate::active_effects::cheat_count();
    crate::log!("settings: reset, {remaining} cheats still active");
    let mut status = if remaining == 0 {
        clothes_note.unwrap_or_else(|| crate::lang::tr("Trainer reset. Saved cars and positions kept").into())
    } else {
        let warning = crate::lang::tr("Some cheats are still active");
        clothes_note.map_or_else(|| warning.into(), |note| format!("{warning}. {note}"))
    };
    if !people_note.is_empty() {
        status.push_str(". ");
        status.push_str(&people_note);
    }
    status
}

#[cfg(test)]
#[test]
fn settings_file_failures_preserve_previous_contents() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("mkt-settings-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("settings.txt");
    assert_eq!(read_settings(&path).unwrap(), "");
    fs::write(&path, [0xff]).unwrap();
    assert!(read_settings(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), [0xff]);
    replace_text(&path, "original").unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _lock = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
        assert!(replace_text(&path, "blocked").is_err());
        assert_eq!(read_settings(&path).unwrap(), "original");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
    replace_text(&path, "updated").unwrap();
    assert_eq!(read_settings(&path).unwrap(), "updated");
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
