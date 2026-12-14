//! MPRIS media player client — pure zbus, no libdbus, no playerctl.
//!
//! Enumerates `org.mpris.MediaPlayer2.*` bus names, prefers whichever is
//! currently Playing, and reads/writes the standard Player interface.

#![allow(clippy::type_complexity)]
use std::collections::HashMap;
use tokio::process::Command;
use zbus::zvariant::OwnedValue;
use zbus::Connection;

#[derive(Debug, Clone, Default)]
pub struct MprisTrack {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub is_playing: bool,
    pub position_sec: f64,
    pub length_sec: f64,
    pub volume_pct: u8,
    pub url: Option<String>,
}

pub struct MprisBackend;

use std::sync::{Mutex, OnceLock};
use std::time::Instant;
static CACHE: OnceLock<Mutex<Option<(Instant, Option<MprisTrack>)>>> = OnceLock::new();

const MPRIS_IFACE: &str = "org.mpris.MediaPlayer2.Player";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";

use crate::libraries::util::truncate_chars;

/// Parse a `file://` MPRIS track URL into a safe absolute media path,
/// rejecting relative paths, traversal, and non-media extensions.
fn safe_mpris_file_path(url: &str) -> Option<std::path::PathBuf> {
    let clean = url.strip_prefix("file://")?;
    if !clean.starts_with('/') || clean.contains("..") {
        crate::dbg_log!("[mpris] rejected unsafe track url: {:?}", clean);
        return None;
    }
    let path = std::path::PathBuf::from(clean);
    const MEDIA_EXTS: &[&str] = &[
        "mp3", "flac", "ogg", "opus", "m4a", "wav", "aac", "m4v", "mkv", "webm", "mp4", "wma",
    ];
    let ext_ok = path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| MEDIA_EXTS.iter().any(|m| ext.eq_ignore_ascii_case(m)));
    if !ext_ok {
        crate::dbg_log!("[mpris] rejected non-media track url: {:?}", clean);
        return None;
    }
    Some(path)
}

async fn session_conn() -> Option<Connection> {
    static SESSION_CONN: tokio::sync::OnceCell<Connection> = tokio::sync::OnceCell::const_new();
    SESSION_CONN
        .get_or_try_init(Connection::session)
        .await
        .ok()
        .cloned()
}

pub(super) fn bus_allowed_by_sources(bus: &str, sources: &super::cycle::MusicSources) -> bool {
    let b = bus.to_lowercase();
    let is_spotify = b.contains("spotify");
    let is_browser = b.contains("firefox")
        || b.contains("chrome")
        || b.contains("chromium")
        || b.contains("brave")
        || b.contains("vivaldi");
    !(is_spotify && !sources.spotify || is_browser && !sources.browser)
}

impl MprisBackend {
    async fn get_active_player() -> Option<(Connection, String)> {
        let conn = session_conn().await?;

        let reply = conn
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "ListNames",
                &(),
            )
            .await
            .ok()?;

        let names: Vec<String> = reply.body().deserialize().ok()?;
        let sources = super::cycle::MusicSources::load();
        // Cap enumeration at 20 to bound D-Bus probe calls.
        let mpris_names: Vec<String> = names
            .into_iter()
            .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
            .filter(|n| !n.ends_with(".playerctld"))
            .filter(|n| bus_allowed_by_sources(n, &sources))
            .take(20)
            .collect();

        if mpris_names.is_empty() {
            return None;
        }

        // Prefer a player that's currently Playing, with a per-player timeout
        // so a hung proxy doesn't block enumeration.
        for name in &mpris_names {
            if let Ok(proxy) = zbus::Proxy::new(&conn, name.as_str(), MPRIS_PATH, MPRIS_IFACE).await
            {
                if let Ok(Ok(status)) = tokio::time::timeout(
                    std::time::Duration::from_secs(2),
                    proxy.get_property::<String>("PlaybackStatus"),
                )
                .await
                {
                    if status == "Playing" {
                        return Some((conn, name.clone()));
                    }
                }
            }
        }

        Some((conn, mpris_names[0].clone()))
    }

    pub fn clear_cache() {
        let c = CACHE.get_or_init(|| Mutex::new(None));
        let mut g = c.lock().unwrap();
        *g = None;
    }

    pub async fn poll() -> Option<MprisTrack> {
        let c = CACHE.get_or_init(|| Mutex::new(None));
        {
            let g = c.lock().unwrap();
            if let Some((t, tr)) = &*g {
                // Cache None results for 30s to avoid repeated 10s hangs
                // across hardware ticks when a player is unresponsive.
                let cache_ttl = if tr.is_some() { 5 } else { 30 };
                if t.elapsed().as_secs() < cache_ttl {
                    return tr.clone();
                }
            }
        }
        // Outer 10s timeout caps worst-case poll_uncached duration.
        let result =
            match tokio::time::timeout(std::time::Duration::from_secs(10), Self::poll_uncached())
                .await
            {
                Ok(r) => r,
                Err(_) => {
                    crate::dbg_log!("[mpris] poll timed out at 10s");
                    None
                }
            };
        {
            let mut g = c.lock().unwrap();
            *g = Some((Instant::now(), result.clone()));
        }
        result
    }

    async fn read_track_from_bus(conn: &Connection, bus: &str) -> Option<MprisTrack> {
        let proxy = zbus::Proxy::new(conn, bus, MPRIS_PATH, MPRIS_IFACE)
            .await
            .ok()?;
        let t = std::time::Duration::from_secs(2);
        let metadata: HashMap<String, OwnedValue> =
            tokio::time::timeout(t, proxy.get_property("Metadata"))
                .await
                .ok()?
                .ok()?;

        let get_str = |key: &str, max: usize| -> Option<String> {
            metadata.get(key).and_then(|v| match &**v {
                zbus::zvariant::Value::Str(s) => Some(truncate_chars(s.as_str(), max)),
                _ => None,
            })
        };

        let title = get_str("xesam:title", 512).unwrap_or_default();
        let album = get_str("xesam:album", 512).unwrap_or_default();
        let url = get_str("xesam:url", 4096);

        let artist = metadata
            .get("xesam:artist")
            .and_then(|v| match &**v {
                zbus::zvariant::Value::Str(s) => Some(truncate_chars(s.as_str(), 512)),
                zbus::zvariant::Value::Array(arr) => {
                    let parts: Vec<String> = arr
                        .iter()
                        .take(8)
                        .filter_map(|item| {
                            if let zbus::zvariant::Value::Str(s) = item {
                                Some(truncate_chars(s.as_str(), 256))
                            } else {
                                None
                            }
                        })
                        .collect();
                    if parts.is_empty() {
                        None
                    } else {
                        Some(parts.join(", "))
                    }
                }
                _ => None,
            })
            .unwrap_or_default();

        if title.is_empty() && artist.is_empty() {
            return None;
        }

        let length_sec = metadata
            .get("mpris:length")
            .and_then(|v| match &**v {
                zbus::zvariant::Value::I64(n) => Some(*n as f64 / 1_000_000.0),
                zbus::zvariant::Value::U64(n) => Some(*n as f64 / 1_000_000.0),
                _ => None,
            })
            .unwrap_or(0.0);

        let is_playing = tokio::time::timeout(t, proxy.get_property::<String>("PlaybackStatus"))
            .await
            .ok()
            .and_then(|r| r.ok())
            .map(|s| s == "Playing")
            .unwrap_or(false);

        let position_sec = tokio::time::timeout(t, proxy.get_property::<i64>("Position"))
            .await
            .ok()
            .and_then(|r| r.ok())
            .map(|p| p as f64 / 1_000_000.0)
            .unwrap_or(0.0);

        let volume_pct = tokio::time::timeout(t, proxy.get_property::<f64>("Volume"))
            .await
            .ok()
            .and_then(|r| r.ok())
            .map(|v| (v * 100.0).clamp(0.0, 100.0) as u8)
            .unwrap_or(100);

        Some(MprisTrack {
            title,
            artist,
            album,
            is_playing,
            position_sec,
            length_sec,
            volume_pct,
            url,
        })
    }

    async fn poll_uncached() -> Option<MprisTrack> {
        let (conn, bus_name) = Self::get_active_player().await?;
        Self::read_track_from_bus(&conn, bus_name.as_str()).await
    }

    async fn call_method(method: &str) {
        let Some((conn, bus_name)) = Self::get_active_player().await else {
            return;
        };
        let Ok(proxy) = zbus::Proxy::new(&conn, bus_name.as_str(), MPRIS_PATH, MPRIS_IFACE).await
        else {
            return;
        };
        let _ = proxy.call_method(method, &()).await;
    }

    pub async fn toggle_play_pause() {
        Self::call_method("PlayPause").await;
    }

    pub async fn next() {
        Self::call_method("Next").await;
    }

    /// List all currently registered MPRIS bus names, capped at 20.
    /// Used by the music cycle to enumerate available players.
    pub async fn list_players() -> Vec<String> {
        let Some(conn) = session_conn().await else {
            return Vec::new();
        };
        let Ok(reply) = conn
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "ListNames",
                &(),
            )
            .await
        else {
            return Vec::new();
        };
        let Ok(names) = reply.body().deserialize::<Vec<String>>() else {
            return Vec::new();
        };
        names
            .into_iter()
            .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
            .filter(|n| !n.ends_with(".playerctld"))
            .take(20)
            .collect()
    }

    /// Poll a specific player by bus name. Used by the music cycle;
    /// the normal `poll()` auto-selects.
    pub async fn poll_for(bus: &str) -> Option<MprisTrack> {
        let conn = session_conn().await?;
        Self::read_track_from_bus(&conn, bus).await
    }

    /// Play or pause a specific player by bus name, falling back to PlayPause.
    pub async fn set_playing_for(bus: &str, play: bool) {
        let Some(conn) = session_conn().await else {
            crate::dbg_log!("[mpris] set_playing_for({}): no session conn", bus);
            return;
        };
        let Ok(proxy) = zbus::Proxy::new(&conn, bus, MPRIS_PATH, MPRIS_IFACE).await else {
            crate::dbg_log!("[mpris] set_playing_for({}): proxy failed", bus);
            return;
        };
        let method = if play { "Play" } else { "Pause" };
        match proxy.call_method(method, &()).await {
            Ok(_) => crate::dbg_log!("[mpris] set_playing_for({}): {} (idempotent)", bus, method),
            Err(_) => {
                let _ = proxy.call_method("PlayPause", &()).await;
                crate::dbg_log!("[mpris] set_playing_for({}): PlayPause fallback", bus);
            }
        }
    }

    pub async fn previous() {
        Self::call_method("Previous").await;
    }

    pub async fn set_position(sec: f64) {
        let Some((conn, bus_name)) = Self::get_active_player().await else {
            return;
        };
        let Ok(proxy) = zbus::Proxy::new(&conn, bus_name.as_str(), MPRIS_PATH, MPRIS_IFACE).await
        else {
            return;
        };
        // Most players ignore the TrackId argument for SetPosition and just
        // seek within the current track. NoTrack is the safe sentinel.
        let Ok(track_id) =
            zbus::zvariant::ObjectPath::try_from("/org/mpris/MediaPlayer2/TrackList/NoTrack")
        else {
            return;
        };
        let pos_us = (sec * 1_000_000.0) as i64;
        let _ = proxy.call_method("SetPosition", &(track_id, pos_us)).await;
    }

    pub async fn set_volume(vol_pct: u8) {
        let Some((conn, bus_name)) = Self::get_active_player().await else {
            return;
        };
        let Ok(proxy) = zbus::Proxy::new(&conn, bus_name.as_str(), MPRIS_PATH, MPRIS_IFACE).await
        else {
            return;
        };
        let _ = proxy.set_property("Volume", (vol_pct as f64) / 100.0).await;
    }

    pub async fn open_track_folder(url_opt: Option<&str>) {
        crate::dbg_log!("[open-folder] RECEIVED URL: {:?}", url_opt);

        if let Some(url) = url_opt {
            let decoded = url
                .strip_prefix("file://")
                .unwrap_or(url)
                .replace("%20", " ")
                .replace("%5B", "[")
                .replace("%5D", "]")
                .replace("%28", "(")
                .replace("%29", ")")
                .replace("%26", "&");
            let mut path = std::path::PathBuf::from(decoded);

            if !path.is_absolute() {
                let base = crate::libraries::backend::music::local::get_music_dir();
                path = base.join(path);
            }

            crate::dbg_log!("[open-folder] CONSTRUCTED PATH: {:?}", path);

            // If the exact file exists, open its parent folder
            if path.exists() && path.is_file() {
                if let Some(parent) = path.parent() {
                    crate::dbg_log!(
                        "[open-folder] SUCCESS (file exists), opening parent: {:?}",
                        parent
                    );
                    let _ = Command::new("xdg-open").arg(parent).spawn();
                    return;
                }
            }

            // If the file is missing, but the directory of the file exists, open that
            if let Some(parent) = path.parent() {
                if parent.exists() && parent.is_dir() {
                    crate::dbg_log!(
                        "[open-folder] PARTIAL SUCCESS (parent dir exists), opening: {:?}",
                        parent
                    );
                    let _ = Command::new("xdg-open").arg(parent).spawn();
                    return;
                }
            }

            // If not found, just try opening the music root as a last resort
            let base = crate::libraries::backend::music::local::get_music_dir();
            crate::dbg_log!(
                "[open-folder] FAILED to find exact path, falling back to root: {:?}",
                base
            );
            let _ = Command::new("xdg-open").arg(base).spawn();
            return;
        }

        let base = crate::libraries::backend::music::local::get_music_dir();
        crate::dbg_log!("[open-folder] NO URL PROVIDED, opening root: {:?}", base);
        let _ = Command::new("xdg-open").arg(base).spawn();
    }

    pub async fn trash_current_track(url_opt: Option<&str>) -> bool {
        // Only trash validated absolute media paths so untrusted xesam:url
        // values cannot destroy arbitrary user files.
        // Some players report no url at all: ask the backends which track
        // plays instead of dropping the request on the floor.
        let owned_url = match url_opt {
            Some(url) => Some(url.to_string()),
            None => super::poll_track().await.0.and_then(|t| t.url),
        };
        let Some(raw) = owned_url.as_deref() else {
            eprintln!("[trash] no track url to trash");
            return false;
        };
        let Some(path) = safe_mpris_file_path(raw) else {
            eprintln!("[trash] refused url {raw:?}");
            return false;
        };
        match Command::new("gio")
            .args(["trash"])
            .arg(&path)
            .status()
            .await
        {
            Ok(status) if status.success() => {
                // The file may have come from the local player, which has no
                // MPRIS handle: skip on the backend that owns playback now.
                super::next_track().await;
                true
            }
            Ok(status) => {
                eprintln!("[trash] gio trash failed for {path:?}: {status}");
                false
            }
            Err(e) => {
                eprintln!("[trash] could not run gio for {path:?}: {e}");
                false
            }
        }
    }
}

#[cfg(test)]
mod safe_mpris_tests {
    use super::safe_mpris_file_path;
    use crate::libraries::util::truncate_chars;
    use std::path::PathBuf;

    #[test]
    fn truncate_short_unchanged() {
        assert_eq!(truncate_chars("", 10), "");
        assert_eq!(truncate_chars("abc", 10), "abc");
        assert_eq!(truncate_chars("abcdefghij", 10), "abcdefghij");
    }

    #[test]
    fn truncate_long_ascii() {
        assert_eq!(truncate_chars("abcdefghij", 5), "abcde");
        assert_eq!(truncate_chars("a".repeat(10000).as_str(), 100).len(), 100);
    }

    #[test]
    fn truncate_unicode_respects_char_boundary() {
        // 5 chars (each 3 bytes UTF-8), cap to 3 chars = 9 bytes
        assert_eq!(truncate_chars("日本語です", 3), "日本語");
        // Never splits a multi-byte char in half
        let out = truncate_chars("日本語です", 4);
        assert_eq!(out.chars().count(), 4);
        assert_eq!(out, "日本語で");
    }

    #[test]
    fn file_path_absolute_accepted() {
        let p = safe_mpris_file_path("file:///home/user/Music/track.mp3");
        assert_eq!(p, Some(PathBuf::from("/home/user/Music/track.mp3")));
    }

    #[test]
    fn file_path_relative_rejected() {
        assert!(safe_mpris_file_path("file://etc/passwd").is_none());
        assert!(safe_mpris_file_path("file://home/user/track.mp3").is_none());
    }

    #[test]
    fn file_path_traversal_rejected() {
        assert!(safe_mpris_file_path("file:///home/user/../../../etc/passwd").is_none());
        assert!(safe_mpris_file_path("file:///home/user/..").is_none());
    }

    #[test]
    fn file_path_non_file_scheme_rejected() {
        assert!(safe_mpris_file_path("http://example.com/track.mp3").is_none());
        assert!(safe_mpris_file_path("https://example.com/track.mp3").is_none());
        assert!(safe_mpris_file_path("spotify:track:abc123").is_none());
        assert!(safe_mpris_file_path("").is_none());
    }

    #[test]
    fn non_media_extension_rejected() {
        // Non-media extensions must be rejected so xesam:url cannot target sensitive files.
        assert!(safe_mpris_file_path("file:///home/u/.ssh/id_rsa").is_none());
        assert!(safe_mpris_file_path("file:///home/u/Documents/thesis.pdf").is_none());
        assert!(safe_mpris_file_path("file:///tmp/notes.txt").is_none());
        assert!(safe_mpris_file_path("file:///home/u/no_extension").is_none());
    }

    #[test]
    fn media_extensions_accepted() {
        for ext in &[
            "mp3", "flac", "ogg", "opus", "m4a", "wav", "aac", "m4v", "mkv", "webm",
        ] {
            let url = format!("file:///home/u/Music/track.{}", ext);
            assert!(safe_mpris_file_path(&url).is_some(), "{} rejected", ext);
        }
        assert!(safe_mpris_file_path("file:///home/u/Music/TRACK.MP3").is_some());
    }
}
