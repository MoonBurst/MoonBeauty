/// Restrict URI-list ingestion to known-safe roots. Any same-user
/// process can `wl-copy file:///home/user/.ssh/id_rsa`, and the
/// clipboard cache would persist a 0600 copy. This confines ingestion
/// to content dirs (Pictures/Downloads/Documents/Desktop/Videos/Music)
/// and the shell's own mbs-tmp scratch. Symlinks are resolved via
/// canonicalize before the check; a symlink inside a safe root that
/// points outside is rejected.
fn is_safe_ingest_root(path: &std::path::Path) -> bool {
    let Ok(canon) = std::fs::canonicalize(path) else {
        return false;
    };
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    let home = crate::libraries::process::home_dir();
    for sub in [
        "Pictures",
        "Downloads",
        "Documents",
        "Desktop",
        "Videos",
        "Music",
    ] {
        roots.push(home.join(sub));
    }
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        roots.push(std::path::PathBuf::from(rt).join("mbs-tmp"));
    }
    roots.iter().any(|root| {
        std::fs::canonicalize(root)
            .ok()
            .is_some_and(|cr| canon.starts_with(&cr))
    })
}

/// Decode a `file://` URI line into a local path. Percent escapes such as
/// `%20` are decoded; `file://localhost/...` maps to `/...`.
fn uri_to_path(line: &str) -> Option<std::path::PathBuf> {
    let rest = line.strip_prefix("file://").unwrap_or(line);
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3)?;
            let text = std::str::from_utf8(hex).ok()?;
            out.push(u8::from_str_radix(text, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok().map(std::path::PathBuf::from)
}

pub fn run(args: &[String]) {
    if args.iter().any(|a| a == "--clipboard-ingest") {
        use std::io::Read;
        // 100 MB cap. stdin is untrusted (any same-user process can
        // pipe to wl-copy). Without this, `yes | wl-copy` buffers GB
        // into memory before we can react. Truncate silently — the
        // head of the paste is what the user wants.
        const MAX_INGEST: u64 = 100 * 1024 * 1024;
        let mut bytes = Vec::new();
        let mut limited = std::io::Read::take(std::io::stdin(), MAX_INGEST + 1);
        if limited.read_to_end(&mut bytes).is_ok() && !bytes.is_empty() {
            if bytes.len() as u64 > MAX_INGEST {
                bytes.truncate(MAX_INGEST as usize);
                eprintln!(
                    "[clipboard-ingest] truncated to {} MB",
                    MAX_INGEST / (1024 * 1024)
                );
            }
            let dir = crate::overlays::clipboard::ClipboardOverlay::clipboard_dir();
            let _ = std::fs::create_dir_all(&dir);
            let index_path = dir.join("index.json");

            // URI-list ingest (annotator saves, file-manager copies).
            if bytes.starts_with(b"file:") {
                let text = String::from_utf8_lossy(&bytes);
                let mut ingested = 0usize;
                for line in text.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }
                    let Some(path) = uri_to_path(line) else {
                        eprintln!("[clipboard-ingest] invalid URI: {}", line);
                        continue;
                    };
                    if !path.is_file() {
                        continue;
                    }
                    if !is_safe_ingest_root(&path) {
                        eprintln!(
                            "[clipboard-ingest] reject URI outside safe roots: {}",
                            path.display()
                        );
                        continue;
                    }
                    if crate::overlays::clipboard::ClipboardOverlay::add_entry(&path, None)
                        .is_some()
                    {
                        ingested += 1;
                        crate::dbg_log!("[clipboard-ingest] URI: {}", path.display());
                    }
                }
                crate::dbg_log!("[clipboard-ingest] URI batch: {} new", ingested);
                std::process::exit(0);
            }

            // Detect images by Magic Bytes (PNG, JPEG, GIF, WebP)
            // JPEG XL: either the 12-byte container signature or a bare
            // codestream (starts with 0xFF 0x0A).
            let is_jxl = crate::libraries::process::is_jxl_bytes(&bytes);
            let is_image = is_jxl
                || bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47])
                || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
                || bytes.starts_with(b"GIF89a")
                || bytes.starts_with(b"GIF87a")
                || (bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP");

            let ext = if is_jxl {
                "jxl"
            } else if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
                "png"
            } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
                "jpg"
            } else if bytes.starts_with(b"GIF89a") || bytes.starts_with(b"GIF87a") {
                "gif"
            } else if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
                "webp"
            } else {
                "txt"
            };
            // Serialize read-modify-write of index.json across concurrent
            // clipboard hooks. Read the index before writing the new file: a
            // corrupt index must not be replaced by a one-item list, because
            // the purge that follows would delete the whole cache.
            let _guard = crate::overlays::clipboard::ClipboardOverlay::index_lock(&dir);
            let mut items =
                match crate::overlays::clipboard::ClipboardOverlay::load_index_for_update(
                    &index_path,
                ) {
                    Ok(items) => items,
                    Err(e) => {
                        eprintln!("[clipboard-ingest] {e}; keeping the existing cache");
                        std::process::exit(1);
                    }
                };

            // Dedupe by content hash. `wl-paste --watch` can fire more
            // than once per wl-copy (fork-mode ownership change), which
            // previously produced N identical rows for one clipboard
            // write. Compare against the TOP entry only — inserting a
            // genuinely-new occurrence of the same content later still
            // works because it lands at items[0] and pushes the old one
            // down.
            let incoming_hash: String = {
                use sha2::Digest as _;
                format!("{:x}", sha2::Sha256::digest(&bytes))
            };

            // Backfill top entry's hash if missing (one-shot migration
            // for rows written before this patch).
            if let Some(top) = items.first_mut() {
                if top.content_hash.is_none() {
                    if let Some(p) =
                        crate::overlays::clipboard::ClipboardOverlay::get_file_path(&dir, top.id)
                    {
                        if let Ok(b) = std::fs::read(&p) {
                            use sha2::Digest as _;
                            top.content_hash = Some(format!("{:x}", sha2::Sha256::digest(&b)));
                        }
                    }
                }
            }

            if items.first().and_then(|t| t.content_hash.as_deref()) == Some(incoming_hash.as_str())
            {
                crate::dbg_log!("[clipboard-ingest] duplicate content, skipping insert");
                std::process::exit(0);
            }

            let id = crate::overlays::clipboard::ClipboardOverlay::next_id(&items);
            let path = dir.join(format!("{}.{}", id, ext));
            if crate::libraries::process::private_write_file(&path, &bytes).is_err() {
                eprintln!("[clipboard-ingest] could not write the cache file");
                std::process::exit(1);
            }

            // Pre-generate the 512x512 preview so the long-running UI
            // process never has to decode the full 4K image later.
            if is_image {
                let _ = crate::overlays::clipboard::ensure_image_preview(&path);
            }
            let text_preview = if is_image {
                String::new()
            } else {
                String::from_utf8_lossy(&bytes[..bytes.len().min(100)]).to_string()
            };

            items.insert(
                0,
                crate::overlays::clipboard::ClipItem {
                    id,
                    text: text_preview,
                    is_image,
                    content_hash: Some(incoming_hash),
                    source_path: None,
                    ext: Some(ext.to_string()),
                },
            );
            items.truncate(2000);

            if let Ok(json) = serde_json::to_string(&items) {
                if crate::libraries::process::atomic_write_private(&index_path, json.as_bytes())
                    .is_ok()
                {
                    // Purge AFTER successful write: if the write fails,
                    // the old index still references files we would
                    // have deleted.
                    crate::overlays::clipboard::ClipboardOverlay::purge_orphans(&dir, &items);
                    crate::dbg_log!(
                        "[clipboard-ingest] Saved {} items, is_image={}",
                        items.len(),
                        is_image
                    );
                }
            }
        }
        std::process::exit(0);
    }
}

#[cfg(test)]
mod tests {
    use super::uri_to_path;

    #[test]
    fn uri_paths_decode_percent_escapes() {
        assert_eq!(
            uri_to_path("file:///home/u/My%20File.png").unwrap(),
            std::path::PathBuf::from("/home/u/My File.png")
        );
        assert_eq!(
            uri_to_path("file://localhost/tmp/a%23b").unwrap(),
            std::path::PathBuf::from("/tmp/a#b")
        );
        assert_eq!(
            uri_to_path("/tmp/plain").unwrap(),
            std::path::PathBuf::from("/tmp/plain")
        );
        assert!(uri_to_path("file:///tmp/bad%ZZ").is_none());
    }
}
