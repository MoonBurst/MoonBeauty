use iced::widget::{button, container, row, scrollable, text, text_input, Row, Stack};
use iced::{Alignment, Element, Length, Padding};
use std::fs;
use std::path::PathBuf;
use tokio::process::Command;

use super::dictionary::{DictionaryOverlay, MeaningEntry};
use crate::libraries::backend::music::MusicSources;
use crate::libraries::backend::{poll_track, LocalMusicBackend, MprisTrack};
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{
    inset_row, themed_hex_card, AngledHexGeometry, ShapeBox, ShapeType,
};
use crate::libraries::style::{
    box_cut, flat_btn, hex_button, inset_top_bottom, inset_x, overlay_input_padding,
    overlay_input_style, overlay_scroll_style, shell_font, slider_style, TextExt,
};

/// The message handler and the window, each in its own file.
mod update;
mod view;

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

/// Cached bookmarks: the mtime they were parsed from, plus the entries.
type BookmarkCache = std::sync::Mutex<(u64, Vec<Bookmark>)>;

/// One bookmark: the text shown and the URL, plus both in lowercase so a
/// keystroke never lowercases the whole list again.
#[derive(Debug, Clone)]
struct Bookmark {
    name: String,
    url: String,
    name_lc: String,
    url_lc: String,
}

impl Bookmark {
    fn new((name, url): (String, String)) -> Self {
        Self {
            name_lc: name.to_lowercase(),
            url_lc: url.to_lowercase(),
            name,
            url,
        }
    }
}

#[derive(Debug, Clone)]
pub enum LauncherMessage {
    SearchChanged(String),
    ExecuteApp(String),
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
    MusicSearchResults(String, Vec<(String, String)>),
    MusicPlaySong(String),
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
    /// Whether the search field holds the music word, which switches the
    /// launcher to the player panel. The check runs on every key, so it lives
    /// in one place.
    pub fn is_music_query(&self) -> bool {
        self.search_query.trim().eq_ignore_ascii_case("music")
    }

    /// Vertical scale of the launcher's music panel for a window height.
    fn music_ui_scale(win_h: f32) -> f32 {
        (win_h / 1000.0).clamp(0.6, 2.0)
    }

    /// Height of one local search result row, plus the gap below it.
    fn music_result_pitch(win_h: f32) -> f32 {
        crate::libraries::style::line_h(Self::music_ui_scale(win_h) * 12.0, 1) + 12.0 + 2.0
    }

    /// Scroll offset that keeps the selected local search result in view.
    fn music_result_scroll_y(idx: usize) -> f32 {
        let win_h = ShellSettings::load()
            .get_window_size("launcher", 840, 650)
            .1;
        Self::music_result_scroll_y_for(idx, win_h)
    }

    fn music_result_scroll_y_for(idx: usize, win_h: f32) -> f32 {
        (idx as f32 * Self::music_result_pitch(win_h) - 50.0).max(0.0)
    }

    pub fn new_empty() -> Self {
        Self::blank(Vec::new(), false, std::collections::HashMap::new())
    }

    /// Every field except the app list, the focus flag and the definition
    /// cache, which the two constructors fill in their own way.
    fn blank(
        all_apps: Vec<AppEntry>,
        focus_requested: bool,
        dict_cache: std::collections::HashMap<String, Vec<MeaningEntry>>,
    ) -> Self {
        Self {
            search_query: String::new(),
            filtered_apps: all_apps.clone(),
            all_apps,
            focus_requested,
            selected_index: 0,
            dict_cache,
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

        Self::blank(all_apps, true, DictionaryOverlay::load_cache())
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
                record.icon_path =
                    crate::overlays::notifications::icon_resolve::resolve_icon_name(&icon_name);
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
        // Cached key: `sort_by_key` calls the closure on every comparison, so
        // it would allocate a lowercased name O(n log n) times.
        apps.sort_by_cached_key(|a| a.name.to_lowercase());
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

        // Cached key: `sort_by_key` would lowercase a name on every comparison.
        let default_id = default_id.as_deref();
        found.sort_by_cached_key(|(id, entry)| {
            (Some(id.as_str()) != default_id, entry.name.to_lowercase())
        });
        Self::log_timing("browser list", found.len(), started);
        found.into_iter().map(|(_, entry)| entry).collect()
    }

    /// Chromium-family bookmarks, cached by file mtime: the JSON is only
    /// re-read when the browser rewrites it. The caller gets the cached list
    /// itself, so a keystroke does not clone every bookmark.
    fn with_bookmarks<R>(f: impl FnOnce(&[Bookmark]) -> R) -> R {
        static CACHE: std::sync::OnceLock<BookmarkCache> = std::sync::OnceLock::new();
        let Some(path) = Self::bookmarks_path() else {
            return f(&[]);
        };
        let mtime = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let cache = CACHE.get_or_init(|| std::sync::Mutex::new((u64::MAX, Vec::new())));
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if guard.0 != mtime {
            let parsed = std::fs::read_to_string(&path)
                .ok()
                .filter(|text| text.len() <= 8 * 1024 * 1024)
                .map(|text| Self::parse_bookmarks(&text))
                .unwrap_or_default();
            *guard = (mtime, parsed.into_iter().map(Bookmark::new).collect());
        }
        f(&guard.1)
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
        Self::with_bookmarks(|list| {
            let mut out: Vec<AppEntry> = Vec::new();
            for bookmark in list {
                if out.len() >= limit {
                    break;
                }
                if !bookmark.name_lc.contains(&q) && !bookmark.url_lc.contains(&q) {
                    continue;
                }
                let exec = format!("url:{}", bookmark.url);
                if out.iter().any(|entry| entry.exec == exec) {
                    continue;
                }
                out.push(AppEntry {
                    name: bookmark.name.clone(),
                    exec,
                    icon: "★".into(),
                    icon_path: None,
                });
            }
            out
        })
    }

    /// Whether an entry looks like what the query was aiming at, so the web
    /// search row can stay below it: a name prefix, or a computed result.
    fn is_close_match(entry: &AppEntry, query_lower: &str) -> bool {
        crate::libraries::util::starts_with_ignore_case(&entry.name, query_lower)
            || entry.exec.starts_with("math:")
            || entry.exec.starts_with("dict:")
            || entry.exec.starts_with("pass:")
    }

    pub async fn open_url(url: &str) {
        crate::libraries::util::open_external(url);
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
        // Bookmarks that match "." sit above it, so do not assume the first row.
        assert!(
            l.filtered_apps.iter().any(|a| a.exec == "internal:unicode"),
            "no unicode row for \".\": {:?}",
            l.filtered_apps.first().map(|a| a.exec.as_str())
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

#[cfg(test)]
mod music_search_tests {
    use super::{AppLauncher, LauncherMessage};

    fn hits(n: usize) -> Vec<(String, String)> {
        (0..n)
            .map(|i| (format!("Song {i}"), format!("/music/{i}.flac")))
            .collect()
    }

    #[test]
    fn space_only_query_clears_results() {
        let mut l = AppLauncher::new_empty();
        l.music_search_query = "old".into();
        l.music_search_results = hits(3);
        l.music_selected_idx = 2;
        let _ = l.update(LauncherMessage::MusicSearchChanged("   ".into()));
        assert!(l.music_search_results.is_empty());
        assert_eq!(l.music_selected_idx, 0);
        assert_eq!(l.music_search_query, "   ");
    }

    #[test]
    fn stale_results_do_not_replace_current_ones() {
        let mut l = AppLauncher::new_empty();
        l.music_search_query = "new".into();
        l.music_search_results = hits(2);
        l.music_selected_idx = 1;
        let _ = l.update(LauncherMessage::MusicSearchResults("old".into(), hits(5)));
        assert_eq!(l.music_search_results.len(), 2);
        assert_eq!(l.music_selected_idx, 1);
    }

    #[test]
    fn matching_results_keep_a_valid_selection() {
        let mut l = AppLauncher::new_empty();
        l.music_search_query = "rock".into();
        l.music_selected_idx = 3;
        let _ = l.update(LauncherMessage::MusicSearchResults(
            " rock ".into(),
            hits(5),
        ));
        assert_eq!(l.music_search_results.len(), 5);
        assert_eq!(l.music_selected_idx, 3);

        let _ = l.update(LauncherMessage::MusicSearchResults("rock".into(), hits(2)));
        assert_eq!(l.music_selected_idx, 1);
    }

    #[test]
    fn result_scroll_step_matches_row_height() {
        let win_h = 650.0;
        let pitch = AppLauncher::music_result_pitch(win_h);
        let step = AppLauncher::music_result_scroll_y_for(5, win_h)
            - AppLauncher::music_result_scroll_y_for(4, win_h);
        assert!((step - pitch).abs() < 0.001);
    }
}
