//! Email client: config, IMAP/SMTP, MIME parsing, secure filesystem.
//!
//! Extracted submodules:
//!   types.rs       — NativeEnvelope, ParsedEmail
//!   validation.rs  — is_safe_imap_uid, is_safe_imap_folder

mod secure_fs;
mod types;
mod validation;

use secure_fs::*;
pub use types::*;
pub use validation::*;

pub const DEFAULT_FOLDERS: &[&str] = &[
    "INBOX", "Unread", "Starred", "Sent", "Drafts", "Trash", "Spam",
];

use async_imap::types::Fetch as AsyncFetch;
use futures_util::TryStreamExt;
use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use mail_parser::MimeHeaders;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use tokio::net::TcpStream;

/// The config, the store, the network reads, the send path and the message
/// actions, each in its own file.
mod actions;
mod config;
mod fetch;
mod send;
mod store;
pub use actions::*;
pub use config::*;
pub use fetch::*;
pub use send::*;
pub use store::*;

// Helpers the split files share. They stay out of the public API.
pub(crate) use config::connect_and_login;
pub(crate) use store::get_cache_dir;

pub fn folders_cache_path() -> std::path::PathBuf {
    crate::libraries::process::data_path("email_cache/folders.json")
}

pub fn load_folders_cache() -> Vec<String> {
    ensure_secure_cache_tree();
    let path = folders_cache_path();
    if let Ok(content) = std::fs::read_to_string(&path) {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&content) {
            return list;
        }
    }
    Vec::new()
}

pub fn save_folders_cache(folders: &[String]) {
    let path = folders_cache_path();
    if let Ok(json) = serde_json::to_string_pretty(folders) {
        let _ = secure_write(&path, json.as_bytes());
    }
}

pub fn contacts_path() -> PathBuf {
    // `data_dir` keeps the path private instead of falling back to cwd or /tmp.
    crate::libraries::process::data_path("contacts.txt")
}

pub fn load_contacts() -> Vec<String> {
    let path = contacts_path();
    // One-shot migration; only accept if every non-empty line looks like an email.
    if !path.exists() {
        let legacy = PathBuf::from("resources/contacts.txt");
        if legacy.exists() {
            if let Ok(content) = std::fs::read_to_string(&legacy) {
                let valid = content
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .all(|l| l.contains('@') && l.len() < 500);
                if valid {
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ =
                        crate::libraries::process::private_write_file(&path, content.as_bytes());
                }
            }
        }
    }
    if let Ok(content) = std::fs::read_to_string(&path) {
        content
            .lines()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        Vec::new()
    }
}

pub async fn save_contact(email: &str) -> Result<(), String> {
    let path = contacts_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| e.to_string())?;
    let _ = chmod_private(&path, false);
    f.write_all(format!("{}\n", email).as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn map_gmail_folder(folder: &str) -> String {
    match folder {
        "Unread" => "INBOX",
        "Starred" => "[Gmail]/Starred",
        "Sent" => "[Gmail]/Sent Mail",
        "Drafts" => "[Gmail]/Drafts",
        "Trash" => "[Gmail]/Trash",
        "Spam" => "[Gmail]/Spam",
        _ => folder,
    }
    .to_string()
}

#[cfg(test)]
mod cache_dir_tests {
    use super::store::get_cache_dir_with_root;

    #[test]
    fn cache_dir_never_escapes_root() {
        let root = std::path::Path::new("/tmp/mbs-test-cache-root-nonexistent");
        for f in &[
            "../../.config/autostart/evil",
            "../../../../tmp/evil",
            "..",
            ".",
            "/etc/passwd",
            "..\\..\\evil",
            "a/../b",
            "",
            "normal",
            "[Gmail]/Sent Mail",
        ] {
            let p = get_cache_dir_with_root(root, f);
            assert!(
                p.starts_with(root),
                "get_cache_dir_with_root({:?}) = {:?} escaped {:?}",
                f,
                p,
                root
            );
        }
    }

    #[test]
    fn known_gmail_folders_preserved() {
        let root = std::path::Path::new("/tmp/mbs-test-cache-root-nonexistent");
        assert_eq!(
            get_cache_dir_with_root(root, "Sent"),
            root.join("[Gmail]/Sent Mail")
        );
        assert_eq!(
            get_cache_dir_with_root(root, "Starred"),
            root.join("[Gmail]/Starred")
        );
        assert_eq!(get_cache_dir_with_root(root, "INBOX"), root.join("INBOX"));
    }
}

#[cfg(test)]
mod draft_tests {
    use super::store::{
        append_draft_to_str, delete_draft_from_str, load_drafts_from_str, read_draft_from_str,
        read_draft_with_attachments_from_str,
    };

    #[test]
    fn drafts_id_matches_body_and_delete_newest_first() {
        let raw = concat!(
            "To: old@example.com\nSubject: Older\nBody old\n---\n",
            "To: new@example.com\nSubject: Newer\n----\nTo: quoted@example.com\nSubject: Quoted\nBody new\n---\n",
        );
        let envs = load_drafts_from_str(raw);
        assert_eq!(envs.len(), 2);
        assert_eq!(envs[0].id, "draft_1");
        assert_eq!(envs[0].subject, "Newer");
        assert_eq!(envs[1].id, "draft_0");
        assert_eq!(envs[1].subject, "Older");

        let newer = read_draft_from_str(raw, &envs[0].id).unwrap();
        assert_eq!(
            newer.text,
            "----\nTo: quoted@example.com\nSubject: Quoted\nBody new"
        );

        let older = read_draft_from_str(raw, &envs[1].id).unwrap();
        assert_eq!(older.text, "Body old");

        let after_delete = delete_draft_from_str(raw, &envs[0].id).unwrap();
        let remaining = load_drafts_from_str(&after_delete);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].subject, "Older");
        assert_eq!(
            read_draft_from_str(&after_delete, &remaining[0].id)
                .unwrap()
                .text,
            "Body old"
        );
    }

    #[test]
    fn new_draft_format_keeps_separators_and_attachments() {
        let body = "line one\n---\nSubject: not a header\nline two";
        let to = "a@example.com\nBcc: other@example.com";
        let subject = "hello\n---\nworld";
        let attachments = vec![std::path::PathBuf::from("/tmp/report.pdf")];
        let raw = append_draft_to_str("", to, subject, body, &attachments).unwrap();
        let envs = load_drafts_from_str(&raw);
        assert_eq!(envs.len(), 1);
        assert_eq!(envs[0].sender, to);
        assert_eq!(envs[0].subject, subject);
        assert_eq!(read_draft_from_str(&raw, &envs[0].id).unwrap().text, body);
        let (_, saved_attachments) =
            read_draft_with_attachments_from_str(&raw, &envs[0].id).unwrap();
        assert_eq!(saved_attachments, attachments);
        let after_delete = delete_draft_from_str(&raw, &envs[0].id).unwrap();
        assert!(load_drafts_from_str(&after_delete).is_empty());
    }

    #[test]
    fn appending_to_a_legacy_file_migrates_it_without_splitting_the_body() {
        let legacy = "To: old@example.com\nSubject: Older\nBody old\n---\n";
        let raw =
            append_draft_to_str(legacy, "new@example.com", "Newer", "x\n---\ny", &[]).unwrap();
        let envs = load_drafts_from_str(&raw);
        assert_eq!(envs.len(), 2);
        assert_eq!(
            read_draft_from_str(&raw, &envs[0].id).unwrap().text,
            "x\n---\ny"
        );
        assert_eq!(
            read_draft_from_str(&raw, &envs[1].id).unwrap().text,
            "Body old"
        );
    }

    #[test]
    fn extract_links_finds_html_and_text_links_and_blocks_unsafe_schemes() {
        let html = r#"
            <p>Confirm below:</p>
            <a href="https://example.com/verify?a=1&amp;b=2">Verify <b>Email</b></a>
            <a href="javascript:alert(1)">Bad</a>
            <a href="file:///etc/passwd">Local</a>
        "#;
        let text = "Confirm below. Also visit https://docs.example.org/help.";
        let links = super::extract_links(Some(html), text);
        assert_eq!(
            links,
            vec![
                (
                    "Verify Email".to_string(),
                    "https://example.com/verify?a=1&b=2".to_string()
                ),
                ("".to_string(), "https://docs.example.org/help".to_string()),
            ]
        );
    }
}

#[cfg(test)]
mod dedup_key_tests {
    use super::fetch::extract_dedup_key;

    #[test]
    fn prefers_folded_message_id_and_falls_back_to_date() {
        let hdr = b"From: Steam <noreply@steampowered.com>\r\nSubject: Receipt\r\nMessage-ID:\r\n <ABC123@steampowered.com>\r\nDate: Tue, 1 Dec 2026 12:00:00 +0000\r\n";
        assert_eq!(
            extract_dedup_key(hdr, "Receipt", "noreply@steampowered.com"),
            "mid:<abc123@steampowered.com>"
        );

        let no_mid = b"Date: Tue, 1 Dec 2026 12:00:00 +0000\r\n";
        assert!(
            extract_dedup_key(no_mid, "Receipt", "noreply@steampowered.com").starts_with("hdr:")
        );
    }
}
