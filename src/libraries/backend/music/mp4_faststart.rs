//! MP4 `moov`-at-end fallback.
//!
//! Symphonia's isomp4 probe only recognizes MP4 files that put `moov`
//! before `mdat` (the "faststart" layout). Encoders that append `moov`
//! — ffmpeg's default for `.m4a` — make `rodio::Decoder::try_from`
//! return `UnrecognizedFormat` even though the container is valid.
//!
//! When the initial decode fails we remux the first audio stream once
//! with ffmpeg (`-c:a copy -movflags +faststart`) into a cached copy
//! under `$XDG_RUNTIME_DIR/mp4-faststart/`, keyed by path + size + mtime,
//! and decode that instead. The copy is content-identical; only the box
//! order changes.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const REMUX_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_CACHED_COPIES: usize = 16;

/// Remuxed copies stay in the session runtime dir rather than `~/.cache`:
/// they are derived scratch that should not outlive the login, unlike the
/// `cache_dir()/moonbeauty/*.json` state files.
fn cache_dir() -> PathBuf {
    crate::libraries::process::mbs_subdir("mp4-faststart")
}

/// Only MP4-family containers can have the `moov` ordering problem.
fn needs_remux(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("m4a" | "mp4" | "mov")
    )
}

/// Stable cache key: the same file path with the same size and mtime
/// always maps to the same cached remux, so editing/replacing a file
/// naturally invalidates it.
fn cache_key(src: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};

    let meta = std::fs::metadata(src).ok()?;
    let mut h = Sha256::new();
    h.update(src.to_string_lossy().as_bytes());
    h.update(meta.len().to_le_bytes());
    if let Ok(modified) = meta.modified() {
        if let Ok(d) = modified.duration_since(std::time::UNIX_EPOCH) {
            h.update(d.as_secs().to_le_bytes());
            h.update(d.subsec_nanos().to_le_bytes());
        }
    }
    Some(format!("{:x}", h.finalize()))
}

/// Return a decodable copy of `src`, remuxing on first use.
///
/// `None` when the extension is not MP4-family, ffmpeg is missing,
/// the remux fails, or it exceeds [`REMUX_TIMEOUT`]; callers then
/// surface the original decode error.
pub fn ensure_faststart(src: &Path) -> Option<PathBuf> {
    if !needs_remux(src) {
        return None;
    }
    let key = cache_key(src)?;
    let dir = cache_dir();
    let dst = dir.join(format!("{key}.m4a"));
    if dst.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return Some(dst);
    }

    run_ffmpeg(src, &dst)?;
    if !dst.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return None;
    }
    prune(&dir);
    Some(dst)
}

fn run_ffmpeg(src: &Path, dst: &Path) -> Option<()> {
    // ffmpeg infers the muxer from the extension, so force `mp4` on the
    // temporary `.part` name used for the atomic rename.
    let tmp = dst.with_extension("part");
    let _ = std::fs::remove_file(&tmp);

    let mut child = Command::new("ffmpeg")
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
        .arg("-i")
        .arg(src)
        .args([
            "-map",
            "0:a:0",
            "-c:a",
            "copy",
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
        ])
        .arg(&tmp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = std::fs::remove_file(&tmp);
                    return None;
                }
                if std::fs::rename(&tmp, dst).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                    return None;
                }
                restrict_permissions(dst);
                return Some(());
            }
            Ok(None) => {
                if started.elapsed() > REMUX_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_file(&tmp);
                    return None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&tmp);
                return None;
            }
        }
    }
}

fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.mode() & 0o777 != 0o600 {
            perms.set_mode(0o600);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
}

/// Keep the cache bounded: newest [`MAX_CACHED_COPIES`] win.
fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("m4a") {
                return None;
            }
            Some((e.metadata().ok()?.modified().ok()?, path))
        })
        .collect();
    if files.len() <= MAX_CACHED_COPIES {
        return;
    }
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    for (_, path) in files.into_iter().skip(MAX_CACHED_COPIES) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::BufReader;

    #[test]
    fn remux_gate_matches_mp4_family_only() {
        for name in ["a.m4a", "a.M4A", "a.mp4", "a.mov"] {
            assert!(needs_remux(Path::new(name)), "{name} should be eligible");
        }
        for name in ["a.mp3", "a.flac", "a.ogg", "a.wav", "a", "a.m4a.part"] {
            assert!(
                !needs_remux(Path::new(name)),
                "{name} should not be eligible"
            );
        }
    }

    #[test]
    fn cache_key_requires_an_existing_file() {
        assert!(cache_key(Path::new("/nonexistent/a.m4a")).is_none());
    }

    /// Top-level MP4 box types, in file order.
    fn box_types(bytes: &[u8]) -> Vec<String> {
        let mut types = Vec::new();
        let mut off = 0usize;
        while off + 8 <= bytes.len() {
            let size = u32::from_be_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
            let ty = String::from_utf8_lossy(&bytes[off + 4..off + 8]).into_owned();
            types.push(ty);
            if size == 0 {
                break;
            }
            if size < 8 {
                break;
            }
            off += size;
        }
        types
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "mbs-{tag}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            std::fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn ffmpeg_available() -> bool {
        Command::new("ffmpeg")
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn make_moov_at_end_fixture(path: &Path) {
        let status = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=0.4"])
            .args(["-c:a", "aac"])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("spawn ffmpeg");
        assert!(status.success(), "ffmpeg could not generate the fixture");
    }

    /// Regression: Symphonia cannot probe MP4s whose `moov` trails `mdat`,
    /// so `ensure_faststart` must produce a decodable, cached copy.
    #[test]
    fn remux_fixes_moov_at_end_probe_gap() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed");
            return;
        }

        let dir = TempDir::new("mp4-fallback");
        let src = dir.0.join("moov-at-end.m4a");
        make_moov_at_end_fixture(&src);

        let boxes = box_types(&std::fs::read(&src).unwrap());
        let pos = |name: &str| boxes.iter().position(|b| b == name).expect(name);
        assert!(
            pos("mdat") < pos("moov"),
            "fixture must reproduce moov-after-mdat, got {boxes:?}"
        );

        let original = rodio::Decoder::try_from(BufReader::new(File::open(&src).unwrap()));
        assert!(
            original.is_err(),
            "fixture should fail the direct probe; the fallback would never run"
        );

        let fixed = ensure_faststart(&src).expect("remux should succeed with ffmpeg available");
        let fixed_boxes = box_types(&std::fs::read(&fixed).unwrap());
        let fixed_pos = |name: &str| {
            fixed_boxes
                .iter()
                .position(|b| b == name)
                .unwrap_or_else(|| panic!("missing {name} in {fixed_boxes:?}"))
        };
        assert!(
            fixed_pos("moov") < fixed_pos("mdat"),
            "remux must put moov before mdat, got {fixed_boxes:?}"
        );
        assert!(
            rodio::Decoder::try_from(BufReader::new(File::open(&fixed).unwrap())).is_ok(),
            "remuxed copy must decode"
        );

        // Second call must hit the cache rather than remux again.
        assert_eq!(ensure_faststart(&src).expect("cache hit"), fixed);

        let key = cache_key(&src).unwrap();
        let cached = cache_dir().join(format!("{key}.m4a"));
        assert_eq!(cached, fixed);
        let _ = std::fs::remove_file(&cached);
    }
}
