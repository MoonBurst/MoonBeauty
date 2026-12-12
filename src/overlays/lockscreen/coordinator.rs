//! Multi-monitor lock coordinator.
//!
//! Coordinator owns the password buffer. Each child is a pure display —
//! it forwards every keystroke over IPC and renders whatever dot count
//! the coordinator broadcasts. Result: typing on DP-1 makes dots appear
//! on DP-1 AND DP-2 simultaneously. Enter from any monitor triggers auth.
//!
//! Child protocol:
//!   →  Key(String)      single char or IME cluster
//!   →  Backspace
//!   →  Submit
//!   ←  BufferUpdate(usize)  current char count in coordinator's buffer
//!   ←  Reset                auth failed, clear everything
//!   ←  Success              auth succeeded, prepare to be killed
//!
//! Hotplug: subscribe to `swaymsg -t subscribe -m '["output"]'`.
//! `added` → spawn child; `removed` → keep child as blocker.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::unix::OwnedWriteHalf;
use zeroize::{Zeroize, Zeroizing};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum LockIpc {
    // ── Client → Coordinator ──
    Key(String),
    Backspace,
    Submit,
    // ── Coordinator → Client ──
    BufferUpdate(usize),
    Reset,
    Success,
}

struct Peer {
    id: usize,
    writer: OwnedWriteHalf,
}

/// Resolve the effective user name. Uses `id -un` (the source of truth
/// for the calling process's euid) before falling back to env vars.
/// `$USER` is not always set — e.g. when launched via `nix develop -c`,
/// `systemd --user`, or certain sway exec contexts. If we fell back to
/// "root" here, pamtester would try to authenticate as root and always fail.
fn resolve_user() -> String {
    use std::sync::OnceLock;
    static CACHE: OnceLock<String> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let id_bin = find_bin("id").unwrap_or_else(|| std::path::PathBuf::from("id"));
            if let Ok(out) = std::process::Command::new(&id_bin).arg("-un").output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !s.is_empty() {
                        return s;
                    }
                }
            }
            std::env::var("USER")
                .or_else(|_| std::env::var("LOGNAME"))
                .unwrap_or_else(|_| "root".into())
        })
        .clone()
}

/// First 8 hex chars of SHA-256(input) for debug logging without logging plaintext.
fn sha256_prefix(s: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    let r = h.finalize();
    format!("{:02x}{:02x}{:02x}{:02x}", r[0], r[1], r[2], r[3])
}

/// Locate a binary reliably even when PATH is empty. NixOS puts most tools
/// in /run/current-system/sw/bin, wrappers in /run/wrappers/bin, and user
/// nix profile in ~/.nix-profile/bin. Fall back to PATH last.
fn find_bin(name: &str) -> Option<std::path::PathBuf> {
    let fallbacks: &[&str] = match name {
        "pamtester" => &[
            "/run/current-system/sw/bin/pamtester",
            "/usr/bin/pamtester",
            "/usr/local/bin/pamtester",
            "/nix/var/nix/profiles/default/bin/pamtester",
        ],
        "sudo" => &["/run/wrappers/bin/sudo", "/usr/bin/sudo", "/bin/sudo"],
        "swaymsg" => &["/run/current-system/sw/bin/swaymsg", "/usr/bin/swaymsg"],
        "id" => &["/usr/bin/id", "/bin/id"],
        _ => &[],
    };
    crate::libraries::process::find_bin(name, fallbacks)
}

/// Sweep stale lockscreen sockets whose embedded PID is not a live
/// coordinator. Called from spawn() before binding the new socket so
/// the sweep can't race with our own freshly-created file.
fn sweep_stale_lockscreen_sockets(runtime_dir: &str, current_pid: u32) {
    let Ok(entries) = std::fs::read_dir(runtime_dir) else {
        return;
    };
    let mut cleaned = 0u32;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(s) = name.to_str() else {
            continue;
        };
        let Some(rest) = s.strip_prefix("moon-beauty-lock-") else {
            continue;
        };
        let Some(pid_str) = rest.strip_suffix(".sock") else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid == current_pid {
            continue;
        }
        let cmdline = std::fs::read(format!("/proc/{}/cmdline", pid)).ok();
        let is_live = cmdline
            .as_ref()
            .map(|c| c.split(|b| *b == 0).any(|part| part == b"--lockscreen"))
            .unwrap_or(false);
        if is_live {
            continue;
        }
        if std::fs::remove_file(entry.path()).is_ok() {
            cleaned += 1;
            eprintln!(
                "[lock-coord] cleaned stale socket {:?} (pid {} no longer a coordinator)",
                entry.path(),
                pid
            );
        }
    }
    if cleaned > 0 {
        eprintln!("[lock-coord] swept {} stale socket file(s)", cleaned);
    }
}

/// Kill all children, wait for them, remove the socket file. Called from
/// the SIGTERM/SIGINT handler before std::process::exit(0).
fn shutdown_lockscreen_children(
    children: &Arc<Mutex<HashMap<String, Child>>>,
    socket_path: &std::path::Path,
) {
    if let Ok(mut g) = children.lock() {
        for (_, mut child) in g.drain() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    let _ = std::fs::remove_file(socket_path);
    eprintln!("[lock-coord] shutdown complete");
}

fn sudo_is_nopasswd() -> bool {
    // Detect whether `sudo` requires a password on this host.
    //
    // Runs `sudo -k -n -v`:
    //   -k  invalidate any cached sudo timestamp (avoids false positives)
    //   -n  never prompt (fails immediately if a password would be needed)
    //   -v  validate (renew) the sudo timestamp
    //
    // Exit 0 = sudo did NOT need a password → NOPASSWD rule active.
    // Exit !=0 = sudo needs a password, or sudo is missing.
    //
    // On a NOPASSWD host, `sudo -v` in authenticate() would return 0
    // with ANY input, making sudo useless as an auth oracle. This check
    // short-circuits that strategy.
    let sudo_bin = find_bin("sudo").unwrap_or_else(|| std::path::PathBuf::from("sudo"));
    std::process::Command::new(&sudo_bin)
        .args(["-k", "-n", "-v"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub struct LockCoordinator;

impl LockCoordinator {
    /// Interactive auth test — run with `--test-lock-auth`. Reads password
    /// from stdin (masked), runs every strategy, reports results.
    pub fn run_auth_test() {
        use std::io::{stdin, BufRead};

        eprintln!("=== Lock auth test ===");
        eprintln!("This bypasses the lock screen and tests the auth logic directly.");
        eprintln!();

        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("=== Lock auth test aborted: runtime: {e} ===");
                return;
            }
        };
        rt.block_on(async {
            // Test sudo availability
            eprintln!("── Environment ──");
            eprintln!("USER = {:?}", std::env::var("USER"));
            match tokio::process::Command::new("which")
                .arg("sudo")
                .output()
                .await
            {
                Ok(out) => eprintln!("sudo = {:?}", String::from_utf8_lossy(&out.stdout).trim()),
                Err(_) => eprintln!("sudo = NOT FOUND"),
            }
            match tokio::process::Command::new("which")
                .arg("pamtester")
                .output()
                .await
            {
                Ok(out) => {
                    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if p.is_empty() {
                        eprintln!("pamtester = not installed");
                    } else {
                        eprintln!("pamtester = {:?}", p);
                    }
                }
                Err(_) => eprintln!("pamtester = not installed"),
            }
            eprintln!();

            // Prompt for password
            eprintln!("── Input ──");
            eprint!("Enter password (visible for debugging): ");
            use std::io::Write;
            std::io::stderr().flush().ok();
            let mut input = String::new();
            stdin().lock().read_line(&mut input).ok();
            let mut password = Zeroizing::new(input.trim_end_matches(['\r', '\n']).to_string());
            input.zeroize();
            eprintln!(
                "len={} first={:?} last={:?}",
                password.chars().count(),
                password.chars().next(),
                password.chars().last()
            );
            eprintln!();

            // Run authenticate with full logging
            eprintln!("── Running strategies ──");
            let ok = Self::authenticate(&password).await;
            eprintln!();
            if ok {
                eprintln!("RESULT: ✓ auth succeeded");
                password.zeroize();
                std::process::exit(0);
            } else {
                eprintln!("RESULT: ✗ all strategies failed");
                password.zeroize();
                std::process::exit(1);
            }
        });
    }

    pub fn spawn() -> ! {
        let runtime_dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
            eprintln!("[lock-coord] FATAL: XDG_RUNTIME_DIR is not set; refusing to place lockscreen socket in shared /tmp");
            std::process::exit(1);
        });
        crate::dbg_log!("[lock-coord] START pid={}", std::process::id());
        let pid = std::process::id();
        let socket_path =
            PathBuf::from(&runtime_dir).join(format!("moon-beauty-lock-{}.sock", pid));
        sweep_stale_lockscreen_sockets(&runtime_dir, pid);
        let _ = std::fs::remove_file(&socket_path);

        #[cfg(not(feature = "lock-debug-bypass"))]
        if std::env::var_os("MBS_LOCK_DEBUG_PASS").is_some() {
            eprintln!("[lock-coord] NOTE: MBS_LOCK_DEBUG_PASS set but lock-debug-bypass feature is not compiled in; NO effect");
        }
        #[cfg(feature = "lock-debug-bypass")]
        if let Ok(v) = std::env::var("MBS_LOCK_DEBUG_PASS") {
            eprintln!(
                "[lock-coord] WARNING: MBS_LOCK_DEBUG_PASS is set (len={}); bypass armed (COMPILE-TIME FEATURE — DO NOT SHIP)",
                v.len()
            );
        }

        {
            let u = resolve_user();
            crate::dbg_log!("[lock-coord] user resolved via id -un → {}", u);
        }

        let children: Arc<Mutex<HashMap<String, Child>>> = Arc::new(Mutex::new(HashMap::new()));
        // Which output's child currently holds the Exclusive keyboard
        // grab. Only one child may be primary: Wayland allows one
        // Exclusive layer surface per seat, and spawning all three as
        // Exclusive lets sway rotate focus mid-typing, dropping chars
        // from the coordinator's buffer.
        let primary_output: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

        // Startup diagnostic: report what auth strategies are usable.
        // Logs a clear WARNING when no strategy can succeed — the
        // lockscreen will fail closed (refuse all passwords) rather than
        // silently accept any input.
        {
            let pam_bin = find_bin("pamtester");
            let sudo_bin = find_bin("sudo");
            let sudo_nopasswd = if sudo_bin.is_some() {
                sudo_is_nopasswd()
            } else {
                false
            };
            crate::dbg_log!(
                "[lock-coord] auth: pamtester={:?} sudo={:?} sudo_nopasswd={}",
                pam_bin,
                sudo_bin,
                sudo_nopasswd
            );
            let usable = pam_bin.is_some() as u32 + (sudo_bin.is_some() && !sudo_nopasswd) as u32;
            if usable == 0 {
                eprintln!(
                    "[lock-coord] WARNING: no working auth strategy. \
                     The lockscreen will FAIL CLOSED — even the correct \
                     password will not unlock. Fix one of: (a) install \
                     pamtester AND enable security.pam.services.login, \
                     (b) remove NOPASSWD from the invoking user's sudoers \
                     rule."
                );
            }
        }

        crate::dbg_log!("[lock-coord] binding socket at {:?}", socket_path);
        let listener = match std::os::unix::net::UnixListener::bind(&socket_path) {
            Ok(l) => {
                let _ = std::fs::set_permissions(&socket_path, {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::Permissions::from_mode(0o600)
                });
                crate::dbg_log!("[lock-coord] socket bound OK");
                l
            }
            Err(e) => {
                eprintln!("[lock-coord] bind failed: {}", e);
                Self::kill_all(&children);
                std::process::exit(1);
            }
        };
        listener.set_nonblocking(true).ok();

        // Initial spawn
        let outputs = Self::list_outputs();
        if outputs.is_empty() {
            crate::dbg_log!("[lock-coord] no outputs — spawning single instance");
            *primary_output.lock().unwrap() = Some(String::new());
            Self::spawn_child("", &socket_path, &children, true);
        } else {
            crate::dbg_log!(
                "[lock-coord] spawning {} children for {:?}",
                outputs.len(),
                outputs
            );
            for (idx, output) in outputs.iter().enumerate() {
                let is_primary = idx == 0;
                if is_primary {
                    *primary_output.lock().unwrap() = Some(output.clone());
                }
                crate::dbg_log!(
                    "[lock-coord] spawning child for output={:?} primary={}",
                    output,
                    is_primary
                );
                Self::spawn_child(output, &socket_path, &children, is_primary);
            }
        }

        // Children are already spawned above, so a runtime failure has to take
        // them down with it — same as the bind and listener-failure arms.
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("[lock-coord] runtime: {}", e);
                Self::kill_all(&children);
                std::process::exit(1);
            }
        };
        rt.block_on(async move {
            let listener = match tokio::net::UnixListener::from_std(listener) {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("[lock-coord] tokio listener: {}", e);
                    Self::kill_all(&children);
                    std::process::exit(1);
                }
            };

            let (event_tx, mut event_rx) = tokio::sync::mpsc::channel::<(usize, LockIpc)>(256);
            let mut peers: Vec<Peer> = Vec::new();
            let mut buffer = String::new();
            let mut next_id: usize = 1;
            // Rate-limit Submit to mitigate PAM/sudo account-lockout DoS.
            let mut last_failed_submit: Option<std::time::Instant> = None;
            let mut fail_streak: u32 = 0;

            // Hotplug watcher
            let children_watch = children.clone();
            let socket_watch = socket_path.clone();
            let primary_output_watch = primary_output.clone();
            tokio::spawn(async move {
                // sway has a native output event stream. Other compositors
                // (Hyprland, niri, dwl/mango, …) go straight to polling, and
                // the stream path falls back to polling if it cannot start or
                // dies mid-lock.
                if crate::libraries::compositor::detect()
                    != crate::libraries::compositor::Compositor::Sway
                {
                    watch_outputs_poll(children_watch, socket_watch, primary_output_watch).await;
                    return;
                }
                let mut cmd = match tokio::process::Command::new("swaymsg")
                    .args(["-t", "subscribe", "-m", r#"["output"]"#])
                    .envs(crate::libraries::compositor::session_env())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!(
                            "[lock-coord] output stream unavailable ({}); polling instead",
                            e
                        );
                        watch_outputs_poll(children_watch, socket_watch, primary_output_watch)
                            .await;
                        return;
                    }
                };
                let Some(out) = cmd.stdout.take() else {
                    watch_outputs_poll(children_watch, socket_watch, primary_output_watch).await;
                    return;
                };
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                        continue;
                    };
                    let change = v.get("change").and_then(|c| c.as_str()).unwrap_or("");
                    let output = v.get("output").and_then(|o| o.as_str()).unwrap_or("").to_string();
                    match change {
                        "added" => {
                            tokio::time::sleep(Duration::from_millis(300)).await;
                            let is_primary = {
                                let mut po = primary_output_watch.lock().unwrap();
                                if po.as_deref() == Some(output.as_str()) {
                                    *po = None;
                                    true
                                } else if po.is_none() {
                                    *po = Some(output.clone());
                                    true
                                } else {
                                    false
                                }
                            };
                            if let Ok(mut map) = children_watch.lock() {
                                if let Some(mut old) = map.remove(&output) {
                                    eprintln!(
                                        "[lock-coord] hotplug: replacing child for {:?}",
                                        output
                                    );
                                    let _ = old.kill();
                                    let _ = old.wait();
                                }
                            }
                            Self::spawn_child(&output, &socket_watch, &children_watch, is_primary);
                        }
                        "removed" => {
                            // Do NOT kill the child. On TTY switch, sway
                            // may emit "removed" for temporarily unavailable
                            // outputs; keeping the child alive as a blocker
                            // avoids an unlocked-screen window.
                            eprintln!(
                                "[lock-coord] hotplug: output removed: {:?} (child kept as blocker)",
                                output
                            );
                        }
                        _ => {}
                    }
                }
            });


            // ── TTY return watcher ──
            // When switching to another VT and back, sway drops the layer
            // surfaces held by lockscreen children without sending Closed.
            // Respawn primary-first on return-to-desktop so sway gets fresh
            // surfaces with only one Exclusive keyboard grab.
            let children_tty = children.clone();
            let socket_tty = socket_path.clone();
            let primary_tty = primary_output.clone();
            tokio::spawn(async move {
                let read_tty = || {
                    std::fs::read_to_string("/sys/class/tty/tty0/active")
                        .ok()
                        .map(|s| s.trim().to_string())
                };
                let desktop_tty = match read_tty() {
                    Some(v) => v,
                    None => {
                        eprintln!(
                            "[lock-coord] TTY watcher disabled: \
                             /sys/class/tty/tty0/active unreadable"
                        );
                        return;
                    }
                };
                crate::dbg_log!(
                    "[lock-coord] TTY watcher active (desktop_tty={:?})",
                    desktop_tty
                );
                let mut last_tty = Some(desktop_tty.clone());
                loop {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    let now_tty = read_tty();
                    if now_tty == last_tty {
                        continue;
                    }
                    // Transition: only act on return-to-desktop.
                    if now_tty.as_deref() == Some(desktop_tty.as_str())
                        && last_tty.as_deref() != Some(desktop_tty.as_str())
                    {
                        eprintln!(
                            "[lock-coord] TTY return to desktop (from {:?}): respawning",
                            last_tty
                        );
                        let current_primary: Option<String> =
                            primary_tty.lock().ok().and_then(|g| g.clone());
                        let mut outputs: Vec<(String, bool)> = Vec::new();
                        if let Ok(mut g) = children_tty.lock() {
                            for (output, mut child) in g.drain() {
                                let _ = child.kill();
                                let _ = child.wait();
                                let is_primary =
                                    current_primary.as_deref() == Some(output.as_str());
                                outputs.push((output, is_primary));
                            }
                        }
                        // Primary first.
                        outputs.sort_by_key(|(_, is_primary)| !*is_primary);
                        // Let sway settle before spawning fresh surfaces.
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        for (idx, (output, is_primary)) in outputs.iter().enumerate() {
                            if idx > 0 {
                                tokio::time::sleep(Duration::from_millis(200)).await;
                            }
                            crate::dbg_log!(
                                "[lock-coord] TTY respawn: {:?} primary={}",
                                output, is_primary
                            );
                            Self::spawn_child(
                                output,
                                &socket_tty,
                                &children_tty,
                                *is_primary,
                            );
                        }
                    }
                    last_tty = now_tty;
                }
            });

            // ── Watchdog: respawn dead children ──
            let children_watchdog = children.clone();
            let socket_watchdog = socket_path.clone();
            let primary_output_watchdog = primary_output.clone();
            tokio::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_millis(200));
                interval.tick().await;
                loop {
                    interval.tick().await;
                    let mut dead: Vec<String> = Vec::new();
                    {
                        let mut map = children_watchdog.lock().unwrap();
                        for (output, child) in map.iter_mut() {
                            match child.try_wait() {
                                Ok(Some(status)) => {
                                    eprintln!(
                                        "[lock-coord] WATCHDOG: child output={:?} died: {:?}",
                                        output, status
                                    );
                                    dead.push(output.clone());
                                }
                                Ok(None) => {}
                                Err(e) => eprintln!(
                                    "[lock-coord] WATCHDOG: try_wait {:?} err: {}",
                                    output, e
                                ),
                            }
                        }
                        for output in &dead {
                            map.remove(output);
                        }
                    }
                    for output in dead {
                        let is_primary = primary_output_watchdog
                            .lock()
                            .unwrap()
                            .as_deref()
                            == Some(output.as_str());
                        eprintln!(
                            "[lock-coord] WATCHDOG: respawning {:?} primary={}",
                            output, is_primary
                        );
                        Self::spawn_child(
                            &output,
                            &socket_watchdog,
                            &children_watchdog,
                            is_primary,
                        );
                    }
                }
            });

            // ── Signal handlers ──
            // Ignore SIGUSR1/USR2/SIGHUP so session events don't kill the
            // coordinator and orphan lockscreen children.
            let children_sig = children.clone();
            let socket_path_sig = socket_path.clone();
            tokio::spawn(async move {
                use tokio::signal::unix::{signal, SignalKind};
                let Ok(mut usr1) = signal(SignalKind::user_defined1()) else { return; };
                let Ok(mut usr2) = signal(SignalKind::user_defined2()) else { return; };
                let Ok(mut hup)  = signal(SignalKind::hangup())      else { return; };
                let Ok(mut term) = signal(SignalKind::terminate())   else { return; };
                let Ok(mut intr) = signal(SignalKind::interrupt())   else { return; };
                loop {
                    tokio::select! {
                        _ = usr1.recv() => eprintln!("[lock-coord] SIGUSR1 ignored"),
                        _ = usr2.recv() => eprintln!("[lock-coord] SIGUSR2 ignored"),
                        _ = hup.recv()  => eprintln!("[lock-coord] SIGHUP ignored"),
                        _ = term.recv() => {
                            eprintln!("[lock-coord] SIGTERM received — shutting down cleanly");
                            shutdown_lockscreen_children(&children_sig, &socket_path_sig);
                            std::process::exit(0);
                        },
                        _ = intr.recv() => {
                            eprintln!("[lock-coord] SIGINT received — shutting down cleanly");
                            shutdown_lockscreen_children(&children_sig, &socket_path_sig);
                            std::process::exit(0);
                        },
                    }
                }
            });

            loop {
                tokio::select! {
                    Ok((stream, _)) = listener.accept() => {
                        let id = next_id;
                        next_id += 1;
                        let (reader, writer) = stream.into_split();
                        let tx = event_tx.clone();
                        tokio::spawn(async move {
                            let mut lines = BufReader::new(reader).lines();
                            while let Ok(Some(line)) = lines.next_line().await {
                                if let Ok(msg) = serde_json::from_str::<LockIpc>(&line) {
                                    if tx.send((id, msg)).await.is_err() { break; }
                                }
                            }
                        });
                        // Send current buffer immediately
                        let mut w = writer;
                        let msg = LockIpc::BufferUpdate(buffer.chars().count());
                        let _ = Self::write_msg(&mut w, &msg).await;
                        peers.push(Peer { id, writer: w });
                        crate::dbg_log!("[lock-coord] peer {} connected ({} total)", id, peers.len());
                    }

                    Some((peer_id, msg)) = event_rx.recv() => {
                        match msg {
                            LockIpc::Key(s) => {
                                // Cap buffer and per-message length.
                                const MAX_BUF: usize = 256;
                                const MAX_PER_KEY: usize = 64;
                                let room = MAX_BUF.saturating_sub(buffer.chars().count());
                                if room == 0 {
                                    eprintln!(
                                        "[lock-coord] buffer at cap ({}), ignoring Key",
                                        MAX_BUF
                                    );
                                } else {
                                    let take = MAX_PER_KEY.min(room);
                                    let added: usize =
                                        s.chars().take(take).map(|c| buffer.push(c)).count();
                                    if std::env::var_os("MBS_LOCK_DEBUG").is_some() {
                                        eprintln!(
                                            "[lock-coord] key from peer {}: +{} chars → len={}",
                                            peer_id,
                                            added,
                                            buffer.chars().count()
                                        );
                                    }
                                    let n = buffer.chars().count();
                                    Self::broadcast(&mut peers, &LockIpc::BufferUpdate(n)).await;
                                }
                            }
                            LockIpc::Backspace => {
                                buffer.pop();
                                let n = buffer.chars().count();
                                Self::broadcast(&mut peers, &LockIpc::BufferUpdate(n)).await;
                            }
                            LockIpc::Submit => {
                                // Exponential backoff (1s * 2^fail_streak, capped at 16s)
                                // limits rapid PAM/sudo auth spawns. Empty submissions are
                                // rejected before incrementing fail_streak.
                                let now = std::time::Instant::now();
                                let exponent = fail_streak.min(4);
                                let min_delay = Duration::from_millis(
                                    1000u64.saturating_mul(1u64 << exponent),
                                );
                                let too_soon = last_failed_submit
                                    .map(|prev| now.duration_since(prev) < min_delay)
                                    .unwrap_or(false);
                                if buffer.is_empty() {
                                    eprintln!("[lock-coord] ignoring empty Submit");
                                } else if too_soon {
                                    eprintln!(
                                        "[lock-coord] Submit rate-limited (fail_streak={}, min_delay={:?})",
                                        fail_streak, min_delay
                                    );
                                } else {
                                    eprintln!(
                                        "[lock-coord] submit from peer {} (len={})",
                                        peer_id, buffer.chars().count()
                                    );
                                    let ok = Self::authenticate(&buffer).await;
                                    if ok {
                                        eprintln!("[lock-coord] SUCCESS");
                                        Self::broadcast(&mut peers, &LockIpc::Success).await;
                                        tokio::time::sleep(Duration::from_millis(200)).await;
                                        Self::kill_all(&children);
                                        let _ = std::fs::remove_file(&socket_path);
                                        // std::process::exit skips Drop; zeroize explicitly.
                                        buffer.zeroize();
                                        std::process::exit(0);
                                    } else {
                                        fail_streak = fail_streak.saturating_add(1);
                                        last_failed_submit = Some(now);
                                        eprintln!(
                                            "[lock-coord] auth failed (fail_streak={})",
                                            fail_streak
                                        );
                                        // Zeroize before clear so password bytes aren't left in freed capacity.
                                        buffer.zeroize();
                                        buffer.clear();
                                        Self::broadcast(&mut peers, &LockIpc::Reset).await;
                                    }
                                }
                            }
                            _ => {}
                        }
                    }

                    else => break,
                }
            }
            std::process::exit(0);
        })
    }

    async fn write_msg(w: &mut OwnedWriteHalf, msg: &LockIpc) -> std::io::Result<()> {
        let mut line = serde_json::to_string(msg).unwrap_or_default();
        line.push('\n');
        w.write_all(line.as_bytes()).await
    }

    async fn broadcast(peers: &mut Vec<Peer>, msg: &LockIpc) {
        let mut dead = Vec::new();
        for (i, peer) in peers.iter_mut().enumerate() {
            if Self::write_msg(&mut peer.writer, msg).await.is_err() {
                dead.push(i);
            }
        }
        for i in dead.into_iter().rev() {
            let p = peers.remove(i);
            eprintln!("[lock-coord] peer {} removed", p.id);
        }
    }

    fn spawn_child(
        output: &str,
        socket_path: &PathBuf,
        children: &Arc<Mutex<HashMap<String, Child>>>,
        is_primary: bool,
    ) {
        if let Ok(map) = children.lock() {
            if map.contains_key(output) {
                return;
            }
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let mut cmd = Command::new(&exe);
        cmd.arg("--lockscreen-instance")
            .env("MBS_LOCK_SOCKET", socket_path)
            .env("MBS_LOCK_PRIMARY", if is_primary { "1" } else { "0" })
            .env("RUST_BACKTRACE", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        if !output.is_empty() {
            cmd.arg(output).env("MBS_LOCK_OUTPUT", output);
        }
        match cmd.spawn() {
            Ok(child) => {
                crate::dbg_log!(
                    "[lock-coord] spawned pid={} for output={:?}",
                    child.id(),
                    output
                );
                if let Ok(mut map) = children.lock() {
                    map.insert(output.to_string(), child);
                }
            }
            Err(e) => eprintln!("[lock-coord] spawn failed for {:?}: {}", output, e),
        }
    }

    fn kill_all(children: &Arc<Mutex<HashMap<String, Child>>>) {
        if let Ok(mut map) = children.lock() {
            for (_name, mut c) in map.drain() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }

    async fn authenticate(password: &str) -> bool {
        use tokio::io::AsyncWriteExt as _;
        let clean = password.trim();
        if clean.is_empty() {
            eprintln!("[lock-coord] auth: empty password");
            return false;
        }

        // ── Debug bypass: compile-time opt-in only ──
        #[cfg(feature = "lock-debug-bypass")]
        if let Ok(debug_pass) = std::env::var("MBS_LOCK_DEBUG_PASS") {
            if !debug_pass.is_empty() && debug_pass == clean {
                eprintln!("[lock-coord] DEBUG BYPASS (compile-time feature): matched");
                return true;
            }
        }

        if std::env::var_os("MBS_LOCK_DEBUG").is_some() {
            eprintln!(
                "[lock-coord] auth attempt: len={} sha256_prefix={}",
                clean.chars().count(),
                sha256_prefix(clean),
            );
        } else if crate::debug_enabled() {
            eprintln!("[lock-coord] auth attempt: len={}", clean.chars().count());
        }

        // Zeroizing overwrites the password bytes on drop, including on early returns.
        let pass_line = Zeroizing::new(format!("{}\n", clean));

        // ── Strategy 0: pamtester ──
        {
            let user = resolve_user();
            let pam_bin =
                find_bin("pamtester").unwrap_or_else(|| std::path::PathBuf::from("pamtester"));
            crate::dbg_log!("[lock-coord] trying pamtester login {} authenticate", user);
            match tokio::process::Command::new(&pam_bin)
                .args(["login", &user, "authenticate"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(mut c) => {
                    if let Some(mut stdin) = c.stdin.take() {
                        let _ = stdin.write_all(pass_line.as_bytes()).await;
                        drop(stdin);
                    }
                    match tokio::time::timeout(
                        std::time::Duration::from_secs(5),
                        c.wait_with_output(),
                    )
                    .await
                    {
                        Ok(Ok(out)) => {
                            let success = out.status.success();
                            let err = String::from_utf8_lossy(&out.stderr);
                            crate::dbg_log!(
                                "[lock-coord] pamtester exit={:?} success={} stderr={:?}",
                                out.status.code(),
                                success,
                                err.trim().chars().take(200).collect::<String>()
                            );
                            if success {
                                return true;
                            }
                        }
                        Ok(Err(e)) => eprintln!("[lock-coord] pamtester wait: {}", e),
                        Err(_) => eprintln!("[lock-coord] pamtester TIMEOUT"),
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    eprintln!("[lock-coord] pamtester not installed");
                }
                Err(e) => eprintln!("[lock-coord] pamtester spawn: {}", e),
            }
        }

        // ── Strategy 1: sudo -S -k -v, guarded by NOPASSWD check ──
        if sudo_is_nopasswd() {
            eprintln!("[lock-coord] sudo is NOPASSWD — refusing to use it as auth oracle");
        } else {
            let sudo_bin = find_bin("sudo").unwrap_or_else(|| std::path::PathBuf::from("sudo"));
            crate::dbg_log!("[lock-coord] trying sudo -v");
            match tokio::process::Command::new(&sudo_bin)
                .args(["-S", "-k", "-v"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(mut c) => {
                    if let Some(mut stdin) = c.stdin.take() {
                        let _ = stdin.write_all(pass_line.as_bytes()).await;
                        drop(stdin);
                    }
                    match tokio::time::timeout(
                        std::time::Duration::from_secs(5),
                        c.wait_with_output(),
                    )
                    .await
                    {
                        Ok(Ok(out)) => {
                            let success = out.status.success();
                            let stderr = String::from_utf8_lossy(&out.stderr);
                            crate::dbg_log!(
                                "[lock-coord] sudo -v exit={:?} success={} stderr={:?}",
                                out.status.code(),
                                success,
                                stderr.trim().chars().take(200).collect::<String>()
                            );
                            if success {
                                return true;
                            }
                        }
                        Ok(Err(e)) => eprintln!("[lock-coord] sudo wait: {}", e),
                        Err(_) => eprintln!("[lock-coord] sudo TIMEOUT"),
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    eprintln!("[lock-coord] sudo not installed");
                }
                Err(e) => eprintln!("[lock-coord] sudo spawn: {}", e),
            }
        }

        eprintln!("[lock-coord] ALL AUTH STRATEGIES FAILED");
        false
    }

    fn list_outputs() -> Vec<String> {
        crate::libraries::compositor::list_outputs()
            .into_iter()
            .filter(|o| o.active)
            .map(|o| o.name)
            .collect()
    }
}

/// Universal output hotplug fallback: diff the compositor's output list.
///
/// Used on compositors without a sway-style event stream, and as a takeover
/// when that stream cannot be started or ends. Children of vanished outputs
/// are kept alive as blockers (no unlocked gap); when the output comes back
/// its child is replaced with a fresh surface, matching the event path.
async fn watch_outputs_poll(
    children: Arc<Mutex<HashMap<String, Child>>>,
    socket_path: PathBuf,
    primary_output: Arc<Mutex<Option<String>>>,
) {
    let mut known: Vec<String> = children
        .lock()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let now: Vec<String> = crate::libraries::compositor::list_outputs()
            .into_iter()
            .filter(|o| o.active)
            .map(|o| o.name)
            .collect();
        if now.is_empty() {
            // Query failed (compositor restarting, no output tool installed).
            // An empty list does not mean every output was removed.
            continue;
        }
        // Forget outputs that vanished so a replug rebuilds their surface.
        known.retain(|o| now.iter().any(|n| n == o));
        let added: Vec<String> = now.into_iter().filter(|o| !known.contains(o)).collect();
        for output in added {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let is_primary = {
                let mut po = primary_output.lock().unwrap();
                if po.as_deref() == Some(output.as_str()) {
                    *po = None;
                    true
                } else if po.is_none() {
                    *po = Some(output.clone());
                    true
                } else {
                    false
                }
            };
            if let Ok(mut map) = children.lock() {
                if let Some(mut old) = map.remove(&output) {
                    eprintln!("[lock-coord] hotplug: replacing child for {:?}", output);
                    let _ = old.kill();
                    let _ = old.wait();
                }
            }
            LockCoordinator::spawn_child(&output, &socket_path, &children, is_primary);
            known.push(output);
        }
    }
}
