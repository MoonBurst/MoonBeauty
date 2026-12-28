//! Process utilities.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

static SIGTERM_FLAG: AtomicBool = AtomicBool::new(false);
static WATCHDOG_ARMED: AtomicBool = AtomicBool::new(false);

extern "C" fn sigterm_handler(_sig: libc::c_int) {
    // Async-signal-safe: single atomic store.
    SIGTERM_FLAG.store(true, Ordering::SeqCst);
}

/// Process-wide allocator tuning. Call once at startup, before iced spawns
/// its threads. Explicit environment settings always win.
pub fn tune_allocator() {
    // glibc reads MALLOC_ARENA_MAX before main(), so setting the variable
    // here only caps children that inherit it. Cap this process with
    // mallopt too, then leave the variable set so spawned overlays and
    // capture helpers get the same limit.
    let arena_limit = if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
        #[allow(unsafe_code)]
        unsafe {
            std::env::set_var("MALLOC_ARENA_MAX", "2");
        }
        Some(2)
    } else {
        None
    };

    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    cap_malloc(arena_limit);

    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    let _ = arena_limit;
}

/// Cap glibc's thread arenas and keep large overlay allocations out of the
/// brk heap.
///
/// glibc raises its mmap threshold dynamically (up to 32 MiB) as big blocks
/// are freed, so decoded mail, launcher icons and text conversions end up in
/// the main heap. Closing an overlay frees them, but the heap keeps the pages
/// mapped: with defaults the process sat ~14 MiB higher for its whole life
/// after a mail/launcher round (PSS 144 MB vs 130 MB). A fixed 128 KiB
/// threshold sends those blocks back to the kernel on free.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn cap_malloc(arena_limit: Option<libc::c_int>) {
    #[allow(unsafe_code)]
    unsafe {
        if let Some(arena_limit) = arena_limit {
            libc::mallopt(libc::M_ARENA_MAX, arena_limit);
        }
        if std::env::var_os("MALLOC_MMAP_THRESHOLD_").is_none() {
            libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
        }
        if std::env::var_os("MALLOC_TRIM_THRESHOLD_").is_none() {
            libc::mallopt(libc::M_TRIM_THRESHOLD, 128 * 1024);
        }
    }
}

/// Install a SIGTERM handler that sets a process-global flag. Idempotent.
/// Call once at app startup. Must be followed by `was_sigterm_signaled()`
/// polling in a tick loop; the handler itself cannot wake async timers.
pub fn install_sigterm_handler() {
    #[allow(unsafe_code)]
    unsafe {
        // fn -> *const () -> sighandler_t: the pointer indirection
        // silences rustc's "fn_ptr_cast" lint. The signal handler
        // signature (extern "C" fn(c_int)) matches sighandler_t.
        let handler = sigterm_handler as *const () as libc::sighandler_t;
        libc::signal(libc::SIGTERM, handler);
    }
    // Watchdog: force-exit 1.5s after SIGTERM if the async loop never
    // polls was_sigterm_signaled(). Without this, SIGTERM is a no-op on
    // any process whose event loop is idle or stuck.
    if WATCHDOG_ARMED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if SIGTERM_FLAG.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(1400));
            #[allow(unsafe_code)]
            unsafe {
                libc::_exit(0);
            }
        }
    });
}

/// True after SIGTERM was received. Poll from a Tick handler.
pub fn was_sigterm_signaled() -> bool {
    SIGTERM_FLAG.load(Ordering::SeqCst)
}

/// Sanitize a folder name derived from an untrusted source (email
/// `From:` display name, IMAP folder name) before use as a path
/// component.
///
/// Every character not in `[A-Za-z0-9 _\-().\[\]]` is replaced with
/// `_`. Leading dots are stripped, residual `..` substrings are collapsed
/// to `_`, and result length is capped at 64 bytes. Empty becomes `"unnamed"`.
pub fn sanitize_folder_name(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric()
                || matches!(c, ' ' | '_' | '-' | '(' | ')' | '.' | '[' | ']')
            {
                c
            } else {
                '_'
            }
        })
        .collect();
    // Strip leading dots: no hidden files, `.` and `..` impossible.
    out = out.trim_start_matches('.').to_string();
    // Collapse any residual `..` (e.g. `a..b`) into `_`.
    while out.contains("..") {
        out = out.replace("..", "_");
    }
    out = out.trim().to_string();
    if out.is_empty() {
        out = "unnamed".to_string();
    }
    if out.len() > 64 {
        out.truncate(64);
    }
    out
}

/// Ensure `path` exists and is a directory at mode 0700. If it already
/// exists with looser permissions, tightens them.
fn ensure_private_dir(path: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }
    let mut perms = std::fs::metadata(path)?.permissions();
    if perms.mode() & 0o777 != 0o700 {
        perms.set_mode(0o700);
        std::fs::set_permissions(path, perms)?;
    }
    Ok(())
}

/// Set `path`'s mode to `mode`, and leave it alone when it already has it.
pub(crate) fn chmod_mode(path: &std::path::Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let mut perms = std::fs::metadata(path)?.permissions();
    if perms.mode() & 0o777 != mode {
        perms.set_mode(mode);
        std::fs::set_permissions(path, perms)?;
    }
    Ok(())
}

/// Overwrite `path` with `bytes` at mode 0600.
///
/// Unlike `std::fs::write` (which inherits umask), this enforces 0600
/// even on pre-existing files via an explicit `chmod_mode` after open.
pub fn private_write_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    let _ = chmod_mode(path, 0o600);
    f.write_all(bytes)?;
    // Flushed before the caller renames or returns: a crash after this point
    // cannot leave the new contents sitting unsaved in the page cache.
    f.sync_all()
}

/// Take an exclusive advisory lock on `path` (creating the lock file at mode
/// 0600) and return the open file. The kernel releases the lock when the file
/// drops, so a cross-process read-modify-write holds it for its whole span.
pub fn lock_file_exclusive(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    use std::os::unix::io::AsRawFd as _;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(path)?;
    #[allow(unsafe_code)]
    loop {
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
        if rc == 0 {
            return Ok(file);
        }
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        return Err(err);
    }
}

/// Append `bytes` to `path` at mode 0600, creating the file and its parent dir
/// at 0700 when they are missing.
pub(crate) fn private_append_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    let _ = chmod_mode(path, 0o600);
    f.write_all(bytes)
}

/// Read N bytes from /dev/urandom, falling back to a time+pid mix if unreadable.
fn urandom_bytes<const N: usize>() -> [u8; N] {
    use std::io::Read;
    let mut buf = [0u8; N];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        if f.read_exact(&mut buf).is_ok() {
            return buf;
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    let combined = nanos.rotate_left(64) ^ pid;
    let bytes = combined.to_ne_bytes();
    let copy = N.min(bytes.len());
    buf[..copy].copy_from_slice(&bytes[..copy]);
    buf
}

/// 16-hex-char random token suitable for unpredictable filename suffixes.
pub fn random_token() -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let bytes = urandom_bytes::<8>();
    let mut out = String::with_capacity(16);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// `$XDG_RUNTIME_DIR/mbs-tmp`, created at 0700.
pub fn mbs_tmp_dir() -> std::path::PathBuf {
    mbs_subdir("mbs-tmp")
}

/// Generate a unique path under `mbs_tmp_dir()`.
/// Callers must open via `private_create_new` / `private_write_new` (`O_CREAT | O_EXCL`).
pub fn mbs_unique_tmp(prefix: &str, ext: &str) -> std::path::PathBuf {
    mbs_tmp_dir().join(format!("{}-{}.{}", prefix, random_token(), ext))
}

/// True iff `path` resolves under `$XDG_RUNTIME_DIR/mbs-tmp/`.
/// Used by `--freeze-fragment` and the annotator handoff to reject
/// arbitrary paths. Canonicalizes parent when the file does not yet exist.
pub fn path_is_under_mbs_tmp(path: &std::path::Path) -> bool {
    let root = mbs_tmp_dir();
    let Ok(canon_root) = std::fs::canonicalize(&root) else {
        return false;
    };
    let canon = if path.exists() {
        std::fs::canonicalize(path).ok()
    } else {
        path.parent()
            .and_then(|p| std::fs::canonicalize(p).ok())
            .and_then(|canon_parent| path.file_name().map(|n| canon_parent.join(n)))
    };
    canon.is_some_and(|c| c.starts_with(&canon_root))
}

/// Open `path` for writing with `O_CREAT | O_EXCL` at mode 0600.
/// Fails with `AlreadyExists` if any file or symlink exists at `path`.
pub fn private_create_new(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

/// `private_create_new` + write all bytes.
pub fn private_write_new(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut f = private_create_new(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Return `$XDG_RUNTIME_DIR` (ensured 0700). Panics if unset — refuses `/tmp` fallback.
pub fn mbs_runtime_dir() -> std::path::PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            panic!(
                "XDG_RUNTIME_DIR is not set — refusing to fall back to /tmp \
                 for per-session state"
            )
        });
    let _ = ensure_private_dir(&dir);
    dir
}

/// `mbs_runtime_dir().join(name)`, created at 0700 if missing.
pub fn mbs_subdir(name: &str) -> std::path::PathBuf {
    let path = mbs_runtime_dir().join(name);
    let _ = ensure_private_dir(&path);
    path
}

/// User data root (`$XDG_DATA_HOME`, i.e. `~/.local/share`).
///
/// Deliberately does not fall back to `/tmp`: that directory is world-writable,
/// so state written under a guessable name can be pre-created or read by any
/// local user. The fallbacks stay inside the session's private runtime dir, the
/// home directory, and only then the system temp dir.
pub fn data_dir() -> PathBuf {
    xdg_or_private(dirs::data_dir(), "mbs-data", ".local/share")
}

/// The fallback chain the three XDG roots share: the real directory, then a
/// private name inside the session's runtime dir, then the home subdirectory,
/// and only then a private name in the system temp dir. One copy so the three
/// roots cannot drift apart.
fn xdg_or_private(xdg: Option<PathBuf>, runtime_name: &str, home_sub: &str) -> PathBuf {
    if let Some(dir) = xdg {
        return dir;
    }
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(runtime).join(runtime_name);
    }
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(home_sub))
        .unwrap_or_else(|| std::env::temp_dir().join(runtime_name))
}

/// `$HOME`. Callers join relative paths onto this, so the last resort is a
/// private directory rather than `/tmp`, where `/tmp/git` and friends are not
/// a home directory at all.
pub fn home_dir() -> PathBuf {
    if let Some(dir) = dirs::home_dir() {
        return dir;
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home);
    }
    std::env::temp_dir().join("mbs-home")
}

/// `$XDG_RUNTIME_DIR`. The fallback is a 0700 directory under the home cache,
/// not `/tmp` itself: per-session state must not live where another local user
/// can pre-create a file at the same path.
pub fn runtime_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(dir);
    }
    let dir = home_dir().join(".cache").join("mbs-runtime");
    let _ = ensure_private_dir(&dir);
    dir
}

/// User config root (`$XDG_CONFIG_HOME`, i.e. `~/.config`), with the same
/// private fallbacks as [`data_dir`] instead of a world-writable `/tmp`.
pub fn config_dir() -> PathBuf {
    xdg_or_private(dirs::config_dir(), "mbs-config", ".config")
}

/// User cache root (`$XDG_CACHE_HOME`, i.e. `~/.cache`), with the same
/// fallback chain as [`data_dir`] so a missing `XDG_CACHE_HOME` cannot drop
/// cache files into the current directory.
pub fn cache_dir() -> PathBuf {
    xdg_or_private(dirs::cache_dir(), "mbs-cache", ".cache")
}

/// A file under the shell's data folder: `$XDG_DATA_HOME/moonbeauty/<rel>`.
pub fn data_path(rel: &str) -> PathBuf {
    data_dir().join("moonbeauty").join(rel)
}

/// A file under the shell's cache folder: `$XDG_CACHE_HOME/moonbeauty/<rel>`.
pub fn cache_path(rel: &str) -> PathBuf {
    cache_dir().join("moonbeauty").join(rel)
}

/// A file under the shell's config folder: `$XDG_CONFIG_HOME/moonbeauty/<rel>`.
pub fn config_path(rel: &str) -> PathBuf {
    config_dir().join("moonbeauty").join(rel)
}

/// Modification time, inode and length of `path`; `None` when unreadable.
pub fn file_sig(path: &std::path::Path) -> Option<(Option<std::time::SystemTime>, u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok(), meta.ino(), meta.len()))
}

/// Lock a mutex and recover the data when a writer panicked while holding it.
pub fn lock_or_recover<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Pretty-print `value` as JSON and write it to `path` at mode 0600.
pub fn write_json_private<T: serde::Serialize>(path: &std::path::Path, value: &T) {
    if let Ok(json) = serde_json::to_string_pretty(value) {
        let _ = atomic_write_private(path, json.as_bytes());
    }
}

/// Move a cache file written by an older build to its namespaced location.
///
/// Earlier builds dropped `moonbeauty_*` files straight into the cache root;
/// everything now lives under `moonbeauty/`. Runs once: when the new path
/// already exists the old file is left untouched, so a rollback does not lose
/// the newer file.
pub fn migrate_cache_file(old: &std::path::Path, new: &std::path::Path) {
    if new.exists() || !old.exists() {
        return;
    }
    if let Some(parent) = new.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::rename(old, new).is_ok() {
        return;
    }
    // Different filesystem or an odd permission: copy, then drop the original.
    if let Ok(bytes) = std::fs::read(old) {
        if atomic_write_private(new, &bytes).is_ok() {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// `pkill -f` pattern for the clipboard watcher the bar spawns.
///
/// Anchored on both ends so `pkill` cannot match an unrelated watcher whose
/// command line merely mentions this binary.
pub const CLIPBOARD_WATCHER_PATTERN: &str =
    r"(^|/)wl-paste --watch [^ ]*moonbeauty --clipboard-ingest$";

/// Scratch files in `mbs-tmp` older than this are discarded.
const PRUNE_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(3600);
/// Standalone logs kept regardless of age, newest first.
const PRUNE_LOG_KEEP: usize = 20;

/// Prune stale scratch files from `mbs_tmp_dir()`.
///
/// Every file older than an hour is deleted, so abandoned screenshots, OCR
/// captures and freeze handoffs cannot pile up for the life of the session;
/// files still being written have a fresh mtime and survive. Standalone logs
/// are capped at the 20 most recent on top of that.
pub fn prune_mbs_tmp() {
    prune_mbs_tmp_at(&mbs_tmp_dir(), std::time::SystemTime::now());
}

/// Testable variant: prune `dir` relative to an explicit `now`.
fn prune_mbs_tmp_at(dir: &std::path::Path, now: std::time::SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let cutoff = now.checked_sub(PRUNE_MAX_AGE).unwrap_or(now);
    let mut logs: Vec<(std::time::SystemTime, std::path::PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Ok(mtime) = meta.modified() else {
            continue;
        };
        let is_log = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("mbs-standalone-") && n.ends_with(".log"));
        if is_log {
            logs.push((mtime, path));
        } else if mtime < cutoff {
            let _ = std::fs::remove_file(&path);
        }
    }
    logs.retain(|(mtime, path)| {
        if *mtime < cutoff {
            let _ = std::fs::remove_file(path);
            false
        } else {
            true
        }
    });
    if logs.len() > PRUNE_LOG_KEEP {
        logs.sort_by_key(|(mtime, _)| std::cmp::Reverse(*mtime));
        for (_, path) in logs.into_iter().skip(PRUNE_LOG_KEEP) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Walk `$XDG_RUNTIME_DIR` and tighten every shell-owned (`mbs-*` / `moonbeauty*`)
/// file and directory to 0700 / 0600 on startup.
pub fn tighten_existing_runtime_state() {
    let Some(xdg) = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    tighten_existing_runtime_state_at(&xdg);
}

/// Testable variant: operates on an explicit root.
fn tighten_existing_runtime_state_at(xdg: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(xdg) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !(name.starts_with("mbs-") || name.starts_with("moonbeauty")) {
            continue;
        }
        if path.is_dir() {
            let _ = ensure_private_dir(&path);
            if let Ok(files) = std::fs::read_dir(&path) {
                for f in files.flatten() {
                    let fp = f.path();
                    if fp.is_file() {
                        let _ = chmod_mode(&fp, 0o600);
                    }
                }
            }
        } else if path.is_file() {
            let _ = chmod_mode(&path, 0o600);
        }
    }
}

pub fn is_safe_app_id(s: &str) -> bool {
    if s.is_empty() || s.contains("..") {
        return false;
    }
    s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Canonicalize an icon candidate and verify it stays under its
/// declared root (or `/nix/store/` on NixOS). Blocks symlink escapes.
pub fn safe_icon_candidate(candidate: &std::path::Path, root: &std::path::Path) -> Option<PathBuf> {
    let canon = std::fs::canonicalize(candidate).ok()?;
    let canon_root = std::fs::canonicalize(root).ok()?;
    // Also accept canonical targets under /nix/store/ because NixOS icons
    // are symlinks into the read-only content-addressed store.
    const NIX_STORE: &str = "/nix/store/";
    if canon.starts_with(&canon_root) || canon.starts_with(NIX_STORE) {
        Some(canon)
    } else {
        eprintln!(
            "[icon] symlink escape blocked: {:?} -> {:?}",
            candidate, canon
        );
        None
    }
}

/// Read a JSON file with a size cap. Returns None on missing / oversized / malformed.
pub fn read_json_capped<T: serde::de::DeserializeOwned>(
    path: &std::path::Path,
    max_bytes: u64,
) -> Option<T> {
    match std::fs::metadata(path) {
        Ok(m) if m.len() > max_bytes => {
            eprintln!(
                "[json] {} is {} bytes, exceeds {} cap; skipping",
                path.display(),
                m.len(),
                max_bytes
            );
            None
        }
        Ok(_) => {
            let raw = std::fs::read_to_string(path).ok()?;
            serde_json::from_str(&raw).ok()
        }
        Err(_) => None,
    }
}

/// A `sh -c` command with the shell's PATH and no stdin.
pub fn shell_command(script: &str) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new("sh");
    cmd.args(["-c", script])
        .env("PATH", augmented_path())
        .stdin(std::process::Stdio::null());
    cmd
}

/// Spawn a command and reap it in a detached thread to prevent zombie accumulation.
pub fn spawn_and_reap(cmd: &mut std::process::Command) -> std::io::Result<u32> {
    let mut child = cmd.spawn()?;
    let pid = child.id();
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(pid)
}

/// End this process when its parent ends.
///
/// The extra bars that "All monitors" starts must not outlive the bar that
/// started them, or a restart would leave them on screen.
pub fn exit_with_parent() {
    // SIGKILL is uncatchable, so a signal handler cannot delay it.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
    }
    // The parent can end before the call above takes effect; the signal is
    // not sent for a parent that is already gone.
    if unsafe { libc::getppid() } == 1 {
        std::process::exit(0);
    }
}

/// Resolve the current executable path, stripping the " (deleted)" suffix
/// that `/proc/PID/exe` appends after `cargo build` replaces a running binary.
pub fn resolve_exe() -> PathBuf {
    std::env::current_exe()
        .ok()
        .map(|p| {
            let s = p.to_string_lossy().into_owned();
            if let Some(stripped) = s.strip_suffix(" (deleted)") {
                PathBuf::from(stripped)
            } else {
                p
            }
        })
        .unwrap_or_else(|| PathBuf::from("moonbeauty"))
}

/// Write a restrictive ImageMagick policy.xml to a private per-session dir
/// and return that dir so child processes can inherit `MAGICK_CONFIGURE_PATH`.
pub fn ensure_imagemagick_policy() -> Option<PathBuf> {
    let xdg = std::env::var_os("XDG_RUNTIME_DIR")?;
    let dir = PathBuf::from(xdg).join("mbs-imagemagick");
    let _ = ensure_private_dir(&dir);
    let policy = dir.join("policy.xml");
    const CONTENT: &str = r#"<policymap>
  <!-- Block delegate + filter execution (ghostscript, rsvg, etc.) -->
  <policy domain="delegate" rights="none" pattern="*" />
  <policy domain="filter" rights="none" pattern="*" />

  <!-- Deny coders with RCE history or file-fetching semantics -->
  <policy domain="coder" rights="none" pattern="MVG" />
  <policy domain="coder" rights="none" pattern="MSL" />
  <policy domain="coder" rights="none" pattern="MSL2" />
  <policy domain="coder" rights="none" pattern="MSVG" />
  <policy domain="coder" rights="none" pattern="URL" />
  <policy domain="coder" rights="none" pattern="HTTPS" />
  <policy domain="coder" rights="none" pattern="HTTP" />
  <policy domain="coder" rights="none" pattern="FTP" />
  <policy domain="coder" rights="none" pattern="EPHEMERAL" />
  <policy domain="coder" rights="none" pattern="TMP" />
  <policy domain="coder" rights="none" pattern="PLT" />
  <policy domain="coder" rights="none" pattern="PS" />
  <policy domain="coder" rights="none" pattern="EPS" />
  <policy domain="coder" rights="none" pattern="PDF" />
  <policy domain="coder" rights="none" pattern="XPS" />

  <!-- Block @file inclusion (info disclosure) -->
  <policy domain="path" rights="none" pattern="@*" />
</policymap>
"#;
    // Only rewrite when content differs — avoid churn on every startup.
    let stale = match std::fs::read_to_string(&policy) {
        Ok(existing) => existing != CONTENT,
        Err(_) => true,
    };
    if stale {
        if let Err(e) = private_write_file(&policy, CONTENT.as_bytes()) {
            eprintln!("[imagemagick] policy write failed: {e}");
            return None;
        }
    }
    Some(dir)
}

#[cfg(test)]
mod safe_app_id_tests {
    use super::is_safe_app_id;

    #[test]
    fn safe_app_ids_accepted() {
        for s in &[
            "firefox",
            "org.mozilla.firefox",
            "org.gnome.Nautilus",
            "steam_app_1234",
            "code-url-handler",
            "a",
            "A.B_C-D",
        ] {
            assert!(is_safe_app_id(s), "expected safe: {:?}", s);
        }
    }

    #[test]
    fn injection_attempts_rejected() {
        for s in &[
            "",
            r#"x"] exec sh -c evil #"#,
            r#"x"] focus"#,
            "../etc/passwd",
            "a b",
            "a;b",
            "a&b",
            "a|b",
            "a$(id)",
            "a`id`",
            "\u{1F600}",
            "..",
            "a..b",
        ] {
            assert!(!is_safe_app_id(s), "expected unsafe: {:?}", s);
        }
        // Control characters — newline is a sway-command separator,
        // null truncates C strings.
        assert!(!is_safe_app_id("a\nb"), "newline must be rejected");
        assert!(!is_safe_app_id("a\x00b"), "null byte must be rejected");
    }
}

#[cfg(test)]
mod sanitize_folder_tests {
    use super::sanitize_folder_name;

    #[test]
    fn benign_names_unchanged() {
        for s in &[
            "Steam",
            "GitHub",
            "Acme Corp.",
            "Foo (local)",
            "a-b_c d",
            "version 1.2",
            "[Gmail]",
        ] {
            assert_eq!(sanitize_folder_name(s), *s, "{:?} changed", s);
        }
    }

    #[test]
    fn path_traversal_rejected() {
        for s in &[
            "../../.config/autostart/evil",
            "..",
            ".",
            "/etc/passwd",
            "\\windows\\system32",
            "a/b",
            "a\\b",
            "a..b",
        ] {
            let out = sanitize_folder_name(s);
            assert!(!out.contains('/'), "{:?} → {:?}", s, out);
            assert!(!out.contains('\\'), "{:?} → {:?}", s, out);
            assert!(!out.contains(".."), "{:?} → {:?}", s, out);
            assert!(!out.starts_with('.'), "{:?} → {:?}", s, out);
            assert!(!out.is_empty(), "{:?} → empty", s);
        }
    }

    #[test]
    fn empty_falls_back() {
        assert_eq!(sanitize_folder_name(""), "unnamed");
        assert_eq!(sanitize_folder_name("   "), "unnamed");
        assert_eq!(sanitize_folder_name("..."), "unnamed");
    }

    #[test]
    fn length_capped() {
        let long = "a".repeat(200);
        assert_eq!(sanitize_folder_name(&long).len(), 64);
    }
}

/// Mode bits of the file at `p`, without the file-type bits. Every permission
/// test below checks the same thing, so they share this one.
#[cfg(test)]
pub(crate) fn test_mode(p: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

/// A unique temp directory path for a test, not yet created.
#[cfg(test)]
pub(crate) fn test_temp_dir(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{tag}-{}", random_token()))
}

/// A unique temp file path for a test, not yet created.
#[cfg(test)]
pub(crate) fn test_temp_file(name: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = path.extension().and_then(|e| e.to_str());
    let token = random_token();
    std::env::temp_dir().join(match ext {
        Some(ext) => format!("{stem}-{token}.{ext}"),
        None => format!("{stem}-{token}"),
    })
}

/// A per-test scratch path under the system temp dir.
#[cfg(test)]
fn test_scratch(prefix: &str, tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{prefix}-{tag}-{}", std::process::id()))
}

#[cfg(test)]
mod runtime_dir_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    use super::test_mode as mode;

    fn unique(tag: &str) -> std::path::PathBuf {
        super::test_scratch("mbs-rt", tag)
    }

    #[test]
    fn ensure_private_dir_creates_0700() {
        let d = unique("create");
        let _ = std::fs::remove_dir_all(&d);
        ensure_private_dir(&d).unwrap();
        assert_eq!(mode(&d), 0o700);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ensure_private_dir_tightens_existing() {
        let d = unique("tighten");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut p = std::fs::metadata(&d).unwrap().permissions();
        p.set_mode(0o755);
        std::fs::set_permissions(&d, p).unwrap();
        assert_eq!(mode(&d), 0o755, "precondition");
        ensure_private_dir(&d).unwrap();
        assert_eq!(mode(&d), 0o700, "post-fix");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ensure_private_dir_idempotent() {
        let d = unique("idem");
        let _ = std::fs::remove_dir_all(&d);
        ensure_private_dir(&d).unwrap();
        ensure_private_dir(&d).unwrap();
        ensure_private_dir(&d).unwrap();
        assert_eq!(mode(&d), 0o700);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn mbs_subdir_lands_under_xdg() {
        let Some(xdg) = std::env::var_os("XDG_RUNTIME_DIR") else {
            eprintln!("SKIP: XDG_RUNTIME_DIR not set");
            return;
        };
        let xdg = std::path::PathBuf::from(xdg);
        let result = mbs_subdir("mbs-test-subdir");
        assert!(result.starts_with(&xdg), "{:?} not under {:?}", result, xdg);
        assert_eq!(mode(&result), 0o700, "subdir mode");
        let _ = std::fs::remove_dir_all(&result);
    }
}

#[cfg(test)]
mod tighten_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    use super::test_mode as mode;

    fn unique(tag: &str) -> std::path::PathBuf {
        super::test_scratch("mbs-tighten", tag)
    }

    #[test]
    fn sweeps_dirs_and_files_and_ignores_foreign() {
        let root = unique("sweep");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let sub = root.join("mbs-tray");
        std::fs::create_dir_all(&sub).unwrap();
        let f1 = sub.join("icon.png");
        std::fs::write(&f1, b"png").unwrap();

        let f2 = root.join("moonbeauty-active-count");
        std::fs::write(&f2, b"3").unwrap();
        let f3 = root.join("mbs-email-notified.txt");
        std::fs::write(&f3, b"x").unwrap();

        let foreign_dir = root.join("pulse");
        std::fs::create_dir_all(&foreign_dir).unwrap();
        let foreign_file = root.join("other-user-state");
        std::fs::write(&foreign_file, b"leave me").unwrap();

        for d in [&sub, &foreign_dir] {
            let mut p = std::fs::metadata(d).unwrap().permissions();
            p.set_mode(0o755);
            std::fs::set_permissions(d, p).unwrap();
        }
        for f in [&f1, &f2, &f3, &foreign_file] {
            let mut p = std::fs::metadata(f).unwrap().permissions();
            p.set_mode(0o644);
            std::fs::set_permissions(f, p).unwrap();
        }

        tighten_existing_runtime_state_at(&root);

        assert_eq!(mode(&sub), 0o700);
        assert_eq!(mode(&f1), 0o600);
        assert_eq!(mode(&f2), 0o600);
        assert_eq!(mode(&f3), 0o600);
        assert_eq!(mode(&foreign_dir), 0o755, "foreign dir must not be touched");
        assert_eq!(
            mode(&foreign_file),
            0o644,
            "foreign file must not be touched"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn idempotent_on_already_tight() {
        let root = unique("idem");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let sub = root.join("mbs-clip");
        std::fs::create_dir_all(&sub).unwrap();
        let f = sub.join("thumb.png");
        std::fs::write(&f, b"png").unwrap();

        tighten_existing_runtime_state_at(&root);
        tighten_existing_runtime_state_at(&root);

        assert_eq!(mode(&sub), 0o700);
        assert_eq!(mode(&f), 0o600);

        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod unique_tmp_tests {
    use super::*;

    use super::test_mode as mode;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let d = super::test_scratch("mbs-uniq", tag);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn token_is_16_hex_and_unique() {
        let a = random_token();
        let b = random_token();
        assert_eq!(a.len(), 16);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b, "successive tokens must differ");
    }

    #[test]
    fn private_create_new_succeeds_on_fresh_path() {
        let d = scratch("fresh");
        let p = d.join("file");
        let mut f = private_create_new(&p).unwrap();
        use std::io::Write as _;
        f.write_all(b"hello").unwrap();
        drop(f);
        assert_eq!(std::fs::read(&p).unwrap(), b"hello");
        assert_eq!(mode(&p), 0o600);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn private_create_new_rejects_existing_file() {
        let d = scratch("exists");
        let p = d.join("file");
        std::fs::write(&p, b"original").unwrap();
        assert!(
            private_create_new(&p).is_err(),
            "create_new must reject existing regular file"
        );
        assert_eq!(std::fs::read(&p).unwrap(), b"original", "content unchanged");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn private_create_new_rejects_symlink_squat() {
        let d = scratch("symlink");
        let target = d.join("victim");
        std::fs::write(&target, b"untouched").unwrap();
        let squatted = d.join("squatted");
        std::os::unix::fs::symlink(&target, &squatted).unwrap();
        assert!(
            private_create_new(&squatted).is_err(),
            "create_new must reject pre-existing symlink"
        );
        assert_eq!(
            std::fs::read(&target).unwrap(),
            b"untouched",
            "symlink target must not be truncated or written"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn private_write_new_writes_and_sets_mode() {
        let d = scratch("write");
        let p = d.join("file");
        private_write_new(&p, b"content").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"content");
        assert_eq!(mode(&p), 0o600);
        assert!(
            private_write_new(&p, b"other").is_err(),
            "second call must fail"
        );
        assert_eq!(std::fs::read(&p).unwrap(), b"content");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn atomic_write_private_replaces_contents_at_mode_0600() {
        let d = scratch("atomic");
        let p = d.join("state.json");
        atomic_write_private(&p, b"first").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"first");
        assert_eq!(mode(&p), 0o600);
        atomic_write_private(&p, b"second").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"second");
        assert!(
            std::fs::read_dir(&d)
                .unwrap()
                .flatten()
                .all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")),
            "no temp file may be left behind"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn mbs_unique_tmp_yields_unique_paths() {
        if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
            eprintln!("SKIP: XDG_RUNTIME_DIR not set");
            return;
        }
        let a = mbs_unique_tmp("mbs-test", "png");
        let b = mbs_unique_tmp("mbs-test", "png");
        assert_ne!(a, b);
        let xdg = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
        assert!(a.starts_with(&xdg), "{:?} not under {:?}", a, xdg);
        assert!(
            a.starts_with(xdg.join("mbs-tmp")),
            "{:?} not under mbs-tmp",
            a
        );
    }
}

/// Chmod the shell's user-content files and their parent directories to
/// safe permissions (0600 files, 0700 dirs). Idempotent.
pub fn tighten_user_state_files() {
    use std::os::unix::fs::PermissionsExt as _;
    fn chmod(p: &std::path::Path, mode: u32) {
        let before = std::fs::metadata(p)
            .ok()
            .map(|m| m.permissions().mode() & 0o777);
        if before.is_some_and(|m| m != mode) && chmod_mode(p, mode).is_ok() {
            eprintln!("[perms] tightened {} -> {:o}", p.display(), mode);
        }
    }
    if let Some(config) = dirs::config_dir() {
        let base = config.join("moonbeauty");
        chmod(&base, 0o700);
        chmod(&base.join("settings.json"), 0o600);
    }
    if let Some(data) = dirs::data_dir() {
        let base = data.join("moonbeauty");
        chmod(&base, 0o700);
        for f in [
            "notes.json",
            "todos.json",
            "friend_profiles.json",
            "email_cache/local_sort.json",
            "clipboard/index.json",
        ] {
            chmod(&base.join(f), 0o600);
        }
        chmod(&base.join("clipboard"), 0o700);
    }
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        let base = std::path::PathBuf::from(rt);
        chmod(&base.join("moon_reminders.json"), 0o600);
    }
}

/// Unified icon resolution across launcher, tray, and notifications.
/// Enforces the `safe_icon_candidate` symlink check on every path.
pub fn resolve_icon_path(icon_name: &str) -> Option<std::path::PathBuf> {
    if icon_name.is_empty() {
        return None;
    }

    // 1. Absolute path handling (with whitelist)
    if icon_name.starts_with('/') {
        let known = [
            "/usr/share/icons/",
            "/usr/share/pixmaps/",
            "/usr/local/share/icons/",
            "/usr/local/share/pixmaps/",
            "/run/current-system/sw/share/icons/",
            "/run/current-system/sw/share/pixmaps/",
            "/var/lib/flatpak/exports/share/icons/",
            "/var/lib/flatpak/exports/share/pixmaps/",
            "/var/lib/snapd/desktop/icons/",
        ];
        let mut ok = known.iter().any(|p| icon_name.starts_with(p));
        if !ok {
            if let Some(home) = dirs::home_dir() {
                let h = home.to_string_lossy();
                ok = icon_name.starts_with(&format!("{}/.local/share/icons/", h))
                    || icon_name.starts_with(&format!("{}/.nix-profile/share/icons/", h))
                    || icon_name
                        .starts_with(&format!("{}/.local/share/flatpak/exports/share/icons/", h));
            }
        }
        if !ok {
            return None;
        }
        return if std::path::Path::new(icon_name).exists() {
            Some(std::path::PathBuf::from(icon_name))
        } else {
            None
        };
    }

    // 2. Relative name validation
    if icon_name.contains("..") || icon_name.contains('/') || icon_name.contains('\\') {
        return None;
    }
    if !icon_name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return None;
    }

    type IconMemo = (
        std::time::Instant,
        std::collections::HashMap<String, Option<PathBuf>>,
    );
    static ICON_CACHE: std::sync::OnceLock<std::sync::Mutex<IconMemo>> = std::sync::OnceLock::new();
    let cache = ICON_CACHE.get_or_init(|| {
        std::sync::Mutex::new((std::time::Instant::now(), std::collections::HashMap::new()))
    });
    {
        let mut g = cache.lock().unwrap();
        // Icon themes change far less often than the launcher's 120 s app
        // rescan, so keep resolved paths across several rescans. Otherwise
        // every scan that outlives this cache walks every theme directory
        // again for each app icon.
        if g.0.elapsed().as_secs() >= 600 {
            g.0 = std::time::Instant::now();
            g.1.clear();
        } else if let Some(hit) = g.1.get(icon_name) {
            return hit.clone();
        }
    }

    type ExistingIconDirs = (Vec<(PathBuf, PathBuf)>, Vec<PathBuf>);
    static EXISTING_DIRS: std::sync::OnceLock<ExistingIconDirs> = std::sync::OnceLock::new();
    let (theme_apps_dirs, flat_dirs) = EXISTING_DIRS.get_or_init(|| {
        let home = home_dir();
        let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
        let theme_roots = [
            PathBuf::from("/etc/profiles/per-user")
                .join(&user)
                .join("share/icons"),
            PathBuf::from("/run/current-system/sw/share/icons"),
            PathBuf::from("/usr/share/icons"),
            home.join(".local/share/icons"),
            home.join(".nix-profile/share/icons"),
            PathBuf::from("/var/lib/flatpak/exports/share/icons"),
            home.join(".local/share/flatpak/exports/share/icons"),
        ];
        let themes = [
            "hicolor",
            "Adwaita",
            "breeze",
            "Papirus",
            "Papirus-Dark",
            "Yaru",
            "Numix",
        ];
        let sizes = [
            "256x256", "128x128", "512x512", "64x64", "48x48", "32x32", "scalable", "symbolic",
        ];
        let mut apps = Vec::new();
        for root in &theme_roots {
            if !root.exists() {
                continue;
            }
            for theme in &themes {
                let theme_dir = root.join(theme);
                if !theme_dir.exists() {
                    continue;
                }
                for size in &sizes {
                    let apps_dir = theme_dir.join(size).join("apps");
                    if apps_dir.exists() {
                        apps.push((apps_dir, root.clone()));
                    }
                }
            }
        }
        let flats = [
            PathBuf::from("/run/current-system/sw/share/pixmaps"),
            PathBuf::from("/usr/share/pixmaps"),
            PathBuf::from("/etc/profiles/per-user")
                .join(&user)
                .join("share/pixmaps"),
            home.join(".nix-profile/share/pixmaps"),
        ]
        .into_iter()
        .filter(|d| d.exists())
        .collect();
        (apps, flats)
    });

    let exts = ["png", "svg", "xpm"];
    let mut found = None;
    'search: for (apps_dir, root) in theme_apps_dirs {
        for ext in &exts {
            let p = apps_dir.join(format!("{}.{}", icon_name, ext));
            if p.exists() {
                if let Some(canon) = safe_icon_candidate(&p, root) {
                    found = Some(canon);
                    break 'search;
                }
            }
        }
    }
    if found.is_none() {
        'flat: for dir in flat_dirs {
            for ext in &exts {
                let p = dir.join(format!("{}.{}", icon_name, ext));
                if p.exists() {
                    if let Some(canon) = safe_icon_candidate(&p, dir) {
                        found = Some(canon);
                        break 'flat;
                    }
                }
            }
        }
    }

    let mut g = cache.lock().unwrap();
    if g.1.len() >= 2000 {
        g.1.clear();
    }
    g.1.insert(icon_name.to_string(), found.clone());
    found
}

/// Atomically overwrite `path` with `bytes` at mode 0600, creating parent dirs if needed.
pub fn atomic_write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    // A unique sibling temp name lets two processes write the same target
    // without sharing one temp file; rename swaps each finished file in whole.
    let stem = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let tmp = path.with_file_name(format!(".{}.{}.tmp", stem, random_token()));
    if let Err(e) = private_write_file(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    // The rename itself is only durable once the directory entry is flushed,
    // so a crash can otherwise roll back to the previous version of the file.
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = std::fs::File::open(parent).and_then(|dir| dir.sync_all());
    }
    Ok(())
}

pub fn augmented_path() -> String {
    let cur = std::env::var("PATH").unwrap_or_default();
    if cur.is_empty() {
        "/run/wrappers/bin:/run/current-system/sw/bin:/usr/bin:/bin".to_string()
    } else {
        format!("/run/wrappers/bin:/run/current-system/sw/bin:{cur}")
    }
}

pub fn is_jxl_bytes(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0x0A])
        || bytes.starts_with(&[
            0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87, 0x0A,
        ])
}

#[cfg(test)]
mod prune_tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn unique(tag: &str) -> std::path::PathBuf {
        super::test_scratch("mbs-prune", tag)
    }

    /// Create `name` with an mtime `age` in the past.
    fn write_aged(dir: &std::path::Path, name: &str, age: Duration) {
        let path = dir.join(name);
        std::fs::write(&path, b"x").unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        f.set_times(std::fs::FileTimes::new().set_modified(SystemTime::now() - age))
            .unwrap();
    }

    #[test]
    fn deletes_stale_files_and_keeps_fresh_ones() {
        let dir = unique("age");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        write_aged(&dir, "old.png", Duration::from_secs(2 * 3600));
        write_aged(&dir, "fresh.png", Duration::from_secs(60));
        // A directory is never pruned, even when its mtime is old.
        let nested = dir.join("mbs-nested");
        std::fs::create_dir_all(&nested).unwrap();
        write_aged(&nested, "inner.png", Duration::from_secs(2 * 3600));

        prune_mbs_tmp_at(&dir, SystemTime::now());

        assert!(!dir.join("old.png").exists(), "stale file survives");
        assert!(dir.join("fresh.png").exists(), "fresh file was deleted");
        assert!(nested.join("inner.png").exists(), "descended into a subdir");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_cache_file_moves_the_old_file_once() {
        let root = unique("migrate");
        let _ = std::fs::remove_dir_all(&root);
        let old = root.join("moonbeauty_dict_cache.json");
        let new = root.join("moonbeauty").join("dict_cache.json");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&old, b"{\"a\":1}").unwrap();

        migrate_cache_file(&old, &new);

        assert!(!old.exists(), "legacy file was not consumed");
        assert_eq!(std::fs::read(&new).unwrap(), b"{\"a\":1}");

        // A second run must not resurrect the old file or touch the new one.
        std::fs::write(&old, b"stale").unwrap();
        migrate_cache_file(&old, &new);
        assert_eq!(
            std::fs::read(&new).unwrap(),
            b"{\"a\":1}",
            "new content overwritten"
        );
        assert!(
            old.exists(),
            "stale file should be left alone once target exists"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn caps_logs_at_twenty_newest() {
        let dir = unique("logs");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // 25 logs under the age cutoff, one minute apart: 01 is newest.
        for minute in 1..=25u64 {
            write_aged(
                &dir,
                &format!("mbs-standalone-{:02}.log", minute),
                Duration::from_secs(minute * 60),
            );
        }
        write_aged(
            &dir,
            "mbs-standalone-old.log",
            Duration::from_secs(2 * 3600),
        );

        prune_mbs_tmp_at(&dir, SystemTime::now());

        let kept: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        assert_eq!(kept.len(), PRUNE_LOG_KEEP, "kept {:?}", kept);
        assert!(!dir.join("mbs-standalone-old.log").exists(), "old log kept");
        assert!(
            dir.join("mbs-standalone-01.log").exists(),
            "newest log dropped"
        );
        assert!(
            !dir.join("mbs-standalone-25.log").exists(),
            "oldest log kept"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

pub fn find_bin(name: &str, fallbacks: &[&str]) -> Option<std::path::PathBuf> {
    for p in fallbacks {
        let pb = std::path::Path::new(p);
        if pb.exists() {
            return Some(pb.to_path_buf());
        }
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in path_env.split(':') {
            let c = std::path::Path::new(dir).join(name);
            if c.exists() {
                return Some(c);
            }
        }
    }
    None
}

/// Find `name` in `fallbacks`, then `~/.nix-profile/bin`, then `$PATH`.
pub fn find_bin_with_home(name: &str, fallbacks: &[&str]) -> Option<std::path::PathBuf> {
    let home_bin = home_dir().join(".nix-profile/bin").join(name);
    let home_str = home_bin.to_string_lossy().into_owned();
    let mut all: Vec<&str> = fallbacks.to_vec();
    all.push(&home_str);
    find_bin(name, &all)
}
