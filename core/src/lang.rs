
use std::cell::Cell;
#[cfg(not(test))]
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Lang {
    pub code: &'static str,
    pub name: &'static str,
    pub font: &'static str,
    pub rtl: bool,
    pub strings: &'static [(&'static str, &'static str)],
}

include!(concat!(env!("OUT_DIR"), "/lang_data.rs"));

#[cfg(not(test))]
static CUR: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static ENGLISH: Cell<bool> = const { Cell::new(false) };
    // Parallel UI tests can render different languages at the same time.
    // In the game the menu, workers and renderer share the atomic selection.
    #[cfg(test)]
    static TEST_LANGUAGE: Cell<usize> = const { Cell::new(0) };
}

fn language_index() -> usize {
    #[cfg(test)]
    { TEST_LANGUAGE.get() }
    #[cfg(not(test))]
    { CUR.load(Ordering::Relaxed) }
}

fn select_language(index: usize) {
    #[cfg(test)]
    TEST_LANGUAGE.set(index);
    #[cfg(not(test))]
    CUR.store(index, Ordering::Relaxed);
}

fn cur() -> Option<&'static Lang> {
    if ENGLISH.with(Cell::get) { None } else { language_index().checked_sub(1).and_then(|k| LANGS.get(k)) }
}

pub fn tr(s: &'static str) -> &'static str {
    cur().and_then(|l| l.strings.binary_search_by_key(&s, |e| e.0).ok().map(|i| l.strings[i].1)).unwrap_or(s)
}

pub fn english<R>(f: impl FnOnce() -> R) -> R {
    ENGLISH.with(|e| {
        let was = e.replace(true);
        let r = f();
        e.set(was);
        r
    })
}

pub fn active() -> bool {
    cur().is_some()
}

pub fn font(default: &'static str) -> &'static str {
    cur().map(|l| l.font).filter(|f| !f.is_empty()).unwrap_or(default)
}

pub fn rtl() -> bool {
    cur().is_some_and(|l| l.rtl)
}

pub fn name() -> &'static str {
    cur().map_or("English", |l| l.name)
}

pub fn code() -> &'static str {
    cur().map_or("en", |l| l.code)
}

pub fn set_code(code: &str) {
    select_language(LANGS.iter().position(|l| l.code.eq_ignore_ascii_case(code)).map_or(0, |k| k + 1));
}

const GET_CURRENT_LANGUAGE: u64 = 0x397C_A033_246E_825A;

/// BCP-47 tags the game's `LOCALIZATION::GET_CURRENT_LANGUAGE` native can
/// return as a lowercase JOAAT hash (the game hashes the full locale tag first,
/// then falls back to the base tag before `-`, defaulting to `joaat("en")`).
const GAME_TAGS: &[&str] = &[
    "en", "en-us", "en-gb",
    "de", "de-de",
    "es", "es-es", "es-mx", "es-419",
    "fr", "fr-fr",
    "it", "it-it",
    "pl", "pl-pl",
    "pt", "pt-br",
    "ru", "ru-ru",
    "ko", "ko-kr",
    "ja", "ja-jp",
    "zh-cn", "zh-hans", "zh-hans-cn", "zh-sg", "zh-chs",
    "zh-tw", "zh-hant", "zh-hant-tw", "zh-hk", "zh-mo", "zh-cht",
];

fn game_tag_from_hash(hash: u32) -> Option<&'static str> {
    if hash == 0 {
        return None;
    }
    GAME_TAGS.iter().copied().find(|t| crate::garage::joaat(t) == hash)
}

fn game_language_hash() -> Option<u32> {
    crate::scriptthread::call(|| crate::scriptthread::native(GET_CURRENT_LANGUAGE, &[]).map(|r| r[0] as u32)).flatten()
}

fn resolve_initial(game_hash: Option<u32>, prefs: &[String], codes: &[&'static str]) -> (&'static str, Option<&'static str>) {
    let game_tag = game_hash.and_then(game_tag_from_hash);
    if let Some(tag) = game_tag {
        let code = pick(&[tag.to_string()], codes);
        if code != "en" {
            return (code, Some(tag));
        }
    }
    (pick(prefs, codes), game_tag)
}

pub fn detect() -> &'static str {
    let codes: Vec<&'static str> = LANGS.iter().map(|l| l.code).collect();
    let game_hash = game_language_hash();
    let prefs = preferred_ui_languages();
    let (code, game_tag) = resolve_initial(game_hash, &prefs, &codes);
    if let Some(tag) = game_tag && pick(&[tag.to_string()], &codes) != "en" {
        crate::log!(
            "language: {code} from the game ({tag}, {:#010x}) (change it in Settings > Language)",
            game_hash.unwrap_or(0)
        );
    } else {
        let game_note = match (game_tag, game_hash) {
            (Some(tag), Some(h)) => format!("game was {tag} ({h:#010x})"),
            (None, Some(h)) => format!("game hash {h:#010x} unrecognized"),
            _ => "game language unavailable".to_string(),
        };
        crate::log!(
            "language: {code} from the Windows display languages {prefs:?} ({game_note}) (change it in Settings > Language)"
        );
    }
    code
}

fn preferred_ui_languages() -> Vec<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut n, mut len) = (0u32, 0u32);
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, std::ptr::null_mut(), &mut len) } == 0 || len == 0 || len > 4096 {
        return Vec::new();
    }
    let mut buf = vec![0u16; len as usize];
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, buf.as_mut_ptr(), &mut len) } == 0 {
        return Vec::new();
    }
    String::from_utf16_lossy(&buf).split('\0').filter(|s| !s.is_empty()).map(str::to_string).collect()
}

fn zh_simplified(tag: &str) -> Option<bool> {
    let parts: Vec<&str> = tag.split('-').collect();
    if parts[0] != "zh" {
        return None;
    }
    let has = |s: &[&str]| parts.iter().any(|p| s.contains(p));
    Some(has(&["hans", "chs"]) || !has(&["hant", "tw", "hk", "mo", "cht"]))
}

fn pick(prefs: &[String], codes: &[&'static str]) -> &'static str {
    for p in prefs {
        let p = p.trim().to_ascii_lowercase().replace('_', "-");
        let base = p.split('-').next().unwrap_or("");
        if base.is_empty() {
            continue;
        }
        if let Some(c) = codes.iter().find(|c| c.eq_ignore_ascii_case(&p)) {
            return c;
        }
        if base == "en" {
            return "en";
        }
        let same = |c: &&&str| {
            let c = c.to_ascii_lowercase();
            match zh_simplified(&p) {
                Some(s) => zh_simplified(&c) == Some(s),
                None => c.split('-').next() == Some(base),
            }
        };
        if let Some(c) = codes.iter().find(same) {
            return c;
        }
    }
    "en"
}

pub fn slider() -> (usize, usize) {
    (language_index(), LANGS.len() + 1)
}

pub fn step(fwd: bool) -> String {
    let n = LANGS.len() + 1;
    let k = language_index();
    select_language(if fwd { (k + 1) % n } else { (k + n - 1) % n });
    format!("{}: {}", tr("Language"), name())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtl_render_does_not_change_other_tests_language() {
        let Some(ar) = LANGS.iter().find(|l| l.code == "ar") else { return };
        let before = code();
        set_code(ar.code);
        assert!(rtl());
        assert_eq!(std::thread::spawn(code).join().unwrap(), "en");
        assert_eq!(code(), "ar");
        set_code(before);
    }

    #[test]
    fn baked_languages_are_searchable() {
        for l in LANGS {
            assert!(!l.name.is_empty() && !l.code.is_empty());
            assert!(l.strings.windows(2).all(|w| w[0].0 < w[1].0), "{}: keys not sorted", l.code);
        }
        assert_eq!(tr("Language"), "Language");
        if !LANGS.is_empty() {
            set_code(LANGS[0].code);
            let (k, v) = LANGS[0].strings.first().copied().unwrap_or(("Language", "Language"));
            assert_eq!(tr(k), v);
            assert_eq!(english(|| tr(k)), k);
            set_code("en");
        }
    }

    #[test]
    fn picks_from_windows_languages() {
        let codes = ["ar", "de", "id", "ja", "ko", "pt-BR", "th", "zh-CN"];
        let p = |prefs: &[&str]| pick(&prefs.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &codes);
        assert_eq!(p(&["zh-CN", "en-US"]), "zh-CN");
        assert_eq!(p(&["zh-Hans-CN"]), "zh-CN");
        assert_eq!(p(&["zh-SG"]), "zh-CN");
        assert_eq!(p(&["zh"]), "zh-CN");
        assert_eq!(p(&["ZH_cn"]), "zh-CN");
        assert_eq!(p(&["en-US", "zh-CN"]), "en");
        assert_eq!(p(&["en-GB", "de-DE"]), "en");
        assert_eq!(p(&["zh-TW"]), "en");
        assert_eq!(p(&["zh-Hant-HK", "de-AT"]), "de");
        assert_eq!(p(&["zh-MO"]), "en");
        assert_eq!(p(&["zh-Hans-TW"]), "zh-CN");
        assert_eq!(p(&["de-CH"]), "de");
        assert_eq!(p(&["pt-PT"]), "pt-BR");
        assert_eq!(p(&["ar-SA"]), "ar");
        assert_eq!(p(&["ar-EG"]), "ar");
        assert_eq!(p(&["id-ID"]), "id");
        assert_eq!(p(&["th-TH"]), "th");
        assert_eq!(p(&["ja-JP"]), "ja");
        assert_eq!(p(&["ko-KR"]), "ko");
        assert_eq!(p(&["fr-FR", "nl-NL"]), "en");
        assert_eq!(p(&[]), "en");
        assert_eq!(p(&["", " ", "-"]), "en");
        let codes_both_zh = ["zh-CN", "zh-TW"];
        let pz = |prefs: &[&str]| pick(&prefs.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &codes_both_zh);
        assert_eq!(pz(&["zh-TW"]), "zh-TW");
        assert_eq!(pz(&["zh-Hant-HK"]), "zh-TW");
        assert_eq!(pz(&["zh-MO"]), "zh-TW");
        assert_eq!(pz(&["zh-Hans-TW"]), "zh-CN");
        assert_eq!(pz(&["zh-CN"]), "zh-CN");
    }

    #[test]
    fn picks_game_language_over_windows_unless_english() {
        let codes = ["de", "es", "fr", "it", "ko", "pl", "pt-BR", "ru", "sv", "tr", "zh-CN", "zh-TW"];
        let prefs = |s: &[&str]| s.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        let h = crate::garage::joaat;

        // Verified game default: joaat("en") == 0x08659ed8.
        assert_eq!(h("en"), 0x0865_9ed8);
        assert_eq!(game_tag_from_hash(0x0865_9ed8), Some("en"));

        // Non-English game language overrides Windows language.
        assert_eq!(resolve_initial(Some(h("de")), &prefs(&["en-US"]), &codes), ("de", Some("de")));
        assert_eq!(resolve_initial(Some(h("es-mx")), &prefs(&["en-US"]), &codes), ("es", Some("es-mx")));
        assert_eq!(resolve_initial(Some(h("es-es")), &prefs(&["en-US"]), &codes), ("es", Some("es-es")));
        assert_eq!(resolve_initial(Some(h("fr")), &prefs(&["en-US"]), &codes), ("fr", Some("fr")));
        assert_eq!(resolve_initial(Some(h("it")), &prefs(&["en-US"]), &codes), ("it", Some("it")));
        assert_eq!(resolve_initial(Some(h("pl")), &prefs(&["en-US"]), &codes), ("pl", Some("pl")));
        assert_eq!(resolve_initial(Some(h("pt-br")), &prefs(&["en-US"]), &codes), ("pt-BR", Some("pt-br")));
        assert_eq!(resolve_initial(Some(h("ru")), &prefs(&["en-US"]), &codes), ("ru", Some("ru")));
        assert_eq!(resolve_initial(Some(h("ko")), &prefs(&["en-US"]), &codes), ("ko", Some("ko")));
        assert_eq!(resolve_initial(Some(h("zh-hans")), &prefs(&["en-US"]), &codes), ("zh-CN", Some("zh-hans")));
        assert_eq!(resolve_initial(Some(h("zh-cn")), &prefs(&["en-US"]), &codes), ("zh-CN", Some("zh-cn")));
        assert_eq!(resolve_initial(Some(h("zh-hant")), &prefs(&["en-US"]), &codes), ("zh-TW", Some("zh-hant")));
        assert_eq!(resolve_initial(Some(h("zh-tw")), &prefs(&["en-US"]), &codes), ("zh-TW", Some("zh-tw")));

        // Game set to English falls back to Windows display language (e.g. sv/tr not in game),
        // or English if Windows is English / unsupported.
        assert_eq!(resolve_initial(Some(h("en")), &prefs(&["sv-SE"]), &codes), ("sv", Some("en")));
        assert_eq!(resolve_initial(Some(h("en")), &prefs(&["tr-TR"]), &codes), ("tr", Some("en")));
        assert_eq!(resolve_initial(Some(h("en")), &prefs(&["en-US"]), &codes), ("en", Some("en")));
        assert_eq!(resolve_initial(Some(h("en")), &prefs(&["nl-NL"]), &codes), ("en", Some("en")));

        // Unrecognized hash or unavailable native falls back to Windows display language -> en.
        assert_eq!(resolve_initial(Some(0xDEAD_BEEF), &prefs(&["de-DE"]), &codes), ("de", None));
        assert_eq!(resolve_initial(None, &prefs(&["fr-FR"]), &codes), ("fr", None));
        assert_eq!(resolve_initial(None, &prefs(&["nl-NL"]), &codes), ("en", None));

        // No duplicate JOAAT hashes across GAME_TAGS.
        let hashes: Vec<u32> = GAME_TAGS.iter().map(|t| h(t)).collect();
        for (i, &x) in hashes.iter().enumerate() {
            assert_ne!(x, 0);
            assert!(!hashes[i + 1..].contains(&x), "duplicate hash for {}", GAME_TAGS[i]);
        }
    }
}
