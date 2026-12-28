//! The network reads: connection test, folder fetch, body sync and message read.

use super::*;

/// One-shot IMAP + SMTP diagnostic. Called by `--test-email`.
/// Returns (imap_ok, smtp_ok, human_report).
pub async fn test_connection() -> Result<(bool, bool, String), String> {
    let cfg = load_config();
    let mut r = String::new();
    r.push_str(&format!("config:  {}\n", config_path().display()));
    r.push_str(&format!("  user:  {}\n", cfg.email));
    r.push_str(&format!("  imap:  {}:{}\n", cfg.imap_host, cfg.imap_port));
    r.push_str(&format!("  smtp:  {}:{}\n", cfg.smtp_host, cfg.smtp_port));
    r.push_str(&format!("  sops key set: {}\n", cfg.sops_key.is_some()));

    let pass = resolve_password(&cfg).await;
    r.push_str(&format!("  password length: {}\n", pass.len()));
    if pass.is_empty() {
        r.push_str("\n⚠️  password empty — set app-password in email.json or password_cmd\n");
        return Ok((false, false, r));
    }

    // IMAP: connect + login + select
    r.push_str("\nimap:\n");
    let imap_ok = match connect_and_login(&cfg.imap_host, cfg.imap_port, &cfg.email, &pass).await {
        Ok(mut session) => {
            r.push_str("  ✅ TCP+TLS+greeting+login\n");
            match session.select("INBOX").await {
                Ok(_) => {
                    r.push_str("  ✅ INBOX select\n");
                    let _ = session.logout().await;
                    true
                }
                Err(e) => {
                    r.push_str(&format!("  ❌ INBOX select: {}\n", e));
                    false
                }
            }
        }
        Err(e) => {
            r.push_str(&format!("  ❌ {}\n", e));
            false
        }
    };

    // SMTP: build only (no send — we don't want to spam)
    r.push_str("\nsmtp:\n");
    let smtp_ok = match lettre::AsyncSmtpTransport::<lettre::Tokio1Executor>::relay(&cfg.smtp_host)
    {
        Ok(builder) => {
            let _mailer: lettre::AsyncSmtpTransport<lettre::Tokio1Executor> = builder
                .port(cfg.smtp_port)
                .credentials(lettre::transport::smtp::authentication::Credentials::new(
                    cfg.email.clone(),
                    pass,
                ))
                .build();
            r.push_str("  ✅ builder configured (not sent)\n");
            true
        }
        Err(e) => {
            r.push_str(&format!("  ❌ builder: {}\n", e));
            false
        }
    };

    Ok((imap_ok, smtp_ok, r))
}

fn extract_header_field(raw: &str, name_lower: &str) -> Option<String> {
    let mut collecting = false;
    let mut val = String::new();
    for line in raw.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with(' ') || line.starts_with('\t') {
            if collecting {
                val.push(' ');
                val.push_str(line.trim());
            }
            continue;
        }
        if collecting {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case(name_lower) {
                val.push_str(v.trim());
                collecting = true;
            }
        }
    }
    let trimmed = val.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

pub(crate) fn extract_dedup_key(header: &[u8], subject: &str, sender_email: &str) -> String {
    let raw = String::from_utf8_lossy(header);
    if let Some(mid) = extract_header_field(&raw, "message-id") {
        return format!("mid:{}", mid.to_ascii_lowercase());
    }
    let date = extract_header_field(&raw, "date").unwrap_or_default();
    format!(
        "hdr:{}|{}|{}",
        date.to_ascii_lowercase(),
        sender_email.trim().to_ascii_lowercase(),
        subject.trim()
    )
}

async fn fetch_envelopes_on_session(
    session: &mut async_imap::Session<async_native_tls::TlsStream<TcpStream>>,
    folder: &str,
) -> Result<Vec<NativeEnvelope>, String> {
    session
        .select(map_gmail_folder(folder))
        .await
        .map_err(|e| e.to_string())?;
    let fetches: Vec<AsyncFetch> = session
        .uid_fetch(
            "1:*",
            "(FLAGS BODY.PEEK[HEADER.FIELDS (SUBJECT FROM DATE MESSAGE-ID)])",
        )
        .await
        .map_err(|e| e.to_string())?
        .try_collect()
        .await
        .map_err(|e| e.to_string())?;

    let mut envs = Vec::new();
    for fetch in fetches.iter().rev() {
        let is_starred = fetch
            .flags()
            .any(|f| matches!(f, async_imap::types::Flag::Flagged));
        if let Some(header) = fetch.header() {
            if let Some(parsed) = mail_parser::MessageParser::default().parse(header) {
                let subj = parsed.subject().unwrap_or("(No Subject)").to_string();
                let from_obj = parsed.from().and_then(|f| match f {
                    mail_parser::Address::List(list) => list.iter().next(),
                    mail_parser::Address::Group(groups) => {
                        groups.first().and_then(|g| g.addresses.first())
                    }
                });
                let from_name = from_obj
                    .and_then(|a| a.name())
                    .unwrap_or_default()
                    .to_string();
                let from_email = from_obj.and_then(|a| a.address()).unwrap_or("").to_string();
                let uid_str = fetch
                    .uid
                    .map(|u| u.to_string())
                    .unwrap_or_else(|| fetch.message.to_string());
                let is_read = fetch
                    .flags()
                    .any(|f| matches!(f, async_imap::types::Flag::Seen));
                let sender_display = if !from_name.trim().is_empty() {
                    from_name
                } else if !from_email.trim().is_empty() {
                    from_email.clone()
                } else {
                    "Unknown".to_string()
                };
                let dedup_key = extract_dedup_key(header, &subj, &from_email);
                envs.push(NativeEnvelope {
                    id: uid_str,
                    subject: subj,
                    sender: sender_display,
                    sender_email: from_email,
                    is_starred,
                    is_read,
                    dedup_key,
                });
            }
        }
    }
    Ok(envs)
}

pub async fn fetch_from_network(folder: &str) -> Result<Vec<NativeEnvelope>, String> {
    crate::dbg_log!("[sync] fetch_from_network called for {}", folder);
    // Validate folder name before reaching IMAP SELECT.
    if !is_safe_imap_folder(folder) {
        return Err(format!("unsafe folder name: {:?}", folder));
    }
    let mut session = open_session().await?;
    let mut envs = fetch_envelopes_on_session(&mut session, folder).await?;

    if folder == "INBOX" || folder == "Unread" {
        let shell_cfg = crate::libraries::config::ShellSettings::load();
        let mut exclude_folders: Vec<String> =
            if !shell_cfg.email.email_inbox_exclude_folders.is_empty() {
                shell_cfg.email.email_inbox_exclude_folders
            } else if shell_cfg.email.email_hide_labeled_from_inbox {
                let cached_folders = load_folders_cache();
                if !cached_folders.is_empty() {
                    cached_folders.into_iter().take(12).collect()
                } else if let Ok(stream) = session.list(Some(""), Some("*")).await {
                    if let Ok(names) = stream.try_collect::<Vec<_>>().await {
                        let discovered: Vec<String> = names
                            .into_iter()
                            .map(|n| n.name().to_string())
                            .filter(|n| {
                                !n.is_empty()
                                    && n != "INBOX"
                                    && !n.starts_with("[Gmail]")
                                    && is_safe_imap_folder(n)
                            })
                            .take(12)
                            .collect();
                        save_folders_cache(&discovered);
                        discovered
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };

        exclude_folders
            .retain(|f| !DEFAULT_FOLDERS.contains(&f.as_str()) && is_safe_imap_folder(f));

        let mut excluded_keys = std::collections::HashSet::<String>::new();
        for ex_folder in exclude_folders {
            if let Ok(ex_envs) = fetch_envelopes_on_session(&mut session, &ex_folder).await {
                save_index(&ex_folder, &ex_envs);
                for e in ex_envs {
                    if !e.dedup_key.is_empty() {
                        excluded_keys.insert(e.dedup_key);
                    }
                }
            }
        }
        if !excluded_keys.is_empty() {
            envs.retain(|e| e.dedup_key.is_empty() || !excluded_keys.contains(&e.dedup_key));
        }
    }

    let _ = session.logout().await;
    if folder == "Unread" {
        envs.retain(|e| !e.is_read);
    }
    Ok(envs)
}

async fn fetch_raw_message(id: &str, folder: &str) -> Result<Vec<u8>, String> {
    // Numeric-uid and folder gates before IMAP commands.
    gate_imap(id, folder)?;
    let mut session = open_session().await?;
    session
        .select(map_gmail_folder(folder))
        .await
        .map_err(|e| e.to_string())?;
    let fetches: Vec<AsyncFetch> = session
        .uid_fetch(id, "(BODY.PEEK[])")
        .await
        .map_err(|e| e.to_string())?
        .try_collect()
        .await
        .map_err(|e| e.to_string())?;
    if let Some(fetch) = fetches.first() {
        if let Some(body) = fetch.body() {
            return Ok(body.to_vec());
        }
    }
    Err("No body".into())
}

/// Take the body-sync lock. A lock left by a crashed process is removed when
/// its recorded PID is no longer alive.
fn acquire_sync_lock(lock_path: &std::path::Path) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    for attempt in 0..2 {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(lock_path)
        {
            Ok(mut f) => {
                let _ =
                    std::io::Write::write_all(&mut f, std::process::id().to_string().as_bytes());
                return Some(f);
            }
            Err(_) if attempt == 0 => {
                let pid = std::fs::read_to_string(lock_path)
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok());
                let alive = pid
                    .map(|p| std::path::Path::new(&format!("/proc/{p}")).exists())
                    .unwrap_or(false);
                if !alive {
                    let _ = std::fs::remove_file(lock_path);
                    continue;
                }
                return None;
            }
            Err(_) => return None,
        }
    }
    None
}

pub async fn sync_bodies_background(folder: String) {
    let lock_path = crate::libraries::process::mbs_runtime_dir().join("mbs_email_sync.lock");
    let Some(_lock_file) = acquire_sync_lock(&lock_path) else {
        crate::dbg_log!("[sync] another process is already syncing, skipping duplicate spawn.");
        return;
    };

    struct LockGuard(std::path::PathBuf);
    impl Drop for LockGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _guard = LockGuard(lock_path);

    let envs = load_index(&folder);
    if envs.is_empty() {
        return;
    }
    crate::dbg_log!(
        "[sync] starting background sync for {} emails in {}",
        envs.len(),
        folder
    );
    let cfg = load_config();
    let pass = resolve_password(&cfg).await;
    let mut session =
        match connect_and_login(&cfg.imap_host, cfg.imap_port, &cfg.email, &pass).await {
            Ok(s) => s,
            Err(e) => {
                crate::dbg_log!("[sync] connect failed: {e}");
                return;
            }
        };
    let imap_folder = map_gmail_folder(&folder);
    // Validate folder name before SELECT.
    if !is_safe_imap_folder(&imap_folder) {
        eprintln!("[sync] refusing unsafe folder: {:?}", imap_folder);
        return;
    }
    if let Err(e) = session.select(&imap_folder).await {
        crate::dbg_log!("[sync] select {} failed: {e}", imap_folder);
        return;
    }

    let mut count = 0;
    let total = envs.len();
    let mut fetched = false;
    for env in envs {
        let cache_file = get_cache_dir(&folder).join(format!("{}.eml", env.id));
        if !cache_file.exists() {
            // Space out real IMAP fetches a little; the first one starts at once.
            if fetched {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
            fetched = true;
            // Numeric-uid gate before uid_fetch.
            if !is_safe_imap_uid(&env.id) {
                eprintln!("[sync] refusing unsafe uid: {:?}", env.id);
                continue;
            }
            match session.uid_fetch(&env.id, "(BODY.PEEK[])").await {
                Ok(stream) => match stream.try_collect::<Vec<_>>().await {
                    Ok(fetches) => {
                        if let Some(fetch) = fetches.first() {
                            if let Some(body) = fetch.body() {
                                // Cap cached raw email body at 100 MB.
                                const MAX_BODY: usize = 100 * 1024 * 1024;
                                if body.len() > MAX_BODY {
                                    crate::dbg_log!(
                                        "[sync] skipping oversize body {} ({} bytes)",
                                        env.id,
                                        body.len()
                                    );
                                    continue;
                                }
                                let _ = secure_write_async(&cache_file, body).await;
                                count += 1;
                                crate::dbg_log!(
                                    "[sync] downloaded {}/{}: {}",
                                    count,
                                    total,
                                    env.id
                                );
                            }
                        }
                    }
                    Err(e) => crate::dbg_log!("[sync] fetch {} failed: {e}", env.id),
                },
                Err(e) => crate::dbg_log!("[sync] uid_fetch {} failed: {e}", env.id),
            }
        }
    }
    let _ = session.logout().await;
    crate::dbg_log!("[sync] background sync finished for {}", folder);
}

pub async fn read_message(id: &str, folder: &str) -> ParsedEmail {
    if id.starts_with("draft_") {
        if let Some(draft) = read_draft(id) {
            return draft;
        }
    }

    // Cap raw MIME size at 100 MB before parsing to bound mail_parser allocations.
    const MAX_RAW: u64 = 100 * 1024 * 1024;
    let cache_file = get_cache_dir(folder).join(format!("{}.eml", id));
    let bytes =
        if cache_file.exists() && cache_file.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            // Pre-check cached size via metadata before allocating.
            if cache_file.metadata().map(|m| m.len()).unwrap_or(0) > MAX_RAW {
                return ParsedEmail {
                    text: format!(
                        "Message too large to display (cached size exceeds {} MB)",
                        MAX_RAW / (1024 * 1024)
                    ),
                    images: Vec::new(),
                    attachments: Vec::new(),
                    links: Vec::new(),
                };
            }
            std::fs::read(&cache_file).unwrap_or_default()
        } else {
            let fetched = match fetch_raw_message(id, folder).await {
                Ok(b) => Ok(b),
                Err(e) => {
                    // A temporary server or login rejection can follow a burst
                    // of connections. Wait a moment and try once more before
                    // showing an error.
                    crate::dbg_log!("[email] fetch {} failed, retrying: {e}", id);
                    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
                    fetch_raw_message(id, folder).await
                }
            };
            match fetched {
                Ok(b) => {
                    if b.len() as u64 > MAX_RAW {
                        return ParsedEmail {
                            text: format!(
                                "Message too large to display ({} MB exceeds {} MB cap)",
                                b.len() / (1024 * 1024),
                                MAX_RAW / (1024 * 1024)
                            ),
                            images: Vec::new(),
                            attachments: Vec::new(),
                            links: Vec::new(),
                        };
                    }
                    let _ = secure_write(&cache_file, &b);
                    b
                }
                Err(e) => {
                    return ParsedEmail {
                        text: format!("Failed to fetch message: {}", e),
                        images: Vec::new(),
                        attachments: Vec::new(),
                        links: Vec::new(),
                    }
                }
            }
        };

    let mut parsed_email = ParsedEmail {
        text: String::new(),
        images: Vec::new(),
        attachments: Vec::new(),
        links: Vec::new(),
    };

    if let Some(parsed) = mail_parser::MessageParser::default().parse(&bytes) {
        // 1. Extract Text & HTML (always scan HTML for links even when plain text exists)
        let html_body = parsed.body_html(0).map(|h| h.to_string());
        if let Some(t) = parsed.body_text(0) {
            parsed_email.text = t.to_string();
        }

        if parsed_email.text.trim().is_empty() {
            if let Some(ref h_str) = html_body {
                // Use a very wide wrap so html2text does not hard-wrap at 80.
                // The `text` widget handles actual pixel-width wrapping at
                // render time; doing both produces mid-word breaks in URLs.
                let unwrapped = html2text::from_read(h_str.as_bytes(), 1_000_000);
                // Clean up: strip angle brackets around URLs, collapse excess
                // blank lines, trim trailing whitespace per line.
                let mut cleaned = String::with_capacity(unwrapped.len());
                let mut prev_blank = false;
                for raw_line in unwrapped.lines() {
                    let line = raw_line.trim_end();
                    let stripped = if line.starts_with('<')
                        && line.ends_with('>')
                        && line.len() > 4
                        && (line[1..].starts_with("http://") || line[1..].starts_with("https://"))
                    {
                        &line[1..line.len() - 1]
                    } else {
                        line
                    };
                    if stripped.is_empty() {
                        if !prev_blank {
                            cleaned.push('\n');
                            prev_blank = true;
                        }
                    } else {
                        cleaned.push_str(stripped);
                        cleaned.push('\n');
                        prev_blank = false;
                    }
                }
                parsed_email.text = cleaned.trim_end().to_string();
            }
        }

        if parsed_email.text.trim().is_empty() {
            parsed_email.text = "This email has no readable text.".into();
        }

        let img_dir = crate::libraries::process::mbs_subdir("mbs-email-images");
        if let Ok(entries) = std::fs::read_dir(&img_dir) {
            let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
            let mut files: Vec<_> = entries
                .flatten()
                .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
                .collect();
            if files.len() > 50 {
                files.sort_by_key(|(m, _)| std::cmp::Reverse(*m));
                for (mtime, p) in files.into_iter().skip(50) {
                    if mtime < cutoff {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
        }

        // 2. Attachments (all non-text parts with a filename are attachments)
        for attachment in parsed.attachments() {
            let name = attachment
                .attachment_name()
                .unwrap_or("unknown")
                .to_string();
            let data = attachment.contents().to_vec();
            crate::dbg_log!("[email-debug] attachment: {} ({} bytes)", name, data.len());
            // Reject attachments over 50 MB.
            const MAX_ATTACH: usize = 50 * 1024 * 1024;
            if data.len() > MAX_ATTACH {
                crate::dbg_log!(
                    "[email] skipping oversize attachment: {} ({} bytes)",
                    name,
                    data.len()
                );
                continue;
            }
            parsed_email.attachments.push((name, data));
        }

        // 3. Inline Images
        for (i, part) in parsed.parts.iter().enumerate() {
            if part.is_text_html() || part.is_text() {
                continue;
            }
            let ctype = part.content_type().map(|c| c.ctype()).unwrap_or("");
            if ctype == "image" {
                let subtype = part
                    .content_type()
                    .and_then(|c| c.subtype())
                    .unwrap_or("png");
                let default_name = format!("image_{}.{}", i, subtype);
                let raw_name = part.attachment_name().unwrap_or(&default_name);
                // Attacker-controlled from Content-Disposition. Keep only the
                // basename to block `../../foo` path traversal.
                let safe_name: String = std::path::Path::new(raw_name)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.trim_start_matches('.').to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| default_name.clone());
                // Reject inline images over 10 MB.
                const MAX_IMG: usize = 10 * 1024 * 1024;
                if part.contents().len() > MAX_IMG {
                    crate::dbg_log!(
                        "[email] skipping oversize inline image: {} ({} bytes)",
                        safe_name,
                        part.contents().len()
                    );
                    continue;
                }
                let img_path = img_dir.join(format!("{}_{}", id, safe_name));
                // Same 0600 rule as the cached message bodies.
                let _ = secure_write(&img_path, part.contents());
                parsed_email.images.push(img_path);
                crate::dbg_log!(
                    "[email-debug] saved image: {} ({} bytes)",
                    safe_name,
                    part.contents().len()
                );
            }
        }

        // Cap rendered body text at 1 MB to keep Iced text layout responsive.
        const MAX_TEXT_BYTES: usize = 1_000_000;
        if parsed_email.text.len() > MAX_TEXT_BYTES {
            let mut cut = MAX_TEXT_BYTES;
            while cut > 0 && !parsed_email.text.is_char_boundary(cut) {
                cut -= 1;
            }
            parsed_email.text.truncate(cut);
            parsed_email
                .text
                .push_str("\n\n[... body truncated at 1 MB ...]");
        }
        parsed_email.links = extract_links(html_body.as_deref(), &parsed_email.text);
        return parsed_email;
    }
    parsed_email.text = "Failed to parse message.".into();
    parsed_email
}
