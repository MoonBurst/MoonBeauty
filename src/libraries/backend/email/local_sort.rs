//! Local-only email sorting.
//!
//! Runs after INBOX fetch. Counts senders; for every sender with ≥ threshold
//! emails and no existing local folder, creates the folder and assigns all
//! that sender's emails to it. INBOX view in the shell filters those out;
//! Gmail's INBOX is untouched.
//!
//! Storage: ~/.local/share/moonbeauty/email_cache/local_sort.json

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;


#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LocalSort {
    /// folder_name → sender info
    pub folders: HashMap<String, FolderInfo>,
    /// "uid@folder" → folder_name. Which emails are sorted out of their Gmail folder.
    pub assignments: HashMap<String, String>,
    /// sender_key → display name (for the user to see)
    pub sender_names: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderInfo {
    pub sender_key: String,
    pub sender_display: String,
    pub created_at: String,
    pub email_count: usize,
}

pub fn path() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("moonbeauty/email_cache/local_sort.json")
}

pub fn load() -> LocalSort {
    let p = path();
    if let Ok(c) = std::fs::read_to_string(&p) {
        if let Ok(s) = serde_json::from_str(&c) {
            return s;
        }
    }
    LocalSort::default()
}

pub fn save(s: &LocalSort) {
    let p = path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let tmp = p.with_extension("tmp");
        if crate::libraries::process::private_write_file(&tmp, json.as_bytes()).is_ok() {
            let _ = std::fs::rename(tmp, p);
        }
    }
}

/// Grouping key. Normalizes case and strips `+tag` from Gmail's plus-addressing
/// so `me+steam@gmail.com` and `me@gmail.com` group together.
pub fn sender_key(email: &str, display: &str) -> String {
    let e = email.trim().to_lowercase();
    if !e.is_empty() {
        if let (Some(plus), Some(at)) = (e.find('+'), e.find('@')) {
            if plus < at {
                return format!("{}{}", &e[..plus], &e[at..]);
            }
        }
        return e;
    }
    display.trim().to_lowercase()
}

/// Derive a human folder name from sender.
pub fn folder_name_from_sender(email: &str, display: &str) -> String {
    let mut d = display.trim().to_string();
    for suffix in [
        " Support",
        " Team",
        " Notifications",
        " Notification",
        " Alerts",
        " Alert",
    ] {
        if let Some(stripped) = d.strip_suffix(suffix) {
            d = stripped.to_string();
            break;
        }
    }
    if !d.is_empty() {
        return crate::libraries::process::sanitize_folder_name(&d);
    }
    // steampowered.com → Steampowered
    if let Some(at) = email.find('@') {
        let domain = &email[at + 1..];
        let root = domain.split('.').next().unwrap_or(domain);
        let mut c = root.chars();
        return crate::libraries::process::sanitize_folder_name(&match c.next() {
            Some(f) => f.to_uppercase().chain(c).collect::<String>(),
            None => "Unknown".to_string(),
        });
    }
    "Unknown".to_string()
}

/// Produce Gmail filter text for a local folder. User pastes this into
/// Gmail → Settings → Filters → Create new filter → "Matches: ...".
pub fn gmail_filter_text_for(folder_name: &str) -> Option<String> {
    let state = load();
    let info = state.folders.get(folder_name)?;
    Some(format!(
        "Matches: from:({})\nDo this: Skip Inbox, Apply label \"{}\"",
        info.sender_key, folder_name
    ))
}

/// If `current_folder` is a local folder and `uid` belongs to it,
/// return the Gmail folder the email actually lives in. Used by
/// `SelectMail` so body-fetch goes to the right IMAP path.
pub fn source_folder_for(uid: &str, current_folder: &str) -> Option<String> {
    let state = load();
    if !state.folders.contains_key(current_folder) {
        return None;
    }
    for (key, local_name) in &state.assignments {
        if local_name != current_folder {
            continue;
        }
        if let Some(at) = key.find('@') {
            if &key[..at] == uid {
                return Some(key[at + 1..].to_string());
            }
        }
    }
    None
}


#[cfg(test)]
mod folder_name_tests {
    use super::folder_name_from_sender;

    #[test]
    fn malicious_display_names_sanitized() {
        for display in &[
            "../../.config/autostart/evil",
            "..",
            ".",
            "/etc/passwd",
            "..\\..\\evil",
            "a/b",
        ] {
            let out = folder_name_from_sender("x@evil.com", display);
            assert!(!out.contains('/'), "{:?} → {:?}", display, out);
            assert!(!out.contains('\\'), "{:?} → {:?}", display, out);
            assert!(!out.contains(".."), "{:?} → {:?}", display, out);
            assert!(!out.starts_with('.'), "{:?} → {:?}", display, out);
            assert!(!out.is_empty(), "{:?} → empty", display);
        }
    }

    #[test]
    fn benign_display_names_unchanged() {
        for name in &["GitHub", "Acme Corp.", "Foo (local)", "version 1.2"] {
            assert_eq!(
                folder_name_from_sender("x@example.com", name),
                *name,
                "{:?} changed",
                name
            );
        }
    }

    #[test]
    fn suffix_strip_still_works() {
        assert_eq!(
            folder_name_from_sender("x@steampowered.com", "Steam Support"),
            "Steam"
        );
    }
}
