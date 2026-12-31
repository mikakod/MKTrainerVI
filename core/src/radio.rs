// Radio controls use the station ID and current sound ID from the running game.
// Public learns tracks through playback. Optional radio_names.txt,
// radio_stations.txt and radio_songs.txt can supply local display labels.
// Live sound IDs may differ from the catalog. Replay checks saved tracks,
// heard tracks, matching titles and the player's radioaliasN settings.
// Research: research/RADIO.md.

use crate::lang::tr;
use crate::locate::Game;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

// AUDIO commands (hashes from the game's command table, build 1.0.2.1)
const GET_NUM_UNLOCKED_RADIO_STATIONS: u64 = 0xAF1F_E218_0E9D_F134;
const GET_RADIO_STATION_NAME: u64 = 0xFB93_5746_4D71_35EA;
const GET_PLAYER_RADIO_STATION_INDEX: u64 = 0x3F95_236C_1750_883B;
const _GET_PLAYER_RADIO_STATION_HASH: u64 = 0x0329_D4DB_2FC4_C2D5;
const GET_CURRENT_TRACK_SOUND_NAME: u64 = 0x82C1_2348_BE8E_F532;
const _GET_CURRENT_TRACK_TIME: u64 = 0x9F04_FC8D_DB7D_C4CA;
const _GET_CURRENT_TRACK_DURATION: u64 = 0xBD16_1DCE_A282_7A85;
const _SKIP_RADIO_CURRENT_TRACK_TO_TIME: u64 = 0xB5F3_6A82_7459_0B89;
const _GET_CURRENT_TRACK_TIME_REMAINING: u64 = 0xC5B4_8E0F_BDE6_25BF;
// Global ~300 s step on every station â€” do not use for Skip To Next Song.
#[allow(dead_code)]
const SKIP_RADIO_FORWARD: u64 = 0x71D1_63DA_9224_4226;
const _FORCE_RADIO_STATION_TRACK: u64 = 0x998A_94AA_11CD_5714;
const _TURN_PLAYER_RADIO_ON: u64 = 0x5F75_7FE3_CEA9_DC72;
const _TURN_PLAYER_RADIO_OFF: u64 = 0xCCF4_C8D9_84F8_8D22;
const FREEZE_RADIO_STATION: u64 = 0xEC7A_2C2F_7985_4901;
const UNFREEZE_RADIO_STATION: u64 = 0xC84D_C8F4_AF23_2CC2;
const _SKIP_RADIO_STATION_FORWARD: u64 = 0x26B0_B995_9763_0CA0;
const _TURN_ENTITY_RADIO_ON: u64 = 0x31B0_1D2D_A84E_FE7B;
const _TURN_ENTITY_RADIO_OFF: u64 = 0xE762_788D_9217_7600;
const IS_RADIO_RETUNING: u64 = 0xB5DE_B19A_5EAE_58C6;
const _FIND_ENTITY_RADIO_ARTIST_TEXT: u64 = 0x4561_E0BA_4D1C_E9CA;
const _FIND_ENTITY_RADIO_SONG_TEXT: u64 = 0x2698_153D_BC2B_0B9A;
/// Resolves a text-label hash to a LocalizedText script object (null args OK).
const _CREATE_LOCALIZED_TEXT: u64 = 0x2383_CE86_E9D5_2467;
const _IS_LOCALIZED_TEXT_EMPTY: u64 = 0x018E_AFFA_A2C5_01E5;
const DOES_TEXT_LABEL_EXIST: u64 = 0x8BA6_C1B4_5C84_9525;
/// `(char* labelName, size) -> managed string` â€” useful once `%dA`/`%dS` is inverted.
const _TEXT_LABEL_TO_STRING: u64 = 0x1DB1_E7D1_420C_2FDB;
/// `(managedString, char* dest, size)` â€” copies the managed string into a C buffer.
const _STRING_TO_TEXT_LABEL: u64 = 0x05F3_3D59_1702_14EA;
/// Vehicle / entity station setter (replaces GTA V `SET_VEH_RADIO_STATION`).
/// Looks up RadioStationSettings (type 0x36) by the station key hash.
const _CHANGE_ENTITY_RADIO_STATION: u64 = 0xBB47_85FF_35F1_69D8;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const IS_PED_SITTING_IN_ANY_VEHICLE: u64 = 0x1246_0107_7D95_5A79;
const GET_GAMEPLAY_CAM_COORD: u64 = 0xF467_A691_A6AC_DFDF;
const GET_GAMEPLAY_CAM_ROT: u64 = 0xA7D6_A859_FDAD_2D4A;
const IS_VEHICLE_ENGINE_ON: u64 = 0xD336_13CF_E552_CF8A;
const IS_COLLISION_MARKED_OUTSIDE: u64 = 0xAE81_DA4D_0D6E_C694;
const GET_VEHICLE_DOOR_ANGLE_RATIO: u64 = 0x098A_5D55_219F_EBD4;
const GET_VEHICLE_CLASS: u64 = 0xB9A1_D69F_41F0_839E;

// PAD fallback if the entity setter refuses (control names unverified on VI)
const SET_CONTROL_VALUE_NEXT_FRAME: u64 = 0x045C_4FA1_175D_A798;
const ENABLE_CONTROL_ACTION: u64 = 0xA29B_3EAA_CAED_DFDA;
const CTRL_NEXT_RADIO: &str = "INPUT_VEH_NEXT_RADIO";
const CTRL_PREV_RADIO: &str = "INPUT_VEH_PREV_RADIO";

// What the menu shows between actions. Refreshed about once a second while the
// menu is open, and after every radio action.
#[derive(Default)]
struct Snapshot {
    station: Option<(u32, String)>,
    track: Option<(u32, f32, f32)>,
    retuning: bool,
}
static SNAP: Mutex<Snapshot> = Mutex::new(Snapshot { station: None, track: None, retuning: false });

static STATIONS: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());
static PARKED: AtomicBool = AtomicBool::new(true);

pub fn parked_line() -> &'static str {
    if PARKED.load(Ordering::Relaxed) { tr("on") } else { tr("off") }
}

pub fn toggle_parked() -> String {
    PARKED.fetch_xor(true, Ordering::Relaxed);
    format!("{}: {}", tr("Radio with Engine Off"), parked_line())
}

static POWER: AtomicBool = AtomicBool::new(true);
// A held station: the key hash and the seconds the song is pinned at. The
// game's own freeze flag only locks the schedule against script skips, so a
// hold is kept by re-seeking to the pin whenever the clock drifts.
static HOLD: Mutex<Option<(u32, f32)>> = Mutex::new(None);
// The Nearest Car Radio row's state (the car itself is found per press).
static ENTITY_RADIO: AtomicBool = AtomicBool::new(false);

/// Tracks heard this session (live name / sound hashes). Find Song catalog
/// ids often differ from what `GET_CURRENT_TRACK_SOUND_NAME` returns; matching
/// by label or sound hash lets Find Song reuse the Saved Tracks pending path.
#[derive(Clone)]
struct Heard {
    station: u32,
    name: u32,
    sound: u32,
    label_key: String,
}
static HEARD: Mutex<Vec<Heard>> = Mutex::new(Vec::new());
/// Recent live tracks per station (newest last). Negative station-clock only
/// restarts the current song; Skip Previous plays the prior entry here.
static TRACK_HIST: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
/// Label hashes â†’ display strings resolved live from the game's text table.
/// Empty string means "tried and failed" so refresh does not re-CREATE every tick.
static LABEL_CACHE: std::sync::OnceLock<Mutex<HashMap<u32, String>>> = std::sync::OnceLock::new();
/// Live sound-name hash â†’ display title. Survives in settings as `radiolivetitleN`.
/// Find Song expands catalog rows through this cache by title overlap.
static LIVE_TITLES: std::sync::OnceLock<Mutex<HashMap<u32, String>>> = std::sync::OnceLock::new();
/// Live sound-name hash â†’ the station it plays on. The "correct path" for a
/// learned song is (station, live id) â€” Find Song needs both to tune and play.
/// Persisted alongside the title as `radiolivetitleN=liveHex,stationHex,title`.
static LIVE_STATION: std::sync::OnceLock<Mutex<HashMap<u32, u32>>> = std::sync::OnceLock::new();
/// Catalog id â†” live capture id (both directions). Find Song's joaat("RHYNO") is
/// not what `GET_CURRENT_TRACK_SOUND_NAME` returns; once linked, play uses the live
/// type-0x0F row and Saved rows can show the catalog title.
static ALIASES: std::sync::OnceLock<Mutex<HashMap<u32, u32>>> = std::sync::OnceLock::new();
/// Schedule label index â†’ `(Artist - Song, failed_at)`, resolved once per
/// index from the game's own `%dA`/`%dS` text labels. `None` title with a
/// recent `failed_at` = "tried and failed for now"; a stale failure is
/// re-attempted (the song's text may have streamed in since).
static INDEX_TITLES: std::sync::OnceLock<Mutex<HashMap<u32, (Option<String>, Option<std::time::Instant>)>>> =
    std::sync::OnceLock::new();
/// Last Find Song / play that had no type-0x0F â€” if the next successful play on
/// the same station lands soon after, treat that live hash as the catalog alias.
static LAST_FAIL: Mutex<Option<(u32, u32, String, std::time::Instant)>> = Mutex::new(None);

fn label_cache() -> &'static Mutex<HashMap<u32, String>> {
    LABEL_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn live_titles() -> &'static Mutex<HashMap<u32, String>> {
    LIVE_TITLES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn live_stations() -> &'static Mutex<HashMap<u32, u32>> {
    LIVE_STATION.get_or_init(|| Mutex::new(HashMap::new()))
}

fn aliases() -> &'static Mutex<HashMap<u32, u32>> {
    ALIASES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn index_titles() -> &'static Mutex<HashMap<u32, (Option<String>, Option<std::time::Instant>)>> {
    INDEX_TITLES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn label_key(s: &str) -> String {
    s.split_whitespace().map(|w| w.to_ascii_lowercase()).collect::<Vec<_>>().join(" ")
}

fn label_tokens(s: &str) -> Vec<String> {
    s.chars()
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .filter(|t| t.len() > 1)
        .map(str::to_string)
        .collect()
}

/// True when one title's words are covered by the other (order-independent).
/// `"RHYNO - Travis Scott"` â†” `"Travis Scott - Rhyno"`.
fn labels_overlap(a: &str, b: &str) -> bool {
    tokens_overlap(&label_tokens(a), &label_tokens(b))
}

/// Token-subset overlap on pre-split titles: every word of the shorter list
/// appears in the longer one. Empty never overlaps.
fn tokens_overlap(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (small, big) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    small.iter().all(|t| big.iter().any(|u| u == t))
}

fn rage_joaat(s: &str) -> u32 {
    let mut h: u32 = 0;
    for b in s.bytes() {
        h = h.wrapping_add(u32::from(b.to_ascii_lowercase()));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

fn remember_alias(a: u32, b: u32) {
    if a == 0 || b == 0 || same_track(a, b) {
        return;
    }
    let mut m = aliases().lock().unwrap_or_else(|p| p.into_inner());
    let already = m.get(&a).is_some_and(|t| same_track(*t, b)) && m.get(&b).is_some_and(|t| same_track(*t, a));
    let put = |m: &mut HashMap<u32, u32>, from: u32, to: u32| {
        if from != 0 {
            m.insert(from, to);
            let af = aud_hash(from);
            if af != from {
                m.insert(af, to);
            }
        }
    };
    put(&mut m, a, b);
    put(&mut m, b, a);
    if !already {
        crate::log!("radio: alias {a:08x} <-> {b:08x}");
    }
}

fn alias_of(track: u32) -> Option<u32> {
    let m = aliases().lock().unwrap_or_else(|p| p.into_inner());
    m.get(&track).copied().or_else(|| m.get(&aud_hash(track)).copied())
}

fn set_heard_label(track: u32, title: &str) {
    let Some(title) = sanitize_title(title) else { return };
    let key = label_key(&title);
    if key.is_empty() || key.starts_with("track ") {
        return;
    }
    let mut v = HEARD.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(e) = v.iter_mut().find(|e| same_track(e.name, track)) {
        e.label_key = key;
    }
}

/// Remember a live capture's display title and link it to the catalog when possible.
fn remember_live_title(station: Option<u32>, live: u32, title: &str) {
    let Some(title) = sanitize_title(title) else { return };
    {
        let mut m = live_titles().lock().unwrap_or_else(|p| p.into_inner());
        let aud = aud_hash(live);
        m.insert(live, title.clone());
        if aud != live {
            m.insert(aud, title.clone());
        }
    }
    if let Some(st) = station {
        // The station is the second half of the play path; Find Song's
        // learned rows need it to tune before the pending play.
        let mut s = live_stations().lock().unwrap_or_else(|p| p.into_inner());
        s.insert(live, st);
        let aud = aud_hash(live);
        if aud != live {
            s.insert(aud, st);
        }
    }
    set_heard_label(live, &title);
    backfill_saved_title(live, &title);
    if let Some(st) = station {
        learn_catalog_alias(st, live, &title);
    } else {
        // No station: still match catalog by title alone.
        for (st, catalog, name) in songs_rows() {
            if labels_overlap(&title, name) {
                remember_alias(*catalog, live);
                backfill_saved_title(live, name);
                crate::log!("radio: titled live {live:08x} -> {name} (catalog {catalog:08x} st {st:08x})");
                return;
            }
        }
        for (h, name) in names_map() {
            if labels_overlap(&title, name) {
                remember_alias(*h, live);
                backfill_saved_title(live, name);
                return;
            }
        }
    }
}

fn live_title_of(track: u32) -> Option<String> {
    let m = live_titles().lock().unwrap_or_else(|p| p.into_inner());
    m.get(&track)
        .or_else(|| m.get(&aud_hash(track)))
        .filter(|t| is_sane_title(t))
        .cloned()
}

/// Lowercase joaat of `"%dA"` / `"%dS"` for track-index artist/song labels.
/// Live indices run well past 1k (logs saw 1515â€¦15100); build once.
fn index_label_name(hash: u32) -> Option<String> {
    static MAP: std::sync::OnceLock<HashMap<u32, String>> = std::sync::OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut m = HashMap::with_capacity(40_000);
        for i in 0..20_000u32 {
            for suf in ['A', 'S'] {
                let name = format!("{i}{suf}");
                m.insert(rage_joaat(&name), name);
            }
        }
        m
    });
    map.get(&hash).cloned()
}

/// Packed radio string tables are often byte-aligned, not 4-byte (live Don Da
/// Da / 1593A sat at `â€¦993b`). `ptr_ok`'s align check would skip them.
fn string_ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0
}

fn read_cstr(p: u64) -> Option<String> {
    use crate::mem::read_bytes;
    if p == 0 || !string_ptr_ok(p) {
        return None;
    }
    let bytes = read_bytes(p, 0x100)?;
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(0);
    if !(1..=0xff).contains(&end) {
        return None;
    }
    let raw = std::str::from_utf8(&bytes[..end]).ok()?;
    sanitize_title(&scrub_gxt(raw))
}

/// Strip GXT control codes (`~n~`, `~COLOR_â€¦~`, â€¦) and collapse whitespace.
pub(crate) fn scrub_gxt(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '~' {
            for x in chars.by_ref() {
                if x == '~' {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Radio UI titles are Latin song/artist names. Reject mis-decoded LocalizedText
/// junk (live saw `` `Ô± `` from a bad script-string layout read, and `@YMn` /
/// `@ZMn` placeholders that poisoned Saved Tracks when the real string sat
/// behind an unaligned pool per-object pointer).
fn sanitize_title(s: &str) -> Option<String> {
    let t = s.trim();
    if t.len() < 2 || t.len() > 96 {
        return None;
    }
    let mut ascii_letters = 0usize;
    let mut weird = 0usize;
    for c in t.chars() {
        if c.is_ascii_alphabetic() {
            ascii_letters += 1;
        } else if c.is_ascii_digit() || " -'&.,!?/()+".contains(c) {
            // fine
        } else if c == '#' {
            // "#1 Stunna" etc.
        } else {
            // `@YMn`, backticks, non-ASCII mojibake, â€¦
            weird += 1;
        }
    }
    if ascii_letters < 2 || weird > 0 {
        return None;
    }
    // Hex fallbacks / empty artist-song placeholders / GXT stubs.
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("track ") || lower == "-" || lower.contains('`') || lower.contains('@') {
        return None;
    }
    // Tiny all-caps codes from a truncated read (live: "UH38") â€” real titles
    // are almost always longer once both halves join as "Artist - Song".
    let compact: String = t.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if compact.len() <= 4 && compact.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(t.to_string())
}

fn is_sane_title(s: &str) -> bool {
    sanitize_title(s).is_some()
}

/// Scan raw pool bytes for a plausible title: some `_CREATE_LOCALIZED_TEXT`
/// objects keep the text in a small pool block behind `+0x18` with no clear
/// header the generic probes recognize (live 0.0.16: blocks at
/// `0x26e4ceXXX`, ~0x30â€“0x40 stride). Longest printable UTF-8 run wins;
/// `sanitize_title` keeps binary junk from ever passing.
fn scan_title_bytes(bytes: &[u8]) -> Option<String> {
    let mut best: Option<String> = None;
    let mut i = 0;
    while i < bytes.len() {
        if !(0x20..0x7f).contains(&bytes[i]) && bytes[i] < 0x80 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < bytes.len() && ((0x20..0x7f).contains(&bytes[j]) || bytes[j] >= 0x80) {
            j += 1;
        }
        let run = &bytes[i..j];
        if (4..=96).contains(&run.len())
            && let Ok(s) = std::str::from_utf8(run)
            && let Some(t) = sanitize_title(s)
            && best.as_ref().is_none_or(|b| t.len() > b.len())
        {
            best = Some(t);
        }
        i = j;
    }
    best
}

/// Live dump layout of the small pool block behind a LocalizedText `+0x18`
/// (Don Da Da / 1593A, 0.0.16): `{shared_ptr, 1, per_object_ptr, 0, â€¦, label_hash}`.
/// The printable title is not inline â€” it sits behind `per_object` at `+0x10`.
fn pool_block_per_object(bytes: &[u8]) -> Option<u64> {
    if bytes.len() < 0x18 {
        return None;
    }
    let ptr = u64::from_le_bytes(bytes[0x10..0x18].try_into().ok()?);
    (ptr != 0).then_some(ptr)
}

/// Read a title from a pool per-object pointer (C string, managed, or raw bytes).
fn title_at_ptr(p: u64) -> Option<String> {
    use crate::mem::read_bytes;
    if p == 0 || !string_ptr_ok(p) {
        return None;
    }
    // Packed tables put the label as the first NUL-terminated C string.
    read_cstr(p).or_else(|| {
        let bytes = read_bytes(p, 0x80)?;
        decode_title_bytes(&bytes).or_else(|| scan_title_bytes(&bytes))
    })
}

/// Try each probe lazily and keep the first string that passes `sanitize_title`.
/// Earlier probes often return `@ZMn`-style stubs; the pool per-object path
/// holds the real name (live: YOUNG NUDY / Don Da Da).
fn first_sane_probe(probes: &[&dyn Fn() -> Option<String>]) -> Option<String> {
    probes.iter().find_map(|f| f().and_then(|s| sanitize_title(&s)))
}

/// The `+0x18` pool-block layout: both the `_TEXT_LABEL_TO_STRING` return
/// and the `_CREATE_LOCALIZED_TEXT` object can point at a small block whose
/// `+0x10` per-object pointer holds the real text (live: 1593A/S for
/// Young Nudy / Don Da Da). Fall back to scanning the block itself.
fn pool_block_title(obj: u64) -> Option<String> {
    use crate::mem::{ptr_ok, read, read_bytes};
    if !ptr_ok(obj) {
        return None;
    }
    let p = read::<u64>(obj + 0x18).filter(|&p| p != 0 && ptr_ok(p))?;
    let bytes = read_bytes(p, 0x80)?;
    if let Some(inner) = pool_block_per_object(&bytes).and_then(title_at_ptr) {
        return Some(inner);
    }
    // Some blocks also stash a secondary pointer around +0x20 / +0x48.
    for off in [0x20usize, 0x48] {
        if bytes.len() >= off + 8 {
            let q = u64::from_le_bytes(bytes[off..off + 8].try_into().ok()?);
            if let Some(s) = title_at_ptr(q) {
                return Some(s);
            }
        }
    }
    scan_title_bytes(&bytes)
}

/// Decode raw bytes as a radio title (UTF-8 or UTF-16LE, GXT scrubbed).
fn decode_title_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    if let Some(end) = bytes.iter().position(|&b| b == 0).filter(|&e| (2..=0x7f).contains(&e))
        && let Ok(s) = std::str::from_utf8(&bytes[..end])
        && let Some(t) = sanitize_title(&scrub_gxt(s))
    {
        return Some(t);
    }
    // UTF-16LE (LocalizedText / some managed strings).
    let u16s: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .take(64)
        .collect();
    if u16s.len() >= 2
        && let Ok(s) = String::from_utf16(&u16s)
        && let Some(t) = sanitize_title(&scrub_gxt(&s))
    {
        return Some(t);
    }
    None
}

/// Copy a managed script string into a buffer via `_STRING_TO_TEXT_LABEL`, then
/// fall back to probing the pointer as UTF-8 / UTF-16 / atString-like layouts.
fn managed_string_to_text(managed: u64) -> Option<String> {
    use crate::mem::{ptr_ok, read, read_bytes};
    use crate::scriptthread::native;
    if !ptr_ok(managed) {
        return None;
    }
    // Fixed buffer in .bss â€” some natives dislike transient stack dest pointers.
    static DEST: Mutex<[u8; 96]> = Mutex::new([0; 96]);
    {
        let mut buf = DEST.lock().unwrap_or_else(|p| p.into_inner());
        buf.fill(0);
        match native(
            _STRING_TO_TEXT_LABEL,
            &[managed, buf.as_mut_ptr() as u64, 64],
        ) {
            Some(_) => {
                if let Some(s) = decode_title_bytes(&buf[..]) {
                    return Some(s);
                }
            }
            None => {
                static ONCE: AtomicBool = AtomicBool::new(false);
                if !ONCE.swap(true, Ordering::Relaxed) {
                    crate::log!("radio: _STRING_TO_TEXT_LABEL handler missing");
                }
            }
        }
    }
    // Direct probe of the managed object.
    if let Some(bytes) = read_bytes(managed, 0x80)
        && let Some(s) = decode_title_bytes(&bytes)
    {
        return Some(s);
    }
    for off in [0u64, 0x08, 0x10, 0x18, 0x20, 0x28] {
        let Some(p) = read::<u64>(managed + off).filter(|&p| ptr_ok(p)) else { continue };
        if let Some(bytes) = read_bytes(p, 0x80)
            && let Some(s) = decode_title_bytes(&bytes)
        {
            return Some(s);
        }
        // (ptr, len) pair: len as u32/u16 beside the pointer.
        for len_off in [off + 8, off + 0x10] {
            let len = read::<u32>(managed + len_off).unwrap_or(0) as usize;
            if (2..=0x100).contains(&len)
                && let Some(bytes) = read_bytes(p, len.min(0x100))
                && let Some(s) = decode_title_bytes(&bytes)
            {
                return Some(s);
            }
        }
    }
    None
}

/// Read a script-string / LocalizedText object using safe memory reads only.
/// Never passes guessed sub-fields into `_STRING_TO_TEXT_LABEL`, which expects
/// a real managed string handle and can fault on arbitrary struct pointers.
fn read_script_string(obj: u64) -> Option<String> {
    use crate::mem::{ptr_ok, read, read_bytes};
    if !ptr_ok(obj) {
        return None;
    }
    let try_at = |base: u64| -> Option<String> {
        if !ptr_ok(base) {
            return None;
        }
        if let Some(bytes) = read_bytes(base, 0x80)
            && let Some(s) = decode_title_bytes(&bytes)
        {
            return Some(s);
        }
        let buf = read::<u64>(base + 0x20).filter(|&p| ptr_ok(p))?;
        let len = read::<u32>(buf + 8).unwrap_or(0) as usize;
        if !(1..=0x800).contains(&len) {
            return None;
        }
        let bytes = read_bytes(buf + 0x28, len.min(0x200))?;
        decode_title_bytes(&bytes)
    };
    try_at(obj)
        .or_else(|| read::<u64>(obj + 0x18).and_then(try_at))
        .or_else(|| read::<u64>(obj + 0x08).and_then(try_at))
        .or_else(|| read::<u64>(obj + 0x20).and_then(try_at))
        .or_else(|| {
            for off in [0x08u64, 0x10, 0x18, 0x20, 0x28, 0x30] {
                let Some(p) = read::<u64>(obj + off).filter(|&p| ptr_ok(p)) else { continue };
                if let Some(bytes) = read_bytes(p, 0x80)
                    && let Some(s) = decode_title_bytes(&bytes)
                {
                    return Some(s);
                }
            }
            None
        })
}


/// Turn a text-label hash into the game's localized string. Successes cache
/// forever; **failures are retryable** â€” the game streams a song's text with
/// its schedule block, so a label that reads as unreadable before the song
/// plays often resolves once it becomes current. A failed attempt only
/// suppresses re-tries for `retry_after` (live proof: playing a whole saved
/// list with the old permanent failure cache titled just 2 of ~15 songs; the
/// rest had been pre-poisoned by the schedule scan while still queued).
static LABEL_FAILED: std::sync::OnceLock<Mutex<HashMap<u32, (std::time::Instant, u32)>>> = std::sync::OnceLock::new();

fn label_failed() -> &'static Mutex<HashMap<u32, (std::time::Instant, u32)>> {
    LABEL_FAILED.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The current song's text is loaded by definition (its label ids came from
/// the entity natives), so re-attempt aggressively when it is playing.
fn resolve_label_current(hash: u32) -> Option<String> {
    resolve_label_retrying(hash, Duration::from_secs(2))
}

/// Any-label resolve (schedule scan, catalog learning): retry failures
/// on a slower cadence so poisoned-by-streaming labels come back.
fn resolve_label(hash: u32) -> Option<String> {
    resolve_label_retrying(hash, Duration::from_secs(30))
}

fn resolve_label_retrying(hash: u32, retry_after: Duration) -> Option<String> {
    if hash == 0 {
        return None;
    }
    // A play past its wall-clock budget stops resolving labels right here.
    if play_time_up() {
        return None;
    }
    {
        let cache = label_cache().lock().unwrap_or_else(|p| p.into_inner());
        if let Some(s) = cache.get(&hash) {
            return (!s.is_empty()).then(|| s.clone());
        }
    }
    {
        let map = names();
        if let Some(n) = map.get(&hash).or_else(|| map.get(&aud_hash(hash))) {
            label_cache().lock().unwrap_or_else(|p| p.into_inner()).insert(hash, n.clone());
            return Some(n.clone());
        }
    }
    let attempts = {
        let failed = label_failed().lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, _)) = failed.get(&hash)
            && at.elapsed() < retry_after
        {
            return None;
        }
        failed.get(&hash).map_or(0, |&(_, n)| n)
    };
    let text = crate::scriptthread::call(move || {
        use crate::scriptthread::native;
        // Only the first couple of attempts per label log their failure
        // detail; retries are quiet until one of them succeeds.
        let verbose = false;
        let exists = native(DOES_TEXT_LABEL_EXIST, &[u64::from(hash)]).is_some_and(|r| r[0] & 0xff != 0);
        // Prefer `%dA`/`%dS` â†’ TEXT_LABEL_TO_STRING: CREATE_LOCALIZED_TEXT's
        // object layout was mis-read as junk (`` `Ô± ``) and poisoned Saved titles.
        if let Some(name) = index_label_name(hash) {
            // Label names like "1515A" / "15100S" need a NUL-terminated buffer.
            let mut buf = [0u8; 24];
            let nb = name.as_bytes();
            if nb.len() < buf.len() {
                buf[..nb.len()].copy_from_slice(nb);
                if let Some(r) = native(_TEXT_LABEL_TO_STRING, &[buf.as_ptr() as u64, 64]) {
                    // Pool per-object first: lazy probes stop at the first sane title and
                    // avoid invoking `_STRING_TO_TEXT_LABEL` unless safe memory reads miss.
                    if let Some(s) = first_sane_probe(&[
                        &|| pool_block_title(r[0]),
                        &|| read_cstr(r[0]),
                        &|| read_script_string(r[0]),
                        &|| managed_string_to_text(r[0]),
                    ]) {
                        crate::log!("radio: label {hash:08x} -> {s} (text-label {name})");
                        return Some(s);
                    }
                    if verbose {
                        crate::log!(
                            "radio: label {hash:08x} text-label {name} returned {:x} unreadable",
                            r[0]
                        );
                    }
                } else if verbose {
                    crate::log!("radio: label {hash:08x} text-label {name} native miss");
                }
            }
        }
        if let Some(obj) = native(_CREATE_LOCALIZED_TEXT, &[0, u64::from(hash), 0]).map(|r| r[0]).filter(|&o| o != 0) {
            let empty = native(_IS_LOCALIZED_TEXT_EMPTY, &[obj]).is_some_and(|r| r[0] & 0xff != 0);
            if !empty {
                let mut rejected = None;
                let mut try_probe = |val: Option<String>| -> Option<String> {
                    let raw = val?;
                    match sanitize_title(&raw) {
                        Some(s) => Some(s),
                        None => {
                            if rejected.is_none() {
                                rejected = Some(raw);
                            }
                            None
                        }
                    }
                };
                if let Some(s) = try_probe(pool_block_title(obj))
                    .or_else(|| try_probe(read_cstr(obj)))
                    .or_else(|| try_probe(read_script_string(obj)))
                {
                    crate::log!("radio: label {hash:08x} -> {s} (localized{})", if attempts > 0 { ", retried" } else { "" });
                    return Some(s);
                }
                if verbose && let Some(probe) = rejected {
                    crate::log!("radio: label {hash:08x} localized junk rejected ({probe:?})");
                }
            } else if verbose {
                crate::log!("radio: label {hash:08x} create empty (exists={exists})");
            }
        } else if verbose {
            crate::log!("radio: label {hash:08x} create failed (exists={exists})");
        }
        None
    })
    .flatten()
    .and_then(|s| sanitize_title(&s));
    match text {
        Some(s) => {
            label_cache().lock().unwrap_or_else(|p| p.into_inner()).insert(hash, s.clone());
            label_failed().lock().unwrap_or_else(|p| p.into_inner()).remove(&hash);
            Some(s)
        }
        None => {
            // Retryable failure: remember when, never poison the success cache.
            label_failed()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(hash, (std::time::Instant::now(), attempts + 1));
            None
        }
    }
}

fn parse_names(text: &str) -> HashMap<u32, String> {
    text.lines()
        .filter_map(|l| {
            let (h, n) = l.split_once(' ')?;
            Some((u32::from_str_radix(h.trim().trim_start_matches("0x"), 16).ok()?, n.trim().to_string()))
        })
        .collect()
}

fn station_names(text: &str) -> HashMap<u32, String> {
    let mut map = parse_names(text);
    for (h, name) in map.clone() {
        map.entry(aud_hash(h)).or_insert(name);
    }
    map
}

fn names_map() -> &'static HashMap<u32, String> {
    static NAMES: std::sync::OnceLock<HashMap<u32, String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let mut map = station_names(&crate::props::data_text("radio_stations.txt").unwrap_or_default());
        map.extend(parse_names(&crate::props::data_text("radio_names.txt").unwrap_or_default()));
        map
    })
}

fn names() -> HashMap<u32, String> {
    names_map().clone()
}

/// Audio metadata is keyed on the low 29 bits of a sound-name hash.
const AUDIO_HASH_MASK: u32 = 0x1fff_ffff;

fn aud_hash(t: u32) -> u32 {
    t & AUDIO_HASH_MASK
}

fn same_track(a: u32, b: u32) -> bool {
    a == b || aud_hash(a) == aud_hash(b)
}

/// Whether the names file knows a track id, in either hash form. Used on the
/// script thread every second or so: no allocation, no clone.
fn names_has(t: u32) -> bool {
    let m = names_map();
    m.contains_key(&t) || m.contains_key(&aud_hash(t))
}

fn label_for(hash: u32) -> String {
    let map = names_map();
    if let Some(n) = map.get(&hash).or_else(|| map.get(&aud_hash(hash))) {
        return n.clone();
    }
    if let Some((_, l)) = STATIONS.lock().unwrap_or_else(|p| p.into_inner()).iter().find(|(h, _)| *h == hash) {
        return l.clone();
    }
    format!("{hash:08x}")
}

fn mmss(t: f32) -> String {
    format!("{}:{:02}", (t.max(0.0) / 60.0) as u32, (t.max(0.0) % 60.0) as u32)
}

/// The tuned station's key hash, read on the game script thread.
fn with_station<R: Send + 'static>(f: impl FnOnce(u32) -> Option<R> + Send + 'static) -> Option<R> {
    crate::scriptthread::call(move || {
        use crate::scriptthread::native;
        let tuned = || {
            if let Some(r) = native(_GET_PLAYER_RADIO_STATION_HASH, &[]) && r[0] != 0 {
                return Some(r[0] as u32);
            }
            let i = native(GET_PLAYER_RADIO_STATION_INDEX, &[])?[0] as u32 as i32;
            if (0..0xff).contains(&i) {
                return native(GET_RADIO_STATION_NAME, &[i as u64]).filter(|r| r[0] != 0).map(|r| r[0] as u32);
            }
            None
        };
        tuned().and_then(f)
    })
    .flatten()
}

fn enumerate_stations() -> Vec<(u32, String)> {
    crate::scriptthread::call(move || {
        use crate::scriptthread::native;
        let n = native(GET_NUM_UNLOCKED_RADIO_STATIONS, &[])?[0] as u32 as usize;
        Some(
            (0..n)
                .filter_map(|i| {
                    let h = native(GET_RADIO_STATION_NAME, &[i as u64]).filter(|r| r[0] != 0)?[0] as u32;
                    Some((h, format!("{} {}", tr("Station"), i + 1)))
                })
                .collect(),
        )
    })
    .flatten()
    .unwrap_or_default()
}

/// Remember a live track so Find Song can resolve catalog ids to type-0x0F.
fn note_heard(station: u32, name: u32, sound: u32) {
    if name == 0 {
        return;
    }
    push_track_history(station, name);
    if sound != 0 {
        remember_alias(name, sound);
    }
    let key = label_key(&track_name(name));
    let mut v = HEARD.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(e) = v.iter_mut().find(|e| same_track(e.name, name)) {
        e.station = station;
        if sound != 0 {
            e.sound = sound;
        }
        if !key.is_empty() && !key.starts_with("track ") {
            e.label_key = key;
        }
        return;
    }
    v.push(Heard {
        station,
        name,
        sound,
        label_key: key,
    });
    const CAP: usize = 128;
    if v.len() > CAP {
        let drop = v.len() - CAP;
        v.drain(0..drop);
    }
}

fn push_track_history(station: u32, track: u32) {
    if station == 0 || track == 0 {
        return;
    }
    let mut hist = TRACK_HIST.lock().unwrap_or_else(|p| p.into_inner());
    if hist
        .last()
        .is_some_and(|(s, t)| same_station(*s, station) && same_track(*t, track))
    {
        return;
    }
    hist.push((station, track));
    const CAP: usize = 48;
    if hist.len() > CAP {
        let drop = hist.len() - CAP;
        hist.drain(0..drop);
    }
}

/// Prior live track on this station (skips the current id).
fn previous_heard_track(station: u32, current: Option<u32>) -> Option<u32> {
    let hist = TRACK_HIST.lock().unwrap_or_else(|p| p.into_inner());
    hist.iter()
        .rev()
        .filter(|(s, t)| same_station(*s, station) && current.is_none_or(|c| !same_track(c, *t)))
        .map(|(_, t)| *t)
        .next()
}

fn hashes_for_label_key(key: &str) -> Vec<u32> {
    if key.is_empty() || key.starts_with("track ") {
        return Vec::new();
    }
    names_map()
        .iter()
        .filter(|(_, n)| label_key(n) == key)
        .map(|(h, _)| *h)
        .collect()
}

/// Every hash form that might unlock type 0x0F for this Find Song / Saved play:
/// catalog id, 29-bit, soundHash, Saved slots, session-heard tracks, and every
/// `radio_names.txt` id that shares the display label.
fn play_hashes(track: u32, label: &str) -> Vec<u32> {
    let mut v = force_hashes(track);
    let push = |out: &mut Vec<u32>, h: u32| {
        if h != 0 && !out.iter().any(|&x| same_track(x, h)) {
            out.push(h);
        }
    };
    // Catalog joaat("RHYNO") â†” live capture, once learned.
    if let Some(a) = alias_of(track) {
        push(&mut v, a);
    }
    let mut keys = Vec::new();
    for s in [label, track_name(track).as_str()] {
        let k = label_key(s);
        if !k.is_empty() && !keys.contains(&k) {
            keys.push(k);
        }
    }
    let saved_rows: Vec<(u32, String)> = SAVED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .flatten()
        .map(|(_, t, title)| (*t, title.clone()))
        .collect();
    for (t, title) in saved_rows {
        let saved_label = if is_sane_title(&title) {
            title
        } else {
            track_name_files(t)
        };
        if same_track(t, track)
            || alias_of(t).is_some_and(|a| same_track(a, track))
            || keys.iter().any(|k| labels_overlap(k, &saved_label))
        {
            push(&mut v, t);
            if let Some(a) = alias_of(t) {
                push(&mut v, a);
            }
        }
    }
    for e in HEARD.lock().unwrap_or_else(|p| p.into_inner()).iter() {
        if same_track(e.name, track)
            || (e.sound != 0 && same_track(e.sound, track))
            || alias_of(e.name).is_some_and(|a| same_track(a, track))
            || keys.iter().any(|k| !e.label_key.is_empty() && labels_overlap(k, &e.label_key))
        {
            push(&mut v, e.name);
            push(&mut v, e.sound);
            if let Some(a) = alias_of(e.name) {
                push(&mut v, a);
            }
        }
    }
    for k in &keys {
        for h in hashes_for_label_key(k) {
            push(&mut v, h);
            if let Some(a) = alias_of(h) {
                push(&mut v, a);
            }
        }
        // Token overlap against radio_names when exact label_key miss (artist/song order).
        for (h, name) in names_map() {
            if labels_overlap(k, name) {
                push(&mut v, *h);
                if let Some(a) = alias_of(*h) {
                    push(&mut v, a);
                }
            }
        }
        // Live title cache: Find Song "Xanny Family - Future" â†’ live 31721604.
        let cached: Vec<(u32, String)> = live_titles()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .map(|(&h, t)| (h, t.clone()))
            .collect();
        for (live, title) in cached {
            if labels_overlap(k, &title) {
                push(&mut v, live);
                if let Some(a) = alias_of(live) {
                    push(&mut v, a);
                }
            }
        }
    }
    crate::log!(
        "radio: play hashes [{}] label={label}",
        v.iter().map(|h| format!("{h:08x}")).collect::<Vec<_>>().join(" ")
    );
    v
}

/// Reads the radio once. Cheap; called about once a second while the menu is open.
pub fn refresh() {
    refresh_ex(true);
}

/// Snapshot + title learn. `scan` runs the schedule window harvest â€” skip it on
/// the play-job success path: those label resolves are `scriptthread::call`-
/// bound (5 s each) and were what left "still starting the previous song"
/// stuck after a live land (0.0.16 Don Da Da / e0779562).
fn refresh_ex(scan: bool) {
    let state = with_station(|h| {
        use crate::mem::read;
        use crate::scriptthread::native;
        let track = native(GET_CURRENT_TRACK_SOUND_NAME, &[u64::from(h)]).filter(|r| r[0] != 0).map(|r| r[0] as u32);
        let time = f32::from_bits(native(_GET_CURRENT_TRACK_TIME, &[u64::from(h)]).map_or(0, |r| r[0] as u32));
        let dur = f32::from_bits(native(_GET_CURRENT_TRACK_DURATION, &[u64::from(h)]).map_or(0, |r| r[0] as u32));
        let retuning = native(IS_RADIO_RETUNING, &[]).is_some_and(|r| r[0] & 0xff != 0);
        let sound = track.and_then(|t| {
            let obj = pool_lookup_on_thread(t, 0x0f)?;
            read::<u32>(obj + 0xc).filter(|&s| s != 0)
        });
        Some((h, track, time, dur, retuning, sound))
    });
    {
        let mut stations = STATIONS.lock().unwrap_or_else(|p| p.into_inner());
        if stations.is_empty() && state.is_some() {
            *stations = enumerate_stations();
        }
    }
    if let Some((h, Some(t), _, _, _, sound)) = state {
        note_heard(h, t, sound.unwrap_or(0));
        if let Some((artist, song)) = now_playing_labels() {
            let combined = format!("{artist} - {song}");
            if is_sane_title(&combined) {
                remember_live_title(Some(h), t, &combined);
            }
        } else if let Some(title) = live_title_of(t) {
            remember_live_title(Some(h), t, &title);
        } else if let Some(cat) = alias_of(t) {
            // Already linked catalogâ†”live: show the catalog title on Saved rows.
            let title = track_name_files(cat);
            if is_sane_title(&title) {
                remember_live_title(Some(h), t, &title);
            }
        }
    }
    let snap = state.map(|(h, track, time, dur, retuning, _)| Snapshot {
        station: Some((h, label_for(h))),
        track: track.map(|t| (t, time, dur)),
        retuning,
    });
    *SNAP.lock().unwrap_or_else(|p| p.into_inner()) = snap.unwrap_or_default();
    // Hold the loop target's pending arm while Repeat is on (session).
    maintain_repeat_pending();
    // Schedule scan: every queued entry pairs its live id with the song label
    // the game will show for it, so titles (and Find Song links) arrive before
    // a song is ever heard. Throttled; label resolves are budgeted inside.
    if scan
        && !play_busy()
        && let Some((h, Some(_), _, _, _, _)) = state
    {
        static SCAN_LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
        let due = {
            let mut last = SCAN_LAST.lock().unwrap_or_else(|p| p.into_inner());
            if last.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
                *last = Some(std::time::Instant::now());
                true
            } else {
                false
            }
        };
        if due {
            scan_station_schedule(h);
        }
    }
}

/// Row label: the tuned station, or that the radio is off.
pub fn station_line() -> String {
    let s = SNAP.lock().unwrap_or_else(|p| p.into_inner());
    match &s.station {
        None => tr("off").into(),
        Some((_, l)) if s.retuning => format!("{l} ({})", tr("retuning")),
        Some((_, l)) => l.clone(),
    }
}

/// Row label: artist and song for what is playing (titles from live cache / files).
/// Untitled airtime (hash-only / no sane Artist - Song) is ads/talk â€” show Intermission.
pub fn now_line() -> String {
    if crate::custom_radio::is_tuned() {
        return crate::custom_radio::now_playing().unwrap_or_else(|| tr("Custom Radio").into());
    }
    match SNAP.lock().unwrap_or_else(|p| p.into_inner()).track {
        Some((t, _, d)) if d > 0.1 => {
            let name = track_name(t);
            if is_sane_title(&name) {
                name
            } else {
                tr("Intermission").into()
            }
        }
        Some(_) => tr("between songs").into(),
        None => tr("off").into(),
    }
}

/// Row label: playhead and length of the current track.
pub fn duration_line() -> String {
    if crate::custom_radio::is_tuned() {
        return crate::custom_radio::duration_line();
    }
    match SNAP.lock().unwrap_or_else(|p| p.into_inner()).track {
        Some((_, t, d)) if d > 0.1 => format!("{} / {}", mmss(t), mmss(d)),
        Some(_) => tr("between songs").into(),
        None => tr("off").into(),
    }
}

pub fn on_line() -> &'static str {
    if POWER.load(Ordering::Relaxed) { tr("on") } else { tr("off") }
}

pub fn frozen_line() -> &'static str {
    if HOLD.lock().unwrap_or_else(|p| p.into_inner()).is_some() { tr("on") } else { tr("off") }
}

#[cfg(test)]
pub(crate) fn set_preview_now(station: Option<(&str, u32)>, track: Option<(u32, f32, f32)>) {
    let mut s = SNAP.lock().unwrap_or_else(|p| p.into_inner());
    s.station = station.map(|(name, hash)| (hash, name.to_string()));
    s.track = track;
    s.retuning = false;
}

/// Session-only loop: keep the same live track pending until turned off.
/// Default off; never written to settings.
static REPEAT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// `(station, live track)` held while Repeat is on.
static REPEAT_TARGET: Mutex<Option<(u32, u32)>> = Mutex::new(None);

pub fn repeat_on() -> bool {
    REPEAT.load(Ordering::Relaxed)
}

pub fn repeat_line() -> &'static str {
    if repeat_on() { tr("on") } else { tr("off") }
}

pub fn toggle_repeat() -> String {
    let on = !REPEAT.load(Ordering::Relaxed);
    REPEAT.store(on, Ordering::Relaxed);
    crate::custom_radio::set_repeat(on);
    if crate::custom_radio::is_tuned() {
        return if on { tr("repeat on").into() } else { tr("repeat off").into() };
    }
    if on {
        let target = {
            let s = SNAP.lock().unwrap_or_else(|p| p.into_inner());
            match (&s.station, &s.track) {
                (Some((st, _)), Some((t, _, d))) if *d > 0.1 => Some((*st, *t)),
                _ => None,
            }
        };
        *REPEAT_TARGET.lock().unwrap_or_else(|p| p.into_inner()) = target;
        if let Some((st, t)) = target {
            crate::log!("radio: repeat on (session) target {t:08x} @ {st:08x}");
            maintain_repeat_pending();
        } else {
            crate::log!("radio: repeat on (session); waiting for a play to lock the track");
        }
    } else {
        *REPEAT_TARGET.lock().unwrap_or_else(|p| p.into_inner()) = None;
        crate::log!("radio: repeat off");
    }
    format!("{}: {}", tr("Repeat"), if on { tr("on") } else { tr("off") })
}

fn no_station() -> String {
    tr("no station tuned; turn the radio on in a car").into()
}

/// Artist and song for what is playing, from the game's own text labels
/// (`_FIND_ENTITY_RADIO_*` on the vehicle radio first, then the ped).
fn now_playing_labels() -> Option<(String, String)> {
    let (a, s) = crate::scriptthread::call(|| {
        use crate::scriptthread::{PLAYER_PED_ID, native};
        let ped = native(PLAYER_PED_ID, &[]).filter(|r| r[0] != 0)?;
        let mut entities = Vec::new();
        // Vehicle audio owns the emitter while driving; ped alone often returns 0.
        if let Some(v) = native(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]).filter(|r| r[0] != 0) {
            entities.push([v[0], v[1]]);
        }
        entities.push([ped[0], ped[1]]);
        for e in entities {
            let a = native(_FIND_ENTITY_RADIO_ARTIST_TEXT, &[e[0], e[1]]).map_or(0, |r| r[0] as u32);
            let s = native(_FIND_ENTITY_RADIO_SONG_TEXT, &[e[0], e[1]]).map_or(0, |r| r[0] as u32);
            if a != 0 && s != 0 {
                return Some((a, s));
            }
        }
        Some((0u32, 0u32))
    })
    .flatten()?;
    {
        // Log-dedup for first-seen artist/song label pairs; capped so a long
        // session cannot grow it without bound.
        static SEEN: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
        let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
        if !seen.contains(&(a, s)) && seen.len() < 512 {
            seen.push((a, s));
            crate::log!("radio: artist label {a:08x}, song label {s:08x}");
        }
    }
    if a == 0 || s == 0 {
        return None;
    }
    // The current song's text is streamed in with it, so retry failures fast
    // here â€” a label the schedule scan could not read while the song was
    // still queued resolves once it actually plays.
    let artist = resolve_label_current(a)?;
    let song = resolve_label_current(s)?;
    Some((artist, song))
}

/// Match a live title to catalog rows on this station and remember catalogâ†”live.
fn learn_catalog_alias(station: u32, live: u32, title: &str) {
    let Some(title) = sanitize_title(title) else { return };
    set_heard_label(live, &title);
    for (st, catalog, name) in songs_rows() {
        if same_station(*st, station) && labels_overlap(&title, name) {
            remember_alias(*catalog, live);
            backfill_saved_title(live, name);
            return;
        }
    }
    for (h, name) in names_map() {
        if labels_overlap(&title, name) {
            remember_alias(*h, live);
            backfill_saved_title(live, name);
            return;
        }
    }
    backfill_saved_title(live, &title);
}

/// Fill empty / junk Saved Track titles when the live song matches a slot.
fn backfill_saved_title(track: u32, title: &str) {
    let Some(title) = sanitize_title(title) else { return };
    let mut saved = SAVED.lock().unwrap_or_else(|p| p.into_inner());
    for slot in saved.iter_mut() {
        if let Some((_, t, old)) = slot.as_mut()
            && same_track(*t, track)
            && (old.is_empty() || !is_sane_title(old))
        {
            crate::log!("radio: titled slot track {t:08x} -> {title}");
            *old = title.clone();
        }
    }
}

/// Reads the radio and says where it is (Enter on the Station and Now Playing
/// rows), with the artist and song when the player's names file has them.
pub fn report() -> String {
    refresh();
    let named = now_playing_labels();
    let s = SNAP.lock().unwrap_or_else(|p| p.into_inner());
    let base = match (&s.station, &s.track) {
        (Some((_, l)), Some((_, t, d))) if *d > 0.1 => format!("{l}: {} {}", tr("track at"), mmss(*t)),
        (Some((_, l)), _) => format!("{l}: {}", tr("between songs")),
        _ => return no_station(),
    };
    match named {
        Some((artist, song)) => format!("{base} â€” {artist} - {song}"),
        None => base,
    }
}

/// Seek helper: absolute seconds into the current track.
fn seek(target: f32) -> Result<String, String> {
    with_station(move |h| {
        use crate::scriptthread::native;
        let dur = f32::from_bits(native(_GET_CURRENT_TRACK_DURATION, &[u64::from(h)]).map_or(0, |r| r[0] as u32));
        if dur <= 0.1 {
            return None;
        }
        let t = target.clamp(0.0, (dur - 0.05).max(0.0));
        let ok = native(_SKIP_RADIO_CURRENT_TRACK_TO_TIME, &[u64::from(h), u64::from(t.to_bits())]).is_some_and(|r| r[0] & 0xff != 0);
        Some((ok, t))
    })
    .map(|(ok, t)| if ok { Ok(mmss(t)) } else { Err(tr("could not seek; the station may be frozen").into()) })
    .unwrap_or_else(|| Err(no_station()))
}

/// Restart the current track from the top.
pub fn restart() -> String {
    if crate::custom_radio::is_tuned() {
        return crate::custom_radio::restart();
    }
    match seek(0.0) {
        Ok(_) => tr("track from the top").into(),
        Err(e) => e,
    }
}

/// Jump forward or back inside the current track.
pub fn nudge(delta: f32) -> String {
    if crate::custom_radio::is_tuned() {
        return crate::custom_radio::nudge(delta);
    }
    let now = with_station(|h| {
        use crate::scriptthread::native;
        Some(f32::from_bits(native(_GET_CURRENT_TRACK_TIME, &[u64::from(h)]).map_or(0, |r| r[0] as u32)))
    });
    match now.map(|t| seek(t + delta)) {
        Some(Ok(at)) => format!("{} {}", tr("track at"), at),
        Some(Err(e)) => e,
        None => no_station(),
    }
}

/// Station clock step on this station only (`[station+0x3a8]`). Negative rewinds.
/// Do **not** use `SKIP_RADIO_FORWARD` for next-song â€” it adds a fixed ~300 s
/// step to every station and lands mid-track in the schedule.
fn station_clock(h: u32, sec: f32) -> bool {
    with_station(move |st| {
        use crate::scriptthread::native;
        if !same_station(st, h) {
            return Some(false);
        }
        Some(
            native(
                _SKIP_RADIO_STATION_FORWARD,
                &[u64::from(st), u64::from(sec.to_bits())],
            )
            .is_some_and(|r| r[0] & 0xff != 0),
        )
    })
    .unwrap_or(false)
}

fn track_clock(h: u32) -> Option<(Option<u32>, f32, f32)> {
    with_station(move |st| {
        use crate::scriptthread::native;
        if !same_station(st, h) {
            return None;
        }
        let track = native(GET_CURRENT_TRACK_SOUND_NAME, &[u64::from(st)])
            .filter(|r| r[0] != 0)
            .map(|r| r[0] as u32);
        let time = f32::from_bits(native(_GET_CURRENT_TRACK_TIME, &[u64::from(st)]).map_or(0, |r| r[0] as u32));
        let dur = f32::from_bits(native(_GET_CURRENT_TRACK_DURATION, &[u64::from(st)]).map_or(0, |r| r[0] as u32));
        Some((track, time, dur))
    })
}

fn track_remaining(h: u32) -> f32 {
    with_station(move |st| {
        use crate::scriptthread::native;
        if !same_station(st, h) {
            return None;
        }
        Some(f32::from_bits(
            native(_GET_CURRENT_TRACK_TIME_REMAINING, &[u64::from(st)]).map_or(0, |r| r[0] as u32),
        ))
    })
    .unwrap_or(0.0)
}

/// After a boundary jump, wait for the new track object then pin it at 0:00.
fn settle_track_start(h: u32, before: Option<u32>) {
    for i in 0..12 {
        if i != 0 && !crate::nap(Duration::from_millis(50)) {
            return;
        }
        let Some((track, time, dur)) = track_clock(h) else {
            continue;
        };
        // Seek once we have a track with a real duration (DJ stubs often fail).
        if dur > 0.5 {
            let _ = with_station(move |st| {
                use crate::scriptthread::native;
                if !same_station(st, h) {
                    return Some(false);
                }
                Some(
                    native(
                        _SKIP_RADIO_CURRENT_TRACK_TO_TIME,
                        &[u64::from(st), u64::from(0.0f32.to_bits())],
                    )
                    .is_some_and(|r| r[0] & 0xff != 0),
                )
            });
        }
        let changed = match (before, track) {
            (Some(a), Some(b)) => !same_track(a, b),
            (None, Some(_)) => true,
            _ => false,
        };
        // Near the top, or we never left the old id (seek-only restart case).
        if time < 1.5 && (changed || i >= 3) {
            crate::log!(
                "radio: settle start i={i} now={track:08x?} time={time:.2}s dur={dur:.2}s changed={changed}"
            );
            return;
        }
    }
}

/// Next song on this station: skip past the **end** of the current track, then
/// seek the new one to 0. Retries a few times to step over DJ/ads when named.
pub fn skip_song() -> String {
    if crate::custom_radio::is_tuned() {
        return crate::custom_radio::next_track();
    }
    if play_busy() {
        return tr("still starting the previous song").into();
    }
    release_hold();
    let Some(h) = with_station(|st| Some(st)) else {
        return no_station();
    };
    let before = track_clock(h).and_then(|(t, _, _)| t);
    let mut ok_any = false;
    for attempt in 0..4 {
        let rem = track_remaining(h);
        let jump = if rem.is_finite() && rem > 0.05 {
            (rem + 0.35).clamp(0.5, 600.0)
        } else {
            5.0
        };
        let ok = station_clock(h, jump);
        ok_any |= ok;
        crate::log!("radio: skip next attempt={attempt} rem={rem:.2}s jump={jump:.2}s ok={ok} before={before:08x?}");
        if !ok {
            break;
        }
        settle_track_start(h, before);
        let now = track_clock(h).and_then(|(t, _, _)| t);
        // Prefer landing on a titled track; otherwise one more boundary.
        if now.is_some_and(|t| names_has(t)) {
            break;
        }
        if now.is_some_and(|t| before.is_none_or(|b| !same_track(b, t))) && attempt >= 1 {
            break;
        }
    }
    // The skip moved the broadcast: harvest the new schedule window right
    // away so everything skipped over lands in Find Song's playable list.
    let _ = scan_station_schedule(h);
    refresh();
    if ok_any {
        tr("skipping forward").into()
    } else {
        tr("could not seek; the station may be frozen").into()
    }
}

/// Previous song: live negative station-clock only restarts the current track
/// (confirmed on 1.0.2.1 â€” `-time` / `-120` leave the same sound-name at 0:00).
/// Play the prior heard track on this station via the same pending path as Saved.
pub fn skip_song_back() -> String {
    if crate::custom_radio::is_tuned() {
        return crate::custom_radio::prev_track();
    }
    if play_busy() {
        return tr("still starting the previous song").into();
    }
    release_hold();
    let Some(h) = with_station(|st| Some(st)) else {
        return no_station();
    };
    let before = track_clock(h).and_then(|(t, _, _)| t);
    // Ensure the current song is in history before we look behind it.
    if let Some(t) = before {
        push_track_history(h, t);
    }
    let Some(prev) = previous_heard_track(h, before) else {
        crate::log!("radio: skip back no history before={before:08x?}");
        return tr("no previous song heard on this station yet").into();
    };
    let label = track_name(prev);
    crate::log!("radio: skip back before={before:08x?} -> {prev:08x} ({label})");
    let hashes = play_hashes(prev, &label);
    let landed = force_track(h, prev, &hashes);
    unlock_station(h);
    let _ = scan_station_schedule(h);
    refresh();
    if landed.is_some() || playing_any(h, &hashes) {
        format!("{} {label}", tr("playing"))
    } else {
        tr("could not start the previous song").into()
    }
}

/// One press of the game's own wheel control, on the script thread. Three
/// next-frame injections so a dropped frame cannot eat the press, then one
/// short settle: the caller reads the tuned station right after anyway.
fn press(hash: u64) {
    for _ in 0..3 {
        let _ = crate::scriptthread::call(move || {
            use crate::scriptthread::native;
            native(ENABLE_CONTROL_ACTION, &[0, hash, 1]);
            native(SET_CONTROL_VALUE_NEXT_FRAME, &[0, hash, u64::from(1.0f32.to_bits())]);
        });
        if !crate::nap(Duration::from_millis(16)) {
            return;
        }
    }
    let _ = crate::nap(Duration::from_millis(50));
}

/// Station keys compare on the full hash; the audio system's 29-bit form also
/// matches, in case a stored key arrives masked.
fn same_station(a: u32, b: u32) -> bool {
    a == b || aud_hash(a) == aud_hash(b)
}

fn wheel() -> Vec<(u32, String)> {
    let mut st = STATIONS.lock().unwrap_or_else(|p| p.into_inner());
    if st.is_empty() {
        *st = enumerate_stations();
    }
    st.clone()
}

/// Player ped handle, plus the vehicle they are using when there is one
/// (vehicle first â€” car radio is the usual listener).
fn radio_entities() -> Vec<[u64; 2]> {
    crate::scriptthread::call(|| {
        use crate::scriptthread::{PLAYER_PED_ID, native};
        let ped = native(PLAYER_PED_ID, &[]).filter(|r| r[0] != 0).map(|r| [r[0], r[1]])?;
        let mut out = Vec::with_capacity(2);
        if let Some(v) = native(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]).filter(|r| r[0] != 0) {
            out.push([v[0], v[1]]);
        }
        out.push(ped);
        Some(out)
    })
    .flatten()
    .unwrap_or_default()
}

/// Live logs: `_CHANGE_ENTITY_RADIO_STATION(stationHash)` always returns 0 â€”
/// arg1 is looked up as type `0x36` and station keys are not in that pool (Kerosene:
/// genre-like list). Tune the active listener audio the same way the native's
/// success path does, but pass the station object from `0x9c9040` directly.
///
/// In a vehicle that is the vehicle audio entity. On foot with Clef earbuds /
/// headphones, `0x0183_B4C0` on the ped (type byte 3) resolves to the same
/// player radio emitter `_GET_PLAYER_RADIO_STATION_HASH` reads â€” so Next /
/// Previous Station must use the ped when there is no vehicle.
fn set_station_engine(station: u32) -> bool {
    crate::scriptthread::call(move || {
        use crate::mem::read;
        use crate::scriptthread::{PLAYER_PED_ID, game_base, native};
        let base = game_base();
        if base == 0 {
            return Some(false);
        }
        let ped = native(PLAYER_PED_ID, &[]).filter(|r| r[0] != 0)?;
        let veh = native(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]).filter(|r| r[0] != 0);
        // Car radio when seated; otherwise the ped / headphones emitter.
        let entity = veh.unwrap_or(ped);
        let via = if veh.is_some() { "vehicle" } else { "ped" };
        let _ = native(_TURN_ENTITY_RADIO_ON, &[entity[0], entity[1], 1]);
        let _ = native(_TURN_PLAYER_RADIO_ON, &[1]);

        // CPhysical from the script handle (same prelude CHANGE_ENTITY uses).
        let mut handle = [entity[0], entity[1]];
        let resolve: unsafe extern "system" fn(*mut [u64; 2]) -> u64 = unsafe { std::mem::transmute(base + 0x0035_0170) };
        let physical = unsafe { resolve(&mut handle) };
        let audio_from_entity = if physical != 0 {
            let audio_fn: unsafe extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(base + 0x0183_B4C0) };
            unsafe { audio_fn(physical) }
        } else {
            0
        };
        let mgr = read::<u64>(base + RADIO_MANAGER_RVA).filter(|&m| m != 0)?;
        // Same getter GET_PLAYER_RADIO_STATION_HASH uses: portable emitter when
        // headphones radio-on (+0x3D7), else the player's vehicle radio slot.
        let audio_from_player = {
            let player_audio: unsafe extern "system" fn(u64) -> u64 =
                unsafe { std::mem::transmute(base + 0x04FD_4560) };
            unsafe { player_audio(mgr) }
        };
        let audio = if audio_from_entity != 0 {
            audio_from_entity
        } else if audio_from_player != 0 {
            audio_from_player
        } else {
            crate::log!("radio: set_station engine â€” no {via} audio (physical={physical:x})");
            return Some(false);
        };
        let by_hash: unsafe extern "system" fn(u64, u32) -> u64 = unsafe { std::mem::transmute(base + STATION_BY_HASH_RVA) };
        let station_obj = unsafe { by_hash(mgr, station) };
        if station_obj == 0 {
            crate::log!("radio: set_station engine â€” 0x9c9040 missed {station:08x}");
            return Some(false);
        }

        // Message blob matching 0x2432760's layout; 0x173bd90 replaces msgid -1.
        #[repr(C)]
        struct Msg {
            station: u64,
            msgid: u32,
            field_c: u32,
            field_10: u32,
            flag_a: u8,
            flag_b: u8,
            _pad: [u8; 2],
        }
        let mut msg = Msg {
            station: station_obj,
            msgid: 0xffff_ffff,
            field_c: 0,
            field_10: 8,
            flag_a: 0,
            flag_b: 1,
            _pad: [0; 2],
        };
        let apply: unsafe extern "system" fn(u64, *mut Msg, u8) -> () = unsafe { std::mem::transmute(base + 0x0173_BD90) };
        unsafe { apply(audio, &mut msg, 0) };
        crate::log!(
            "radio: set_station engine via={via} audio={audio:x} (entity={audio_from_entity:x} player={audio_from_player:x}) station_obj={station_obj:x} hash={station:08x}"
        );
        Some(true)
    })
    .flatten()
    .unwrap_or(false)
}

/// Tune the player's radio to `station`. Prefers the listener-audio engine path
/// (vehicle in-car, ped / headphones on foot); `_CHANGE_ENTITY_RADIO_STATION`
/// is kept as a long-shot (genre-list arg).
fn set_station(station: u32) -> bool {
    release_hold();
    let _ = crate::scriptthread::cmd(_TURN_PLAYER_RADIO_ON, &[1]);
    POWER.store(true, Ordering::Relaxed);
    if with_station(|h| Some(h)).is_some_and(|h| same_station(h, station)) {
        return true;
    }
    if radio_entities().is_empty() {
        crate::log!("radio: set_station {station:08x} â€” no ped handle");
        return false;
    }
    // Engine apply can return true without the listener hash changing â€” still
    // fall through to CHANGE / longer poll / PAD (see tune_to).
    let engine_ok = set_station_engine(station);
    let wait_land = |steps: usize| -> bool {
        for i in 0..steps {
            if with_station(|h| Some(h)).is_some_and(|h| same_station(h, station)) {
                return true;
            }
            if play_time_up() {
                return false;
            }
            let retuning = crate::scriptthread::cmd(IS_RADIO_RETUNING, &[]).is_some_and(|r| r[0] & 0xff != 0);
            if i == 0 || retuning {
                let _ = (); // keep polling through the retune window
            }
            if !crate::nap(Duration::from_millis(80)) {
                break;
            }
        }
        with_station(|h| Some(h)).is_some_and(|h| same_station(h, station))
    };
    if wait_land(12) {
        crate::log!("radio: set_station {station:08x} landed (engine_ok={engine_ok})");
        return true;
    }
    let ents = radio_entities();
    let _ = crate::scriptthread::call(move || {
        use crate::scriptthread::native;
        for e in &ents {
            let _ = native(_TURN_ENTITY_RADIO_ON, &[e[0], e[1], 1]);
            let r = native(_CHANGE_ENTITY_RADIO_STATION, &[e[0], e[1], u64::from(station), 1, 0]);
            crate::log!(
                "radio: CHANGE_ENTITY_RADIO fallback entity={:x} station={station:08x} -> {:?}",
                e[0],
                r.map(|r| r[0] & 0xff)
            );
        }
        Some(())
    });
    if wait_land(15) {
        crate::log!("radio: set_station {station:08x} landed after CHANGE (engine_ok={engine_ok})");
        return true;
    }
    crate::log!("radio: set_station {station:08x} engine_ok={engine_ok} landed=false");
    false
}

/// Tune to `target` by station hash. Falls back to wheel PAD presses only if
/// the entity setter did not land.
fn tune_to(target: u32) -> bool {
    if with_station(|h| Some(h)).is_some_and(|h| same_station(h, target)) {
        return true;
    }
    // Two engine/CHANGE attempts â€” the first apply often races a retune window.
    if set_station(target) || set_station(target) {
        return true;
    }
    let wheel = wheel();
    let n = wheel.len();
    if n == 0 {
        return false;
    }
    if !wheel.iter().any(|(h, _)| same_station(*h, target)) {
        crate::log!("radio: tune_to {target:08x} not on unlocked wheel ({n} stations)");
        return false;
    }
    // Radio may still look "off" after a failed engine apply; nudge once so PAD
    // has a current index to walk from.
    let cur = match with_station(|h| Some(h)) {
        Some(h) => h,
        None => {
            let (first, _) = wheel[0];
            let _ = set_station(first);
            match with_station(|h| Some(h)) {
                Some(h) => h,
                None => {
                    crate::log!("radio: tune_to {target:08x} â€” no listener hash for PAD");
                    return false;
                }
            }
        }
    };
    if same_station(cur, target) {
        return true;
    }
    let idx = |h: u32| wheel.iter().position(|(w, _)| same_station(*w, h));
    let (fwd, bwd) = match (idx(cur), idx(target)) {
        (Some(c), Some(t)) => ((t + n - c) % n, (c + n - t) % n),
        _ => return false,
    };
    let next = u64::from(crate::garage::joaat(CTRL_NEXT_RADIO));
    let prev = u64::from(crate::garage::joaat(CTRL_PREV_RADIO));
    let press_until = |control: u64, presses: usize| {
        let steps = presses.max(1).min(n.saturating_mul(2).max(1));
        for _ in 0..steps {
            press(control);
            for _ in 0..10 {
                if with_station(|h| Some(h)).is_some_and(|h| same_station(h, target)) {
                    return true;
                }
                if !crate::nap(Duration::from_millis(50)) {
                    return false;
                }
            }
        }
        false
    };
    let ok = if fwd <= bwd {
        press_until(next, fwd) || press_until(prev, bwd)
    } else {
        press_until(prev, bwd) || press_until(next, fwd)
    };
    if !ok {
        crate::log!("radio: tune_to {target:08x} PAD miss (cur={cur:08x} fwd={fwd} bwd={bwd} n={n})");
    }
    ok
}

/// What the station is playing right now, by sound-name hash.
fn now_playing(station: u32) -> Option<u32> {
    crate::scriptthread::call(move || {
        use crate::scriptthread::native;
        native(GET_CURRENT_TRACK_SOUND_NAME, &[u64::from(station)]).filter(|r| r[0] != 0).map(|r| r[0] as u32)
    })
    .flatten()
}

fn is_playing(station: u32, track: u32) -> bool {
    now_playing(station).is_some_and(|n| same_track(n, track))
}

/// Drop a Freeze Station hold so it cannot pin the previous song over a play.
fn release_hold() {
    let Some((h, _)) = HOLD.lock().unwrap_or_else(|p| p.into_inner()).take() else {
        return;
    };
    let _ = crate::scriptthread::cmd(_TURN_PLAYER_RADIO_ON, &[1]);
    let _ = crate::scriptthread::cmd(UNFREEZE_RADIO_STATION, &[u64::from(h)]);
    POWER.store(true, Ordering::Relaxed);
}

/// Hashes `_FORCE_RADIO_STATION_TRACK` should try for one catalog / capture id.
/// Live `GET_CURRENT_TRACK_SOUND_NAME` returns the RadioTrackSettings name at
/// `[item+0x2F8]+8`. The streamed sound name sits at `+0xC` of that same
/// record (ragetools `soundHash`); type-0x12 metadata may be keyed on either.
fn force_hashes(track: u32) -> Vec<u32> {
    let mut v = vec![track];
    let aud = aud_hash(track);
    if aud != track {
        v.push(aud);
    }
    if let Some(sound) = track_record_field(track, 0xc).filter(|h| *h != 0 && !v.contains(h)) {
        v.push(sound);
        let sa = aud_hash(sound);
        if sa != sound && !v.contains(&sa) {
            v.push(sa);
        }
    }
    v
}

const POOL_STORE_RVA: u64 = 0x4DDB_100;
const POOL_LOOKUP_RVA: u64 = 0x4E7E_0F0;
/// Pending next-track slots on the station object (consumed by `0x245E880` /
/// the selector at `0x245DEAA`). Soft request â€” no freeze, no queue append.
const STATION_PENDING_HASH: u64 = 0x630;
const STATION_PENDING_HASH_ALT: u64 = 0x628;
const STATION_PENDING_OBJ: u64 = 0x388;

fn pool_lookup(track: u32, typ: u32) -> Option<u64> {
    crate::scriptthread::call(move || pool_lookup_on_thread(track, typ)).flatten()
}

fn pool_lookup_on_thread(track: u32, typ: u32) -> Option<u64> {
    use crate::scriptthread::game_base;
    let base = game_base();
    if base == 0 {
        return None;
    }
    let get_store: unsafe extern "system" fn(i32) -> u64 = unsafe { std::mem::transmute(base + POOL_STORE_RVA) };
    let lookup: unsafe extern "system" fn(u64, u32, u32) -> u64 = unsafe { std::mem::transmute(base + POOL_LOOKUP_RVA) };
    let store = unsafe { get_store(2) };
    if store == 0 {
        return None;
    }
    for &h in &[track, aud_hash(track)] {
        let obj = unsafe { lookup(store, h, typ) };
        if obj != 0 {
            return Some(obj);
        }
    }
    None
}

fn station_object(station: u32) -> Option<u64> {
    use crate::mem::ptr_ok;
    use crate::scriptthread::game_base;
    let base = game_base();
    if base == 0 {
        return None;
    }
    let mgr = crate::mem::read::<u64>(base + RADIO_MANAGER_RVA).filter(|&m| m != 0)?;
    let by_hash: unsafe extern "system" fn(u64, u32) -> u64 = unsafe { std::mem::transmute(base + STATION_BY_HASH_RVA) };
    let obj = unsafe { by_hash(mgr, station) };
    (obj != 0 && ptr_ok(obj)).then_some(obj)
}

/// Resolve the live RadioTrackSettings / metadata record for `track` in audio
/// store 2 and read a u32 field. Types tried: 0x0F (RadioTrackSettings), 0x12
/// (force's lookup â€” almost never present for live captures).
fn track_record_field(track: u32, offset: u32) -> Option<u32> {
    crate::scriptthread::call(move || {
        use crate::mem::read;
        use crate::scriptthread::game_base;
        let base = game_base();
        if base == 0 {
            return None;
        }
        let get_store: unsafe extern "system" fn(i32) -> u64 = unsafe { std::mem::transmute(base + POOL_STORE_RVA) };
        let lookup: unsafe extern "system" fn(u64, u32, u32) -> u64 = unsafe { std::mem::transmute(base + POOL_LOOKUP_RVA) };
        let store = unsafe { get_store(2) };
        if store == 0 {
            return None;
        }
        for &typ in &[0x0fu32, 0x12] {
            for &h in &[track, aud_hash(track)] {
                let obj = unsafe { lookup(store, h, typ) };
                if obj != 0 {
                    return read::<u32>(obj + u64::from(offset));
                }
            }
        }
        None
    })
    .flatten()
}

fn freeze_flag(station_obj: u64) -> u8 {
    crate::mem::read::<u8>(station_obj + 0x650).unwrap_or(0)
}

fn queue_count(station_obj: u64) -> u32 {
    crate::mem::read::<u32>(station_obj + 0x14).unwrap_or(0)
}

fn ensure_freeze_flag(obj: u64) {
    use crate::mem::is_writable;
    if crate::mem::read::<u8>(obj + 0x650).unwrap_or(0) == 0 && is_writable(obj + 0x650, 1) {
        unsafe { *((obj + 0x650) as *mut u8) = 1 };
        crate::log!("radio: wrote freeze flag +0x650 -> 1");
    }
}

// Both hashes form a single update. Check the full span, including page crossings.
fn pending_hashes_writable(obj: u64) -> bool {
    const SPAN: usize = (STATION_PENDING_HASH - STATION_PENDING_HASH_ALT) as usize + size_of::<u32>();
    crate::mem::ptr_ok(obj) && crate::mem::is_writable(obj + STATION_PENDING_HASH_ALT, SPAN)
}

/// Clear pending so a successful land cannot re-select the same track forever.
fn clear_pending(station_obj: u64) {
    use crate::mem::is_writable;
    if pending_hashes_writable(station_obj) {
        unsafe {
            *((station_obj + STATION_PENDING_HASH) as *mut u32) = 0;
            *((station_obj + STATION_PENDING_HASH_ALT) as *mut u32) = 0;
        }
    }
    if crate::mem::ptr_ok(station_obj) && is_writable(station_obj + STATION_PENDING_OBJ, 8) {
        unsafe { ((station_obj + STATION_PENDING_OBJ) as *mut u64).write_unaligned(0) };
    }
}

/// Find Song / Saved: resolve type-0x0F settings under any known hash form.
/// Returns `(hash to arm in +0x630, settings ptr)`. Prefers the settings
/// record's own name at `+8` (what `GET_CURRENT_TRACK_SOUND_NAME` returns).
fn resolve_type0f_on_thread(hashes: &[u32]) -> Option<(u32, u64)> {
    use crate::mem::read;
    for &h in hashes {
        let Some(obj) = pool_lookup_on_thread(h, 0x0f) else { continue };
        let name = read::<u32>(obj + 8).unwrap_or(0);
        let sound = read::<u32>(obj + 0xc).unwrap_or(0);
        let arm = if name != 0 { name } else { h };
        crate::log!(
            "radio: type-0f via {h:08x} obj={obj:x} arm={arm:08x} sound={sound:08x}"
        );
        return Some((arm, obj));
    }
    None
}

/// Ask the station's own next-track selector for a heard song. Writes the
/// pending hash (`+0x630` / `+0x628`) and optional settings pointer (`+0x388`)
/// that `0x245E880` / `0x245DEAA` consume.
fn request_pending(station_obj: u64, track: u32, settings: u64) -> bool {
    use crate::mem::{is_writable, read};
    if !pending_hashes_writable(station_obj) { return false; }
    unsafe {
        *((station_obj + STATION_PENDING_HASH) as *mut u32) = track;
        *((station_obj + STATION_PENDING_HASH_ALT) as *mut u32) = track;
    }
    if settings != 0 && is_writable(station_obj + STATION_PENDING_OBJ, 8) {
        unsafe { ((station_obj + STATION_PENDING_OBJ) as *mut u64).write_unaligned(settings) };
    }
    let h = read::<u32>(station_obj + STATION_PENDING_HASH).unwrap_or(0);
    let o = read::<u64>(station_obj + STATION_PENDING_OBJ).unwrap_or(0);
    crate::log!("radio: pending request track={track:08x} +630={h:08x} +388={o:x}");
    true
}

/// Dump the live queue head so we can compare a natural entry to our attempts.
fn log_queue_head(station_obj: u64) {
    use crate::mem::read;
    let count = read::<u32>(station_obj + 0x14).unwrap_or(0);
    let arr = read::<u64>(station_obj + 0x18).unwrap_or(0);
    if count == 0 || arr == 0 {
        crate::log!("radio: queue head empty count={count}");
        return;
    }
    let Some(entry) = read::<u64>(arr + u64::from(count.saturating_sub(1)) * 8) else {
        crate::log!("radio: queue head unreadable");
        return;
    };
    let kind = read::<u32>(entry + 0x54).unwrap_or(0);
    let meta = read::<u64>(entry + 0x2f8).unwrap_or(0);
    let name = if meta != 0 { read::<u32>(meta + 8).unwrap_or(0) } else { 0 };
    let sound = if meta != 0 { read::<u32>(meta + 0xc).unwrap_or(0) } else { 0 };
    crate::log!(
        "radio: queue head entry={entry:x} kind={kind} meta={meta:x} name={name:08x} sound={sound:08x}"
    );
}

/// Skip past the *end* of the current track so `0x245E880` runs and consumes
/// `+0x630` (or advances past a filler when our track is already queued). Must
/// be on the script thread (natives, no nested `call`).
fn advance_past_current(station: u32, station_obj: u64, tag: &str) {
    use crate::scriptthread::native;
    log_queue_head(station_obj);
    let rem = f32::from_bits(
        native(_GET_CURRENT_TRACK_TIME_REMAINING, &[u64::from(station)])
            .map(|r| r[0] as u32)
            .unwrap_or(0),
    );
    // Past the current track end (+Îµ). Cap absurd rem reads; floor tiny ones.
    let jump = if rem.is_finite() && rem > 0.0 {
        (rem + 0.35).clamp(1.0, 600.0)
    } else {
        1.5
    };
    let ok = native(_SKIP_RADIO_STATION_FORWARD, &[u64::from(station), u64::from(jump.to_bits())])
        .is_some_and(|r| r[0] & 0xff != 0);
    let pending = crate::mem::read::<u32>(station_obj + STATION_PENDING_HASH).unwrap_or(0);
    let now = native(GET_CURRENT_TRACK_SOUND_NAME, &[u64::from(station)])
        .filter(|r| r[0] != 0)
        .map(|r| r[0] as u32);
    crate::log!(
        "radio: boundary skip ({tag}) rem={rem:.2}s jump={jump:.2}s ok={ok} pending630={pending:08x} now={now:08x?}"
    );
}

/// Arm pending, then skip past the *end* of the current track so `0x245E880`
/// runs and consumes `+0x630`. Live: a short in-track jump (~1.25 s) never
/// clears pending â€” only crossing the real track boundary does. One rem+Îµ
/// skip per attempt; extra full skips mid-wait dump the schedule. Must be on
/// the script thread (natives, no nested `call`).
fn request_pending_and_advance(station: u32, station_obj: u64, track: u32, settings: u64) {
    if request_pending(station_obj, track, settings) {
        advance_past_current(station, station_obj, "arm");
    }
}

fn playing_any(station: u32, hashes: &[u32]) -> bool {
    now_playing(station).is_some_and(|n| hashes.iter().any(|&h| same_track(n, h)))
}

fn matches_any(n: u32, hashes: &[u32]) -> bool {
    hashes.iter().any(|&h| same_track(n, h))
}

/// Outcome of one short poll window after a boundary jump.
enum PendingPoll {
    Landed,
    /// Wrong track is current while ours is queued / still pending â€” drain it.
    DrainFiller,
    TimedOut,
}

/// Fast poll: 50 ms steps. Drain as soon as a wrong `now` is stable for ~150 ms
/// with our request still alive â€” do not sit for seconds before the next rem+Îµ.
/// Clears `+0x630` as soon as a *newly* queued entry for our track appears so
/// subsequent boundaries (e.g. draining a filler) do not enqueue a second copy.
fn poll_pending(
    station: u32,
    hashes: &[u32],
    station_obj: u64,
    initial_entries: &[u64],
    max_ms: u64,
) -> PendingPoll {
    let steps = (max_ms / 50).max(1) as usize;
    let mut wrong_streak = 0u8;
    for i in 0..steps {
        if playing_any(station, hashes) {
            return PendingPoll::Landed;
        }
        if play_time_up() {
            crate::log!("radio: poll stopping: play out of time");
            return PendingPoll::TimedOut;
        }
        let mut pending = crate::mem::read::<u32>(station_obj + STATION_PENDING_HASH).unwrap_or(0);
        let newly_queued = has_new_queue_entry(station_obj, hashes, initial_entries);
        if newly_queued && pending != 0 && matches_any(pending, hashes) {
            clear_pending(station_obj);
            crate::log!("radio: cleared pending {pending:08x} once newly queued");
            pending = crate::mem::read::<u32>(station_obj + STATION_PENDING_HASH).unwrap_or(0);
        }
        let pending_ours = pending != 0 && matches_any(pending, hashes);
        let now = now_playing(station);
        let wrong = now.is_some_and(|n| !matches_any(n, hashes));
        if i == 0 || i + 1 == steps || wrong_streak == 2 {
            crate::log!(
                "radio: poll queue_count={} queued={} now={now:08x?} pending630={pending:08x} wrong_streak={wrong_streak}",
                queue_count(station_obj),
                newly_queued
            );
        }
        if wrong && (newly_queued || pending_ours || pending == 0) {
            // pending==0 + wrong + newly_queued: selector consumed pending into queue
            // behind the filler â€” drain without re-arming.
            wrong_streak = wrong_streak.saturating_add(1);
            if wrong_streak >= 3 {
                return PendingPoll::DrainFiller;
            }
        } else {
            wrong_streak = 0;
        }
        if !crate::nap(Duration::from_millis(50)) {
            return PendingPoll::TimedOut;
        }
    }
    if playing_any(station, hashes) {
        PendingPoll::Landed
    } else {
        let pending = crate::mem::read::<u32>(station_obj + STATION_PENDING_HASH).unwrap_or(0);
        let newly_queued = has_new_queue_entry(station_obj, hashes, initial_entries);
        let pending_ours = pending != 0 && matches_any(pending, hashes);
        if newly_queued || pending_ours {
            PendingPoll::DrainFiller
        } else {
            PendingPoll::TimedOut
        }
    }
}

fn wait_until_playing(station: u32, hashes: &[u32], station_obj: Option<u64>, tries: usize) -> bool {
    for i in 0..tries {
        if playing_any(station, hashes) {
            return true;
        }
        if play_time_up() {
            crate::log!("radio: wait stopping: play out of time");
            break;
        }
        if let Some(o) = station_obj {
            if i == 0 || i + 1 == tries || (i % 10 == 0) {
                crate::log!(
                    "radio: wait queue_count={} queued={} now={:08x?} pending630={:08x}",
                    queue_count(o),
                    hashes.iter().any(|&h| queue_has_track(o, h)),
                    now_playing(station),
                    crate::mem::read::<u32>(o + STATION_PENDING_HASH).unwrap_or(0)
                );
            }
        }
        if !crate::nap(Duration::from_millis(50)) {
            return false;
        }
    }
    playing_any(station, hashes)
}

/// After a land: drop pending (stops loops) and seek the track to 0:00 quickly.
fn finish_pending_land(station: u32, station_obj: Option<u64>, track: u32) {
    if let Some(o) = station_obj {
        clear_pending(o);
        // Read back: a stale `+0x630` re-triggers this song at every later
        // boundary, so make sure the clear actually stuck.
        for _ in 0..3 {
            if crate::mem::read::<u32>(o + STATION_PENDING_HASH).unwrap_or(0) == 0 {
                break;
            }
            clear_pending(o);
            if !crate::nap(Duration::from_millis(20)) {
                break;
            }
        }
    }
    // We already know this is our track â€” short settle, not the full skip-song wait.
    for i in 0..6 {
        let _ = with_station(move |st| {
            use crate::scriptthread::native;
            if !same_station(st, station) {
                return Some(false);
            }
            Some(
                native(
                    _SKIP_RADIO_CURRENT_TRACK_TO_TIME,
                    &[u64::from(st), u64::from(0.0f32.to_bits())],
                )
                .is_some_and(|r| r[0] & 0xff != 0),
            )
        });
        let time = track_clock(station).map(|(_, t, _)| t).unwrap_or(99.0);
        if time < 1.5 {
            note_heard(station, track, 0);
            crate::log!("radio: pending landed now={track:08x} seek0 i={i} time={time:.2}s");
            return;
        }
        if !crate::nap(Duration::from_millis(40)) {
            break;
        }
    }
    note_heard(station, track, 0);
    crate::log!("radio: pending landed now={track:08x}");
}

/// Play attempt for one track (`hashes` from `play_hashes`: catalog + heard + label aliases).
/// - Type 0x12 present: freeze â†’ native FORCE â†’ unfreeze.
/// - Type 0x0F (Saved / heard Find Song): arm pending, rem+Îµ, then **drain**
///   intervening schedule tracks until current matches; clear pending + seek 0.
/// - Neither: do nothing to the radio.
/// Returns the live hash that landed when known (pending arm / readback).
fn force_track(station: u32, track: u32, hashes: &[u32]) -> Option<u32> {
    let hashes_for_call = hashes.to_vec();
    let (obj, pending_arm) = crate::scriptthread::call(move || {
        use crate::scriptthread::native;
        let Some(obj) = station_object(station) else {
            crate::log!("radio: station object miss {station:08x}");
            return None;
        };
        let mut meta12 = None;
        for &h in &hashes_for_call {
            if let Some(o) = pool_lookup_on_thread(h, 0x12) {
                meta12 = Some((h, o));
                break;
            }
        }

        if let Some((h, _)) = meta12 {
            native(FREEZE_RADIO_STATION, &[u64::from(station)]);
            ensure_freeze_flag(obj);
            crate::log!("radio: freeze ok flag={} void={} on {station:08x}", freeze_flag(obj), queue_count(obj));
            native(_FORCE_RADIO_STATION_TRACK, &[u64::from(station), u64::from(h)]);
            native(UNFREEZE_RADIO_STATION, &[u64::from(station)]);
            crate::log!("radio: force via type-12 hash {h:08x}");
            Some((obj, None))
        } else if let Some((arm, settings)) = resolve_type0f_on_thread(&hashes_for_call) {
            let mut check_hashes = hashes_for_call.clone();
            if !check_hashes.iter().any(|&h| same_track(h, arm)) {
                check_hashes.push(arm);
            }
            let initial_entries = matching_queue_entries(obj, &check_hashes);
            request_pending_and_advance(station, obj, arm, settings);
            let now_playing_ours = native(GET_CURRENT_TRACK_SOUND_NAME, &[u64::from(station)])
                .filter(|r| r[0] != 0)
                .map(|r| r[0] as u32)
                .is_some_and(|n| matches_any(n, &check_hashes));
            if has_new_queue_entry(obj, &check_hashes, &initial_entries) || now_playing_ours {
                clear_pending(obj);
                crate::log!("radio: cleared pending {arm:08x} immediately after arm+skip");
            }
            Some((obj, Some((arm, settings, initial_entries))))
        } else {
            crate::log!("radio: no type-0f/0x12 in pool; not mutating the station");
            Some((obj, None))
        }
    })
    .flatten()
    .map_or((None, None), |(o, p)| (Some(o), p));
    crate::log!(
        "radio: forced [{}] on station {station:08x}",
        hashes.iter().map(|h| format!("{h:08x}")).collect::<Vec<_>>().join(" ")
    );

    let mut match_hashes = hashes.to_vec();
    if let Some((arm, _, _)) = pending_arm.as_ref() {
        let arm = *arm;
        if !match_hashes.iter().any(|&h| same_track(h, arm)) {
            match_hashes.push(arm);
        }
    }

    let landed_hash = || {
        now_playing(station).filter(|n| matches_any(*n, &match_hashes)).or_else(|| {
            match_hashes
                .iter()
                .copied()
                .find(|&h| playing_any(station, &[h]))
        })
    };

    // Type-12 path: just wait for current.
    if pending_arm.is_none() {
        if wait_until_playing(station, &match_hashes, obj, 40) {
            let now = landed_hash().unwrap_or(track);
            crate::log!("radio: type-12 landed now={now:08x}");
            return Some(now);
        }
        return landed_hash();
    }

    let (Some(o), Some((arm, settings, initial_entries))) = (obj, pending_arm) else {
        return None;
    };
    // Same logic as before, faster polls: drain fillers as soon as a wrong
    // `now` is stable (~150 ms), not after a multi-second wait.
    for drain in 0..6 {
        if play_time_up() {
            crate::log!("radio: drain {drain} stopping: play out of time");
            break;
        }
        match poll_pending(station, &match_hashes, o, &initial_entries, 900) {
            PendingPoll::Landed => {
                // A superseded job must not seek-0 again â€” that restarts the
                // track the takeover already started ("same song twice").
                if play_job_superseded() {
                    clear_our_pending(o, &match_hashes, arm, "superseded after land");
                    return None;
                }
                finish_pending_land(station, Some(o), arm);
                return landed_hash().or(Some(arm));
            }
            PendingPoll::DrainFiller => {
                if play_job_superseded() {
                    clear_our_pending(o, &match_hashes, arm, "superseded mid-drain");
                    return None;
                }
                let pending = crate::mem::read::<u32>(o + STATION_PENDING_HASH).unwrap_or(0);
                let newly_queued = has_new_queue_entry(o, &match_hashes, &initial_entries);
                let pending_ours = pending != 0 && matches_any(pending, match_hashes.as_slice());
                crate::log!(
                    "radio: drain {drain} queued={newly_queued} pending630={pending:08x} pending_ours={pending_ours} now={:08x?}",
                    now_playing(station)
                );
                if !newly_queued && !pending_ours && pending != 0 {
                    break;
                }
                let drain_hashes = match_hashes.clone();
                let drain_initial = initial_entries.clone();
                let _ = crate::scriptthread::call(move || {
                    if newly_queued {
                        clear_pending(o);
                        advance_past_current(station, o, "drain");
                    } else {
                        request_pending_and_advance(station, o, arm, settings);
                        if has_new_queue_entry(o, &drain_hashes, &drain_initial) {
                            clear_pending(o);
                            crate::log!("radio: cleared pending {arm:08x} after drain arm");
                        }
                    }
                });
            }
            PendingPoll::TimedOut => {
                crate::log!("radio: drain {drain} timed out now={:08x?}", now_playing(station));
                break;
            }
        }
    }
    if play_job_superseded() {
        clear_our_pending(o, &match_hashes, arm, "superseded after drain");
        return None;
    }
    if playing_any(station, &match_hashes) {
        finish_pending_land(station, Some(o), arm);
        // Repeat (session): lock this land as the loop target and re-arm pending.
        if REPEAT.load(Ordering::Relaxed) {
            *REPEAT_TARGET.lock().unwrap_or_else(|p| p.into_inner()) = Some((station, arm));
            arm_repeat_pending(station, o, arm);
        }
        return landed_hash().or(Some(arm));
    }
    // Nothing landed (or we ran out of play budget mid-drain). Our pending
    // slot must NOT survive this call: the selector does not zero `+0x630`
    // itself, so a stale value re-triggers the same song at every later
    // track boundary â€” the live "same song, from the start, again and
    // again" report (fact 23). A value that is neither ours nor queued is
    // not ours to touch.
    clear_our_pending(
        o,
        &match_hashes,
        arm,
        if play_time_up() { "play budget" } else { "no land" },
    );
    None
}

/// Re-arm pending for Repeat (no rem+Îµ â€” wait for the natural track end).
fn arm_repeat_pending(station: u32, station_obj: u64, track: u32) {
    let settings = crate::scriptthread::call(move || {
        resolve_type0f_on_thread(&[track]).map(|(_, s)| s)
    })
    .flatten()
    .unwrap_or(0);
    if request_pending(station_obj, track, settings) {
        crate::log!("radio: repeat: pending {track:08x} on {station:08x}");
    } else {
        crate::log!("radio: repeat: could not arm {track:08x}");
    }
}

/// Keep `+0x630` armed for the repeat target so each natural end restarts it.
fn maintain_repeat_pending() {
    if !REPEAT.load(Ordering::Relaxed) || play_busy() {
        return;
    }
    let Some((station, track)) = *REPEAT_TARGET.lock().unwrap_or_else(|p| p.into_inner()) else {
        return;
    };
    let _ = crate::scriptthread::call(move || {
        let Some(obj) = station_object(station) else { return };
        let pending = crate::mem::read::<u32>(obj + STATION_PENDING_HASH).unwrap_or(0);
        if pending != 0 && same_track(pending, track) {
            return;
        }
        let settings = resolve_type0f_on_thread(&[track]).map(|(_, s)| s).unwrap_or(0);
        if request_pending(obj, track, settings) {
            crate::log!("radio: repeat: pending {track:08x} on {station:08x}");
        }
    });
}

/// Zero `+0x630` when it still holds one of our hashes (fact 23).
fn clear_our_pending(station_obj: u64, hashes: &[u32], arm: u32, why: &str) {
    let pending = crate::mem::read::<u32>(station_obj + STATION_PENDING_HASH).unwrap_or(0);
    if pending == 0 || !matches_any(pending, hashes) {
        return;
    }
    clear_pending(station_obj);
    let left = crate::mem::read::<u32>(station_obj + STATION_PENDING_HASH).unwrap_or(0);
    if left != 0 {
        crate::log!("radio: pending {left:08x} survived clear ({why}); the song may still start later");
    } else {
        crate::log!("radio: cleared pending {arm:08x} ({why}); avoids same-song replay");
    }
}

fn unlock_station(station: u32) {
    let _ = crate::scriptthread::cmd(UNFREEZE_RADIO_STATION, &[u64::from(station)]);
}

// Station object and track lists, read once per station from the live game.
// The station's queued track entries are `[station+0x18]`, count `+0x14`
// (0x5103000 walks that queue); each entry's sound-name is `[entry+0x2F8]+8`.
static STATION_CACHE: Mutex<Vec<(u32, u64, Vec<u32>)>> = Mutex::new(Vec::new());

// Engine addresses used only to find a station's own track lists.
// DAT_14ab5cdf8: the radio manager pointer; 0x9c9040(manager, station hash)
// returns the station object (the same lookup every radio native uses).
const RADIO_MANAGER_RVA: u64 = 0x0AB5_CDF8;
const STATION_BY_HASH_RVA: u64 = 0x009C_9040;

/// Walks the station's track-list hash map (`[station+0x3b8]` buckets,
/// `[station+0x3c0]` count; nodes are `{hash: u32, ..., next: *node @ +0x10}`,
/// as `0x14d89b0` reads them), then the settings record's list table
/// (`[station+0x360] â†’ +0x3c` count / `+0x40` entries of 12 bytes, hash at +0).
/// The map alone only had category ids on VCRR; the settings table holds the
/// concrete music lists force needs unlocked (`283a75c4` / `2a4b046e` â€¦).
fn track_list_hashes(station_obj: u64) -> Vec<u32> {
    use crate::mem::read;
    let mut out = Vec::new();
    let push = |out: &mut Vec<u32>, h: u32| {
        if h != 0 && !out.contains(&h) {
            out.push(h);
        }
    };
    if let (Some(buckets), Some(count)) = (read::<u64>(station_obj + 0x3b8), read::<u32>(station_obj + 0x3c0))
        && buckets != 0
        && count != 0
        && count <= 1_000_000
    {
        for i in 0..u64::from(count) {
            let Some(mut node) = read::<u64>(buckets + i * 8) else { continue };
            for _ in 0..64 {
                if node == 0 {
                    break;
                }
                if let Some(h) = read::<u32>(node) {
                    push(&mut out, h);
                }
                let Some(next) = read::<u64>(node + 0x10) else { break };
                if next == node {
                    break;
                }
                node = next;
            }
        }
    }
    // Settings-table walk produced garbage ids (0x002028xx) on live VCRR /
    // Dirty South objects â€” layout guess was wrong. Stick to the map lists.
    let _ = station_obj;
    out
}

/// The station object plus its track lists, read once per session.
fn station_info(station: u32) -> Option<(u64, Vec<u32>)> {
    {
        let cache = STATION_CACHE.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((_, obj, lists)) = cache.iter().find(|(s, _, _)| *s == station) {
            return Some((*obj, lists.clone()));
        }
    }
    let found = crate::scriptthread::call(move || {
        use crate::scriptthread::game_base;
        let base = game_base();
        if base == 0 {
            return None;
        }
        let mgr = crate::mem::read::<u64>(base + RADIO_MANAGER_RVA).filter(|&m| m != 0)?;
        let lookup: unsafe extern "system" fn(u64, u32) -> u64 = unsafe { std::mem::transmute(base + STATION_BY_HASH_RVA) };
        let obj = unsafe { lookup(mgr, station) };
        (obj != 0).then(|| (obj, track_list_hashes(obj)))
    })
    .flatten();
    let Some((obj, lists)) = found else { return None };
    crate::log!(
        "radio: station {station:08x} track lists [{}]",
        lists.iter().map(|h| format!("{h:08x}")).collect::<Vec<_>>().join(" ")
    );
    STATION_CACHE.lock().unwrap_or_else(|p| p.into_inner()).push((station, obj, lists.clone()));
    Some((obj, lists))
}

/// Pure check: whether `current` contains at least one queue entry pointer
/// not present in the pre-arm `initial` snapshot.
fn has_new_entry(current: &[u64], initial: &[u64]) -> bool {
    current.iter().any(|e| !initial.contains(e))
}

/// Every non-zero entry pointer in the station's live queue whose track meta
/// name matches one of `hashes`.
fn matching_queue_entries(station_obj: u64, hashes: &[u32]) -> Vec<u64> {
    use crate::mem::read;
    let Some(arr) = read::<u64>(station_obj + 0x18) else { return Vec::new() };
    let Some(count) = read::<u32>(station_obj + 0x14) else { return Vec::new() };
    if arr == 0 || count > 4096 {
        return Vec::new();
    }
    let mut entries = Vec::new();
    for i in 0..u64::from(count) {
        let Some(entry) = read::<u64>(arr + i * 8) else { continue };
        if entry == 0 {
            continue;
        }
        let Some(meta) = read::<u64>(entry + 0x2f8) else { continue };
        if meta != 0 && read::<u32>(meta + 8).is_some_and(|h| matches_any(h, hashes)) {
            entries.push(entry);
        }
    }
    entries
}

/// Whether the station queue now holds at least one entry for `hashes` that was
/// not present in `initial_entries` (distinguishes a freshly scheduled copy from
/// an old played-out entry still sitting in the rolling window).
fn has_new_queue_entry(station_obj: u64, hashes: &[u32], initial_entries: &[u64]) -> bool {
    has_new_entry(&matching_queue_entries(station_obj, hashes), initial_entries)
}

/// Whether the station's live queue already holds an entry for this track.
/// True means `_FORCE_RADIO_STATION_TRACK` found the metadata and queued it;
/// the remaining problem is activation, not lookup.
fn queue_has_track(station_obj: u64, track: u32) -> bool {
    !matching_queue_entries(station_obj, &[track]).is_empty()
}

// ---- Station schedule scan -------------------------------------------------
//
// The artist/song engines (`0x4C0BD00` / `0x4C0BBD0`, behind
// `_FIND_ENTITY_RADIO_ARTIST_TEXT` / `_SONG_TEXT`) do not read a per-song
// field: the queue entry itself carries a `{u32 ms, u32 label-index}` segment
// table (count `+0xBC`, array `+0xC0`) that `0x2462C30` walks at the current
// play position; the index is formatted `%dA`/`%dS` and joaat'd into the text
// label (0/1 = "no song label": DJ, ads, interstitials). Every entry in the
// station queue â€” played-out window plus lookahead â€” therefore pairs its live
// track id (`[entry+0x2F8]+8`) with the label index the game will show for it,
// long before the song is ever heard. Scanning the queue hands Find Song and
// Saved Tracks real titles (and catalogâ†”live aliases) for free.

/// Settings-record pointer on a queue entry (name +8 / soundHash +0xC).
const ENTRY_META: u64 = 0x2F8;
/// Count of `{ms, label-index}` pairs in a queue entry's segment table.
const ENTRY_SEGMENT_COUNT: u64 = 0xBC;
/// Array of `{u32 ms, u32 label-index}` pairs, sorted by ms.
const ENTRY_SEGMENT_TABLE: u64 = 0xC0;
/// How many new label indices one scan pass may resolve; the rest wait for the
/// next pass so a first-ever scan cannot stall the menu tick.
const SCAN_LABEL_BUDGET: usize = 6;
/// A failed schedule-label resolve suppresses re-attempts for this long;
/// after it, the next scan tries again (streamed text may have arrived).
const INDEX_RETRY: Duration = Duration::from_secs(20);

/// Distinct song-label indices in one entry's segment table. Values 0/1 are
/// "nothing labeled here"; â‰¥2 is the index the engines hash into `%dA`/`%dS`.
fn segment_indices(rows: &[(u32, u32)]) -> Vec<u32> {
    let mut v: Vec<u32> = Vec::new();
    for &(_, val) in rows {
        if val >= 2 && !v.contains(&val) {
            v.push(val);
        }
    }
    v
}

/// Live schedule pairs `(track name hash, label index)`, read on the script
/// thread from the station's queue. Bounded: the queue is a small rolling
/// window of the station's broadcast, never more than a few dozen entries.
fn collect_schedule_pairs(station: u32) -> Vec<(u32, u32)> {
    crate::scriptthread::call(move || {
        use crate::mem::{ptr_ok, read};
        let Some(obj) = station_object(station) else { return Vec::new() };
        let Some(arr) = read::<u64>(obj + 0x18).filter(|&p| p != 0 && ptr_ok(p)) else { return Vec::new() };
        let count = read::<u32>(obj + 0x14).unwrap_or(0).min(96) as u64;
        let mut out = Vec::new();
        for i in 0..count {
            let Some(entry) = read::<u64>(arr + i * 8).filter(|&e| e != 0 && ptr_ok(e)) else { continue };
            let Some(meta) = read::<u64>(entry + ENTRY_META).filter(|&m| m != 0 && ptr_ok(m)) else { continue };
            let Some(name) = read::<u32>(meta + 8).filter(|&n| n != 0) else { continue };
            let rows: Vec<(u32, u32)> = read::<u64>(entry + ENTRY_SEGMENT_TABLE)
                .filter(|&p| p != 0 && ptr_ok(p))
                .map(|table| {
                    let n = read::<u32>(entry + ENTRY_SEGMENT_COUNT).unwrap_or(0).min(32) as usize;
                    (0..n).filter_map(|j| read::<[u32; 2]>(table + j as u64 * 8).map(|[a, b]| (a, b))).collect()
                })
                .unwrap_or_default();
            for idx in segment_indices(&rows) {
                if !out.iter().any(|&(n, x)| n == name && x == idx) {
                    out.push((name, idx));
                }
            }
        }
        out
    })
    .unwrap_or_default()
}

/// Resolve one schedule label index into `Artist - Song` through the game's
/// own `%dA`/`%dS` text labels â€” same resolve path as the vehicle emitter,
/// but it works for any track the station has scheduled, played or not, and
/// with no entity at all. Successes cache forever; failures retry after
/// `INDEX_RETRY` (a queued song's text often only appears once it plays, so
/// a permanent failure cache here was why a full saved-list playthrough
/// titled only 2 songs).
fn index_title(index: u32) -> Option<String> {
    if !(2..100_000).contains(&index) {
        return None;
    }
    {
        let m = index_titles().lock().unwrap_or_else(|p| p.into_inner());
        if let Some((t, failed_at)) = m.get(&index) {
            if let Some(t) = t {
                return Some(t.clone());
            }
            if failed_at.is_some_and(|at| at.elapsed() < INDEX_RETRY) {
                return None;
            }
            // Stale failure: fall through and re-attempt below.
        }
    }
    // The engines require both halves; an artist-only row would mistitle slots.
    let title = match (resolve_label(rage_joaat(&format!("{index}A"))), resolve_label(rage_joaat(&format!("{index}S")))) {
        (Some(a), Some(s)) => sanitize_title(&format!("{a} - {s}")),
        _ => None,
    };
    index_titles()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(index, (title.clone(), title.is_none().then(std::time::Instant::now)));
    if let Some(ref t) = title {
        crate::log!("radio: schedule label {index} -> {t}");
    }
    title
}

/// Learn titles for every track in the station's schedule window: each queue
/// entry pairs its live track id with the label index the game itself shows
/// while it plays. New titles land in the live-title cache (`radiolivetitleN`
/// on save), backfill Saved slots, and link catalog rows through title
/// overlap â€” so Find Song can start a song the player has not heard yet.
fn scan_station_schedule(station: u32) -> usize {
    scan_station_schedule_budgeted(station, SCAN_LABEL_BUDGET)
}

/// The schedule scan with an explicit new-label budget (background passes use
/// a smaller one so they can never stall the worker for long).
fn scan_station_schedule_budgeted(station: u32, budget: usize) -> usize {
    let pairs = collect_schedule_pairs(station);
    // Once per station per session: how much schedule the queue exposes. This
    // is the number that decides how many songs can link without hearing.
    {
        static LOGGED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        let mut logged = LOGGED.lock().unwrap_or_else(|p| p.into_inner());
        if !logged.contains(&station) && logged.len() < 64 {
            logged.push(station);
            crate::log!("radio: schedule {station:08x}: {} pair(s) in window", pairs.len());
        }
    }
    let mut learned = 0usize;
    let mut resolved = 0usize;
    let mut seen: Vec<u32> = Vec::new();
    for (name, index) in &pairs {
        // Never run label resolves on top of an in-flight play: each miss can
        // sit on `scriptthread::call` for up to 5 s and starve the play job.
        if play_busy() || play_time_up() {
            break;
        }
        if !seen.contains(index) {
            seen.push(*index);
            // "Known" = titled, or failed so recently that a retry would
            // waste budget. A stale failure is re-attempted below.
            let known = index_titles()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get(index)
                .is_some_and(|(t, failed_at)| {
                    t.is_some() || failed_at.is_some_and(|at| at.elapsed() < INDEX_RETRY)
                });
            if !known {
                if resolved >= budget {
                    // Unresolved and out of budget: pick it up on the next pass.
                    continue;
                }
                resolved += 1;
            }
        }
        let Some(title) = index_title(*index) else { continue };
        if live_title_of(*name).is_some() {
            // Already titled (vehicle labels, an earlier pass, or settings).
            continue;
        }
        remember_live_title(Some(station), *name, &title);
        learned += 1;
    }
    if learned > 0 {
        crate::log!("radio: schedule scan {station:08x}: {learned} new title(s) from {} pair(s)", pairs.len());
    }
    learned
}

/// Background harvest, called from the worker loop every pass (self-throttled
/// to ~10 s): while any station is playing â€” menu open or closed â€” keep
/// learning the schedule window, so driving and skipping with the game's own
/// radio grows Find Song's playable library the same way Saved Tracks grow.
pub fn harvest_tick() {
    // Every worker pass while Repeat is on (menu open or closed).
    maintain_repeat_pending();
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    let Some(h) = with_station(|h| Some(h)) else { return };
    scan_station_schedule_budgeted(h, 3);
}

/// Dump one station's own track lists and probe members as type-0x0F, so a
/// live log answers whether never-heard catalog rows have pool settings.
/// Layout (from `0x2460D90` / `0x2461E20`): category map `[station+0x3b8]`
/// buckets â†’ nodes `{key u32 @+0, count u32 @+4, entries @+8 (16-byte:
/// list settings obj), next @+0x10}`; each list's `+0x44` hash resolves a
/// member table (count `+8`, inline u32 live track ids `+0xC+i*4`).
const SETTINGS_HASH_TO_ID_RVA: u64 = 0x4DD_3330;
const SETTINGS_ID_TO_OBJ_RVA: u64 = 0x4DD_3360;

fn log_station_lists(station: u32) {
    crate::scriptthread::call(move || {
        use crate::mem::{ptr_ok, read};
        use crate::scriptthread::game_base;
        let base = game_base();
        if base == 0 {
            return;
        }
        let Some(obj) = station_object(station) else {
            crate::log!("radio: lists {station:08x} â€” no station object");
            return;
        };
        let get_store: unsafe extern "system" fn(i32) -> u64 = unsafe { std::mem::transmute(base + POOL_STORE_RVA) };
        let store = unsafe { get_store(2) };
        let buckets = read::<u64>(obj + 0x3b8).unwrap_or(0);
        let bcount = read::<u32>(obj + 0x3c0).unwrap_or(0).min(64);
        if store == 0 || buckets == 0 || bcount == 0 {
            crate::log!("radio: lists {station:08x} none (store={store:x} buckets={buckets:x} count={bcount})");
            return;
        }
        let hash_to_id: unsafe extern "system" fn(u32, *mut u32) = unsafe { std::mem::transmute(base + SETTINGS_HASH_TO_ID_RVA) };
        let id_to_obj: unsafe extern "system" fn(u64, u32, *mut u64) -> bool = unsafe { std::mem::transmute(base + SETTINGS_ID_TO_OBJ_RVA) };
        let mut lists = 0usize;
        'outer: for b in 0..u64::from(bcount) {
            let mut node = read::<u64>(buckets + b * 8).unwrap_or(0);
            for _ in 0..64 {
                if node == 0 || !ptr_ok(node) {
                    break;
                }
                let key = read::<u32>(node).unwrap_or(0);
                let lcount = read::<u32>(node + 4).unwrap_or(0).min(64) as u64;
                let larr = read::<u64>(node + 8).unwrap_or(0);
                if larr != 0 && ptr_ok(larr) {
                    for j in 0..lcount {
                        let Some(list) = read::<u64>(larr + j * 16).filter(|&p| p != 0 && ptr_ok(p)) else { continue };
                        lists += 1;
                        let members_hash = read::<u32>(list + 0x44).unwrap_or(0);
                        let mut id = 0u32;
                        unsafe { hash_to_id(members_hash, &mut id) };
                        let mut members_obj = 0u64;
                        let ok = unsafe { id_to_obj(store, id, &mut members_obj) };
                        let mcount = if ok && members_obj != 0 && ptr_ok(members_obj) {
                            read::<u32>(members_obj + 8).unwrap_or(0).min(4096)
                        } else {
                            0
                        };
                        let mut sample: Vec<String> = Vec::new();
                        for k in 0..u64::from(mcount.min(16)) {
                            let Some(m) = read::<u32>(members_obj + 0xc + k * 4).filter(|&m| m != 0) else { continue };
                            let named = match pool_lookup_on_thread(m, 0x0f) {
                                Some(o) => {
                                    let name = read::<u32>(o + 8).unwrap_or(0);
                                    let sound = read::<u32>(o + 0xc).unwrap_or(0);
                                    format!("{m:08x}(0f {name:08x}/{sound:08x})")
                                }
                                None => format!("{m:08x}(no 0f)"),
                            };
                            sample.push(named);
                        }
                        crate::log!(
                            "radio: list cat {key:08x} members {members_hash:08x} id={id:x} count={mcount} [{}]",
                            sample.join(" ")
                        );
                        if lists >= 8 {
                            break 'outer;
                        }
                    }
                }
                let Some(next) = read::<u64>(node + 0x10) else { break };
                if next == node {
                    break;
                }
                node = next;
            }
        }
        if lists == 0 {
            crate::log!("radio: lists {station:08x} â€” map walk found no list objects");
        }
    });
}

/// Log whether store-2 already has a type-0x12 / 0x0F object for this track,
/// and dump the first few u32 fields of a live 0x0F settings object.
fn log_pool_probe(track: u32) {
    crate::scriptthread::call(move || {
        use crate::mem::read;
        use crate::scriptthread::game_base;
        let base = game_base();
        if base == 0 {
            return;
        }
        let get_store: unsafe extern "system" fn(i32) -> u64 = unsafe { std::mem::transmute(base + POOL_STORE_RVA) };
        let lookup: unsafe extern "system" fn(u64, u32, u32) -> u64 = unsafe { std::mem::transmute(base + POOL_LOOKUP_RVA) };
        let store = unsafe { get_store(2) };
        if store == 0 {
            crate::log!("radio: pool store 2 missing");
            return;
        }
        let mut hashes = vec![track, aud_hash(track)];
        // soundHash from settings +0xC, if any â€” probe it as type 0x12 too.
        for &h in &[track, aud_hash(track)] {
            let obj = unsafe { lookup(store, h, 0x0f) };
            if obj != 0
                && let Some(sound) = read::<u32>(obj + 0xc).filter(|s| *s != 0 && !hashes.contains(s))
            {
                hashes.push(sound);
                break;
            }
        }
        for &h in &hashes {
            for &typ in &[0x12u32, 0x0f] {
                let obj = unsafe { lookup(store, h, typ) };
                crate::log!("radio: pool hash {h:08x} type {typ:02x} -> {obj:x}");
                if typ == 0x0f && obj != 0 {
                    let fields: Vec<_> = (0..8)
                        .filter_map(|i| read::<u32>(obj + i * 4).map(|v| format!("+{:x}={v:08x}", i * 4)))
                        .collect();
                    crate::log!("radio: type-0f fields {}", fields.join(" "));
                }
            }
        }
    });
}

/// After a successful land: catalogâ†”live aliases, Saved titles, and adopt a
/// recent Find Song miss on this station when the landed play's own title
/// evidence matches the missed name â€” **or**, for the deliberate
/// Find-then-Saved flow, when the very next press is a Saved slot with no
/// title evidence at all (the user knows the mapping; live case: "Don Da Da
/// - Young Nudy" refused in Find Song but played fine from its untitled
/// slot). Titled evidence that does not overlap never adopts; a
/// saved-slot-only adoption must be fresh (60 s).
fn adopt_play_land(game_station: u32, track: u32, label: &str, hashes: &[u32], now: u32, from_saved_slot: bool) {
    remember_alias(track, now);
    for &h in hashes {
        remember_alias(h, now);
    }
    let live_title = now_playing_labels()
        .map(|(a, s)| format!("{a} - {s}"))
        .filter(|t| is_sane_title(t));
    let file_title = [now, track]
        .into_iter()
        .map(track_name_files)
        .find(|t| is_sane_title(t));
    let mut title = if is_sane_title(label) {
        Some(label.to_string())
    } else {
        live_title.or(file_title)
    };
    // Pair a recent Find Song miss with this live land.
    if let Some((st, cat, lab, at)) = LAST_FAIL.lock().unwrap_or_else(|p| p.into_inner()).take() {
        if same_station(st, game_station) && at.elapsed() < Duration::from_secs(180) {
            // Corroborated: the landed play shows the missed song's name.
            let overlap = [title.as_deref(), Some(label)]
                .into_iter()
                .flatten()
                .filter(|t| is_sane_title(t))
                .any(|t| labels_overlap(&lab, t));
            // Deliberate Find-then-Saved: an untitled Saved-slot press right
            // after the miss IS the user telling us "this slot is that song".
            let via_saved_slot = from_saved_slot
                && title.is_none()
                && !is_sane_title(label)
                && at.elapsed() < Duration::from_secs(60);
            if overlap || via_saved_slot {
                remember_alias(cat, now);
                if title.as_deref().is_none_or(|t| !is_sane_title(t)) && is_sane_title(&lab) {
                    title = Some(lab.clone());
                }
                crate::log!(
                    "radio: linked failed find {cat:08x} ({lab}) -> live {now:08x}{}",
                    if via_saved_slot && !overlap { " (saved-slot link)" } else { "" }
                );
            } else {
                *LAST_FAIL.lock().unwrap_or_else(|p| p.into_inner()) = Some((st, cat, lab, at));
            }
        } else {
            *LAST_FAIL.lock().unwrap_or_else(|p| p.into_inner()) = Some((st, cat, lab, at));
        }
    }
    if let Some(ref title) = title {
        remember_live_title(Some(game_station), now, title);
    }
}

/// Tunes to the song's station, forces the track, and confirms readback.
/// Find Song and Saved Tracks share this path: expand catalog ids through the
/// session hear-cache / label aliases, then the same pending+drain as Saved.
/// Never seeks the schedule as a fallback. Runs on the job thread under a
/// hard wall-clock budget (`PLAY_TIME_LIMIT`) so a slow phase can never pin
/// the busy flag forever.
pub fn play(station: u32, track: u32, label: &str, from_saved_slot: bool) -> String {
    // `play_async` already bound TLS job id + deadline. Sync callers
    // (`track_activate`) get a one-shot binding so budget checks still work.
    let _sync = (PLAY_THREAD_JOB.get() == 0).then(SyncPlayBinding::enter);
    let began = std::time::Instant::now();
    crate::log!("radio: play begin {station:08x} {track:08x} ({label})");
    release_hold();
    let _ = crate::scriptthread::cmd(_TURN_PLAYER_RADIO_ON, &[1]);
    POWER.store(true, Ordering::Relaxed);
    if with_station(|h| Some(h)).is_none_or(|h| !same_station(h, station)) && !tune_to(station) {
        crate::log!("radio: play end (no tune) after {:.1}s", began.elapsed().as_secs_f32());
        return tr("could not tune to the song's station").into();
    }
    // From here the game's own station key is used: its lookups compare raw.
    let Some(game_station) = with_station(|h| Some(h)).filter(|h| same_station(*h, station)) else {
        crate::log!("radio: play end (no station) after {:.1}s", began.elapsed().as_secs_f32());
        return tr("could not tune to the song's station").into();
    };
    // The station's schedule window carries (live id, song label) pairs for
    // tracks it has queued; learning them now can link this Find Song row to
    // a live type-0x0F id before the first expansion below.
    scan_station_schedule(game_station);
    if play_time_up() {
        unlock_station(game_station);
        crate::log!("radio: play end (out of time before force) after {:.1}s", began.elapsed().as_secs_f32());
        return tr("could not start the song; play it once from a saved slot or the radio, then Find Song can start it").into();
    }
    let hashes = play_hashes(track, label);
    // Already on it (common on the "second press"): do not boundary-skip away.
    if playing_any(game_station, &hashes) {
        let now = now_playing(game_station).unwrap_or(track);
        crate::log!("radio: already playing {track:08x} now={now:08x}");
        adopt_play_land(game_station, track, label, &hashes, now, from_saved_slot);
        refresh_ex(false);
        crate::log!("radio: play end (already playing) after {:.1}s", began.elapsed().as_secs_f32());
        return format!("{} {label}", tr("playing"));
    }
    let aud = aud_hash(track);
    crate::log!("radio: play station {game_station:08x} track {track:08x} aud {aud:08x}");
    // station_info is cached after the first hit; skip the heavy pool probe on
    // the success path so play starts faster.
    let _ = station_info(game_station);
    let landed = force_track(game_station, track, &hashes);
    unlock_station(game_station);
    let now = landed
        .or_else(|| now_playing(game_station).filter(|n| matches_any(*n, &hashes)))
        .filter(|&n| matches_any(n, &hashes) || landed.is_some());
    if let Some(now) = now.or(landed) {
        adopt_play_land(game_station, track, label, &hashes, now, from_saved_slot);
        // Snapshot only â€” a schedule scan here queued enough label resolves to
        // starve the script thread and pin the busy flag after a successful land.
        refresh_ex(false);
        let shown = if is_sane_title(label) {
            label.to_string()
        } else {
            track_name(now)
        };
        crate::log!("radio: play end after {:.1}s", began.elapsed().as_secs_f32());
        format!("{} {shown}", tr("playing"))
    } else {
        *LAST_FAIL.lock().unwrap_or_else(|p| p.into_inner()) =
            Some((game_station, track, label.to_string(), std::time::Instant::now()));
        log_pool_probe(track);
        log_station_lists(game_station);
        crate::log!("radio: force did not land; leaving the station alone");
        crate::log!("radio: play end (no land) after {:.1}s", began.elapsed().as_secs_f32());
        tr("could not start the song; play it once from a saved slot or the radio, then Find Song can start it").into()
    }
}

// ---- async play job --------------------------------------------------------
//
// `play` takes seconds (tune, pending arm, drain polls, label resolves). It
// used to run inside `menu::tick`'s synchronous job execution, freezing every
// menu input for that long â€” swapping Saved Tracks in a row looked like a
// dead menu. The work now runs on its own thread and the menu publishes the
// result line when it lands (same shape as the clothes job). The busy flag
// also stops a second play or a skip from arming the station's pending slot
// while one is already in flight â€” two overlapping drains were another way
// to leave a stale pending behind.
//
// Live (0.0.16): a landed play once hung in its post-land label work with
// every call queue-bound, so the busy flag stuck and every later press said
// "still starting the previous song" forever. The job is now zombie-proof:
// plays have a hard wall-clock budget every long loop respects, and a busy
// flag older than `PLAY_STALE_AFTER` is treated as dead â€” a new play may
// start, and the zombie's late result is dropped by job id.

/// Wall-clock budget for one play (tune â†’ land â†’ cleanup). Kept in lockstep
/// with `PLAY_STALE_AFTER` so a play tries to abandon and clear `+0x630`
/// itself before the menu offers a takeover.
const PLAY_TIME_LIMIT: Duration = Duration::from_secs(5);
/// Max time the menu may refuse with "still starting the previous song".
/// After this, a new press takes over; the zombie must clear its own pending
/// and must not seek-0 again (fact 23 / same-song replay). Safe at â‰¤ limit
/// only because `play_job_superseded` aborts the old drain cleanly.
const PLAY_STALE_AFTER: Duration = Duration::from_secs(5);

#[derive(Default)]
struct PlayJob {
    busy: bool,
    id: u64,
    started: Option<std::time::Instant>,
    done: Option<String>,
}
static PLAY_JOB: Mutex<PlayJob> = Mutex::new(PlayJob { busy: false, id: 0, started: None, done: None });
static PLAY_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    /// Job id for the play running on **this** thread (0 = not a play worker).
    static PLAY_THREAD_JOB: Cell<u64> = const { Cell::new(0) };
}

/// Per-job deadline: `(job_id, when)`. Takeover arms a new id without the
/// zombie's `Drop` clearing the new deadline.
static PLAY_DEADLINE: Mutex<Option<(u64, std::time::Instant)>> = Mutex::new(None);

/// Arms this job's deadline; clears only that job's entry on scope exit.
struct PlayDeadlineGuard {
    id: u64,
}
impl PlayDeadlineGuard {
    fn arm(id: u64) -> Self {
        *PLAY_DEADLINE.lock().unwrap_or_else(|p| p.into_inner()) = Some((
            id,
            std::time::Instant::now()
                .checked_add(PLAY_TIME_LIMIT)
                .unwrap_or_else(std::time::Instant::now),
        ));
        PlayDeadlineGuard { id }
    }
}
impl Drop for PlayDeadlineGuard {
    fn drop(&mut self) {
        let mut d = PLAY_DEADLINE.lock().unwrap_or_else(|p| p.into_inner());
        if d.as_ref().is_some_and(|(i, _)| *i == self.id) {
            *d = None;
        }
    }
}

/// True when this play thread was taken over (job id no longer current).
/// Sync `play()` bindings are not registered in `PLAY_JOB` â€” only a *busy*
/// job with a different id counts as a takeover.
fn play_job_superseded() -> bool {
    let id = PLAY_THREAD_JOB.get();
    if id == 0 {
        return false;
    }
    let j = PLAY_JOB.lock().unwrap_or_else(|p| p.into_inner());
    j.busy && j.id != id
}

static PLAY_THREADS: Mutex<Vec<std::thread::JoinHandle<()>>> = Mutex::new(Vec::new());

/// True when the in-flight play is past its budget, or this worker was
/// superseded by a takeover. No deadline / not on a play thread â†’ never up
/// (menu refresh / harvest keep running).
fn play_time_up() -> bool {
    if crate::stopping() || play_job_superseded() {
        return true;
    }
    let id = PLAY_THREAD_JOB.get();
    let d = PLAY_DEADLINE.lock().unwrap_or_else(|p| p.into_inner());
    if id != 0 {
        return d.is_some_and(|(i, t)| i == id && std::time::Instant::now() > t);
    }
    d.is_some_and(|(_, t)| std::time::Instant::now() > t)
}

/// Whether a play is still (believably) running on the job thread.
pub fn play_busy() -> bool {
    let j = PLAY_JOB.lock().unwrap_or_else(|p| p.into_inner());
    j.busy && j.started.is_some_and(|t| t.elapsed() < PLAY_STALE_AFTER)
}

/// The finished play result line, if any; the menu status picks it up.
pub fn play_done() -> Option<String> {
    PLAY_JOB.lock().unwrap_or_else(|p| p.into_inner()).done.take()
}

/// Start a play on the job thread. Returns immediately: `"working..."` when
/// started, or a refusal while another play is still in flight (a stuck one
/// past `PLAY_STALE_AFTER` is taken over, loudly).
pub fn play_async(station: u32, track: u32, label: &str, from_saved_slot: bool) -> String {
    let id = {
        let mut j = PLAY_JOB.lock().unwrap_or_else(|p| p.into_inner());
        if j.busy {
            let stuck = j.started.is_some_and(|t| t.elapsed() >= PLAY_STALE_AFTER);
            if !stuck {
                return tr("still starting the previous song").into();
            }
            crate::log!(
                "radio: play job stuck {:.0}s; taking it over",
                j.started.map_or(0.0, |t| t.elapsed().as_secs_f32())
            );
        }
        j.busy = true;
        j.started = Some(std::time::Instant::now());
        j.done = None;
        let id = PLAY_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        j.id = id;
        id
    };
    let label = label.to_string();
    let handle = std::thread::spawn(move || {
        PLAY_THREAD_JOB.set(id);
        let _deadline = PlayDeadlineGuard::arm(id);
        let s = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            play(station, track, &label, from_saved_slot)
        }))
        .unwrap_or_else(|_| tr("could not start the song").into());
        PLAY_THREAD_JOB.set(0);
        // Drop deadline before publishing so a late Drop cannot race a newer job.
        drop(_deadline);
        if play_job_id_is(id) {
            crate::log!("menu: {s}");
            let mut j = PLAY_JOB.lock().unwrap_or_else(|p| p.into_inner());
            if j.id == id {
                j.busy = false;
                j.started = None;
                j.done = Some(s);
            }
        } else {
            crate::log!("radio: play job {id} superseded; dropping result ({s})");
        }
    });
    let mut threads = PLAY_THREADS.lock().unwrap_or_else(|p| p.into_inner());
    threads.retain(|t| !t.is_finished());
    threads.push(handle);
    "working...".into()
}

fn play_job_id_is(id: u64) -> bool {
    PLAY_JOB.lock().unwrap_or_else(|p| p.into_inner()).id == id
}

/// One-shot TLS job id + deadline for synchronous `play()` callers.
struct SyncPlayBinding {
    _deadline: PlayDeadlineGuard,
}
impl SyncPlayBinding {
    fn enter() -> Self {
        let id = PLAY_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        PLAY_THREAD_JOB.set(id);
        SyncPlayBinding {
            _deadline: PlayDeadlineGuard::arm(id),
        }
    }
}
impl Drop for SyncPlayBinding {
    fn drop(&mut self) {
        PLAY_THREAD_JOB.set(0);
    }
}

/// Find Song's packed (station, track) id, played on the job thread.
pub fn play_packed_async(packed: u64, label: &str) -> String {
    let (station, track) = ((packed >> 32) as u32, packed as u32);
    play_async(station, track, label, false)
}

/// Whether Enter on this Saved Tracks slot would start a play (the slow path
/// that belongs on the job thread) rather than capture into it.
pub fn track_will_play(k: usize, over: bool) -> bool {
    !over && SAVED.lock().unwrap_or_else(|p| p.into_inner()).get(k).is_some_and(|s| s.is_some())
}

/// Saved Tracks Enter on an occupied slot: resolve the slot's label cheaply,
/// then hand the play to the job thread.
pub fn track_activate_async(k: usize) -> String {
    let slot = SAVED.lock().unwrap_or_else(|p| p.into_inner()).get(k).cloned().flatten();
    let Some((st, t, title)) = slot else {
        // Empty slot: falls back to a capture, which is quick and synchronous.
        return track_activate(k, false);
    };
    let label = if is_sane_title(&title) { title } else { track_name(t) };
    play_async(st, t, &label, true)
}

/// Step one station on the unlocked wheel (car or headphones listener).
pub fn retune(next: bool) -> String {
    release_hold();
    let _ = crate::scriptthread::cmd(_TURN_PLAYER_RADIO_ON, &[1]);
    POWER.store(true, Ordering::Relaxed);
    let wheel = wheel();
    if wheel.is_empty() {
        return no_station();
    }
    let Some(cur) = with_station(|h| Some(h)) else {
        // Radio off / no listener: still try the first unlocked station so the
        // row can turn the radio on instead of only complaining.
        let (h, _) = wheel[0];
        return if set_station(h) {
            refresh();
            format!("{} {}", tr("tuned to"), label_for(h))
        } else {
            no_station()
        };
    };
    let n = wheel.len();
    let i = wheel.iter().position(|(h, _)| same_station(*h, cur)).unwrap_or(0);
    let j = if next { (i + 1) % n } else { (i + n - 1) % n };
    let (target, _) = wheel[j];
    crate::log!("radio: retune {} from {cur:08x} to {target:08x} (wheel {i}->{j}/{n})", if next { "next" } else { "prev" });
    if set_station(target) {
        refresh();
        format!("{} {}", tr("tuned to"), label_for(target))
    } else {
        // Last resort: one PAD volley in the requested direction.
        let hash = u64::from(crate::garage::joaat(if next { CTRL_NEXT_RADIO } else { CTRL_PREV_RADIO }));
        for _ in 0..4 {
            press(hash);
            if with_station(|h| Some(h)).is_some_and(|h| !same_station(h, cur)) {
                refresh();
                let l = with_station(|h| Some(label_for(h))).unwrap_or_else(|| label_for(target));
                return format!("{} {l}", tr("tuned to"));
            }
        }
        refresh();
        tr("the station did not change; this build may use other wheel controls").into()
    }
}

/// Player radio power, as the trainer last set it.
pub fn toggle_power() -> String {
    let on = !POWER.load(Ordering::Relaxed);
    POWER.store(on, Ordering::Relaxed);
    let id = if on { _TURN_PLAYER_RADIO_ON } else { _TURN_PLAYER_RADIO_OFF };
    let _ = crate::scriptthread::cmd(id, &[1]);
    format!("{}: {}", tr("Radio"), if on { tr("on") } else { tr("off") })
}

/// The station's broadcast clock jumps forward: past DJ chatter and ads,
/// into whatever the schedule holds next. The engine refuses while the
/// station is frozen.
pub fn skip_station_30() -> String {
    let ok = with_station(|h| {
        use crate::scriptthread::native;
        native(_SKIP_RADIO_STATION_FORWARD, &[u64::from(h), u64::from(30.0f32.to_bits())]).map(|r| r[0] & 0xff != 0)
    });
    // The clock jump drags new schedule entries into the window; harvest them.
    if ok == Some(true) && let Some(h) = with_station(|h| Some(h)) {
        let _ = scan_station_schedule(h);
    }
    match ok {
        Some(true) => format!("{} +30 s", tr("station clock")),
        Some(false) => tr("could not seek; the station may be frozen").into(),
        None => no_station(),
    }
}

/// The closest car's radio, forced on or off through the game's own entity
/// radio path. The engine may want the car's engine running before the
/// sound comes out.
pub fn toggle_entity_radio(g: &Game) -> String {
    let Some(v) = crate::spawn::nearest_vehicle(g, 30.0) else { return tr("no car within 30 m").into() };
    let base = g.base;
    let on = !ENTITY_RADIO.load(Ordering::Relaxed);
    let id = if on { _TURN_ENTITY_RADIO_ON } else { _TURN_ENTITY_RADIO_OFF };
    let ok = crate::scriptthread::call(move || {
        let h = crate::scriptthread::handle_of(base, v);
        if h[0] == 0 {
            return None;
        }
        crate::scriptthread::native(id, &[h[0], h[1], 1])
    })
    .flatten()
    .is_some();
    if ok {
        ENTITY_RADIO.store(on, Ordering::Relaxed);
        format!("{}: {}", tr("Nearest Car Radio"), if on { tr("on") } else { tr("off") })
    } else {
        tr("could not switch the car radio").into()
    }
}

pub fn entity_line() -> &'static str {
    if ENTITY_RADIO.load(Ordering::Relaxed) { tr("on") } else { tr("off") }
}

/// Freeze the tuned station: the radio goes quiet, the game's own lock flag
/// holds the schedule, and a slow seek pin backs that up. Unfreeze resumes the
/// song from the same spot.
pub fn toggle_freeze() -> String {
    let mut hold = HOLD.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((h, _)) = hold.take() {
        drop(hold);
        let _ = crate::scriptthread::cmd(_TURN_PLAYER_RADIO_ON, &[1]);
        let _ = crate::scriptthread::cmd(UNFREEZE_RADIO_STATION, &[u64::from(h)]);
        POWER.store(true, Ordering::Relaxed);
        refresh();
        return tr("station unfrozen").into();
    }
    drop(hold);
    match with_station(|h| {
        use crate::scriptthread::native;
        let lo = |id: u64| f32::from_bits(native(id, &[u64::from(h)]).map_or(0, |r| r[0] as u32));
        let (t, r, d) = (lo(_GET_CURRENT_TRACK_TIME), lo(_GET_CURRENT_TRACK_TIME_REMAINING), lo(_GET_CURRENT_TRACK_DURATION));
        crate::log!("radio: freeze {h:08x} time {t:.1} rem {r:.1} dur {d:.1}");
        let pin = if t > 0.05 && t < d { t } else if r > 0.05 && r < d { (d - r).max(0.0) } else { t };
        Some((h, pin))
    }) {
        Some((h, pin)) => {
            *HOLD.lock().unwrap_or_else(|p| p.into_inner()) = Some((h, pin));
            let _ = crate::scriptthread::cmd(FREEZE_RADIO_STATION, &[u64::from(h)]);
            let _ = crate::scriptthread::cmd(_TURN_PLAYER_RADIO_OFF, &[1]);
            POWER.store(false, Ordering::Relaxed);
            refresh();
            tr("station frozen").into()
        }
        None => no_station(),
    }
}

fn is_outside_at(pos: [f32; 3]) -> Option<bool> {
    let args = crate::scriptthread::v3(pos);
    crate::scriptthread::native(IS_COLLISION_MARKED_OUTSIDE, &args).map(|r| r[0] & 0xff != 0)
}

// Only query the listener for the first in-range exterior source this tick.
// An unknown listener result applies to every source, too.
fn emitter_occlusion(
    listener_pos: [f32; 3],
    mut outside_at: impl FnMut([f32; 3]) -> Option<bool>,
) -> impl FnMut([f32; 3]) -> bool {
    let mut listener = None;
    move |source_pos| {
        let outside = *listener.get_or_insert_with(|| outside_at(listener_pos));
        outside.is_some_and(|a| outside_at(source_pos).is_some_and(|b| a != b))
    }
}

/// Inspects a vehicle's `audRadioEmitter` (ONLY call on known vehicle script handles).
/// Returns `Some((is_wktt, is_active))`.
fn vehicle_emitter_state(veh_handle: [u64; 2]) -> Option<(bool, bool)> {
    let (station, active) = vehicle_station(veh_handle)?;
    Some((crate::custom_radio::station_hook::station_is_custom(station), active))
}

fn vehicle_station(veh_handle: [u64; 2]) -> Option<(u64, bool)> {
    let base = crate::scriptthread::game_base();
    if base == 0 {
        return None;
    }
    let mut handle = veh_handle;
    let resolve: unsafe extern "system" fn(*mut [u64; 2]) -> u64 =
        unsafe { std::mem::transmute(base + 0x0035_0170) };
    let physical = unsafe { resolve(&mut handle) };
    if physical == 0
        || !crate::mem::ptr_ok(physical)
        || crate::mem::read::<u8>(physical + 0x30) != Some(2)
    {
        return None;
    }
    let audio_fn: unsafe extern "system" fn(u64) -> u64 =
        unsafe { std::mem::transmute(base + 0x0183_B4C0) };
    let emitter = unsafe { audio_fn(physical) };
    if emitter == 0 || !crate::mem::ptr_ok(emitter) {
        return None;
    }
    let st = crate::mem::read::<u64>(emitter + 0x1c0).unwrap_or(0);
    let on = crate::mem::read::<u8>(emitter + 0x3d7).unwrap_or(0) == 1;
    let state = crate::mem::read::<u32>(emitter + 0x38c).unwrap_or(0);
    Some((st, on || (1..=4).contains(&state)))
}

fn query_player_station() -> Option<u32> {
    use crate::scriptthread::native;
    let idx = native(GET_PLAYER_RADIO_STATION_INDEX, &[]).map(|r| r[0] as u32 as i32);
    if !idx.is_none_or(|i| (0..0xff).contains(&i)) {
        return None;
    }
    idx.and_then(|i| native(GET_RADIO_STATION_NAME, &[i as u64]))
        .map(|r| r[0] as u32)
        .filter(|&h| h != 0)
        .or_else(|| {
            native(_GET_PLAYER_RADIO_STATION_HASH, &[])
                .map(|r| r[0] as u32)
                .filter(|&h| h != 0)
        })
}

fn vehicle_is_open_air(v: [u64; 2]) -> bool {
    use crate::scriptthread::native;
    if let Some(cls) = native(GET_VEHICLE_CLASS, &[v[0], v[1]]).map(|r| r[0] as u32) {
        // 8 = Motorcycles, 13 = Cycles, 14 = Boats
        if matches!(cls, 8 | 13 | 14) {
            return true;
        }
    }
    (0..6).any(|d| {
        native(GET_VEHICLE_DOOR_ANGLE_RATIO, &[v[0], v[1], d])
            .is_some_and(|r| f32::from_bits(r[0] as u32) > 0.12)
    })
}

fn nearby_wktt_vehicles(base: u64, listener_pos: [f32; 3], radius: f32) -> Vec<(u64, [f32; 3])> {
    use crate::custom_radio::station_hook::{emitter_is_active_wktt, vehicle_ptr_emitter};
    use crate::mem::{ptr_ok, read};
    let ptr = |x: u64| read::<u64>(x).filter(|&v| ptr_ok(v)).unwrap_or(0);
    let pool = ptr(base + crate::build::BUILDS[0].offsets.entity_pools + 2 * 8);
    if pool == 0 {
        return Vec::new();
    }
    let storage = ptr(pool);
    let elem = u64::from(read::<u32>(pool + 8).unwrap_or(0));
    let n = read::<u32>(pool + 0x0c).unwrap_or(0);
    let flags = ptr(pool + 0x28);
    let occ = read::<u32>(pool + 0x30).unwrap_or(0);
    if storage == 0 || flags == 0 || occ == 0 || !(1..=0x4_0000).contains(&elem) {
        return Vec::new();
    }
    let r2 = radius * radius;
    let mut out = Vec::new();
    // Unlocked pool: recheck candidates immediately before using each vehicle.
    for i in crate::custom_radio::station_hook::radio_pool_candidates::<true>(flags, n, occ) {
        let v = storage + i * elem;
        let Some(pos) = crate::game::world_position(v) else {
            continue;
        };
        if !pos.iter().all(|x| x.is_finite()) {
            continue;
        }
        let dx = pos[0] - listener_pos[0];
        let dy = pos[1] - listener_pos[1];
        let dz = pos[2] - listener_pos[2];
        if dx * dx + dy * dy + dz * dz > r2 {
            continue;
        }
        if let Some(em) = vehicle_ptr_emitter(v) {
            if emitter_is_active_wktt(em) {
                out.push((v, pos));
            }
        }
    }
    out
}

#[derive(Clone, Copy)]
struct CarRadio {
    handle: [u64; 2],
    station: u64,
    active: bool,
    running: bool,
    keep: bool,
    seated_at: std::time::Instant,
}

impl CarRadio {
    fn command(self, previous: Option<Self>) -> Option<u64> {
        if self.running || self.station == 0 {
            return None;
        }
        let prior = previous.filter(|p| p.handle == self.handle && p.station == self.station);
        if !self.keep && self.active && prior.is_none_or(|p| p.running || p.keep || !p.active) {
            return Some(_TURN_ENTITY_RADIO_OFF);
        }
        // Only bridge shutdown once. Never retune or revive a manually silenced car.
        if self.keep && prior.is_some_and(|p| p.running && p.active) {
            return Some(_TURN_ENTITY_RADIO_ON);
        }
        None
    }
}

fn update_car_radio(seated: Option<[u64; 2]>, keep: bool) -> Option<CarRadio> {
    use crate::scriptthread::native;
    static LAST_CAR: Mutex<Option<CarRadio>> = Mutex::new(None);
    let mut last = LAST_CAR.lock().unwrap_or_else(|p| p.into_inner());
    let previous = *last;
    // After the exit animation, only revisit the parked car on a settings change.
    let dormant = seated.is_none() && previous.is_some_and(|p| p.seated_at.elapsed() >= Duration::from_secs(8));
    let (handle, seated_at) = match (seated, previous) {
        (Some(h), _) => (h, std::time::Instant::now()),
        (None, Some(p)) if !dormant || p.keep != keep => (p.handle, p.seated_at),
        _ => return None,
    };
    *last = None;
    let (station, active) = vehicle_station(handle)?;
    if dormant && previous.is_some_and(|p| p.station != station || p.running) {
        return None;
    }
    let result = native(IS_VEHICLE_ENGINE_ON, &handle)?;
    let car = CarRadio { handle, station, active, running: result[0] & 0xff != 0, keep, seated_at };
    if let Some(id) = car.command(previous)
        && (id == _TURN_ENTITY_RADIO_OFF || POWER.load(Ordering::Relaxed))
    {
        native(id, &[handle[0], handle[1], 1]);
    }
    *last = Some(car);
    Some(car)
}

/// Runs on the game script thread: keeps a held song pinned.
pub fn tick() {
    use crate::custom_radio::spatial::{
        EmitterProfile, MODE_INTERIOR, SpatialParams, combine_spatial, compute_emitter_spatial, emitter_in_range,
    };
    use crate::custom_radio::station_hook::{CUSTOM_STATION_KEY, active_wktt_world_emitters};
    use crate::scriptthread::{GET_ENTITY_COORDS, PLAYER_PED_ID, native, to_v3};
    static LAST_CR: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    static RECENT_VEHS: Mutex<Vec<[u64; 2]>> = Mutex::new(Vec::new());

    crate::custom_radio::headbang::check_exit_fast();

    let custom = crate::custom_radio::mode() != crate::custom_radio::SourceMode::Off;
    let mut last_cr = LAST_CR.lock().unwrap_or_else(|p| p.into_inner());
    if last_cr.is_none_or(|t| t.elapsed() >= Duration::from_millis(if custom { 25 } else { 100 })) {
        *last_cr = Some(std::time::Instant::now());
        let ped = native(PLAYER_PED_ID, &[]).filter(|r| r[0] != 0);
        let veh = ped
            .and_then(|p| native(GET_VEHICLE_PED_IS_USING, &[p[0], p[1], 0]))
            .filter(|r| r[0] != 0);
        // Wait until seated before switching to the interior cabin branch so
        // door-opening / boarding animations keep Clef earbuds or exterior
        // vehicle audio alive without a drop.
        let seated = veh.is_some()
            && ped.is_some_and(|p| {
                native(IS_PED_SITTING_IN_ANY_VEHICLE, &[p[0], p[1]])
                    .is_some_and(|r| r[0] & 0xff != 0)
            });
        let keep = PARKED.load(Ordering::Relaxed);
        let car = update_car_radio(veh.filter(|_| seated).map(|v| [v[0], v[1]]), keep);
        if custom {
            let player_wktt = POWER.load(Ordering::Relaxed)
                && query_player_station() == Some(CUSTOM_STATION_KEY);

            let (want_play, in_veh, direct_stereo, spatial_params) = if let Some(v) = veh.filter(|_| seated) {
                let vh = [v[0], v[1]];
                let engine_on = car.map(|c| c.running).unwrap_or_else(|| {
                    native(IS_VEHICLE_ENGINE_ON, &vh).is_some_and(|r| r[0] & 0xff != 0)
                });
                let veh_st = car.map(|c| (crate::custom_radio::station_hook::station_is_custom(c.station), c.active));
                let seated_wktt = player_wktt
                    || (POWER.load(Ordering::Relaxed) && veh_st == Some((true, true)));
                let (audible, via_car) = if !seated_wktt || (!keep && !engine_on && !native(GET_VEHICLE_CLASS, &vh).is_some_and(|r| r[0] as u32 == 13)) {
                    let mut recent = RECENT_VEHS.lock().unwrap_or_else(|p| p.into_inner());
                    recent.retain(|r| r[0] != vh[0]);
                    (false, false)
                } else if engine_on {
                    let mut recent = RECENT_VEHS.lock().unwrap_or_else(|p| p.into_inner());
                    recent.retain(|r| r[0] != vh[0]);
                    recent.insert(0, vh);
                    recent.truncate(4);
                    (true, true)
                } else {
                    match veh_st {
                        Some((true, true)) => {
                            let mut recent = RECENT_VEHS.lock().unwrap_or_else(|p| p.into_inner());
                            recent.retain(|r| r[0] != vh[0]);
                            recent.insert(0, vh);
                            recent.truncate(4);
                            (true, true)
                        }
                        Some((true, false)) => {
                            let is_cycle = native(GET_VEHICLE_CLASS, &vh)
                                .is_some_and(|r| r[0] as u32 == 13);
                            (is_cycle, false)
                        }
                        Some((false, _)) | None => (true, false),
                    }
                };
                let sp = if audible {
                    SpatialParams::DIRECT
                } else {
                    SpatialParams::SILENT
                };
                (audible, via_car, true, sp)
            } else if player_wktt {
                // Priority 1: Clef earbuds / headphones on foot
                (true, false, true, SpatialParams::DIRECT)
            } else {
                // Priority 2: World 3D emitters (stereos/boomboxes + nearby/recent WKTT vehicles)
                let listener = crate::esp::camera_listener().or_else(|| {
                    let cam_pos = native(GET_GAMEPLAY_CAM_COORD, &[])
                        .map(|r| to_v3(&r))
                        .or_else(|| {
                            ped.and_then(|p| native(GET_ENTITY_COORDS, &[p[0], p[1], 0]).map(|r| to_v3(&r)))
                        })
                        .filter(|p| p.iter().all(|x| x.is_finite()))?;
                    let yaw = native(GET_GAMEPLAY_CAM_ROT, &[2])
                        .map(|r| to_v3(&r)[2].to_radians())
                        .unwrap_or(0.0);
                    let fwd = [yaw.sin(), yaw.cos(), 0.0];
                    let right = [yaw.cos(), -yaw.sin(), 0.0];
                    Some((cam_pos, fwd, right))
                });

                if let Some((lp, fwd, right)) = listener {
                    let base = crate::scriptthread::game_base();
                    let mut occluded = emitter_occlusion(lp, is_outside_at);
                    let mut contribs = Vec::new();

                    for e in active_wktt_world_emitters() {
                        if e.is_frontend {
                            contribs.push(SpatialParams::DIRECT);
                        } else if emitter_in_range(lp, e.pos, e.max_distance) {
                            contribs.push(compute_emitter_spatial(
                                lp,
                                fwd,
                                right,
                                e.pos,
                                e.max_distance,
                                if e.is_static { EmitterProfile::StaticRadio } else { EmitterProfile::OpenAir },
                                occluded(e.pos),
                            ));
                        }
                    }

                    // Even while muted, a nearby match keeps a recent handle alive.
                    // Keep the full discovery radius for this deduplication.
                    const VEHICLE_RANGE: f32 = 34.0;
                    let powered = POWER.load(Ordering::Relaxed);
                    let need_vehicles = powered || !RECENT_VEHS.lock().unwrap_or_else(|p| p.into_inner()).is_empty();
                    let nearby = if need_vehicles && base != 0 {
                        nearby_wktt_vehicles(base, lp, 40.0)
                    } else {
                        Vec::new()
                    };
                    for &(vptr, veh_pos) in &nearby {
                        if !powered || !emitter_in_range(lp, veh_pos, VEHICLE_RANGE) {
                            continue;
                        }
                        let vh = crate::scriptthread::handle_of(base, vptr);
                        if !keep && (vh[0] == 0
                            || !native(IS_VEHICLE_ENGINE_ON, &vh).is_some_and(|r| r[0] & 0xff != 0)) {
                            continue;
                        }
                        let profile = if vh[0] != 0 && vehicle_is_open_air(vh) {
                            EmitterProfile::VehicleOpen
                        } else {
                            EmitterProfile::VehicleClosed
                        };
                        contribs.push(compute_emitter_spatial(
                            lp,
                            fwd,
                            right,
                            veh_pos,
                            VEHICLE_RANGE,
                            profile,
                            occluded(veh_pos),
                        ));
                    }

                    {
                        let mut recent = RECENT_VEHS.lock().unwrap_or_else(|p| p.into_inner());
                        recent.retain(|&lv| {
                            let Some(veh_pos) = native(GET_ENTITY_COORDS, &[lv[0], lv[1], 0])
                                .map(|r| to_v3(&r))
                                .filter(|p| p.iter().all(|x| x.is_finite()))
                            else {
                                return false;
                            };
                            if !nearby.is_empty() {
                                let mut h = lv;
                                let resolve: unsafe extern "system" fn(*mut [u64; 2]) -> u64 =
                                    unsafe { std::mem::transmute(base + 0x0035_0170) };
                                let vptr = unsafe { resolve(&mut h) };
                                if vptr != 0 && nearby.iter().any(|&(ptr, _)| ptr == vptr) {
                                    return true;
                                }
                            }
                            let veh_st = vehicle_emitter_state(lv);
                            if let Some((false, _)) = veh_st {
                                return false;
                            }
                            // Keep pruning invalid and retuned handles even while inaudible.
                            if !powered || !emitter_in_range(lp, veh_pos, VEHICLE_RANGE) {
                                return true;
                            }
                            let active = native(IS_VEHICLE_ENGINE_ON, &[lv[0], lv[1]])
                                .is_some_and(|r| r[0] & 0xff != 0)
                                || (keep && veh_st == Some((true, true)));
                            if active {
                                let profile = if vehicle_is_open_air(lv) {
                                    EmitterProfile::VehicleOpen
                                } else {
                                    EmitterProfile::VehicleClosed
                                };
                                contribs.push(compute_emitter_spatial(
                                    lp,
                                    fwd,
                                    right,
                                    veh_pos,
                                    VEHICLE_RANGE,
                                    profile,
                                    occluded(veh_pos),
                                ));
                            }
                            true
                        });
                    }

                    let combined = combine_spatial(&contribs);
                    let direct = (combined.mode & MODE_INTERIOR) != 0;
                    let on = direct || !combined.gain.is_quiet();
                    (on, false, direct, combined)
                } else {
                    (false, false, false, SpatialParams::SILENT)
                }
            };

            crate::custom_radio::tick(
                want_play,
                in_veh,
                direct_stereo,
                spatial_params,
                ped.map(|r| [r[0], r[1]]),
                veh.map(|r| [r[0], r[1]]),
            );
        }
    }
    drop(last_cr);
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let Some((h, pin)) = *HOLD.lock().unwrap_or_else(|p| p.into_inner()) else { return };
    let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
    if last.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
        return;
    }
    *last = Some(std::time::Instant::now());
    native(_SKIP_RADIO_CURRENT_TRACK_TO_TIME, &[u64::from(h), u64::from(pin.to_bits())]);
}

/// Unfreezes a held song and brings the radio back before the hook goes away.
pub fn shutdown() {
    crate::custom_radio::shutdown();
    let handles = std::mem::take(&mut *PLAY_THREADS.lock().unwrap_or_else(|p| p.into_inner()));
    for t in handles {
        let _ = t.join();
    }
    // The script tick also takes HOLD. Drop the lock before waiting for it.
    release_hold();
    // A leaked pending slot would keep re-triggering its song after unload;
    // sweep every station object this session touched.
    for (_, obj, _) in STATION_CACHE.lock().unwrap_or_else(|p| p.into_inner()).iter() {
        clear_pending(*obj);
    }
}

pub const SAVED_COUNT: usize = 50;
/// Slots shown per Saved Tracks page (5 pages of 10).
pub const SAVED_PAGE_SIZE: usize = 10;
pub const SAVED_PAGES: usize = SAVED_COUNT / SAVED_PAGE_SIZE;
/// Station hash, track hash, and a display title (may be empty â†’ resolve later).
static SAVED: Mutex<[Option<(u32, u32, String)>; SAVED_COUNT]> = Mutex::new([const { None }; SAVED_COUNT]);

fn songs_titles() -> &'static HashMap<u32, String> {
    static MAP: std::sync::OnceLock<HashMap<u32, String>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let mut m = HashMap::new();
        for (_st, t, n) in parse_songs(&crate::props::data_text("radio_songs.txt").unwrap_or_default()) {
            m.entry(t).or_insert_with(|| n.clone());
            let aud = aud_hash(t);
            if aud != t {
                m.entry(aud).or_insert(n);
            } else {
                let _ = n;
            }
        }
        m
    })
}

/// Title from live cache / `radio_songs.txt` / `radio_names.txt` (no `SAVED` lock).
fn track_name_files(t: u32) -> String {
    if let Some(n) = live_title_of(t) {
        return n;
    }
    let lookup = |id: u32| {
        songs_titles()
            .get(&id)
            .or_else(|| songs_titles().get(&aud_hash(id)))
            .or_else(|| names_map().get(&id))
            .or_else(|| names_map().get(&aud_hash(id)))
            .cloned()
    };
    if let Some(n) = lookup(t) {
        return n;
    }
    // Live capture id â†’ catalog title via learned alias.
    if let Some(a) = alias_of(t)
        && let Some(n) = lookup(a).or_else(|| live_title_of(a))
    {
        return n;
    }
    format!("{} {t:08x}", tr("Track"))
}

/// Best display title for a track hash: saved title, live cache, songs catalog,
/// names file, then a hex fallback. Never calls back into code that already holds `SAVED`.
fn track_name(t: u32) -> String {
    let saved_title = SAVED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .flatten()
        .find(|(_, trk, title)| same_track(*trk, t) && is_sane_title(title))
        .map(|(_, _, title)| title.clone());
    if let Some(title) = saved_title {
        return title;
    }
    track_name_files(t)
}

fn capture_title(track: u32) -> String {
    if let Some((artist, song)) = now_playing_labels() {
        let combined = format!("{artist} - {song}");
        if let Some(s) = sanitize_title(&combined) {
            remember_live_title(None, track, &s);
            return s;
        }
    }
    let n = track_name(track);
    sanitize_title(&n).unwrap_or_default()
}

pub fn saved_to_settings() -> String {
    let mut out = format!("radio_parked={}\n", PARKED.load(Ordering::Relaxed) as u8);
    {
        let saved = SAVED.lock().unwrap_or_else(|p| p.into_inner());
        for (k, s) in saved.iter().enumerate() {
            if let Some((st, t, title)) = s {
                out.push_str(&format!("radiotrack{}={st:x},{t:x}\n", k + 1));
                let clean = title.replace(['\n', '\r'], " ").trim().to_string();
                if let Some(clean) = sanitize_title(&clean) {
                    out.push_str(&format!("radiotracktitle{}={clean}\n", k + 1));
                }
            }
        }
    }
    {
        let titles = live_titles().lock().unwrap_or_else(|p| p.into_inner());
        let stations = live_stations().lock().unwrap_or_else(|p| p.into_inner());
        let mut rows: Vec<(u32, Option<u32>, String)> = titles
            .iter()
            .filter(|(_, t)| is_sane_title(t))
            .map(|(&h, t)| {
                let st = stations.get(&h).copied().or_else(|| stations.get(&aud_hash(h)).copied());
                (h, st, t.clone())
            })
            .collect();
        // Prefer the full live hash over its 29-bit form when both are cached.
        rows.sort_by_key(|(h, _, _)| (aud_hash(*h), !(*h > aud_hash(*h))));
        rows.dedup_by_key(|(h, _, _)| aud_hash(*h));
        rows.sort_by_key(|(h, _, _)| *h);
        // Cap so the harvested library cannot grow the settings file forever.
        for (i, (h, st, title)) in rows.into_iter().take(LIVE_TITLE_ROWS).enumerate() {
            let clean = title.replace(['\n', '\r'], " ");
            match st {
                // The station is the play path's other half â€” keep it with the
                // title so Find Song can list this row as playable.
                Some(st) => out.push_str(&format!("radiolivetitle{}={h:x},{st:x},{clean}\n", i + 1)),
                None => out.push_str(&format!("radiolivetitle{}={h:x},{clean}\n", i + 1)),
            }
        }
    }
    let aliases = aliases().lock().unwrap_or_else(|p| p.into_inner());
    let mut pairs: Vec<(u32, u32)> = aliases
        .iter()
        .filter(|(a, b)| *a < *b)
        .map(|(&a, &b)| (a, b))
        .collect();
    pairs.sort_unstable();
    for (i, (a, b)) in pairs.into_iter().enumerate() {
        out.push_str(&format!("radioalias{}={a:x},{b:x}\n", i + 1));
    }
    // Human-readable / shippable twin of the learned playable rows.
    save_songs_cache();
    out
}

/// Header for `songs.cache.txt` beside the log (vehicles.cache-style).
const SONGS_CACHE_HEADER: &str = "# mktrainervi-songs-cache v1";

/// Playable learned rows only: `liveHex stationHex Artist - Song`, grouped by
/// station for readability. Same field order as `radio_songs.txt` so a shipped
/// file drops into `mods\mktrainervi\songs.cache.txt` and loads cold.
fn format_songs_cache(rows: &[(u32, u32, String)]) -> String {
    let mut out = String::from(SONGS_CACHE_HEADER);
    out.push('\n');
    out.push_str("# liveHash stationHash Artist - Song\n");
    out.push_str("# Rows with a station are one-press Find Song / Saved paths.\n");
    let mut last_st = None;
    for (st, live, title) in rows {
        if last_st != Some(*st) {
            last_st = Some(*st);
            out.push_str(&format!("# --- {} ({st:08x}) ---\n", label_for(*st)));
        }
        let clean = title.replace(['\n', '\r'], " ");
        out.push_str(&format!("{live:08x} {st:08x} {clean}\n"));
    }
    out
}

fn playable_learned_rows() -> Vec<(u32, u32, String)> {
    let titles = live_titles().lock().unwrap_or_else(|p| p.into_inner());
    let stations = live_stations().lock().unwrap_or_else(|p| p.into_inner());
    let mut rows: Vec<(u32, u32, String)> = titles
        .iter()
        .filter(|(_, t)| is_sane_title(t))
        .filter_map(|(&h, t)| {
            let st = stations.get(&h).copied().or_else(|| stations.get(&aud_hash(h)).copied())?;
            Some((st, h, t.clone()))
        })
        .collect();
    rows.sort_by_key(|(st, h, _)| (*st, aud_hash(*h), !(*h > aud_hash(*h))));
    rows.dedup_by_key(|(st, h, _)| (*st, aud_hash(*h)));
    rows.sort_by(|(st, _, t), (st2, _, t2)| {
        (st, t.to_ascii_lowercase()).cmp(&(st2, t2.to_ascii_lowercase()))
    });
    rows.into_iter().take(LIVE_TITLE_ROWS).collect()
}

fn save_songs_cache() {
    let rows = playable_learned_rows();
    if rows.is_empty() {
        return;
    }
    let Some(path) = crate::log::beside("songs.cache.txt") else { return };
    let data = format_songs_cache(&rows);
    let tmp = path.with_file_name("songs.cache.tmp");
    if std::fs::write(&tmp, &data).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
        return;
    }
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::write(path, data);
}

/// Load shipped or previously harvested `songs.cache.txt` into the live library.
/// Called before settings `radiolivetitleN` so session settings still win on
/// conflicts. File beside the log first, then optional research/data copy.
fn load_songs_cache() {
    let text = crate::log::beside("songs.cache.txt")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .or_else(|| crate::props::data_text("songs.cache.txt"))
        .unwrap_or_default();
    if text.is_empty() {
        return;
    }
    let rows = parse_songs(&text);
    if rows.is_empty() {
        return;
    }
    for (st, live, title) in &rows {
        remember_live_title(Some(*st), *live, title);
    }
    crate::log!("radio: loaded {} playable path(s) from songs.cache.txt", rows.len());
}

/// Rows of learned live titles kept in `settings.txt`. The harvest can learn
/// hundreds over a long session; the cap keeps the file bounded (oldest rows
/// beyond it are simply not re-read after a restart).
const LIVE_TITLE_ROWS: usize = 512;

/// One `radiolivetitleN` row. New format `liveHex,stationHex,title` (written
/// since the Find Song harvest), legacy `liveHex,title`. A legacy title that
/// happens to parse as hex with a comma after it would misread as new-format â€”
/// real song titles never do; the ambiguity is accepted for back-compat.
fn parse_live_title_row(v: &str) -> Option<(u32, Option<u32>, String)> {
    let mut parts = v.splitn(3, ',');
    let live = u32::from_str_radix(parts.next()?.trim(), 16).ok()?;
    if live == 0 {
        return None;
    }
    let second = parts.next()?;
    // Grab the tail once: the new-format probe below must not eat it from the
    // iterator when the station field turns out not to be hex.
    let third = parts.next();
    if let (Some(t), Ok(station)) = (&third, u32::from_str_radix(second.trim(), 16)) {
        // live,station,title â€” title may itself contain commas (third+ holds them).
        return Some((live, (station != 0).then_some(station), t.to_string()));
    }
    // Legacy live,title â€” a comma inside the title kept the tail together.
    Some((live, None, match third {
        Some(rest) => format!("{second},{rest}"),
        None => second.to_string(),
    }))
}

pub fn saved_from_settings(get: &dyn Fn(&str) -> Option<String>) {
    PARKED.store(get("radio_parked").as_deref() != Some("0"), Ordering::Relaxed);
    // Shipped / harvested playable paths first; settings rows below override.
    load_songs_cache();
    for i in 1..=64 {
        let Some(v) = get(&format!("radioalias{i}")) else { break };
        let Some((a, b)) = v.split_once(',') else { continue };
        let Ok(a) = u32::from_str_radix(a.trim(), 16) else { continue };
        let Ok(b) = u32::from_str_radix(b.trim(), 16) else { continue };
        remember_alias(a, b);
    }
    for i in 1..=LIVE_TITLE_ROWS {
        let Some(v) = get(&format!("radiolivetitle{i}")) else { break };
        let Some((live, station, title)) = parse_live_title_row(&v) else { continue };
        remember_live_title(station, live, title.trim());
    }
    let mut loaded: Vec<(u32, u32, String)> = Vec::new();
    {
        let mut saved = SAVED.lock().unwrap_or_else(|p| p.into_inner());
        for (k, slot) in saved.iter_mut().enumerate() {
            *slot = get(&format!("radiotrack{}", k + 1)).and_then(|v| {
                let (st, t) = v.split_once(',')?;
                let st = u32::from_str_radix(st.trim(), 16).ok()?;
                let t = u32::from_str_radix(t.trim(), 16).ok()?;
                let mut title = get(&format!("radiotracktitle{}", k + 1)).unwrap_or_default();
                if !is_sane_title(&title) {
                    title.clear();
                }
                if title.is_empty() {
                    let named = track_name_files(t);
                    if is_sane_title(&named) {
                        title = named;
                    }
                }
                Some((st, t, title))
            });
            if let Some((st, t, title)) = slot.clone() {
                loaded.push((st, t, title));
            }
        }
    }
    // Outside SAVED lock â€” remember_live_title may backfill slots.
    for (st, t, title) in loaded {
        if is_sane_title(&title) {
            remember_live_title(Some(st), t, &title);
        }
    }
    // One cache summary at startup: what the caches actually hold before the
    // session touches the radio, so a log can be read without guessing.
    let saved = SAVED.lock().unwrap_or_else(|p| p.into_inner()).iter().flatten().count();
    let titled = {
        let m = live_titles().lock().unwrap_or_else(|p| p.into_inner());
        let mut forms: Vec<u32> = m.keys().copied().collect();
        forms.sort_unstable_by_key(|&h| aud_hash(h));
        forms.dedup_by_key(|&mut h| aud_hash(h));
        forms.len()
    };
    let alias_pairs = aliases().lock().unwrap_or_else(|p| p.into_inner()).len() / 2;
    crate::log!(
        "radio: caches â€” {saved} saved track(s), {titled} live title(s), {alias_pairs} alias pair(s); names file {} entries, songs file {} rows",
        names_map().len(),
        songs_rows().len()
    );
}

fn capture_now() -> Option<(u32, u32, String)> {
    let (h, t) = with_station(|h| {
        use crate::scriptthread::native;
        let t = native(GET_CURRENT_TRACK_SOUND_NAME, &[u64::from(h)]).filter(|r| r[0] != 0)?[0] as u32;
        Some((h, t))
    })?;
    let title = capture_title(t);
    note_heard(h, t, 0);
    Some((h, t, title))
}

fn save_slot(k: usize, (st, t, title): (u32, u32, String)) -> String {
    let title = sanitize_title(&title).unwrap_or_default();
    let shown = if title.is_empty() { track_name(t) } else { title.clone() };
    if let Some(slot) = SAVED.lock().unwrap_or_else(|p| p.into_inner()).get_mut(k) {
        *slot = Some((st, t, title.clone()));
    }
    if is_sane_title(&title) {
        remember_live_title(Some(st), t, &title);
    }
    crate::log!("radio: saved slot {} station {st:08x} track {t:08x} -> {shown}", k + 1);
    format!("{} {}: {} {shown}", tr("Slot"), k + 1, tr("saved"))
}

/// Enter on a saved track slot plays it (tuning to its station first); an
/// empty slot, or Right, captures what is playing now into it.
pub fn track_activate(k: usize, over: bool) -> String {
    let saved = SAVED.lock().unwrap_or_else(|p| p.into_inner()).get(k).cloned().flatten();
    if let (Some((st, t, title)), false) = (saved, over) {
        let label = if is_sane_title(&title) {
            title
        } else {
            track_name(t)
        };
        return play(st, t, &label, true);
    }
    match capture_now() {
        Some(pair) => save_slot(k, pair),
        None => no_station(),
    }
}

pub fn track_label(k: usize) -> String {
    // Clone out before any further work â€” a `match` on `SAVED.lock()â€¦` keeps the
    // guard alive through the arms, and `track_name` would deadlock the menu.
    let slot = SAVED.lock().unwrap_or_else(|p| p.into_inner()).get(k).cloned().flatten();
    match slot {
        Some((_, t, title)) => {
            let name = if is_sane_title(&title) {
                title
            } else {
                track_name_files(t)
            };
            format!("{} {}: {name}", tr("Slot"), k + 1)
        }
        None => format!("{} {}: {}", tr("Slot"), k + 1, tr("empty")),
    }
}

/// Capture what is playing into the first empty slot.
pub fn capture_free() -> String {
    let free = SAVED.lock().unwrap_or_else(|p| p.into_inner()).iter().position(|s| s.is_none());
    match (capture_now(), free) {
        (Some(pair), Some(k)) => save_slot(k, pair),
        (Some(_), None) => tr("every slot is full; save over one in Saved Tracks").into(),
        (None, _) => no_station(),
    }
}

/// One data line of `radio_songs.txt` / `songs.cache.txt`:
/// `<trackhash-hex> <stationhash-hex> <display name>`. Comment lines (`#â€¦`) skip.
fn parse_songs(text: &str) -> Vec<(u32, u32, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                return None;
            }
            let mut w = l.splitn(3, ' ');
            let t = u32::from_str_radix(w.next()?.trim().trim_start_matches("0x"), 16).ok()?;
            let s = u32::from_str_radix(w.next()?.trim().trim_start_matches("0x"), 16).ok()?;
            let n = w.next()?.trim();
            let n = sanitize_title(n)?;
            (t != 0 && s != 0).then_some((s, t, n))
        })
        .collect()
}

/// Parsed `radio_songs.txt`, read once. Title learning used to re-read and
/// re-parse the file per call; the schedule scan can call it many times.
fn songs_rows() -> &'static Vec<(u32, u32, String)> {
    static ROWS: std::sync::OnceLock<Vec<(u32, u32, String)>> = std::sync::OnceLock::new();
    ROWS.get_or_init(|| parse_songs(&crate::props::data_text("radio_songs.txt").unwrap_or_default()))
}

/// The Find Song catalog: the **learned library** first â€” every live id the
/// harvest titled, with the station it plays on, so Enter starts it exactly
/// like a Saved replay â€” then `radio_songs.txt` rows (shipped + beside-log)
/// that are not already covered by a learned row, then the Saved slots.
/// Playable cold paths also load from shipped / beside-log `songs.cache.txt`.
pub fn songs() -> Vec<(u64, String, String)> {
    // Clone out of the lock first â€” `track_name_files` must not nest `SAVED`
    // (that deadlocked menu open / Find Song catalog load).
    let saved: Vec<(u32, u32, String)> = SAVED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .flatten()
        .map(|(s, t, title)| (*s, *t, title.clone()))
        .collect();
    // Learned rows: (station, live id, title) with the station known â€” the
    // pair is the "correct path"; packed it is playable from cold, like Saved.
    let learned: Vec<(u32, u32, String)> = {
        let titles = live_titles().lock().unwrap_or_else(|p| p.into_inner());
        let stations = live_stations().lock().unwrap_or_else(|p| p.into_inner());
        let mut rows: Vec<(u32, u32, String)> = titles
            .iter()
            .filter(|(_, t)| is_sane_title(t))
            .filter_map(|(&h, t)| {
                let st = stations.get(&h).copied().or_else(|| stations.get(&aud_hash(h)).copied())?;
                Some((st, h, t.clone()))
            })
            .collect();
        // Prefer the full live hash over its 29-bit form, and one row per
        // (station, title) so a recapture or reordered label does not
        // double-list a song.
        let title_key = |t: &str| {
            let mut w = label_tokens(t);
            w.sort();
            w.join(" ")
        };
        rows.sort_by_key(|(s, h, _)| (*s, aud_hash(*h), !(*h > aud_hash(*h))));
        rows.dedup_by_key(|(s, h, _)| (*s, aud_hash(*h)));
        rows.sort_by(|(s, _, t), (s2, _, t2)| (s, title_key(t)).cmp(&(s2, title_key(t2))));
        rows.dedup_by(|(s, _, a), (s2, _, b)| s == s2 && title_key(a) == title_key(b));
        rows.into_iter()
            // Saved slots already list these under their own group.
            .filter(|(_, h, _)| !saved.iter().any(|(_, t, _)| same_track(*t, *h)))
            .collect()
    };
    let learned_tokens: Vec<(u32, Vec<String>)> = learned
        .iter()
        .map(|(st, _, title)| (*st, label_tokens(title)))
        .collect();
    let mut v: Vec<(u64, String, String)> = learned
        .iter()
        .map(|(st, h, title)| ((u64::from(*st) << 32) | u64::from(*h), title.clone(), label_for(*st)))
        .collect();
    // Catalog rows that a learned row already covers (same station, same
    // title in any word order) are dropped: only the learned id can start.
    let text = crate::props::data_text("radio_songs.txt").unwrap_or_default();
    for (s, t, n) in parse_songs(&text) {
        let covered = learned_tokens
            .iter()
            .any(|(st, tokens)| same_station(*st, s) && tokens_overlap(tokens, &label_tokens(&n)));
        if !covered {
            v.push(((u64::from(s) << 32) | u64::from(t), n, label_for(s)));
        }
    }
    for (s, t, title) in saved {
        let name = if title.is_empty() { track_name_files(t) } else { title };
        v.push(((u64::from(s) << 32) | u64::from(t), name, tr("Saved").into()));
    }
    v.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    v.dedup_by(|a, b| a.0 == b.0);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exterior_occlusion_queries_the_listener_lazily_once_per_tick() {
        let listener = [0.0; 3];
        let outside = [1.0; 3];
        let inside = [2.0; 3];
        let unknown = [3.0; 3];
        let queries = std::cell::RefCell::new(Vec::new());
        let query = |pos| {
            queries.borrow_mut().push(pos);
            (pos != unknown).then_some(pos != inside)
        };
        let mut occluded = emitter_occlusion(listener, query);
        assert!(queries.borrow().is_empty());
        assert!(!occluded(outside));
        assert!(occluded(inside));
        assert!(!occluded(unknown));
        assert_eq!(*queries.borrow(), [listener, outside, inside, unknown]);

        queries.borrow_mut().clear();
        let mut occluded = emitter_occlusion(unknown, query);
        assert!(!occluded(outside));
        assert!(!occluded(inside));
        assert_eq!(*queries.borrow(), [unknown]);
    }

    #[test]
    fn parked_radio_only_bridges_the_same_playing_station_once() {
        let driving = CarRadio {
            handle: [1, 2], station: 7, active: true, running: true,
            keep: true, seated_at: std::time::Instant::now(),
        };
        let stopped = CarRadio { running: false, active: false, ..driving };
        assert_eq!(stopped.command(Some(driving)), Some(_TURN_ENTITY_RADIO_ON));
        assert_eq!(stopped.command(Some(stopped)), None);
        assert_eq!(stopped.command(Some(CarRadio { active: false, ..driving })), None);
        assert_eq!(stopped.command(Some(CarRadio { station: 8, ..driving })), None);
        assert_eq!(stopped.command(Some(CarRadio { handle: [3, 4], ..driving })), None);
        let muted = CarRadio { keep: false, active: true, ..stopped };
        assert_eq!(muted.command(Some(driving)), Some(_TURN_ENTITY_RADIO_OFF));
        assert_eq!(muted.command(Some(muted)), None);
        assert_eq!(driving.command(Some(muted)), None);
    }

    #[test]
    fn pending_hash_pair_is_written_and_cleared_together() {
        let mut station = [0u64; 208];
        let obj = station.as_mut_ptr() as u64;
        assert!(!request_pending(0, 7, 0));
        assert!(request_pending(obj, 7, 42));
        for offset in [STATION_PENDING_HASH, STATION_PENDING_HASH_ALT] {
            assert_eq!(crate::mem::read::<u32>(obj + offset), Some(7));
        }
        assert_eq!(crate::mem::read::<u64>(obj + STATION_PENDING_OBJ), Some(42));
        clear_pending(obj);
        assert!(station.iter().all(|&value| value == 0));
    }

    #[test]
    fn names_and_songs_parse() {
        let n = parse_names("1234abcd V-Rock\n0xdeadbeef Emotion 98.3\nxyz nope\n12 ok");
        assert_eq!(n.len(), 3);
        assert_eq!(n[&0x1234abcd], "V-Rock");
        assert_eq!(n[&0x12], "ok");
        assert!(!n.contains_key(&0));
        let s = parse_songs("1234abcd 5678 Song Title Here\n0 5678 zero hash\nzz zz bad\n11 22 ok");
        assert_eq!(s, vec![(0x5678, 0x1234abcd, "Song Title Here".into()), (0x22, 0x11, "ok".into())]);
    }

    #[test]
    fn time_formats_as_mmss() {
        assert_eq!(mmss(0.0), "0:00");
        assert_eq!(mmss(65.4), "1:05");
        assert_eq!(mmss(-2.0), "0:00");
    }

    #[test]
    fn packed_hashes_round_trip() {
        let packed = (u64::from(0xdeadbeefu32) << 32) | u64::from(0x1234abcdu32);
        assert_eq!((packed >> 32) as u32, 0xdeadbeef);
        assert_eq!(packed as u32, 0x1234abcd);
    }

    #[test]
    fn audio_hash_keeps_29_bits() {
        // RHYNO's catalog id and its 29-bit metadata key (from song_names.tsv).
        assert_eq!(aud_hash(0x3c95_8a52), 0x1c95_8a52);
        assert!(same_track(0x3c95_8a52, 0x1c95_8a52));
        // The old 25-bit mask false-matched unrelated tracks during sweeps.
        assert_ne!(aud_hash(0x3c95_8a52), 0x3c95_8a52 & 0x01ff_ffff);
    }

    #[test]
    fn catalog_rhyno_is_joaat_of_name() {
        assert_eq!(rage_joaat("RHYNO"), 0x3c95_8a52);
    }

    #[test]
    fn title_tokens_match_either_order() {
        assert!(labels_overlap("RHYNO - Travis Scott", "Travis Scott - Rhyno"));
        assert!(labels_overlap("Rhyno", "RHYNO - Travis Scott"));
        assert!(!labels_overlap("Travis Scott - Rhyno", "SICKO MODE - Travis Scott"));
    }

    #[test]
    fn sanitize_rejects_misdecoded_titles() {
        assert!(sanitize_title("RHYNO - Travis Scott").is_some());
        assert!(sanitize_title("#1 Stunna - Big Tymers").is_some());
        assert!(sanitize_title("YOUNG NUDY").is_some());
        assert!(sanitize_title("Don Da Da").is_some());
        assert!(sanitize_title("`Ô± - `Ô±").is_none());
        assert!(sanitize_title("`Ô±").is_none());
        assert!(sanitize_title("Track 052da8ea").is_none());
        // Live 0.0.16 placeholders that poisoned Saved Tracks.
        assert!(sanitize_title("@YMn").is_none());
        assert!(sanitize_title("@ZMn").is_none());
        assert!(sanitize_title("@YMn - @YMn").is_none());
        assert!(sanitize_title("@ZMn - @ZMn").is_none());
        assert!(sanitize_title("BOSSMAN DLOW - @ZMn").is_none());
        assert!(sanitize_title("UH38 - @ZMn").is_none());
        assert!(sanitize_title("UH38").is_none());
        assert!(sanitize_title("Jm-@&").is_none());
    }

    #[test]
    fn index_labels_cover_live_artist_song_ids() {
        // Live VCRR / Find Song labels from playtest logs (far above the old 0..1024 scan).
        assert_eq!(index_label_name(0x66f1_4f10).as_deref(), Some("1527A"));
        assert_eq!(index_label_name(0x1771_2fc1).as_deref(), Some("1527S"));
        assert_eq!(index_label_name(0x24e5_a3d6).as_deref(), Some("1515A"));
        assert_eq!(index_label_name(0x96e2_32e6).as_deref(), Some("5060A"));
        assert_eq!(index_label_name(0xe824_ee76).as_deref(), Some("15100A"));
    }

    #[test]
    fn segment_indices_pick_song_labels_only() {
        // One entry: DJ intro (unlabeled), the song, an unlabeled outro.
        let rows = [(0u32, 1u32), (5_000, 1515), (211_000, 1)];
        assert_eq!(segment_indices(&rows), vec![1515]);
        // Talk / ad blocks never carry a song label.
        assert!(segment_indices(&[(0, 0), (60_000, 1)]).is_empty());
        assert!(segment_indices(&[]).is_empty());
        // Duplicate rows for one song collapse into a single index.
        assert_eq!(segment_indices(&[(0, 7), (10, 7)]), vec![7]);
    }

    #[test]
    fn schedule_index_formats_as_live_label_hashes() {
        // The artist/song engines format the segment index as "%dA"/"%dS" and
        // joaat it; live VCRR labels came back as exactly these hashes.
        assert_eq!(rage_joaat(&format!("{}A", 1527)), 0x66f1_4f10);
        assert_eq!(rage_joaat(&format!("{}S", 1527)), 0x1771_2fc1);
    }

    #[test]
    fn songs_cache_round_trips_with_comments() {
        let text = format_songs_cache(&[
            (0xa7e557a1, 0xe0779562, "YOUNG NUDY - Don Da Da".into()),
            (0xa7e557a1, 0x4dffb655, "BOSSMAN DLOW - Mr Pot Scraper".into()),
            (0xcbc02b72, 0x8e7252aa, "TRICK DADDY - I'm A Thug".into()),
        ]);
        assert!(text.starts_with(SONGS_CACHE_HEADER));
        assert!(text.contains("# ---"));
        let rows = parse_songs(&text);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0], (0xa7e557a1, 0xe0779562, "YOUNG NUDY - Don Da Da".into()));
        assert_eq!(rows[2].1, 0x8e7252aa);
    }

    #[test]
    fn live_title_rows_parse_both_formats() {
        // New format keeps the play path's station half.
        assert_eq!(
            parse_live_title_row("052da8ea,a7e557a1,RHYNO - Travis Scott"),
            Some((0x052da8ea, Some(0xa7e557a1), "RHYNO - Travis Scott".into()))
        );
        // Legacy row: title only, no station â€” still good for name lookup.
        assert_eq!(
            parse_live_title_row("31721604,Xanny Family - Future"),
            Some((0x31721604, None, "Xanny Family - Future".into()))
        );
        // Commas inside the title survive both formats.
        assert_eq!(
            parse_live_title_row("052da8ea,a7e557a1,Artist - A, B and C"),
            Some((0x052da8ea, Some(0xa7e557a1), "Artist - A, B and C".into()))
        );
        assert_eq!(
            parse_live_title_row("31721604,Xanny Family, vol. 2"),
            Some((0x31721604, None, "Xanny Family, vol. 2".into()))
        );
        assert_eq!(parse_live_title_row("nothex,Title"), None);
        assert_eq!(parse_live_title_row("0,,"), None);
    }

    #[test]
    fn token_overlap_is_order_free() {
        assert!(tokens_overlap(&label_tokens("RHYNO - Travis Scott"), &label_tokens("Travis Scott - Rhyno")));
        // Shared artist alone must not count as the same song.
        assert!(!tokens_overlap(&label_tokens("Travis Scott - Rhyno"), &label_tokens("SICKO MODE - Travis Scott")));
        assert!(!tokens_overlap(&[], &label_tokens("anything")));
    }

    #[test]
    fn pool_scan_finds_titles_among_binary() {
        // A pool block: binary header, then the text, then a NUL.
        let mut bytes = vec![0u8; 0x40];
        bytes[..8].copy_from_slice(&0x1234_5678_9abc_def0u64.to_le_bytes());
        let text = b"TRAVIS SCOTT";
        bytes[0x10..0x10 + text.len()].copy_from_slice(text);
        bytes[0x10 + text.len()] = 0;
        assert_eq!(scan_title_bytes(&bytes).as_deref(), Some("TRAVIS SCOTT"));
        // Pure binary never invents a title.
        assert!(scan_title_bytes(&[0u8; 64]).is_none());
        // Short junk does not pass either.
        assert!(scan_title_bytes(&[b'a', b'b', 0, 0, 0, 0, 0, 0]).is_none());
    }

    #[test]
    fn pool_block_exposes_per_object_at_0x10() {
        // Live 1593A dump shape: shared_ptr, refcount 1, per_object, zeros.
        let mut bytes = vec![0u8; 0x30];
        bytes[0x08..0x10].copy_from_slice(&1u64.to_le_bytes());
        bytes[0x10..0x18].copy_from_slice(&0x0000_0026_387c_093bu64.to_le_bytes());
        assert_eq!(pool_block_per_object(&bytes), Some(0x0000_0026_387c_093b));
        assert!(pool_block_per_object(&bytes[..0x10]).is_none());
        assert!(pool_block_per_object(&[0u8; 0x18]).is_none());
    }

    #[test]
    fn has_new_entry_detects_only_newly_queued_entries() {
        // Fresh request with no pre-existing copy in the rolling queue.
        assert!(!has_new_entry(&[], &[]));
        assert!(has_new_entry(&[0x1000], &[]));
        // Unchanged played-out entry still in the rolling window must not look newly queued.
        assert!(!has_new_entry(&[0x1000], &[0x1000]));
        // Played-out entry + newly appended copy at a new pointer -> newly queued.
        assert!(has_new_entry(&[0x1000, 0x2000], &[0x1000]));
    }

    #[test]
    fn local_stations_resolve_full_and_short_ids() {
        let labels = station_names("a0000042 Test Radio\nbad-row");
        assert_eq!(labels[&0xa0000042], "Test Radio");
        assert_eq!(labels[&0x42], "Test Radio");
        assert!(station_names("").is_empty());
    }

    #[cfg(all(bundled_lists, feature = "shipped"))]
    #[test]
    fn shipped_station_names_resolve_full_and_29bit_hashes() {
        assert_eq!(label_for(0xa7e5_57a1), "VCRR");
        assert_eq!(label_for(0x07e5_57a1), "VCRR");
        assert_eq!(label_for(0x8929_0e4e), "Flash FM");
        assert_eq!(label_for(0xc93a_6878), "V-Rock");
    }
}
