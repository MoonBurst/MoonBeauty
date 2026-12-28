//! The on-disk store: cache paths, the envelope index and the drafts.

use super::*;

// ── Secure filesystem helpers ────────────────────────────────────

pub(crate) fn get_cache_dir(folder: &str) -> PathBuf {
    let base = crate::libraries::process::data_dir();
    let root = base.join("moonbeauty/email_cache");
    get_cache_dir_with_root(&root, folder)
}

/// Testable variant: takes the cache root explicitly so unit tests can
/// assert the escape-prevention property without mutating XDG_DATA_HOME.
/// Cache file for one parsed message body. Uses the same folder mapping and
/// sanitizing as every other email store path.
pub fn message_cache_path(folder: &str, id: &str) -> PathBuf {
    get_cache_dir(folder).join(format!("{}.eml", id))
}

pub(crate) fn get_cache_dir_with_root(root: &std::path::Path, folder: &str) -> PathBuf {
    let mapped = map_gmail_folder(folder);
    let components: Vec<String> = mapped
        .split('/')
        .filter(|c| !c.is_empty() && !c.starts_with('.'))
        .map(crate::libraries::process::sanitize_folder_name)
        .collect();
    if components.is_empty() {
        return root.join("__invalid__");
    }
    let path: PathBuf = components.iter().map(String::as_str).collect();
    let path = root.join(&path);
    // Defense-in-depth: refuse any path that escapes root.
    if !path.starts_with(root) || path == root {
        eprintln!(
            "[email] SECURITY: refusing unsafe cache path {:?} (root {:?})",
            path, root
        );
        return root.join("__invalid__");
    }
    path
}

pub fn load_index(folder: &str) -> Vec<NativeEnvelope> {
    let path = get_cache_dir(folder).join("index.json");
    if let Ok(content) = std::fs::read_to_string(path) {
        if let Ok(mut envs) = serde_json::from_str::<Vec<NativeEnvelope>>(&content) {
            // Reject non-numeric envelope ids before they reach IMAP uid_* commands.
            let before = envs.len();
            envs.retain(|e| is_safe_imap_uid(&e.id));
            if envs.len() < before {
                eprintln!(
                    "[email] dropped {} unsafe envelope id(s) from {}",
                    before - envs.len(),
                    folder
                );
            }
            return envs;
        }
    }
    Vec::new()
}

pub fn save_index(folder: &str, envs: &[NativeEnvelope]) {
    let dir = get_cache_dir(folder);
    let path = dir.join("index.json");
    if let Ok(content) = serde_json::to_string_pretty(envs) {
        let _ = secure_write(&path, content.as_bytes());
    }
}

pub fn drafts_path() -> std::path::PathBuf {
    crate::libraries::process::data_path("drafts.txt")
}

/// One draft as stored in `drafts.txt`. The file is a JSON array. Older
/// files used plain `To:/Subject:/body` records separated by `\n---\n`, which
/// broke when the body contained that separator; legacy input is still read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SavedDraft {
    #[serde(default)]
    pub(crate) to: String,
    #[serde(default)]
    pub(crate) subject: String,
    #[serde(default)]
    pub(crate) body: String,
    #[serde(default)]
    pub(crate) attachments: Vec<PathBuf>,
}

fn split_draft_chunks(content: &str) -> Vec<String> {
    content
        .split("\n---\n")
        .map(|s| s.strip_suffix("\n---").unwrap_or(s).trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_draft_chunk(chunk: &str) -> (String, String, String) {
    let mut to = String::new();
    let mut subject = String::new();
    let mut body_lines = Vec::new();
    let mut in_body = false;
    for line in chunk.lines() {
        if !in_body && line.starts_with("To: ") {
            to = line[4..].to_string();
        } else if !in_body && line.starts_with("Subject: ") {
            subject = line[9..].to_string();
            in_body = true;
        } else if in_body {
            body_lines.push(line);
        }
    }
    (to, subject, body_lines.join("\n").trim().to_string())
}

fn legacy_drafts(content: &str) -> Vec<SavedDraft> {
    split_draft_chunks(content)
        .into_iter()
        .map(|chunk| {
            let (to, subject, body) = parse_draft_chunk(&chunk);
            SavedDraft {
                to,
                subject,
                body,
                attachments: Vec::new(),
            }
        })
        .collect()
}

fn parse_drafts_checked(content: &str) -> Result<Vec<SavedDraft>, String> {
    if content.trim().is_empty() {
        return Ok(Vec::new());
    }
    if content.trim_start().starts_with('[') {
        serde_json::from_str::<Vec<SavedDraft>>(content)
            .map_err(|e| format!("cannot parse drafts: {e}"))
    } else {
        Ok(legacy_drafts(content))
    }
}

fn parse_drafts(content: &str) -> Vec<SavedDraft> {
    parse_drafts_checked(content).unwrap_or_default()
}

pub(crate) fn append_draft_to_str(
    content: &str,
    to: &str,
    subject: &str,
    body: &str,
    attachments: &[PathBuf],
) -> Result<String, String> {
    let mut drafts = parse_drafts_checked(content)?;
    drafts.push(SavedDraft {
        to: to.to_string(),
        subject: subject.to_string(),
        body: body.to_string(),
        attachments: attachments.to_vec(),
    });
    serde_json::to_string(&drafts).map_err(|e| e.to_string())
}

fn draft_at<'a>(drafts: &'a [SavedDraft], id: &str) -> Option<&'a SavedDraft> {
    let num = id.strip_prefix("draft_")?.parse::<usize>().ok()?;
    drafts.get(num)
}

pub fn save_draft_sync(
    to: &str,
    subject: &str,
    body: &str,
    attachments: &[PathBuf],
) -> Result<(), String> {
    let path = drafts_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let _guard = crate::libraries::process::lock_file_exclusive(&path.with_extension("lock"))
        .map_err(|e| e.to_string())?;
    let existing = match std::fs::read_to_string(&path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("could not read drafts file: {e}")),
    };
    let new_content = append_draft_to_str(&existing, to, subject, body, attachments)?;
    secure_write_atomic(&path, new_content.as_bytes()).map_err(|e| e.to_string())?;
    crate::dbg_log!("[draft] saved successfully");
    Ok(())
}

pub(crate) fn load_drafts_from_str(content: &str) -> Vec<NativeEnvelope> {
    let drafts = parse_drafts(content);
    let mut envs: Vec<NativeEnvelope> = drafts
        .iter()
        .enumerate()
        .map(|(idx, draft)| NativeEnvelope {
            id: format!("draft_{}", idx),
            subject: draft.subject.clone(),
            sender: draft.to.clone(),
            sender_email: draft.to.clone(),
            is_starred: false,
            is_read: true,
            dedup_key: String::new(),
        })
        .collect();
    envs.reverse();
    envs
}

fn decode_basic_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_basic_html_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_safe_http_url(url: &str) -> bool {
    let u = url.trim();
    if u.len() > 2048 || u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let lower = u.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

pub fn extract_links(html: Option<&str>, text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::<String>::new();
    const MAX_LINKS: usize = 50;

    let mut push_link = |label: String, raw_url: String| {
        if out.len() >= MAX_LINKS {
            return;
        }
        let url = decode_basic_html_entities(raw_url.trim());
        if !is_safe_http_url(&url) {
            return;
        }
        if seen.insert(url.clone()) {
            let clean_label = if label.is_empty() || label == url {
                String::new()
            } else {
                label.chars().take(80).collect()
            };
            out.push((clean_label, url));
        }
    };

    if let Some(h) = html {
        let lower = h.to_ascii_lowercase();
        let mut pos = 0usize;
        while let Some(rel_start) = lower[pos..].find("<a") {
            let tag_start = pos + rel_start;
            let after_a = tag_start + 2;
            let next_ch = lower[after_a..].chars().next();
            if !matches!(next_ch, Some(c) if c.is_whitespace() || c == '>') {
                pos = after_a;
                continue;
            }
            let Some(rel_end) = lower[after_a..].find('>') else {
                break;
            };
            let tag_end = after_a + rel_end;
            let attrs = &h[after_a..tag_end];
            let attrs_lower = &lower[after_a..tag_end];

            let mut href_val: Option<String> = None;
            let mut search_at = 0usize;
            while let Some(h_rel) = attrs_lower[search_at..].find("href") {
                let h_idx = search_at + h_rel;
                let prev_ok = h_idx == 0
                    || attrs_lower[..h_idx]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_whitespace());
                let rest = &attrs[h_idx + 4..];
                let rest_trimmed = rest.trim_start();
                if prev_ok && rest_trimmed.starts_with('=') {
                    let after_eq = rest_trimmed[1..].trim_start();
                    if let Some(quoted) = after_eq.strip_prefix('"') {
                        if let Some(q_end) = quoted.find('"') {
                            href_val = Some(quoted[..q_end].to_string());
                        }
                    } else if let Some(quoted) = after_eq.strip_prefix('\'') {
                        if let Some(q_end) = quoted.find('\'') {
                            href_val = Some(quoted[..q_end].to_string());
                        }
                    } else {
                        let end = after_eq
                            .find(|c: char| c.is_whitespace() || c == '>')
                            .unwrap_or(after_eq.len());
                        href_val = Some(after_eq[..end].to_string());
                    }
                    break;
                }
                search_at = h_idx + 4;
            }

            let close_start = lower[tag_end + 1..].find("</a>").map(|r| tag_end + 1 + r);
            if let Some(url) = href_val {
                let label = if let Some(cs) = close_start {
                    strip_html_tags(&h[tag_end + 1..cs])
                } else {
                    String::new()
                };
                push_link(label, url);
            }
            pos = close_start.map(|cs| cs + 4).unwrap_or(tag_end + 1);
        }
    }

    for token in text.split_whitespace() {
        let trimmed = token
            .trim_start_matches(['<', '(', '[', '"', '\''])
            .trim_end_matches(['>', ')', ']', '"', '\'', '.', ',', ';']);
        let low = trimmed.to_ascii_lowercase();
        if low.starts_with("https://") || low.starts_with("http://") {
            push_link(String::new(), trimmed.to_string());
        }
    }

    out
}

pub(crate) fn read_draft_with_attachments_from_str(
    content: &str,
    id: &str,
) -> Option<(ParsedEmail, Vec<PathBuf>)> {
    let drafts = parse_drafts(content);
    let draft = draft_at(&drafts, id)?;
    let links = extract_links(None, &draft.body);
    Some((
        ParsedEmail {
            text: draft.body.clone(),
            images: Vec::new(),
            attachments: Vec::new(),
            links,
        },
        draft.attachments.clone(),
    ))
}

#[cfg(test)]
pub(crate) fn read_draft_from_str(content: &str, id: &str) -> Option<ParsedEmail> {
    read_draft_with_attachments_from_str(content, id).map(|(mail, _)| mail)
}

pub(crate) fn delete_draft_from_str(content: &str, id: &str) -> Result<String, String> {
    let num = id
        .strip_prefix("draft_")
        .ok_or_else(|| "invalid draft id".to_string())?
        .parse::<usize>()
        .map_err(|_| "invalid draft number".to_string())?;
    let mut drafts = parse_drafts_checked(content)?;
    if num >= drafts.len() {
        return Err(format!(
            "draft index {} out of bounds (len: {})",
            num,
            drafts.len()
        ));
    }
    drafts.remove(num);
    serde_json::to_string(&drafts).map_err(|e| e.to_string())
}

pub fn delete_draft(id: &str) -> Result<(), String> {
    let path = drafts_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let _guard = crate::libraries::process::lock_file_exclusive(&path.with_extension("lock"))
        .map_err(|e| e.to_string())?;
    let Ok(content) = std::fs::read_to_string(&path) else {
        return Err("could not read drafts file".into());
    };
    let new_content = delete_draft_from_str(&content, id)?;
    secure_write_atomic(&path, new_content.as_bytes()).map_err(|e| e.to_string())?;
    crate::dbg_log!("[draft] successfully deleted {}", id);
    Ok(())
}

pub fn load_drafts() -> Vec<NativeEnvelope> {
    let path = drafts_path();
    let Ok(content) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    load_drafts_from_str(&content)
}

pub fn read_draft_with_attachments(id: &str) -> Option<(ParsedEmail, Vec<PathBuf>)> {
    let path = drafts_path();
    let content = std::fs::read_to_string(&path).ok()?;
    read_draft_with_attachments_from_str(&content, id)
}

pub fn read_draft(id: &str) -> Option<ParsedEmail> {
    read_draft_with_attachments(id).map(|(mail, _)| mail)
}

/// Envelope list from the on-disk index only. Never touches the network; the
/// caller is expected to paint this and then kick off `fetch_from_network`.
pub fn load_envelopes_cached(folder: &str) -> Vec<NativeEnvelope> {
    let mut cached = load_index(folder);
    if folder == "Unread" {
        cached.retain(|e| !e.is_read);
    }
    cached
}
