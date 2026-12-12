use iced::widget::{button, column, container, row, scrollable, text, text_input, Row, Stack};
use iced::{Alignment, Element, Length, Padding};
use std::fs;
use std::path::PathBuf;
use tokio::process::Command;

use super::dictionary::{DictionaryOverlay, MeaningEntry};
use crate::libraries::backend::music::MusicSources;
use crate::libraries::backend::{poll_track, LocalMusicBackend, MprisTrack};
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{themed_hex_card, AngledHexGeometry, ShapeBox, ShapeType};
use crate::libraries::style::{
    flat_btn, framed_input, inset_top_bottom, inset_x, opt_btn, opt_btn_text, shell_font,
    slider_style, TextExt,
};

#[derive(Debug, Clone)]
pub struct AppEntry {
    pub name: String,
    pub exec: String,
    pub icon: String,
    pub icon_path: Option<String>,
}

/// One parsed `.desktop` file. The app list and the browser list are both
/// derived from the same records, so the application directories are only
/// read once per cache window.
#[derive(Debug, Clone)]
struct DesktopRecord {
    id: String,
    name: String,
    exec: String,
    icon_name: Option<String>,
    icon_path: Option<String>,
    categories: String,
    mimes: String,
}

/// Cached browser list: the scan time plus the entries it produced.
type BrowserCache = std::sync::Mutex<Option<(std::time::Instant, Vec<AppEntry>)>>;

/// Cached bookmarks: the mtime they were parsed from, plus the pairs.
type BookmarkCache = std::sync::Mutex<(u64, Vec<(String, String)>)>;

#[derive(Debug, Clone)]
pub enum LauncherMessage {
    SearchChanged(String),
    ExecuteApp(String),
    Dismiss,
    Refocus,
    SelectNext,
    SelectPrev,
    SelectDown,
    SelectUp,
    DictLookupReady(String, Vec<MeaningEntry>),
    MusicLoaded(Option<MprisTrack>),
    MusicPlayPause,
    MusicNext,
    MusicPrev,
    MusicSeek(f64),
    MusicSetVolume(u8),
    MusicTick,
    MusicCycle,
    MusicOpenFolder(Option<String>),
    MusicTrashConfirm,
    MusicTrashExecute(Option<String>),
    MusicSearchChanged(String),
    MusicSearchSubmit,
    MusicSearchResults(Vec<(String, String)>),
    MusicPlaySong(String),
    MusicSelectNext,
    MusicSelectPrev,
    MusicPlaySelected,
    MusicToggleSource(usize),
    MusicTriggerAction,
    EnterPressed,
}

pub const LAUNCHER_SEARCH_ID: &str = "launcher_search";
pub const MUSIC_SEARCH_ID: &str = "music_search";
pub const FOCUS_DUMMY_ID: &str = "focus_dummy";

pub struct AppLauncher {
    pub search_query: String,
    pub all_apps: Vec<AppEntry>,
    pub filtered_apps: Vec<AppEntry>,
    pub focus_requested: bool,
    pub selected_index: usize,
    pub(super) dict_cache: std::collections::HashMap<String, Vec<MeaningEntry>>,
    pub(super) dict_pending: Option<String>,
    pub music_state: Option<MprisTrack>,
    pub music_search_query: String,
    pub music_search_results: Vec<(String, String)>,
    pub music_selected_idx: usize,
    pub music_sources: MusicSources,
    pub trash_confirm: bool,
    pub music_focus_idx: usize,
}

impl Default for AppLauncher {
    fn default() -> Self {
        Self::new()
    }
}

impl AppLauncher {
    pub fn new_empty() -> Self {
        Self {
            search_query: String::new(),
            all_apps: Vec::new(),
            filtered_apps: Vec::new(),
            focus_requested: false,
            selected_index: 0,
            dict_cache: std::collections::HashMap::new(),
            dict_pending: None,
            music_state: None,
            music_search_query: String::new(),
            music_search_results: Vec::new(),
            music_selected_idx: 0,
            music_sources: MusicSources::load(),
            trash_confirm: false,
            music_focus_idx: 0,
        }
    }

    pub fn new() -> Self {
        let mut all_apps = vec![
            AppEntry {
                name: "Settings & Options".into(),
                exec: "internal:settings".into(),
                icon: "⚙".into(),
                icon_path: None,
            },
            AppEntry {
                name: "Clipboard Manager".into(),
                exec: "internal:clip".into(),
                icon: "📋".into(),
                icon_path: None,
            },
            AppEntry {
                name: "Quick Notes".into(),
                exec: "internal:notes".into(),
                icon: "📝".into(),
                icon_path: None,
            },
            AppEntry {
                name: "Password Store".into(),
                exec: "internal:pass".into(),
                icon: "🔑".into(),
                icon_path: None,
            },
            AppEntry {
                name: "Power & Session".into(),
                exec: "internal:power".into(),
                icon: "⚡".into(),
                icon_path: None,
            },
            AppEntry {
                name: "Tasks & Todos".into(),
                exec: "internal:todo".into(),
                icon: "✅".into(),
                icon_path: None,
            },
            AppEntry {
                name: "Reminders & Alarms".into(),
                exec: "internal:reminders".into(),
                icon: "⏰".into(),
                icon_path: None,
            },
            AppEntry {
                name: "Calendar & Events".into(),
                exec: "internal:calendar".into(),
                icon: "📅".into(),
                icon_path: None,
            },
            AppEntry {
                name: "Unicode Glyphs".into(),
                exec: "internal:unicode".into(),
                icon: "🔣".into(),
                icon_path: None,
            },
            AppEntry {
                name: "Screenshot".into(),
                exec: "moonbeauty --screenshot".into(),
                icon: "📷".into(),
                icon_path: None,
            },
        ];
        for cm in ShellSettings::load().modules.custom_modules {
            if cm.open_mode == crate::libraries::config::settings::CustomOpenMode::Overlay {
                all_apps.push(AppEntry {
                    name: cm.name,
                    exec: format!("internal:{}", cm.id),
                    icon: "🧩".into(),
                    icon_path: None,
                });
            }
        }
        all_apps.extend(Self::scan_desktop_files_cached());

        Self {
            search_query: String::new(),
            filtered_apps: all_apps.clone(),
            all_apps,
            focus_requested: true,
            selected_index: 0,
            dict_cache: DictionaryOverlay::load_cache(),
            dict_pending: None,
            music_state: None,
            music_search_query: String::new(),
            music_search_results: Vec::new(),
            music_selected_idx: 0,
            music_sources: MusicSources::load(),
            trash_confirm: false,
            music_focus_idx: 0,
        }
    }

    /// Every `.desktop` file in XDG precedence order, parsed once and shared
    /// by the app list and the browser list. Cached for two minutes like the
    /// launcher itself, so a freshly installed app shows up without a rescan
    /// on every keystroke.
    fn desktop_records() -> Vec<DesktopRecord> {
        type RecordCache = std::sync::Mutex<Option<(std::time::Instant, Vec<DesktopRecord>)>>;
        static CACHE: std::sync::OnceLock<RecordCache> = std::sync::OnceLock::new();
        let cache = CACHE.get_or_init(|| std::sync::Mutex::new(None));
        if let Ok(g) = cache.lock() {
            if let Some((t, records)) = &*g {
                if t.elapsed().as_secs() < 120 {
                    let started = std::time::Instant::now();
                    let cached = records.clone();
                    Self::log_timing("desktop cache hit", cached.len(), started);
                    return cached;
                }
            }
        }
        let started = std::time::Instant::now();
        let mut records = Vec::new();
        for dir in Self::desktop_dirs() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) != Some("desktop") {
                    continue;
                }
                let Some(id) = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.to_lowercase())
                else {
                    continue;
                };
                let Ok(content) = fs::read_to_string(&path) else {
                    continue;
                };
                if let Some(record) = Self::parse_desktop_entry(&id, &content) {
                    records.push(record);
                }
            }
        }
        Self::log_timing("desktop scan", records.len(), started);
        // Resolve icons outside the parse loop so the timing shows how much
        // of a rescan is the icon lookup versus reading the desktop files.
        let icon_started = std::time::Instant::now();
        for record in &mut records {
            if let Some(icon_name) = record.icon_name.take() {
                record.icon_path = Self::resolve_icon(&icon_name);
            }
        }
        Self::log_timing("icon paths", records.len(), icon_started);
        if let Ok(mut g) = cache.lock() {
            *g = Some((std::time::Instant::now(), records.clone()));
        }
        records
    }

    /// One `[Desktop Entry]` group. Hidden entries are dropped here because
    /// both the app list and the browser list skip them.
    fn parse_desktop_entry(id: &str, content: &str) -> Option<DesktopRecord> {
        let mut name: Option<String> = None;
        let mut exec: Option<String> = None;
        let mut icon_name: Option<String> = None;
        let mut categories = String::new();
        let mut mimes = String::new();
        let mut hidden = false;
        let mut in_main_section = false;

        for line in content.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_main_section = line.eq_ignore_ascii_case("[Desktop Entry]");
                continue;
            }
            if !in_main_section {
                continue;
            }
            if let Some(v) = line.strip_prefix("Name=") {
                if name.is_none() {
                    name = Some(v.trim().chars().take(256).collect());
                }
            } else if let Some(v) = line.strip_prefix("Exec=") {
                if exec.is_none() {
                    exec = Some(
                        Self::strip_field_codes(v.trim())
                            .trim()
                            .chars()
                            .take(4096)
                            .collect(),
                    );
                }
            } else if let Some(v) = line.strip_prefix("Icon=") {
                if icon_name.is_none() {
                    icon_name = Some(v.trim().chars().take(128).collect());
                }
            } else if let Some(v) = line.strip_prefix("Categories=") {
                categories = v.trim().chars().take(1024).collect();
            } else if let Some(v) = line.strip_prefix("MimeType=") {
                mimes = v.trim().chars().take(4096).collect();
            } else if line.eq_ignore_ascii_case("NoDisplay=true")
                || line.eq_ignore_ascii_case("Hidden=true")
            {
                hidden = true;
            }
        }

        if hidden {
            return None;
        }
        let (name, exec) = (name?, exec?);
        if exec.is_empty() {
            return None;
        }
        Some(DesktopRecord {
            id: id.to_string(),
            icon_name,
            icon_path: None,
            name,
            exec,
            categories,
            mimes,
        })
    }

    pub fn scan_desktop_files_cached() -> Vec<AppEntry> {
        let started = std::time::Instant::now();
        let mut apps = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for record in Self::desktop_records() {
            let key = format!(
                "{}|{}",
                record.name.to_lowercase(),
                record.exec.to_lowercase()
            );
            if seen.insert(key) {
                apps.push(AppEntry {
                    name: record.name,
                    exec: record.exec,
                    icon: "🚀".to_string(),
                    icon_path: record.icon_path,
                });
            }
        }
        apps.sort_by_key(|a| a.name.to_lowercase());
        Self::log_timing("app list", apps.len(), started);
        apps
    }

    /// `MBS_TIMING=1` prints the cost of the scans that run when the launcher
    /// opens, so a regression can be measured without a profiler.
    fn log_timing(what: &str, items: usize, started: std::time::Instant) {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let enabled = *ENABLED
            .get_or_init(|| std::env::var_os("MBS_TIMING").is_some_and(|value| value != "0"));
        if !enabled {
            return;
        }
        eprintln!(
            "[timing] {}: {} items in {:.2} ms",
            what,
            items,
            started.elapsed().as_secs_f64() * 1000.0
        );
    }

    /// Application directories in XDG precedence order (earlier wins).
    fn desktop_dirs() -> Vec<PathBuf> {
        let home = crate::libraries::process::home_dir();
        let user = std::env::var("USER").unwrap_or_else(|_| "user".into());

        // `$XDG_DATA_HOME` outranks every system dir, so the user's own
        // entries win the name+exec dedup below and can override a packaged
        // launcher instead of showing up as a duplicate beside it.
        let mut dirs: Vec<PathBuf> = vec![
            home.join(".local/share/applications"),
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
            PathBuf::from("/run/current-system/sw/share/applications"),
            PathBuf::from("/etc/profiles/per-user")
                .join(&user)
                .join("share/applications"),
            home.join(".nix-profile/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            home.join(".local/share/flatpak/exports/share/applications"),
            PathBuf::from("/run/flatpak/exports/share/applications"),
            PathBuf::from("/var/lib/snapd/desktop/applications"),
        ];

        if let Ok(xdg) = std::env::var("XDG_DATA_DIRS") {
            for d in xdg.split(':') {
                if !d.is_empty() {
                    dirs.push(PathBuf::from(d).join("applications"));
                }
            }
        }

        dirs
    }

    fn resolve_icon(name: &str) -> Option<String> {
        crate::libraries::process::resolve_icon_path(name).map(|p| p.to_string_lossy().into_owned())
    }

    /// A typed URL, normalised with `https://` when the scheme is missing.
    /// Only obvious hosts qualify, so a word like `notes` stays a search while
    /// `example.com` opens the browser.
    fn url_candidate(raw: &str) -> Option<String> {
        let q = raw.trim();
        if q.is_empty() || q.chars().any(char::is_whitespace) {
            return None;
        }
        let lower = q.to_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            return Some(q.to_string());
        }
        let host = q.split(['/', '?', '#']).next().unwrap_or("");
        let hostname = host.split_once(':').map_or(host, |(h, _)| h);
        let is_local = hostname == "localhost" || hostname.parse::<std::net::Ipv4Addr>().is_ok();
        let tld_ok = hostname.rsplit_once('.').is_some_and(|(_, tld)| {
            (2..=24).contains(&tld.len()) && tld.chars().all(|c| c.is_ascii_alphabetic())
        });
        if is_local || tld_ok {
            return Some(format!("https://{}", q));
        }
        None
    }

    /// Search URL for a free-text query. `!g`, `!d`/`!ddg`, `!w`/`!wiki`,
    /// `!gh` and `!nix` pick a different engine; everything else uses
    /// Startpage.
    fn build_url(raw: &str) -> Option<String> {
        let q = raw.trim();
        if q.is_empty() {
            return None;
        }

        let (base, clean_q) = if let Some(stripped) = q.strip_prefix("!g ") {
            ("https://www.google.com/search?q=", stripped)
        } else if let Some(stripped) = q.strip_prefix("!d ").or_else(|| q.strip_prefix("!ddg ")) {
            ("https://duckduckgo.com/?q=", stripped)
        } else if let Some(stripped) = q.strip_prefix("!w ").or_else(|| q.strip_prefix("!wiki ")) {
            (
                "https://en.wikipedia.org/wiki/Special:Search?search=",
                stripped,
            )
        } else if let Some(stripped) = q.strip_prefix("!gh ") {
            ("https://github.com/search?q=", stripped)
        } else if let Some(stripped) = q.strip_prefix("!nix ") {
            (
                "https://search.nixos.org/packages?channel=unstable&query=",
                stripped,
            )
        } else {
            ("https://www.startpage.com/sp/search?query=", q)
        };

        // RFC 3986 percent-encoding over UTF-8 bytes: encoding code points
        // would mangle non-ASCII input and emit 3+ hex digits for `é` or `中`.
        let encoded: String = clean_q
            .bytes()
            .map(|b| match b {
                b' ' => "+".into(),
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{:02X}", b),
            })
            .collect();

        Some(format!("{}{}", base, encoded))
    }

    fn shorten(raw: &str, max: usize) -> String {
        let t = raw.trim();
        if t.chars().count() <= max {
            return t.to_string();
        }
        format!(
            "{}...",
            t.chars().take(max.saturating_sub(3)).collect::<String>()
        )
    }

    /// `mimeapps.list` files in priority order, most specific first.
    fn mimeapps_files() -> Vec<PathBuf> {
        let config = dirs::config_dir().unwrap_or_else(|| PathBuf::from("/etc/xdg"));
        let data = dirs::data_dir().unwrap_or_else(|| PathBuf::from("/usr/share"));
        let desktop = std::env::var("XDG_CURRENT_DESKTOP")
            .ok()
            .and_then(|d| d.split(':').next().map(|s| s.to_lowercase()))
            .unwrap_or_default();

        let mut candidates = vec![
            config.join("mimeapps.list"),
            config.join("applications/mimeapps.list"),
            data.join("applications/mimeapps.list"),
        ];
        if !desktop.is_empty() {
            candidates.insert(0, config.join(format!("{}-mimeapps.list", desktop)));
            candidates.push(
                data.join("applications")
                    .join(format!("{}-mimeapps.list", desktop)),
            );
        }
        candidates.extend([
            PathBuf::from("/etc/xdg/mimeapps.list"),
            PathBuf::from("/usr/share/applications/mimeapps.list"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications/mimeapps.list"),
        ]);
        candidates.retain(|path| path.is_file());
        candidates
    }

    /// Desktop id (`firefox.desktop`) the MIME database names for web links.
    fn default_browser_id() -> Option<String> {
        Self::mimeapps_files()
            .iter()
            .filter_map(|file| fs::read_to_string(file).ok())
            .find_map(|text| Self::parse_default_handler(&text))
    }

    fn parse_default_handler(text: &str) -> Option<String> {
        const KEYS: &[&str] = &[
            "x-scheme-handler/https",
            "x-scheme-handler/http",
            "text/html",
        ];
        let mut section = String::new();
        let mut best: Option<(usize, String)> = None;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                section = line.to_string();
                continue;
            }
            if !section.eq_ignore_ascii_case("[Default Applications]") {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let Some(rank) = KEYS.iter().position(|k| *k == key.trim()) else {
                continue;
            };
            let id = value.split(';').next().unwrap_or("").trim();
            if id.is_empty() {
                continue;
            }
            if best.as_ref().is_none_or(|(r, _)| rank < *r) {
                best = Some((rank, id.to_lowercase()));
            }
        }
        best.map(|(_, id)| id)
    }

    fn desktop_is_browser(categories: &str, mimes: &str) -> bool {
        categories
            .split(';')
            .any(|c| c.eq_ignore_ascii_case("WebBrowser"))
            || mimes.split(';').any(|m| {
                m.eq_ignore_ascii_case("x-scheme-handler/http")
                    || m.eq_ignore_ascii_case("x-scheme-handler/https")
            })
    }

    /// Installed browsers for the `browser` query, MIME default first.
    /// Cached for a couple of minutes like the app scan.
    fn browser_entries() -> Vec<AppEntry> {
        static CACHE: std::sync::OnceLock<BrowserCache> = std::sync::OnceLock::new();
        let cache = CACHE.get_or_init(|| std::sync::Mutex::new(None));
        if let Ok(g) = cache.lock() {
            if let Some((t, entries)) = &*g {
                if t.elapsed().as_secs() < 120 {
                    return entries.clone();
                }
            }
        }
        let entries = Self::scan_browsers();
        if let Ok(mut g) = cache.lock() {
            *g = Some((std::time::Instant::now(), entries.clone()));
        }
        entries
    }

    fn scan_browsers() -> Vec<AppEntry> {
        let started = std::time::Instant::now();
        let default_id = Self::default_browser_id();
        let mut seen_ids = std::collections::HashSet::new();
        let mut found: Vec<(String, AppEntry)> = Vec::new();

        for record in Self::desktop_records() {
            // Earlier directories shadow later ones.
            if !seen_ids.insert(record.id.clone()) {
                continue;
            }
            if !Self::desktop_is_browser(&record.categories, &record.mimes)
                || found.iter().any(|(_, entry)| entry.exec == record.exec)
            {
                continue;
            }
            found.push((
                record.id,
                AppEntry {
                    name: record.name,
                    exec: record.exec,
                    icon: "🌐".into(),
                    icon_path: record.icon_path,
                },
            ));
        }

        found.sort_by_key(|(id, entry)| {
            (
                Some(id.as_str()) != default_id.as_deref(),
                entry.name.to_lowercase(),
            )
        });
        Self::log_timing("browser list", found.len(), started);
        found.into_iter().map(|(_, entry)| entry).collect()
    }

    /// Chromium-family bookmarks, cached by file mtime: the JSON is only
    /// re-read when the browser rewrites it.
    fn bookmarks() -> Vec<(String, String)> {
        static CACHE: std::sync::OnceLock<BookmarkCache> = std::sync::OnceLock::new();
        let Some(path) = Self::bookmarks_path() else {
            return Vec::new();
        };
        let mtime = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let cache = CACHE.get_or_init(|| std::sync::Mutex::new((u64::MAX, Vec::new())));
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if guard.0 == mtime {
            return guard.1.clone();
        }
        let parsed = std::fs::read_to_string(&path)
            .ok()
            .filter(|text| text.len() <= 8 * 1024 * 1024)
            .map(|text| Self::parse_bookmarks(&text))
            .unwrap_or_default();
        *guard = (mtime, parsed);
        guard.1.clone()
    }

    fn bookmarks_path() -> Option<PathBuf> {
        let config = dirs::config_dir()?;
        const BROWSERS: &[&str] = &[
            "chromium",
            "google-chrome",
            "BraveSoftware/Brave-Browser",
            "microsoft-edge",
            "vivaldi",
        ];
        BROWSERS
            .iter()
            .map(|browser| config.join(browser).join("Default").join("Bookmarks"))
            .find(|path| path.is_file())
    }

    fn parse_bookmarks(json: &str) -> Vec<(String, String)> {
        let Ok(root) = serde_json::from_str::<serde_json::Value>(json) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(roots) = root.get("roots") {
            Self::collect_bookmarks(roots, &mut out);
        }
        out
    }

    fn collect_bookmarks(node: &serde_json::Value, out: &mut Vec<(String, String)>) {
        const MAX: usize = 1000;
        if out.len() >= MAX {
            return;
        }
        if node.get("type").and_then(|t| t.as_str()) == Some("url") {
            let name = node.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = node.get("url").and_then(|v| v.as_str()).unwrap_or("");
            if !name.is_empty() && !url.is_empty() {
                out.push((name.to_string(), url.to_string()));
            }
            return;
        }
        if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
            for child in children {
                Self::collect_bookmarks(child, out);
            }
        } else if let Some(map) = node.as_object() {
            // The `roots` level is an object of folders, not a folder itself.
            for value in map.values() {
                Self::collect_bookmarks(value, out);
            }
        }
    }

    fn bookmark_matches(raw: &str, limit: usize) -> Vec<AppEntry> {
        let q = raw.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<AppEntry> = Vec::new();
        for (name, url) in Self::bookmarks() {
            if out.len() >= limit {
                break;
            }
            if !name.to_lowercase().contains(&q) && !url.to_lowercase().contains(&q) {
                continue;
            }
            let exec = format!("url:{}", url);
            if out.iter().any(|entry| entry.exec == exec) {
                continue;
            }
            out.push(AppEntry {
                name,
                exec,
                icon: "★".into(),
                icon_path: None,
            });
        }
        out
    }

    /// Whether an entry looks like what the query was aiming at, so the web
    /// search row can stay below it: a name prefix, or a computed result.
    fn is_close_match(entry: &AppEntry, query_lower: &str) -> bool {
        entry.name.to_lowercase().starts_with(query_lower)
            || entry.exec.starts_with("math:")
            || entry.exec.starts_with("dict:")
            || entry.exec.starts_with("pass:")
    }

    pub async fn open_url(url: &str) {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }

    pub fn update(&mut self, message: LauncherMessage) -> iced::Task<LauncherMessage> {
        match message {
            LauncherMessage::Refocus => return iced::widget::operation::focus(LAUNCHER_SEARCH_ID),
            LauncherMessage::EnterPressed => {
                if self.search_query.trim().to_lowercase() == "music" {
                    if self.music_focus_idx == 0 {
                        return self.update(LauncherMessage::MusicPlaySelected);
                    } else {
                        return self.update(LauncherMessage::MusicTriggerAction);
                    }
                } else if let Some(selected) = self.filtered_apps.get(self.selected_index) {
                    return self.update(LauncherMessage::ExecuteApp(selected.exec.clone()));
                }
                return iced::Task::none();
            }
            LauncherMessage::MusicTriggerAction => {
                match self.music_focus_idx {
                    3 => return self.update(LauncherMessage::MusicPrev),
                    4 => return self.update(LauncherMessage::MusicPlayPause),
                    5 => return self.update(LauncherMessage::MusicNext),
                    6 => return self.update(LauncherMessage::MusicCycle),
                    7 => {
                        if let Some(m) = &self.music_state {
                            return self.update(LauncherMessage::MusicOpenFolder(m.url.clone()));
                        }
                    }
                    8 => {
                        if self.trash_confirm {
                            if let Some(m) = &self.music_state {
                                return self
                                    .update(LauncherMessage::MusicTrashExecute(m.url.clone()));
                            }
                        } else {
                            return self.update(LauncherMessage::MusicTrashConfirm);
                        }
                    }
                    9 => return self.update(LauncherMessage::MusicToggleSource(0)),
                    10 => return self.update(LauncherMessage::MusicToggleSource(1)),
                    11 => return self.update(LauncherMessage::MusicToggleSource(2)),
                    12 => return self.update(LauncherMessage::MusicPlaySelected),
                    _ => {}
                }
                return iced::Task::none();
            }
            LauncherMessage::SelectNext => {
                if self.search_query.trim().to_lowercase() == "music" {
                    if self.music_focus_idx == 0 {
                        return iced::Task::none(); // Let text_input handle Right arrow
                    } else if self.music_focus_idx == 1 {
                        if let Some(m) = &self.music_state {
                            return self.update(LauncherMessage::MusicSeek(
                                (m.position_sec + 5.0).min(m.length_sec),
                            ));
                        }
                    } else if self.music_focus_idx == 2 {
                        if let Some(m) = &self.music_state {
                            return self.update(LauncherMessage::MusicSetVolume(
                                (m.volume_pct + 5).min(100),
                            ));
                        }
                    } else {
                        self.music_focus_idx = match self.music_focus_idx {
                            3..=6 => (self.music_focus_idx + 1).min(6),
                            7 | 8 => (self.music_focus_idx + 1).min(8),
                            9..=11 => (self.music_focus_idx + 1).min(11),
                            _ => self.music_focus_idx,
                        };
                        return iced::widget::operation::focus(FOCUS_DUMMY_ID);
                    }
                } else if !self.filtered_apps.is_empty() {
                    self.selected_index = (self.selected_index + 1) % self.filtered_apps.len();
                }
                return iced::Task::none();
            }
            LauncherMessage::SelectPrev => {
                if self.search_query.trim().to_lowercase() == "music" {
                    if self.music_focus_idx == 0 {
                        return iced::Task::none(); // Let text_input handle Left arrow
                    } else if self.music_focus_idx == 1 {
                        if let Some(m) = &self.music_state {
                            return self.update(LauncherMessage::MusicSeek(
                                (m.position_sec - 5.0).max(0.0),
                            ));
                        }
                    } else if self.music_focus_idx == 2 {
                        if let Some(m) = &self.music_state {
                            return self.update(LauncherMessage::MusicSetVolume(
                                m.volume_pct.saturating_sub(5),
                            ));
                        }
                    } else {
                        self.music_focus_idx = match self.music_focus_idx {
                            3..=6 => (self.music_focus_idx - 1).max(3),
                            7 | 8 => (self.music_focus_idx - 1).max(7),
                            9..=11 => (self.music_focus_idx - 1).max(9),
                            _ => self.music_focus_idx,
                        };
                        return iced::widget::operation::focus(FOCUS_DUMMY_ID);
                    }
                } else if !self.filtered_apps.is_empty() {
                    self.selected_index = (self.selected_index + self.filtered_apps.len() - 1)
                        % self.filtered_apps.len();
                }
                return iced::Task::none();
            }
            LauncherMessage::SelectDown => {
                if self.search_query.trim().to_lowercase() == "music" {
                    if self.music_focus_idx == 12
                        && self.music_selected_idx
                            < self.music_search_results.len().saturating_sub(1)
                    {
                        self.music_selected_idx += 1;
                        return iced::widget::operation::scroll_to(
                            iced::widget::Id::new("music_scroll"),
                            iced::widget::scrollable::AbsoluteOffset {
                                x: 0.0,
                                y: (self.music_selected_idx as f32 * 28.0 - 50.0).max(0.0),
                            },
                        );
                    } else if self.music_focus_idx < 12 {
                        self.music_focus_idx = match self.music_focus_idx {
                            0 => 1,
                            1 => 2,
                            2 => 4,       // Volume -> Play
                            3..=6 => 7,   // Controls -> Folder
                            7 | 8 => 9,   // Act -> Local
                            9..=11 => 12, // Sources -> Results
                            _ => 12,
                        };
                        if self.music_focus_idx == 0 {
                            return iced::widget::operation::focus(MUSIC_SEARCH_ID);
                        }
                        return iced::widget::operation::focus(FOCUS_DUMMY_ID);
                    }
                    return iced::Task::none();
                } else if !self.filtered_apps.is_empty() {
                    let math_count = self
                        .filtered_apps
                        .iter()
                        .filter(|a| a.exec.starts_with("math:"))
                        .count();
                    let step = if math_count > 0 && self.selected_index < math_count {
                        3
                    } else {
                        1
                    };
                    self.selected_index =
                        (self.selected_index + step).min(self.filtered_apps.len() - 1);
                }
                return iced::Task::none();
            }
            LauncherMessage::SelectUp => {
                if self.search_query.trim().to_lowercase() == "music" {
                    if self.music_focus_idx == 12 && self.music_selected_idx > 0 {
                        self.music_selected_idx -= 1;
                        return iced::widget::operation::scroll_to(
                            iced::widget::Id::new("music_scroll"),
                            iced::widget::scrollable::AbsoluteOffset {
                                x: 0.0,
                                y: (self.music_selected_idx as f32 * 28.0 - 50.0).max(0.0),
                            },
                        );
                    } else if self.music_focus_idx > 0 {
                        self.music_focus_idx = match self.music_focus_idx {
                            0 => 0,
                            1 => 0,
                            2 => 1,
                            3..=6 => 2,  // Controls -> Volume
                            7 | 8 => 4,  // Act -> Play
                            9..=11 => 7, // Sources -> Folder
                            12 => 11,    // Results -> Browser
                            _ => 0,
                        };
                        if self.music_focus_idx == 0 {
                            return iced::widget::operation::focus(MUSIC_SEARCH_ID);
                        }
                        return iced::widget::operation::focus(FOCUS_DUMMY_ID);
                    }
                    return iced::Task::none();
                } else if !self.filtered_apps.is_empty() {
                    let math_count = self
                        .filtered_apps
                        .iter()
                        .filter(|a| a.exec.starts_with("math:"))
                        .count();
                    let step = if math_count > 0 && self.selected_index < math_count {
                        3
                    } else {
                        1
                    };
                    self.selected_index = self.selected_index.saturating_sub(step);
                }
                return iced::Task::none();
            }
            LauncherMessage::DictLookupReady(word, defs) => {
                self.dict_cache.insert(word.clone(), defs);
                if self.dict_pending.as_deref() == Some(&word) {
                    self.dict_pending = None;
                }
                let q = self.search_query.clone();
                return self.update(LauncherMessage::SearchChanged(q));
            }
            LauncherMessage::SearchChanged(q) => {
                self.search_query = q.clone();
                self.selected_index = 0;
                let lower = q.trim().to_lowercase();

                if lower == "music" {
                    self.music_focus_idx = 0;
                    let mut tasks = vec![iced::widget::operation::focus(MUSIC_SEARCH_ID)];
                    if self.music_state.is_none() {
                        tasks.push(iced::Task::perform(
                            async { poll_track().await.0 },
                            LauncherMessage::MusicLoaded,
                        ));
                    }
                    return iced::Task::batch(tasks);
                }

                let mut routed = false;
                let mut filtered: Vec<AppEntry> = if lower.is_empty() {
                    self.all_apps.clone()
                } else {
                    let mut f: Vec<AppEntry> = self
                        .all_apps
                        .iter()
                        .filter(|a| {
                            a.name.to_lowercase().contains(&lower)
                                || a.exec.to_lowercase().contains(&lower)
                        })
                        .cloned()
                        .collect();
                    if let Some(alias) = Self::routing_alias(&lower) {
                        routed = true;
                        if !f.iter().any(|a| a.exec == alias.exec) {
                            f.insert(0, alias);
                        }
                    }
                    f
                };

                if let Some(dict_entries) = self.compute_dict_entries(&q) {
                    let mut dict_items = dict_entries;
                    dict_items.append(&mut filtered);
                    filtered = dict_items;
                    if let Some(word) = self.dict_word_to_lookup(&q) {
                        self.dict_pending = Some(word.clone());
                        self.filtered_apps = filtered;
                        let w1 = word.clone();
                        return iced::Task::perform(
                            async move { DictionaryOverlay::lookup_word(&w1).await },
                            move |defs| LauncherMessage::DictLookupReady(word.clone(), defs),
                        );
                    }
                }

                if let Some(pass_entries) = Self::compute_pass_entries(&q) {
                    let mut pass_items: Vec<AppEntry> = pass_entries
                        .into_iter()
                        .map(|(name, exec)| AppEntry {
                            name,
                            exec,
                            icon: ">".to_string(),
                            icon_path: None,
                        })
                        .collect();
                    pass_items.append(&mut filtered);
                    filtered = pass_items;
                }

                let conversions = Self::compute_multi_conversions(&q);
                if !conversions.is_empty() {
                    let mut math_entries: Vec<AppEntry> = conversions
                        .into_iter()
                        .map(|(label, exec)| AppEntry {
                            name: label,
                            exec,
                            icon: "=".to_string(),
                            icon_path: None,
                        })
                        .collect();
                    math_entries.append(&mut filtered);
                    filtered = math_entries;
                }

                // One surface for apps and the web. A typed URL and bookmark
                // hits sit above the app matches; the web search row rises
                // above them too when nothing close matched, and otherwise
                // falls below as a fallback.
                let typed_url = Self::url_candidate(&q);
                let browser_query =
                    matches!(lower.as_str(), "browser" | "browsers" | "web browser");
                let mut head: Vec<AppEntry> = Vec::new();
                if let Some(url) = &typed_url {
                    head.push(AppEntry {
                        name: format!("Open {}", url),
                        exec: format!("url:{}", url),
                        icon: ">".into(),
                        icon_path: None,
                    });
                } else if browser_query {
                    // The MIME default browser first, then every other installed one.
                    head.extend(Self::browser_entries());
                } else {
                    head.extend(Self::bookmark_matches(&q, 3));
                }
                if typed_url.is_none() {
                    if let Some(url) = Self::build_url(&q) {
                        let search = AppEntry {
                            name: format!("Search the web for \"{}\"", Self::shorten(&q, 48)),
                            exec: format!("search:{}", url),
                            icon: ">".into(),
                            icon_path: None,
                        };
                        let close = routed
                            || !head.is_empty()
                            || filtered.iter().any(|a| Self::is_close_match(a, &lower));
                        if close {
                            filtered.push(search);
                        } else {
                            head.push(search);
                        }
                    }
                }
                if !head.is_empty() {
                    // A browser listed on top must not repeat in the app
                    // matches below it.
                    let taken: Vec<String> = head.iter().map(|e| e.exec.clone()).collect();
                    filtered.retain(|a| !taken.contains(&a.exec));
                }
                filtered.splice(0..0, head);

                self.filtered_apps = filtered;
                return iced::Task::none();
            }
            LauncherMessage::MusicLoaded(state) => {
                self.music_state = state;
                return iced::Task::none();
            }
            LauncherMessage::MusicTick => {
                if self.search_query.trim().to_lowercase() == "music" {
                    return iced::Task::perform(
                        async { poll_track().await.0 },
                        LauncherMessage::MusicLoaded,
                    );
                }
                return iced::Task::none();
            }
            LauncherMessage::MusicPlayPause => {
                return iced::Task::perform(
                    async {
                        crate::libraries::backend::music::toggle_play_pause().await;
                        poll_track().await.0
                    },
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicNext => {
                return iced::Task::perform(
                    async {
                        crate::libraries::backend::music::next_track().await;
                        poll_track().await.0
                    },
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicPrev => {
                return iced::Task::perform(
                    async {
                        crate::libraries::backend::music::previous_track().await;
                        poll_track().await.0
                    },
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicCycle => {
                return iced::Task::perform(
                    crate::libraries::backend::music::cycle_and_poll(),
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicSeek(secs) => {
                if let Some(m) = &mut self.music_state {
                    m.position_sec = secs;
                }
                return iced::Task::perform(
                    crate::libraries::backend::music::seek_and_poll(secs),
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicSetVolume(vol) => {
                if let Some(m) = &mut self.music_state {
                    m.volume_pct = vol;
                }
                return iced::Task::perform(
                    crate::libraries::backend::music::set_volume_and_poll(vol),
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicOpenFolder(url) => {
                return iced::Task::perform(
                    async move {
                        crate::libraries::backend::MprisBackend::open_track_folder(url.as_deref())
                            .await;
                    },
                    |_| LauncherMessage::MusicTick,
                )
            }
            LauncherMessage::MusicTrashConfirm => self.trash_confirm = true,
            LauncherMessage::MusicTrashExecute(url) => {
                self.trash_confirm = false;
                return iced::Task::perform(
                    async move {
                        crate::libraries::backend::MprisBackend::trash_current_track(
                            url.as_deref(),
                        )
                        .await;
                    },
                    |_| LauncherMessage::MusicTick,
                );
            }
            LauncherMessage::MusicToggleSource(idx) => {
                match idx {
                    0 => self.music_sources.local = !self.music_sources.local,
                    1 => self.music_sources.spotify = !self.music_sources.spotify,
                    2 => self.music_sources.browser = !self.music_sources.browser,
                    _ => {}
                }
                self.music_sources.save();
            }
            LauncherMessage::MusicSearchChanged(q) => {
                self.music_search_query = q.clone();
                self.music_selected_idx = 0;
                if q.is_empty() {
                    self.music_search_results.clear();
                    return iced::Task::none();
                }
                return iced::Task::perform(
                    async move { LocalMusicBackend::search_songs(&q).await },
                    LauncherMessage::MusicSearchResults,
                );
            }
            LauncherMessage::MusicSearchSubmit => {
                return iced::Task::done(LauncherMessage::MusicPlaySelected)
            }
            LauncherMessage::MusicSearchResults(res) => {
                self.music_search_results = res;
                self.music_selected_idx = 0;
            }
            LauncherMessage::MusicSelectNext => {
                if !self.music_search_results.is_empty() {
                    self.music_selected_idx =
                        (self.music_selected_idx + 1).min(self.music_search_results.len() - 1);
                }
            }
            LauncherMessage::MusicSelectPrev => {
                if !self.music_search_results.is_empty() {
                    self.music_selected_idx = self.music_selected_idx.saturating_sub(1);
                }
            }
            LauncherMessage::MusicPlaySelected => {
                if self
                    .music_search_results
                    .get(self.music_selected_idx)
                    .is_some()
                {
                    let urls: Vec<String> = self
                        .music_search_results
                        .iter()
                        .map(|(_, u)| u.clone())
                        .collect();
                    let idx = self.music_selected_idx;
                    return iced::Task::perform(
                        async move {
                            LocalMusicBackend::play_queue(&urls, idx).await;
                            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                            poll_track().await.0
                        },
                        LauncherMessage::MusicLoaded,
                    );
                }
            }
            LauncherMessage::MusicPlaySong(url) => {
                if let Some(idx) = self
                    .music_search_results
                    .iter()
                    .position(|(_, u)| u == &url)
                {
                    let urls: Vec<String> = self
                        .music_search_results
                        .iter()
                        .map(|(_, u)| u.clone())
                        .collect();
                    return iced::Task::perform(
                        async move {
                            LocalMusicBackend::play_queue(&urls, idx).await;
                            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                            poll_track().await.0
                        },
                        LauncherMessage::MusicLoaded,
                    );
                }
            }
            _ => {}
        }
        iced::Task::none()
    }

    fn routing_alias(query: &str) -> Option<AppEntry> {
        let (name, exec) = match query {
            "cfg" | "set" | "settings" | "config" | "prefs" | "preferences" | "options"
            | "settings & options" | "preference" | "configuration" => {
                ("Settings & Options", "internal:settings")
            }
            "clip" | "clipboard" | "clipboard manager" | "clipboard history" | "paste"
            | "pastebin" => ("Clipboard Manager", "internal:clip"),
            "todo" | "td" | "task" | "tasks" | "tasks & todos" | "task list" => {
                ("Tasks & Todos", "internal:todo")
            }
            "note" | "notes" | "quick notes" | "quicknote" => ("Quick Notes", "internal:notes"),
            "power" | "pwr" | "session" | "power & session" | "logout" | "reboot" | "shutdown"
            | "lock" | "lockscreen" => ("Power & Session", "internal:power"),
            "remind" | "reminder" | "reminders" | "alarm" | "alarms" | "reminders & alarms"
            | "timer" | "timers" => ("Reminders & Alarms", "internal:reminders"),
            "cal" | "calendar" | "birthday" | "birthdays" | "holiday" | "holidays" => {
                ("Calendar & Events", "internal:calendar")
            }
            "." | "unicode" | "glyph" | "glyphs" | "symbol" | "symbols" | "emoji" | "emojis"
            | "unicode glyphs" => ("Unicode", "internal:unicode"),
            "email" | "mail" | "em" | "mail client" | "inbox" => ("Email", "internal:email"),
            "rng" | "dice" | "roll" | "random" | "rand" | "d20" => ("RNG / Dice", "internal:rng"),
            "amogus" | "amongus" | "among us" | "sus" => ("Among Us", "internal:amogus"),
            "shot" | "screenshot" | "capture" => ("Screenshot", "moonbeauty --screenshot"),
            _ => return None,
        };
        Some(AppEntry {
            name: name.into(),
            exec: exec.into(),
            icon: ">".into(),
            icon_path: None,
        })
    }

    #[cfg(test)]
    pub(crate) fn parse_exec_for_test(exec: &str) -> Option<(String, Vec<String>)> {
        Self::parse_exec(exec)
    }
    #[cfg(test)]
    pub(crate) fn strip_field_codes_for_test(raw: &str) -> String {
        Self::strip_field_codes(raw)
    }

    fn strip_field_codes(raw: &str) -> String {
        let mut out = String::with_capacity(raw.len());
        let mut it = raw.chars().peekable();
        while let Some(c) = it.next() {
            if c == '%' {
                match it.next() {
                    Some('%') => out.push('%'),
                    Some(_) => {}
                    None => out.push('%'),
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    fn parse_exec(exec: &str) -> Option<(String, Vec<String>)> {
        let mut tokens: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut in_single = false;
        let mut in_double = false;
        let mut it = exec.chars().peekable();
        while let Some(c) = it.next() {
            match (c, in_single, in_double) {
                ('\\', false, false) => {
                    if let Some(&n) = it.peek() {
                        cur.push(n);
                        it.next();
                    } else {
                        cur.push('\\');
                    }
                }
                ('\'', false, false) => in_single = true,
                ('\'', true, _) => in_single = false,
                ('"', false, false) => in_double = true,
                ('"', _, true) => in_double = false,
                (' ', false, false) | ('\t', false, false) => {
                    if !cur.is_empty() {
                        tokens.push(std::mem::take(&mut cur));
                    }
                }
                _ => cur.push(c),
            }
        }
        if in_single || in_double {
            return None;
        }
        if !cur.is_empty() {
            tokens.push(cur);
        }
        let mut tok_it = tokens.into_iter();
        let prog = tok_it.next()?;
        Some((prog, tok_it.collect()))
    }

    pub async fn launch(exec: &str) {
        if exec.is_empty() {
            return;
        }
        let Some((prog, args)) = Self::parse_exec(exec) else {
            crate::dbg_log!("[launcher] refusing to launch: unparseable Exec {:?}", exec);
            return;
        };
        let _ = Command::new("systemd-run")
            .args(["--user", "--collect", "--quiet", "--slice=app.slice", "--"])
            .arg(&prog)
            .args(&args)
            .spawn();
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, LauncherMessage> {
        let (win_w, win_h) = settings.get_window_size("launcher", 840, 650);
        let us = (win_h / 1000.0).clamp(0.6, 2.0);

        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let pad_top = 18.0_f32 * us;
        let pad_bottom = 16.0_f32 * us;
        let hex = AngledHexGeometry::new(win_w, win_h, cut_f, angle_deg);
        let (search_inward, _list_top_inset, _list_bottom_inset, list_side_inset) =
            hex.search_list_insets();
        let footer_inward = hex.inset_at(pad_bottom + 8.0, 16.0);

        let input = text_input(
            "Search apps, settings or the web — a URL opens in your browser",
            &self.search_query,
        )
        .id(LAUNCHER_SEARCH_ID)
        .font(shell_font(iced::font::Weight::Normal))
        .on_input(LauncherMessage::SearchChanged)
        .on_submit(LauncherMessage::EnterPressed)
        .padding(us * 14.0)
        .size((theme.font_size_overlay) as f32)
        .width(Length::Fill)
        .style(framed_input(
            theme.surface_alt,
            theme.border,
            theme.focus,
            theme.control_border_width,
            theme.control_border_width + 0.5,
            8.0,
            theme.muted,
            theme.text,
            theme.focus,
        ));

        let input_row = container(input)
            .width(Length::Fill)
            .padding(inset_x(search_inward));

        let bottom_footer = container(
            text("↑↓ Select  •  Tab Focus  •  Enter Activate  •  ESC Dismiss")
                .size(us * 11.0)
                .shell()
                .color(theme.muted)
                .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(inset_x(footer_inward));

        if self.search_query.trim().to_lowercase() == "music" {
            let music_ui: Element<'_, LauncherMessage> = if let Some(m) = &self.music_state {
                let title = if m.title.is_empty() {
                    "No Track"
                } else {
                    &m.title
                };
                let artist = if m.artist.is_empty() {
                    "No Artist"
                } else {
                    &m.artist
                };
                let playing_btn = if m.is_playing { "Pause" } else { "Play" };

                let focus_border = |idx: usize| {
                    if self.music_focus_idx == idx {
                        theme.focus
                    } else {
                        theme.border
                    }
                };
                let focus_bg = |idx: usize| {
                    if self.music_focus_idx == idx {
                        theme.surface_alt
                    } else {
                        theme.background
                    }
                };

                let seek_bar = iced::widget::slider(
                    0.0..=m.length_sec.max(1.0),
                    m.position_sec,
                    LauncherMessage::MusicSeek,
                )
                .style(slider_style(
                    theme.text,
                    theme.surface_alt,
                    focus_border(1),
                    2.0,
                ));

                let vol_bar =
                    iced::widget::slider(0..=100, m.volume_pct, LauncherMessage::MusicSetVolume)
                        .style(slider_style(
                            theme.text,
                            theme.surface_alt,
                            focus_border(2),
                            2.0,
                        ));

                let btn_style = move |idx: usize| {
                    opt_btn_text(Some(focus_bg(idx)), focus_border(idx), 2.0, 4.0, theme.text)
                };

                let controls = row![
                    button(text("< Prev").size(us * 14.0))
                        .on_press(LauncherMessage::MusicPrev)
                        .padding([6, 12])
                        .width(Length::Fill)
                        .style(btn_style(3)),
                    button(text(playing_btn).size(us * 14.0))
                        .on_press(LauncherMessage::MusicPlayPause)
                        .padding([6, 12])
                        .width(Length::Fill)
                        .style(btn_style(4)),
                    button(text("Next >").size(us * 14.0))
                        .on_press(LauncherMessage::MusicNext)
                        .padding([6, 12])
                        .width(Length::Fill)
                        .style(btn_style(5)),
                    button(text("Cycle").size(us * 14.0))
                        .on_press(LauncherMessage::MusicCycle)
                        .padding([6, 12])
                        .width(Length::Fill)
                        .style(btn_style(6)),
                ]
                .spacing(10)
                .width(Length::Fill);

                let act_row = row![
                    button(text("Folder").size(us * 14.0))
                        .on_press(LauncherMessage::MusicOpenFolder(m.url.clone()))
                        .padding([6, 12])
                        .width(Length::Fill)
                        .style(btn_style(7)),
                    button(
                        text(if self.trash_confirm {
                            "Confirm?"
                        } else {
                            "Trash"
                        })
                        .size(us * 14.0)
                        .color(if self.trash_confirm {
                            theme.danger
                        } else {
                            theme.text
                        })
                    )
                    .on_press(if self.trash_confirm {
                        LauncherMessage::MusicTrashExecute(m.url.clone())
                    } else {
                        LauncherMessage::MusicTrashConfirm
                    })
                    .padding([6, 12])
                    .width(Length::Fill)
                    .style(btn_style(8)),
                ]
                .spacing(10)
                .width(Length::Fill);

                let src_btn = |label: &'static str, idx: usize| -> Element<'_, LauncherMessage> {
                    let active = match idx {
                        0 => self.music_sources.local,
                        1 => self.music_sources.spotify,
                        2 => self.music_sources.browser,
                        _ => false,
                    };
                    let focused = self.music_focus_idx == 9 + idx;

                    let bg = if focused {
                        theme.surface_alt // Focused background overrides active state
                    } else if active {
                        theme.text // Active background
                    } else {
                        theme.background // Inactive background
                    };
                    let fg = if focused {
                        theme.text
                    } else if active {
                        theme.background
                    } else {
                        theme.text
                    };

                    button(text(label).size(us * 12.0).bold().color(fg))
                        .on_press(LauncherMessage::MusicToggleSource(idx))
                        .padding([4, 10])
                        .width(Length::Fill)
                        .style(opt_btn_text(
                            Some(bg),
                            if focused { theme.focus } else { theme.border },
                            if focused { 3.0 } else { 1.0 },
                            4.0,
                            fg,
                        ))
                        .into()
                };

                let src_row = row![
                    text("Sources:").size(us * 12.0).bold().color(theme.text),
                    iced::widget::space::horizontal(),
                    src_btn("Local", 0),
                    src_btn("Spotify", 1),
                    src_btn("Browser", 2)
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill);

                let search_input = text_input("Search local music...", &self.music_search_query)
                    .id(MUSIC_SEARCH_ID)
                    .on_input(LauncherMessage::MusicSearchChanged)
                    .on_submit(LauncherMessage::MusicSearchSubmit)
                    .padding(8)
                    .size(us * 14.0)
                    .style(framed_input(
                        focus_bg(0),
                        focus_border(0),
                        focus_border(0),
                        2.0,
                        2.0,
                        4.0,
                        theme.text,
                        theme.text,
                        theme.text,
                    ));

                let mut results_col = column![].spacing(2);
                for (i, (title, url)) in self.music_search_results.iter().enumerate() {
                    let url_clone = url.clone();
                    let is_sel = i == self.music_selected_idx;
                    let bg = if is_sel { theme.text } else { theme.background };
                    let fg = if is_sel { theme.background } else { theme.text };

                    let btn = button(text(title).size(us * 12.0).color(fg))
                        .on_press(LauncherMessage::MusicPlaySong(url_clone))
                        .padding(6)
                        .width(Length::Fill)
                        .style(opt_btn(
                            Some(bg),
                            if is_sel && self.music_focus_idx == 12 {
                                theme.focus
                            } else {
                                theme.text
                            },
                            if is_sel && self.music_focus_idx == 12 {
                                2.0
                            } else {
                                1.0
                            },
                            4.0,
                        ));
                    results_col = results_col.push(btn);
                }

                let scroll_results = scrollable(results_col)
                    .id(iced::widget::Id::new("music_scroll"))
                    .height(Length::Fill);

                container(
                    column![
                        search_input,
                        scroll_results,
                        text(format!("{} - {}", title, artist))
                            .size(us * 18.0)
                            .bold()
                            .color(theme.text)
                            .align_x(Alignment::Center),
                        column![
                            row![
                                text("0:00").size(us * 12.0).color(theme.text),
                                seek_bar,
                                text(format!(
                                    "{}:{:02}",
                                    (m.length_sec as u32) / 60,
                                    (m.length_sec as u32) % 60
                                ))
                                .size(us * 12.0)
                                .color(theme.text)
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                            row![
                                text("VOL").size(us * 12.0).bold().color(theme.text),
                                vol_bar,
                                text(format!("{}%", m.volume_pct))
                                    .size(us * 12.0)
                                    .color(theme.text)
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        ]
                        .spacing(10),
                        controls,
                        act_row,
                        src_row,
                        text_input("", "")
                            .id(FOCUS_DUMMY_ID)
                            .width(Length::Fixed(0.0)),
                    ]
                    .spacing(14)
                    .align_x(Alignment::Center)
                    .width(Length::Fill)
                    .height(Length::Fill),
                )
                .padding(20)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            } else {
                container(text("Loading music...").size(us * 20.0).color(theme.muted))
                    .center_x(Length::Fill)
                    .padding(40)
                    .into()
            };

            let music_list = container(music_ui)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: 10.0,
                    right: list_side_inset,
                    bottom: 0.0,
                    left: list_side_inset,
                });

            return themed_hex_card(
                win_w,
                win_h,
                cut_f,
                angle_deg,
                theme,
                column![input_row, music_list, bottom_footer]
                    .spacing(12)
                    .padding(inset_top_bottom(pad_top, pad_bottom))
                    .width(Length::Fill)
                    .height(Length::Fill),
            );
        }

        let math_count = self
            .filtered_apps
            .iter()
            .filter(|a| a.exec.starts_with("math:"))
            .count();
        let math_items: Vec<&AppEntry> = self
            .filtered_apps
            .iter()
            .filter(|a| a.exec.starts_with("math:"))
            .take(40)
            .collect();
        let app_items: Vec<&AppEntry> = self
            .filtered_apps
            .iter()
            .filter(|a| !a.exec.starts_with("math:"))
            .take(40)
            .collect();

        let mut content_col = column![].spacing(us * 10.0).width(Length::Fill);

        if !math_items.is_empty() {
            let tile_h = 76.0_f32 * us;
            let content_w = win_w - list_side_inset * 2.0;
            let tile_w = ((content_w - 12.0 * us) / 3.0).max(60.0 * us);
            let mut grid_col = column![].spacing(6.0 * us).width(Length::Fill);
            for (chunk_idx, chunk) in math_items.chunks(3).enumerate() {
                let mut grid_row = Row::new().spacing(6.0 * us).width(Length::Fill);
                for (rel_i, item) in chunk.iter().enumerate() {
                    let global_idx = chunk_idx * 3 + rel_i;
                    let is_selected = global_idx == self.selected_index;
                    let exec_cmd = item.exec.clone();
                    let copy_val = item.exec.strip_prefix("math:").unwrap_or("").to_string();
                    let input_part = if item.name.starts_with("= ") {
                        let q = self.search_query.clone();
                        if q.chars().count() > 20 {
                            q.chars().take(17).collect::<String>() + "..."
                        } else {
                            q
                        }
                    } else {
                        item.name.split(" = ").next().unwrap_or("").to_string()
                    };

                    let bg = if is_selected {
                        theme.surface_alt
                    } else {
                        theme.background
                    };
                    let border_c = if is_selected {
                        theme.text
                    } else {
                        theme.border
                    };

                    let tile_bg = ShapeBox::new()
                        .shape(ShapeType::Hexagon {
                            cut: (8.0 * us).round() as u16,
                        })
                        .background(bg)
                        .border(border_c, theme.control_border_width)
                        .size(Length::Fixed(tile_w), Length::Fixed(tile_h));
                    let tile_content = container(
                        column![
                            text(copy_val)
                                .size((theme.font_size_overlay + 1) as f32)
                                .bold()
                                .color(theme.text)
                                .align_x(Alignment::Center)
                                .wrapping(iced::widget::text::Wrapping::None),
                            text(input_part)
                                .size((theme.font_size_normal.saturating_sub(2)) as f32)
                                .color(theme.muted)
                                .align_x(Alignment::Center)
                                .wrapping(iced::widget::text::Wrapping::None),
                        ]
                        .spacing(2.0 * us)
                        .align_x(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .padding([0.0, us * 20.0]);

                    let tile_inner =
                        container(Stack::new().push(tile_bg.view()).push(tile_content))
                            .width(Length::Fixed(tile_w))
                            .height(Length::Fixed(tile_h))
                            .clip(true);
                    let tile = button(tile_inner)
                        .on_press(LauncherMessage::ExecuteApp(exec_cmd))
                        .padding(0)
                        .width(Length::Fixed(tile_w))
                        .height(Length::Fixed(tile_h))
                        .style(flat_btn);
                    grid_row = grid_row.push(tile);
                }
                for _ in chunk.len()..3 {
                    grid_row = grid_row.push(
                        container("")
                            .width(Length::Fixed(tile_w))
                            .height(Length::Fixed(tile_h)),
                    );
                }
                grid_col = grid_col.push(grid_row);
            }
            content_col = content_col.push(grid_col);
        }

        if !app_items.is_empty() {
            let gap = 12.0 * us;
            let inner_pad_x = 20.0 * us;
            let inner_pad_y = 10.0 * us;
            let icon_size = settings.bar.launcher_icon_size as f32 * us;
            let icon_hex_size = icon_size * 1.40;
            let icon_hex_cut: u16 = ((icon_hex_size * 0.10) as u16).max((8.0 * us) as u16);
            let row_h = icon_hex_size + inner_pad_y * 2.0;
            let row_w = win_w - list_side_inset * 2.0;
            let mut grid_col = column![].spacing(gap);

            for (idx_offset, app) in app_items.iter().enumerate() {
                let idx = math_count + idx_offset;
                let exec_cmd = app.exec.clone();
                let is_selected = idx == self.selected_index;

                let row_bg = ShapeBox::new()
                    .shape(ShapeType::Hexagon {
                        cut: (18.0 * us).round() as u16,
                    })
                    .background(if is_selected {
                        theme.surface_alt
                    } else {
                        theme.background
                    })
                    .border(
                        if is_selected {
                            theme.text
                        } else {
                            theme.border
                        },
                        theme.control_border_width,
                    )
                    .size(Length::Fixed(row_w), Length::Fixed(row_h));

                let icon_elem: Element<'_, LauncherMessage> = if let Some(ref path) = app.icon_path
                {
                    if path.ends_with(".svg") {
                        iced::widget::svg(iced::widget::svg::Handle::from_path(path.clone()))
                            .width(Length::Fixed(icon_size))
                            .height(Length::Fixed(icon_size))
                            .into()
                    } else {
                        iced::widget::image(iced::widget::image::Handle::from_path(path.clone()))
                            .width(Length::Fixed(icon_size))
                            .height(Length::Fixed(icon_size))
                            .content_fit(iced::ContentFit::Contain)
                            .into()
                    }
                } else {
                    container(text(&app.icon).size(us * 64.0).color(theme.text))
                        .width(Length::Fixed(icon_size))
                        .height(Length::Fixed(icon_size))
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .into()
                };

                let icon_bg = ShapeBox::new()
                    .shape(ShapeType::Hexagon { cut: icon_hex_cut })
                    .background(theme.background)
                    .border(
                        if is_selected {
                            theme.text
                        } else {
                            theme.border
                        },
                        theme.control_border_width,
                    )
                    .size(Length::Fixed(icon_hex_size), Length::Fixed(icon_hex_size));
                let icon_stack = Stack::new().push(icon_bg.view()).push(
                    container(icon_elem)
                        .width(Length::Fixed(icon_hex_size))
                        .height(Length::Fixed(icon_hex_size))
                        .center_x(Length::Fill)
                        .center_y(Length::Fill),
                );

                let name_txt = text(&app.name)
                    .size(us * 18.0)
                    .bold()
                    .color(if is_selected {
                        theme.text_strong
                    } else {
                        theme.text
                    });
                let exec_txt = text(&app.exec)
                    .size(us * 12.0)
                    .font(iced::Font::MONOSPACE)
                    .color(theme.muted);
                let info_col = column![name_txt, exec_txt]
                    .spacing(4.0 * us)
                    .align_x(Alignment::Start)
                    .width(Length::Fill);
                let row_inner = row![
                    icon_stack,
                    container(info_col)
                        .width(Length::Fill)
                        .padding(iced::Padding {
                            top: 0.0,
                            right: us * 20.0,
                            bottom: 0.0,
                            left: us * 20.0
                        })
                ]
                .spacing(0)
                .align_y(iced::alignment::Vertical::Center)
                .width(Length::Fill);
                let row_content = container(row_inner)
                    .width(Length::Fixed(row_w))
                    .height(Length::Fixed(row_h))
                    .padding(iced::Padding {
                        top: inner_pad_y,
                        right: inner_pad_x,
                        bottom: inner_pad_y,
                        left: inner_pad_x,
                    });
                let row_stack = Stack::new().push(row_bg.view()).push(row_content);
                let row_btn = button(row_stack)
                    .on_press(LauncherMessage::ExecuteApp(exec_cmd))
                    .padding(0)
                    .width(Length::Fixed(row_w))
                    .height(Length::Fixed(row_h))
                    .style(flat_btn);
                grid_col = grid_col.push(row_btn);
            }
            content_col = content_col.push(grid_col);
        }

        if math_items.is_empty() && app_items.is_empty() {
            content_col = content_col.push(
                container(
                    text("No results")
                        .size((theme.font_size_overlay) as f32)
                        .color(theme.muted),
                )
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding(us * 20.0),
            );
        }

        let list_container = container(
            scrollable(content_col)
                .id(iced::widget::Id::new("launcher_scroll"))
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(inset_x(list_side_inset));

        themed_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme,
            column![input_row, list_container, bottom_footer]
                .spacing(us * 12.0)
                .padding(inset_top_bottom(pad_top, pad_bottom))
                .width(Length::Fill)
                .height(Length::Fill),
        )
    }
}

#[cfg(test)]
mod parse_exec_tests {
    use super::{AppLauncher, LauncherMessage};
    #[test]
    fn simple_command() {
        let (prog, args) = AppLauncher::parse_exec_for_test("firefox").unwrap();
        assert_eq!(prog, "firefox");
        assert!(args.is_empty());
    }
    #[test]
    fn command_with_args() {
        let (prog, args) = AppLauncher::parse_exec_for_test("firefox --new-window").unwrap();
        assert_eq!(prog, "firefox");
        assert_eq!(args, vec!["--new-window"]);
    }
    #[test]
    fn double_quoted_argument() {
        let (prog, args) = AppLauncher::parse_exec_for_test(r#"foo "bar baz""#).unwrap();
        assert_eq!(prog, "foo");
        assert_eq!(args, vec!["bar baz"]);
    }
    #[test]
    fn single_quoted_argument() {
        let (prog, args) = AppLauncher::parse_exec_for_test("foo 'bar baz'").unwrap();
        assert_eq!(prog, "foo");
        assert_eq!(args, vec!["bar baz"]);
    }
    #[test]
    fn shell_metachars_are_literal_args() {
        let (prog, args) = AppLauncher::parse_exec_for_test("foo; rm -rf ~").unwrap();
        assert_eq!(prog, "foo;");
        assert_eq!(args, vec!["rm", "-rf", "~"]);
    }
    #[test]
    fn dollar_command_substitution_literal() {
        let (prog, args) = AppLauncher::parse_exec_for_test("firefox $(id)").unwrap();
        assert_eq!(prog, "firefox");
        assert_eq!(args, vec!["$(id)"]);
    }
    #[test]
    fn unbalanced_quote_rejected() {
        assert!(AppLauncher::parse_exec_for_test(r#"foo "bar"#).is_none());
        assert!(AppLauncher::parse_exec_for_test("foo 'bar").is_none());
    }
    #[test]
    fn empty_returns_none() {
        assert!(AppLauncher::parse_exec_for_test("").is_none());
        assert!(AppLauncher::parse_exec_for_test("   ").is_none());
    }
    #[test]
    fn backslash_escape() {
        let (prog, args) = AppLauncher::parse_exec_for_test(r"foo\\bar").unwrap();
        assert_eq!(prog, "foo\\bar");
        assert!(args.is_empty());
    }
    #[test]
    fn percent_codes_stripped() {
        assert_eq!(
            AppLauncher::strip_field_codes_for_test("firefox %u"),
            "firefox "
        );
        assert_eq!(
            AppLauncher::strip_field_codes_for_test("app %f --flag"),
            "app  --flag"
        );
        assert_eq!(
            AppLauncher::strip_field_codes_for_test("echo 100%%"),
            "echo 100%"
        );
    }

    #[test]
    fn mimeapps_default_browser_is_read() {
        let text = "[Default Applications]\nx-scheme-handler/http=firefox.desktop\nx-scheme-handler/https=chromium.desktop;firefox.desktop\n[Added Associations]\nx-scheme-handler/https=firefox.desktop\n";
        assert_eq!(
            AppLauncher::parse_default_handler(text),
            Some("chromium.desktop".into())
        );
        assert_eq!(
            AppLauncher::parse_default_handler("[Added Associations]\n"),
            None
        );
    }

    #[test]
    fn browser_desktop_entries_are_recognised() {
        assert!(AppLauncher::desktop_is_browser("Network;WebBrowser;", ""));
        assert!(AppLauncher::desktop_is_browser(
            "",
            "text/html;x-scheme-handler/https;"
        ));
        assert!(!AppLauncher::desktop_is_browser(
            "Utility;TextEditor;",
            "text/plain;"
        ));
    }

    #[test]
    fn dot_routes_to_unicode_without_breaking_decimals() {
        let mut l = AppLauncher::new_empty();
        let _ = l.update(LauncherMessage::SearchChanged(".".into()));
        assert_eq!(l.selected_index, 0);
        assert_eq!(
            l.filtered_apps.first().map(|a| a.exec.as_str()),
            Some("internal:unicode")
        );

        let _ = l.update(LauncherMessage::SearchChanged(".5km".into()));
        assert!(l.filtered_apps.iter().any(|a| a.exec.starts_with("math:")));
    }

    #[test]
    fn urls_are_recognised_but_words_are_not() {
        assert_eq!(
            AppLauncher::url_candidate("example.com"),
            Some("https://example.com".into())
        );
        assert_eq!(
            AppLauncher::url_candidate("https://x.dev/a?b=1"),
            Some("https://x.dev/a?b=1".into())
        );
        assert_eq!(
            AppLauncher::url_candidate("localhost:8080"),
            Some("https://localhost:8080".into())
        );
        assert_eq!(AppLauncher::url_candidate("notes"), None);
        assert_eq!(AppLauncher::url_candidate("hello world"), None);
        assert_eq!(AppLauncher::url_candidate("example.com two"), None);
    }

    #[test]
    fn typed_url_is_the_first_entry() {
        let mut l = AppLauncher::new_empty();
        let _ = l.update(LauncherMessage::SearchChanged("example.com".into()));
        assert_eq!(
            l.filtered_apps.first().map(|a| a.exec.as_str()),
            Some("url:https://example.com")
        );
    }

    #[test]
    fn web_search_leads_when_nothing_matches() {
        let mut l = AppLauncher::new_empty();
        let _ = l.update(LauncherMessage::SearchChanged("rust tutorial".into()));
        let first = l.filtered_apps.first().expect("search entry");
        assert!(first
            .exec
            .starts_with("search:https://www.startpage.com/sp/search?query=rust+tutorial"));
    }

    #[test]
    fn user_desktop_dir_is_searched_before_system_dirs() {
        let dirs = AppLauncher::desktop_dirs();
        let user_dir = crate::libraries::process::home_dir().join(".local/share/applications");
        let user_index = dirs
            .iter()
            .position(|dir| *dir == user_dir)
            .expect("user applications dir is searched");
        assert_eq!(
            user_index, 0,
            "a user override should outrank packaged entries"
        );
        let system_index = dirs
            .iter()
            .position(|dir| dir == std::path::Path::new("/usr/share/applications"))
            .expect("system applications dir is searched");
        assert!(user_index < system_index);
    }

    #[test]
    fn web_search_falls_below_a_name_prefix_match() {
        let mut l = AppLauncher::new_empty();
        l.all_apps = vec![super::AppEntry {
            name: "RustDesk".into(),
            exec: "rustdesk".into(),
            icon: ">".into(),
            icon_path: None,
        }];
        let _ = l.update(LauncherMessage::SearchChanged("rust".into()));
        assert_eq!(
            l.filtered_apps.first().map(|a| a.name.as_str()),
            Some("RustDesk")
        );
        assert!(l
            .filtered_apps
            .last()
            .expect("search entry")
            .exec
            .starts_with("search:"));
    }

    #[test]
    fn desktop_entry_parses_browser_fields_and_drops_hidden() {
        let text = "[Desktop Entry]\nName=Test Browser\nExec=test %U\nIcon=test\nCategories=WebBrowser;\nMimeType=x-scheme-handler/https;\n";
        let record = AppLauncher::parse_desktop_entry("test.desktop", text).expect("record");
        assert_eq!(record.name, "Test Browser");
        assert_eq!(record.exec, "test");
        assert!(AppLauncher::desktop_is_browser(
            &record.categories,
            &record.mimes
        ));
        assert!(AppLauncher::parse_desktop_entry(
            "hidden.desktop",
            "[Desktop Entry]\nName=Hidden\nExec=hidden\nHidden=true\n"
        )
        .is_none());
    }

    #[test]
    fn bookmark_json_is_walked() {
        let json = r#"{"roots":{"bookmark_bar":{"type":"folder","children":[{"type":"url","name":"Docs","url":"https://docs.rs"},{"type":"folder","name":"nest","children":[{"type":"url","name":"Iced","url":"https://iced.rs"}]}]}}}"#;
        assert_eq!(
            AppLauncher::parse_bookmarks(json),
            vec![
                ("Docs".to_string(), "https://docs.rs".to_string()),
                ("Iced".to_string(), "https://iced.rs".to_string()),
            ]
        );
    }

    #[test]
    fn engine_prefixes_pick_other_searches() {
        let google = AppLauncher::build_url("!g rust").expect("non-empty");
        assert!(google.starts_with("https://www.google.com/search?q=rust"));
        let wiki = AppLauncher::build_url("!w rust").expect("non-empty");
        assert!(wiki.starts_with("https://en.wikipedia.org/wiki/Special:Search?search=rust"));
        assert!(AppLauncher::build_url("   ").is_none());
    }
}
