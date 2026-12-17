//! Static index of every row of the Settings window, for the Settings search field.
//!
//! `ENTRIES` lists the rows by tab (0 General, 1 Clipboard, 2 Snippets, 3 AI, 4 Translate,
//! 5 Capture, 6 Notes, 7 Scripts, 8 Integrations, 9 Advanced) in the order they are drawn. The title is the exact title of the row;
//! a test in the app walks every tab and fails when a drawn row is missing here or an entry is
//! never drawn.

/// One Settings row.
pub struct Entry {
    /// Tab the row lives on (0..=8).
    pub tab: usize,
    /// Exact title of the row.
    pub title: &'static str,
    /// Extra words that find the row.
    pub keywords: &'static [&'static str],
}

const fn e(tab: usize, title: &'static str, keywords: &'static [&'static str]) -> Entry {
    Entry { tab, title, keywords }
}

/// Most results `search` returns.
pub const MAX_RESULTS: usize = 8;

pub const ENTRIES: &[Entry] = &[
    // 0 General
    e(0, "Launcher hotkey", &["shortcut", "keybinding", "alt space", "record", "open", "global"]),
    e(0, "Appearance", &["theme", "dark", "light", "system", "mode", "color", "colour"]),
    e(
        0,
        "Custom themes",
        &["theme", "colours", "colors", "accent", "background", "import", "export", "duplicate", "editor", "contrast", "palette"],
    ),
    e(0, "Compact mode", &["minimal", "search bar", "small", "collapse", "widgets", "cards"]),
    e(0, "Widget order", &["widget", "widgets", "launcher widgets", "edit widgets", "edit", "pencil", "drag", "reorder", "move", "cards"]),
    e(
        0,
        "Recent command",
        &[
            "widget",
            "widgets",
            "launcher widgets",
            "compact",
            "launcher",
            "card",
            "cards",
            "add",
            "remove",
            "reorder",
            "recent",
            "command",
            "last",
            "run",
        ],
    ),
    e(
        0,
        "Activity",
        &[
            "widget",
            "widgets",
            "launcher widgets",
            "compact",
            "launcher",
            "card",
            "cards",
            "add",
            "remove",
            "reorder",
            "activity",
            "days",
            "history",
            "week",
            "7 days",
        ],
    ),
    e(
        0,
        "Now Playing",
        &[
            "widget",
            "widgets",
            "launcher widgets",
            "compact",
            "launcher",
            "card",
            "cards",
            "add",
            "remove",
            "reorder",
            "music",
            "song",
            "track",
            "media",
            "now playing",
            "play",
            "pause",
        ],
    ),
    e(
        0,
        "Notes",
        &[
            "widget",
            "widgets",
            "launcher widgets",
            "compact",
            "launcher",
            "card",
            "cards",
            "add",
            "remove",
            "reorder",
            "notes",
            "pinned",
            "recent",
        ],
    ),
    e(
        0,
        "Recent chats",
        &[
            "widget",
            "widgets",
            "launcher widgets",
            "compact",
            "launcher",
            "card",
            "cards",
            "add",
            "remove",
            "reorder",
            "chats",
            "conversations",
            "ask ai",
            "recent",
        ],
    ),
    e(
        0,
        "Weather",
        &[
            "widget",
            "widgets",
            "launcher widgets",
            "compact",
            "launcher",
            "card",
            "cards",
            "add",
            "remove",
            "reorder",
            "weather",
            "forecast",
            "temperature",
            "hourly",
        ],
    ),
    e(
        0,
        "My Schedule",
        &[
            "widget",
            "widgets",
            "launcher widgets",
            "compact",
            "launcher",
            "card",
            "cards",
            "add",
            "remove",
            "reorder",
            "calendar",
            "schedule",
            "events",
            "agenda",
        ],
    ),
    e(
        0,
        "Next Event",
        &[
            "widget",
            "widgets",
            "launcher widgets",
            "compact",
            "launcher",
            "card",
            "cards",
            "add",
            "remove",
            "reorder",
            "calendar",
            "event",
            "next",
            "meeting",
        ],
    ),
    e(
        0,
        "Markets",
        &[
            "widget",
            "widgets",
            "launcher widgets",
            "compact",
            "launcher",
            "card",
            "cards",
            "add",
            "remove",
            "reorder",
            "markets",
            "market",
            "stocks",
            "stock",
            "crypto",
            "coins",
            "finance",
            "bolsa",
            "acciones",
            "cripto",
            "criptomonedas",
            "mercados",
        ],
    ),
    e(
        0,
        "Markets settings",
        &[
            "markets",
            "market",
            "stocks",
            "stock",
            "crypto",
            "cryptocurrency",
            "coins",
            "quotes",
            "finance",
            "yahoo",
            "coingecko",
            "settings",
            "bolsa",
            "acciones",
            "cripto",
            "criptomonedas",
            "mercados",
        ],
    ),
    e(
        0,
        "Stock symbols",
        &[
            "markets",
            "stocks",
            "stock",
            "symbols",
            "tickers",
            "finance",
            "yahoo",
            "quotes",
            "shares",
            "bolsa",
            "acciones",
            "mercados",
            "stock symbols",
        ],
    ),
    e(
        0,
        "Crypto assets",
        &[
            "markets",
            "crypto",
            "cryptocurrency",
            "coins",
            "bitcoin",
            "ethereum",
            "solana",
            "coingecko",
            "assets",
            "tickers",
            "cripto",
            "criptomonedas",
            "mercados",
            "crypto assets",
        ],
    ),
    e(0, "Weather city", &["weather", "forecast", "city", "location", "open-meteo", "temperature", "manual", "geocoding"]),
    e(0, "Weather unit", &["weather", "temperature", "unit", "celsius", "fahrenheit", "degrees", "forecast"]),
    e(0, "Launch at login", &["startup", "start", "boot", "login item", "autostart"]),
    e(
        0,
        "Language",
        &[
            "idioma",
            "sprache",
            "langue",
            "idioma",
            "言語",
            "语言",
            "locale",
            "interface",
            "translation",
            "español",
            "deutsch",
            "français",
            "english",
        ],
    ),
    e(0, "Drop wheel", &["drag", "files", "wheel", "convert", "radial"]),
    e(0, "Convert wheel key", &["modifier", "shift", "drag", "files", "conversion"]),
    e(0, "Tools wheel key", &["modifier", "control", "drag", "compress", "crop", "redact"]),
    e(0, "Actions wheel key", &["modifier", "option", "drag", "copy", "move", "airdrop"]),
    e(0, "Enter on Finder selection", &["return", "rename", "finder", "convert", "accessibility"]),
    e(0, "Menu bar icon", &["tray", "status bar", "restart", "mouse"]),
    e(
        0,
        "Now playing in the notch",
        &[
            "music",
            "spotify",
            "apple music",
            "player",
            "song",
            "track",
            "media",
            "pill",
            "notch",
            "island",
            "now playing",
            "browser",
            "youtube",
            "podcast",
            "play pause",
        ],
    ),
    e(0, "Check for updates automatically", &["update", "github", "upgrade", "version", "privacy", "network"]),
    e(0, "Install updates", &["update", "automatic", "ask first", "release notes", "upgrade"]),
    e(0, "Version", &["update", "check now", "release", "about", "install", "upgrade"]),
    e(0, "Sensitivity", &["fuzzy", "matching", "search", "low", "high", "typo"]),
    e(0, "Include files", &["spotlight", "file search", "results", "root search"]),
    e(0, "Web search fallback", &["url", "google", "browser", "query", "search the web", "engine"]),
    // 1 Clipboard
    e(1, "Record history", &["copy", "paste", "history", "password", "privacy", "enable"]),
    e(1, "Keep history for", &["retention", "days", "delete", "expire", "clean", "pinned"]),
    // 2 Snippets
    e(2, "Expand while typing", &["expansion", "keyword", "text", "abbreviation", "accessibility", "autocomplete"]),
    // 3 AI
    e(3, "Provider", &["openai", "anthropic", "claude", "chatgpt", "ollama", "engine", "chat"]),
    e(3, "Preset", &["ollama", "lm studio", "openai", "server", "local"]),
    e(3, "Server", &["url", "endpoint", "ollama", "base", "address", "host", "v1"]),
    e(3, "Model", &["llm", "gpt", "claude", "name", "custom", "refresh"]),
    e(3, "API key", &["token", "secret", "keychain", "password", "credential", "sk"]),
    e(3, "Account", &["sign in", "login", "chatgpt", "session", "sign out", "oauth"]),
    e(3, "Command-line tool", &["claude code", "cli", "install", "terminal", "binary"]),
    // 4 Translate
    e(4, "Translate wheel key", &["modifier", "control", "drag", "text", "wheel"]),
    e(4, "Languages", &["translate", "locale", "language", "target", "list", "spanish", "english"]),
    e(4, "After translating", &["output", "replace", "paste", "copy", "window", "auto", "javascript"]),
    e(4, "Translating effect", &["glow", "animation", "effect", "shimmer", "translating", "blur", "reduce motion"]),
    e(
        4,
        "Provider",
        &["engine", "translation", "same as chat", "openai", "anthropic", "claude", "chatgpt", "apple", "offline", "on-device"],
    ),
    e(4, "Download languages", &["apple", "translation", "offline", "language pack", "download", "installed", "system settings"]),
    e(4, "Model", &["llm", "translation", "default", "custom", "gpt"]),
    // 5 Capture
    e(5, "Capture folder", &["screenshot", "screenshots", "save", "directory", "path", "pictures", "location"]),
    e(5, "Format", &["png", "jpg", "jpeg", "image", "screenshot", "file type"]),
    e(5, "After capture", &["show", "copy", "save", "clipboard", "window", "screenshot", "result"]),
    e(5, "Include cursor", &["pointer", "mouse", "screenshot", "arrow"]),
    e(5, "Recording frame rate", &["fps", "30", "60", "screen recording", "video", "smooth"]),
    e(5, "Recording countdown", &["timer", "delay", "seconds", "screen recording", "video", "start"]),
    e(5, "Camera", &["webcam", "facecam", "face", "video", "overlay", "screen recording", "record"]),
    e(5, "Camera device", &["webcam", "facecam", "default", "pick", "choose", "refresh", "devices"]),
    e(5, "Microphone", &["mic", "voice", "audio", "narration", "screen recording", "record"]),
    e(5, "Microphone device", &["mic", "audio", "input", "default", "pick", "choose", "refresh", "devices"]),
    e(5, "System audio", &["sound", "computer audio", "speakers", "audio", "screen recording", "record"]),
    e(5, "Capture Area shortcut", &["hotkey", "keybinding", "screenshot", "region", "selection", "key"]),
    e(5, "Capture Window shortcut", &["hotkey", "keybinding", "screenshot", "key"]),
    e(5, "Capture Screen shortcut", &["hotkey", "keybinding", "screenshot", "display", "fullscreen", "key"]),
    e(5, "Capture Scrolling shortcut", &["hotkey", "keybinding", "screenshot", "long", "full page", "stitch", "key"]),
    e(5, "Record Screen shortcut", &["hotkey", "keybinding", "video", "screen recording", "screencast", "display", "key"]),
    e(5, "Record Area shortcut", &["hotkey", "keybinding", "video", "screen recording", "screencast", "region", "selection", "key"]),
    e(5, "Record Window shortcut", &["hotkey", "keybinding", "video", "screen recording", "screencast", "key"]),
    // 6 Notes
    e(6, "Show Notes Toggle Button in Menu Bar", &["floating notes", "status bar", "tray", "icon", "button", "show", "hide", "window"]),
    e(6, "Escape Key Loses Focus", &["esc", "close", "window", "keyboard", "floating notes", "unfocus"]),
    e(6, "Zoom", &["notes", "size", "text size", "scale", "percent", "reset", "actual size", "floating notes"]),
    // 7 Scripts
    e(7, "Default folder", &["scripts", "directory", "path", "raycast", "commands"]),
    e(7, "Add directory", &["scripts", "folder", "path", "extra", "home"]),
    // 8 Integrations
    e(8, "Notion token", &["notion", "integration", "secret", "keychain", "api", "password", "credential", "connect"]),
    e(8, "Test connection", &["notion", "check", "verify", "token", "integration", "connected", "workspace"]),
    e(8, "Capture target", &["notion", "page", "database", "data source", "quick capture", "target", "clear", "save to"]),
    e(8, "Find a page or database", &["notion", "search", "capture", "target", "choose", "pick", "shared"]),
    e(8, "Setup guide", &["notion", "integration", "my-integrations", "connections", "share pages", "help", "token"]),
    e(8, "Vault", &["obsidian", "vault", "notes", "markdown", "daily", "pick", "clear", "open"]),
    e(8, "Vault folder", &["obsidian", "vault", "notes", "markdown", "daily", "choose", "folder", "finder"]),
    e(8, "Obsidian app", &["obsidian", "vault", "notes", "markdown", "daily", "installed", "download", "status"]),
    e(8, "Run Raycast extensions", &["raycast", "extensions", "store", "node", "plugins", "permissions"]),
    // 9 Advanced
    e(9, "Accessibility", &["permission", "privacy", "grant", "window management", "security", "access"]),
    e(9, "1 rem", &["px", "pixels", "css", "calculator", "em", "units"]),
    e(9, "Window gap", &["spacing", "margin", "snap", "tiling", "edges", "pt"]),
    e(9, "Automatic tiling", &["tile", "windows", "layout", "arrange", "snap", "auto", "shoji", "on", "off"]),
    e(9, "Tiling layout", &["columns", "grid", "spiral", "main", "stack", "display", "monitor"]),
    e(9, "Space", &["gap", "spacing", "margin", "tiling", "pt", "windows"]),
    e(9, "Apps that are not tiled", &["exclude", "exclusion", "tile", "ignore", "float", "app", "dialogs"]),
    e(9, "Activate windows on hover", &["focus follows mouse", "pointer", "raise", "tiling", "mouse"]),
    e(
        9,
        "Quick actions above windows",
        &["bar", "toolbar", "buttons", "option", "alt", "hold", "tiling", "focus", "float", "swap", "exclude"],
    ),
    e(9, "Highlight border", &["outline", "focused window", "tiling", "frame"]),
    e(9, "Border color", &["colour", "highlight", "tiling", "accent"]),
    e(9, "Data folder", &["storage", "files", "open", "settings.json", "backup", "location", "path"]),
    e(9, "Sync with iCloud", &["icloud", "drive", "sync", "macs", "devices", "backup", "share", "cloud", "opt-in"]),
    e(9, "Sync now", &["icloud", "sync", "status", "last sync", "other macs", "refresh", "merge"]),
];

/// Lower-cases and strips the basic Latin accents, one char to one char (so a match position in
/// the result is a char position in the original).
pub fn normalize(s: &str) -> String {
    s.chars()
        .map(|c| {
            let c = c.to_lowercase().next().unwrap_or(c);
            match c {
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
                'ç' => 'c',
                'è' | 'é' | 'ê' | 'ë' => 'e',
                'ì' | 'í' | 'î' | 'ï' => 'i',
                'ñ' => 'n',
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
                'ù' | 'ú' | 'û' | 'ü' => 'u',
                'ý' | 'ÿ' => 'y',
                other => other,
            }
        })
        .collect()
}

/// Rank of `entry` for the normalized query `q` (terms are its whitespace-separated words):
/// 0 title starts with q, 1 title contains q, 2 a keyword starts with q, 3 every term matches the
/// title or a keyword. `None` when some term matches nothing.
fn rank(entry: &Entry, q: &str, terms: &[&str]) -> Option<u8> {
    rank_in(entry, q, terms, crate::i18n::language())
}

/// `rank` where the title also matches in `lang` (the row's title in the interface language and
/// the English one both find the row; keywords stay English).
fn rank_in(entry: &Entry, q: &str, terms: &[&str], lang: crate::i18n::Lang) -> Option<u8> {
    let english = normalize(entry.title);
    let shown = normalize(&crate::i18n::tr_in(entry.title, lang));
    let titles: Vec<&str> = if shown == english { vec![&english] } else { vec![&shown, &english] };
    // keywords match in English and, where the table has them, in the interface language
    let mut keywords: Vec<String> = entry.keywords.iter().map(|k| normalize(k)).collect();
    if lang != crate::i18n::Lang::En {
        keywords.extend(entry.keywords.iter().filter_map(|k| crate::i18n::lookup(k, lang)).map(normalize));
    }
    if !terms.iter().all(|t| titles.iter().any(|ti| ti.contains(t)) || keywords.iter().any(|k| k.contains(t))) {
        return None;
    }
    Some(if titles.iter().any(|t| t.starts_with(q)) {
        0
    } else if titles.iter().any(|t| t.contains(q)) {
        1
    } else if keywords.iter().any(|k| k.starts_with(q)) {
        2
    } else {
        3
    })
}

/// Entries matching `query`, best first, at most `MAX_RESULTS`. Case and basic accents are
/// ignored; every whitespace-separated word must match the title or a keyword. An empty query
/// matches nothing.
pub fn search(query: &str) -> Vec<&'static Entry> {
    let terms_owned = normalize(query);
    let terms: Vec<&str> = terms_owned.split_whitespace().collect();
    if terms.is_empty() {
        return vec![];
    }
    let q = terms.join(" ");
    let mut hits: Vec<(u8, &'static Entry)> = ENTRIES.iter().filter_map(|en| rank(en, &q, &terms).map(|r| (r, en))).collect();
    // stable: inside a rank the entries keep their order (tab, then position in the tab)
    hits.sort_by_key(|(r, en)| (*r, en.tab));
    hits.into_iter().take(MAX_RESULTS).map(|(_, en)| en).collect()
}

/// Char range `(start, len)` of the first query word inside `title` (for highlighting), or `None`.
pub fn match_range(title: &str, query: &str) -> Option<(usize, usize)> {
    let t = normalize(title);
    let qn = normalize(query);
    let q = qn.split_whitespace().next()?;
    let byte = t.find(q)?;
    Some((t[..byte].chars().count(), q.chars().count()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(q: &str) -> Vec<(usize, &'static str)> {
        search(q).iter().map(|e| (e.tab, e.title)).collect()
    }

    #[test]
    fn empty_and_blank_queries_match_nothing() {
        assert!(search("").is_empty());
        assert!(search("   \t ").is_empty());
    }

    #[test]
    fn title_prefix_beats_title_contains_beats_keywords() {
        let r = titles("model");
        assert_eq!(r[..2], [(3, "Model"), (4, "Model")], "title starts with the query first");
        // Preset lists "server" as a keyword and comes first in the tab, Server owns it as title
        assert_eq!(titles("server")[..2], [(3, "Server"), (3, "Preset")]);
        // keyword-only hit comes after a title hit
        let r = titles("dark");
        assert_eq!(r[0], (0, "Appearance"), "keyword match");
        let r = titles("ollama");
        assert!(r.contains(&(3, "Server")));
    }

    #[test]
    fn ranks_are_ordered_title_start_title_contains_keyword_start_keyword_contains() {
        let launcher = ENTRIES.iter().find(|e| e.title == "Launcher hotkey").unwrap();
        let terms = |q: &'static str| q.split_whitespace().collect::<Vec<_>>();
        assert_eq!(rank(launcher, "launcher", &terms("launcher")), Some(0));
        assert_eq!(rank(launcher, "hotkey", &terms("hotkey")), Some(1));
        assert_eq!(rank(launcher, "short", &terms("short")), Some(2));
        assert_eq!(rank(launcher, "cut", &terms("cut")), Some(3));
        assert_eq!(rank(launcher, "zzz", &terms("zzz")), None);
    }

    #[test]
    fn every_term_must_match_title_or_keywords() {
        assert!(titles("launcher shortcut").contains(&(0, "Launcher hotkey")));
        assert!(titles("shortcut launcher").contains(&(0, "Launcher hotkey")));
        assert!(search("launcher zzzz").is_empty(), "one unmatched term rejects the entry");
        assert!(titles("api keychain").contains(&(3, "API key")));
        assert!(!titles("api shortcut").contains(&(3, "API key")));
    }

    #[test]
    fn case_and_accents_are_ignored() {
        assert_eq!(normalize("Café ÑANDÚ"), "cafe nandu");
        assert_eq!(titles("LAUNCHER"), titles("launcher"));
        assert_eq!(titles("  launcher  "), titles("launcher"));
        assert_eq!(titles("compáct"), titles("compact"));
    }

    #[test]
    fn results_are_capped_at_eight_and_stable() {
        let r = titles("e");
        assert_eq!(r.len(), MAX_RESULTS);
        assert_eq!(r, titles("e"), "deterministic");
        // inside a rank: by tab
        let tabs: Vec<usize> = search("wheel").iter().map(|e| e.tab).collect();
        let mut sorted = tabs.clone();
        sorted.sort();
        assert_eq!(tabs, sorted, "equal ranks keep tab order: {:?}", titles("wheel"));
    }

    #[test]
    fn the_notes_settings_are_indexed_on_their_own_tab() {
        for (q, title) in [
            ("menu bar", "Show Notes Toggle Button in Menu Bar"),
            ("floating notes", "Show Notes Toggle Button in Menu Bar"),
            ("escape", "Escape Key Loses Focus"),
            ("esc focus", "Escape Key Loses Focus"),
            ("zoom", "Zoom"),
            ("notes zoom", "Zoom"),
        ] {
            assert!(titles(q).contains(&(6, title)), "{q:?} finds {title:?}: {:?}", titles(q));
        }
        assert_eq!(titles("zoom")[0], (6, "Zoom"));
        assert!(
            !ENTRIES.iter().any(|e| e.tab == 6 && e.title.to_lowercase().contains("format bar")),
            "the Format Bar toggle stays in the action panel"
        );
        assert_eq!(ENTRIES.iter().filter(|e| e.tab == 6).count(), 3);
        // the tabs after Capture moved by one: Notes 6, Scripts 7, Integrations 8, Advanced 9
        assert_eq!(titles("default folder"), vec![(7, "Default folder")]);
        assert_eq!(titles("window gap")[0], (9, "Window gap"));
        assert_eq!(titles("notion token")[0], (8, "Notion token"));
    }

    #[test]
    fn the_capture_settings_are_indexed_on_their_own_tab() {
        let rows: Vec<&str> = ENTRIES.iter().filter(|e| e.tab == 5).map(|e| e.title).collect();
        assert_eq!(
            rows,
            [
                "Capture folder",
                "Format",
                "After capture",
                "Include cursor",
                "Recording frame rate",
                "Recording countdown",
                "Camera",
                "Camera device",
                "Microphone",
                "Microphone device",
                "System audio",
                "Capture Area shortcut",
                "Capture Window shortcut",
                "Capture Screen shortcut",
                "Capture Scrolling shortcut",
                "Record Screen shortcut",
                "Record Area shortcut",
                "Record Window shortcut",
            ]
        );
        for (q, title) in
            [("screenshot folder", "Capture folder"), ("fps", "Recording frame rate"), ("capture area", "Capture Area shortcut")]
        {
            assert!(titles(q).contains(&(5, title)), "{q:?} finds {title:?}: {:?}", titles(q));
        }
    }

    #[test]
    fn rows_are_found_by_their_title_in_the_interface_language_and_in_english() {
        use crate::i18n::{with_language, Lang};
        let launcher = ENTRIES.iter().find(|e| e.title == "Launcher hotkey").unwrap();
        let terms = |q: &'static str| q.split_whitespace().collect::<Vec<_>>();
        let de = crate::i18n::tr_in("Launcher hotkey", Lang::De).to_string();
        assert_ne!(de, "Launcher hotkey", "the German title exists");
        let q = normalize(&de);
        let qt: Vec<&str> = q.split_whitespace().collect();
        assert_eq!(rank_in(launcher, &q, &qt, Lang::De), Some(0), "German title finds it in German");
        assert_eq!(rank_in(launcher, "launcher", &terms("launcher"), Lang::De), Some(0), "English still works");
        assert_eq!(rank_in(launcher, &q, &qt, Lang::En), None, "a German query finds nothing in English");
        with_language(Lang::De, || assert!(search(&de).iter().any(|e| e.title == "Launcher hotkey")));
    }

    #[test]
    fn keywords_match_in_the_interface_language_when_the_table_has_them() {
        use crate::i18n::{with_language, Lang};
        let launcher = ENTRIES.iter().find(|e| e.title == "Appearance").unwrap();
        let es = crate::i18n::lookup("dark", Lang::Es).expect("a Spanish keyword");
        let q = normalize(es);
        let qt: Vec<&str> = q.split_whitespace().collect();
        assert_eq!(rank_in(launcher, &q, &qt, Lang::Es), Some(2), "the Spanish keyword finds the row");
        assert_eq!(rank_in(launcher, &q, &qt, Lang::En), None, "not in English");
        assert_eq!(rank_in(launcher, "dark", &["dark"], Lang::Es), Some(2), "English keywords still work");
        with_language(Lang::De, || {
            let de = normalize(crate::i18n::lookup("dark", Lang::De).unwrap());
            assert!(search(&de).iter().any(|e| e.title == "Appearance"));
        });
    }

    #[test]
    fn match_range_points_at_the_first_word() {
        assert_eq!(match_range("Launcher hotkey", "hot"), Some((9, 3)));
        assert_eq!(match_range("Launcher hotkey", "zzz"), None);
        assert_eq!(match_range("Compact mode", "  MODE x"), Some((8, 4)));
    }

    #[test]
    fn the_launcher_widget_rows_are_searchable_in_english_and_the_interface_language() {
        use crate::i18n::{with_language, Lang};
        for q in ["widget", "widgets", "launcher widgets"] {
            let hits = titles(q);
            for want in ["Recent command", "Activity", "Now Playing"] {
                assert!(hits.contains(&(0, want)), "{q:?} finds {want:?}: {hits:?}");
            }
        }
        assert!(titles("recent command").contains(&(0, "Recent command")));
        assert!(titles("activity").contains(&(0, "Activity")));
        assert!(titles("now playing").contains(&(0, "Now Playing")));
        for q in ["notes", "weather", "calendar", "schedule", "recent chats"] {
            let hits = titles(q);
            assert!(hits.iter().any(|(tab, _)| *tab == 0), "{q:?} finds a launcher widget row: {hits:?}");
        }
        assert!(titles("weather city").contains(&(0, "Weather city")));
        assert!(titles("fahrenheit").contains(&(0, "Weather unit")));
        with_language(Lang::Es, || {
            let es = crate::i18n::tr("Now Playing").to_string();
            assert_ne!(es, "Now Playing");
            assert!(titles(&es).contains(&(0, "Now Playing")), "{es:?} finds the Now Playing row");
            assert!(titles("widgets").contains(&(0, "Activity")), "English keywords still work in Spanish");
        });
    }

    #[test]
    fn the_markets_settings_are_searchable_in_english_and_spanish() {
        use crate::i18n::{with_language, Lang};
        let hits = titles("markets");
        for want in ["Markets", "Markets settings", "Stock symbols", "Crypto assets"] {
            assert!(hits.contains(&(0, want)), "`markets` finds {want:?}: {hits:?}");
        }
        assert!(titles("stocks").contains(&(0, "Stock symbols")));
        assert!(titles("stock symbols").contains(&(0, "Stock symbols")));
        assert!(titles("crypto").contains(&(0, "Crypto assets")));
        assert!(titles("crypto assets").contains(&(0, "Crypto assets")));
        with_language(Lang::Es, || {
            let hits = titles("mercados");
            for want in ["Markets", "Markets settings", "Stock symbols", "Crypto assets"] {
                assert!(hits.contains(&(0, want)), "`mercados` finds {want:?} in Spanish: {hits:?}");
            }
            assert!(titles("cripto").contains(&(0, "Crypto assets")), "Spanish keyword finds crypto: {:?}", titles("cripto"));
        });
    }

    #[test]
    fn every_entry_has_a_title_a_valid_tab_and_unique_title_within_its_tab() {
        let mut seen = std::collections::HashSet::new();
        for en in ENTRIES {
            assert!(!en.title.trim().is_empty());
            assert!(en.tab <= 9, "{} has tab {}", en.title, en.tab);
            assert!(seen.insert((en.tab, en.title)), "duplicate {} in tab {}", en.title, en.tab);
        }
        let tabs: Vec<usize> = ENTRIES.iter().map(|e| e.tab).collect();
        let mut sorted = tabs.clone();
        sorted.sort();
        assert_eq!(tabs, sorted, "entries are listed by tab");
        for t in 0..=8 {
            assert!(ENTRIES.iter().any(|e| e.tab == t), "tab {t} has entries");
        }
    }
}
