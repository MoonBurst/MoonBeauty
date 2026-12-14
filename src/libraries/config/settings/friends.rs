//! Friend profiles: per-sender readouts, TTS and content rules.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use super::cache::invalidate_settings_cache;
use super::ContentRule;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendProfile {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default = "default_profile_color")]
    pub color: String,
    #[serde(default)]
    pub sound: bool,
    #[serde(default)]
    pub sound_path: Option<String>,
    #[serde(default)]
    pub tts: bool,
    #[serde(default)]
    pub read_body: bool,
    #[serde(default)]
    pub default_readout: Option<String>,
    #[serde(default)]
    pub content_rules: Vec<ContentRule>,
}

pub(super) fn default_profile_color() -> String {
    "#f7f700".to_string()
}

pub fn find_friend_profiles_path() -> PathBuf {
    // XDG data only (no cwd-relative fallback): `data_dir` falls back to the
    // runtime dir and then `$HOME`, so a missing `XDG_DATA_HOME` cannot put
    // this file next to the current directory.
    let base = crate::libraries::process::data_dir();
    let target = base.join("moonbeauty").join("friend_profiles.json");
    // One-shot migration: only when target absent AND source parses as
    // Vec<FriendProfile>. Rejects arbitrary files.
    if !target.exists() {
        let legacy = PathBuf::from("resources/friend_profiles.json");
        if legacy.exists() {
            if let Ok(content) = fs::read_to_string(&legacy) {
                if serde_json::from_str::<Vec<FriendProfile>>(&content).is_ok() {
                    if let Some(parent) = target.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let _ =
                        crate::libraries::process::private_write_file(&target, content.as_bytes());
                }
            }
        }
    }
    target
}

/// Repair friend profiles written by older builds: templates that leaked the
/// placeholder text into the spoken line, and profiles that predate the
/// "logged in" rule.
///
/// Applied on every read (it is idempotent) so a machine with
/// `friend_profiles.json` but no `settings.json` is repaired too.
pub(super) fn migrate_friend_profiles(profiles: &mut [FriendProfile]) {
    for p in profiles {
        if let Some(ref mut readout) = p.default_readout {
            if readout.contains("a new")
                || readout.contains("voice message")
                || readout.contains("{summary}")
            {
                *readout = "Message from {name}".to_string();
            }
        }
        if !p
            .content_rules
            .iter()
            .any(|r| crate::libraries::util::contains_ignore_case(&r.pattern, "logged in"))
        {
            p.content_rules.push(ContentRule {
                pattern: "logged in".into(),
                readout: "{name} has logged in".into(),
                sound_path: None,
            });
        }
    }
}

pub(super) fn read_friend_profiles(path: &Path) -> Vec<FriendProfile> {
    // 4 MB cap.
    let mut profiles =
        crate::libraries::process::read_json_capped::<Vec<FriendProfile>>(path, 4 * 1024 * 1024)
            .unwrap_or_default();
    migrate_friend_profiles(&mut profiles);
    profiles
}

pub fn load_friend_profiles() -> Vec<FriendProfile> {
    read_friend_profiles(&find_friend_profiles_path())
}

pub fn save_friend_profiles(profiles: &[FriendProfile]) -> Result<(), std::io::Error> {
    if cfg!(test) {
        return Ok(());
    }
    let path = find_friend_profiles_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(profiles)?;
    crate::libraries::process::private_write_file(&path, json.as_bytes())?;
    invalidate_settings_cache();
    Ok(())
}
