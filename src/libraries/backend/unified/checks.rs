//! Crate-based "unified" system checks — no shell subprocess for the common
//! cases. Each item check uses an async function that talks to /proc, sockets,
//! D-Bus, or std::fs directly. Only the escape-hatch `Command` variants shell
//! out, and those are opt-in.

use crate::libraries::config::settings::{
    BarDisplay, ReadoutSeverity, ReadoutTrigger, UnifiedButton, UnifiedCheck, UnifiedEventRule,
    UnifiedItem, UnifiedToggle,
};
use crate::libraries::util::truncate_chars;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::timeout;

#[derive(Debug, Clone)]
pub struct UnifiedButtonStatus {
    pub button_idx: usize,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct UnifiedItemStatus {
    pub name: String,
    pub is_ok: bool,
    pub message: String,
    pub override_top_bar: bool,
    pub buttons: Vec<UnifiedButtonStatus>,
    pub bar_display: BarDisplay,
    pub bar_readout: Option<(String, ReadoutSeverity)>,
}

pub fn effective_buttons(item: &UnifiedItem) -> Vec<UnifiedButton> {
    if !item.buttons.is_empty() {
        return item.buttons.clone();
    }
    let mut out = Vec::new();
    if let Some(ref toggle) = item.toggle {
        let cmd = match toggle {
            UnifiedToggle::Command { command } => command.clone(),
            UnifiedToggle::Systemctl { action, unit } => {
                format!("systemctl {} {}", action, unit)
            }
            UnifiedToggle::Podman { action, container } => {
                format!("podman {} {}", action, container)
            }
            UnifiedToggle::Docker { action, container } => {
                format!("docker {} {}", action, container)
            }
        };
        out.push(UnifiedButton {
            label: item
                .toggle_label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Run")
                .to_string(),
            command: cmd,
            else_command: None,
        });
    }
    if let Some(open) = item
        .open_cmd
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        out.push(UnifiedButton {
            label: "Open".to_string(),
            command: open.to_string(),
            else_command: None,
        });
    }
    out
}

pub fn resolve_button_label(raw: &str, is_ok: bool) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return Some("Run".to_string());
    }
    if let Some((on_lbl, off_lbl)) = s.split_once('|') {
        let chosen = if is_ok { on_lbl.trim() } else { off_lbl.trim() };
        if chosen.is_empty() {
            return None;
        }
        return Some(chosen.to_string());
    }
    Some(s.to_string())
}

pub fn format_readout_template(template: &str, name: &str, output: &str) -> String {
    let trimmed_tpl = template.trim();
    if trimmed_tpl.is_empty() {
        return if output.trim().is_empty() {
            name.to_string()
        } else {
            format!("{}: {}", name, output.trim())
        };
    }
    trimmed_tpl
        .replace("{name}", name)
        .replace("{output}", output.trim())
        .trim()
        .to_string()
}

async fn match_event_rule(
    rule: &UnifiedEventRule,
    item_name: &str,
    is_ok: bool,
    message: &str,
) -> Option<(String, ReadoutSeverity)> {
    let cond = rule.condition.trim();
    match rule.trigger {
        ReadoutTrigger::Command => {
            if cond.is_empty() {
                return None;
            }
            let (cond_ok, cond_out, _) = run_shell_check(cond).await;
            if cond_ok {
                let out = if cond_out.is_empty() {
                    message
                } else {
                    cond_out.as_str()
                };
                Some((
                    format_readout_template(&rule.readout, item_name, out),
                    rule.severity,
                ))
            } else {
                None
            }
        }
        ReadoutTrigger::WhenOk => {
            let text_ok =
                cond.is_empty() || crate::libraries::util::contains_ignore_case(message, cond);
            if is_ok && text_ok {
                Some((
                    format_readout_template(&rule.readout, item_name, message),
                    rule.severity,
                ))
            } else {
                None
            }
        }
        ReadoutTrigger::WhenFail => {
            let text_ok =
                cond.is_empty() || crate::libraries::util::contains_ignore_case(message, cond);
            if !is_ok && text_ok {
                Some((
                    format_readout_template(&rule.readout, item_name, message),
                    rule.severity,
                ))
            } else {
                None
            }
        }
        ReadoutTrigger::OutputContains => {
            if !cond.is_empty() && crate::libraries::util::contains_ignore_case(message, cond) {
                Some((
                    format_readout_template(&rule.readout, item_name, message),
                    rule.severity,
                ))
            } else {
                None
            }
        }
    }
}

pub async fn check_unified_items(items: &[UnifiedItem]) -> Vec<UnifiedItemStatus> {
    let ctx = std::sync::Arc::new(CheckCtx::new());
    let mut set = tokio::task::JoinSet::new();
    for (idx, item) in items.iter().enumerate() {
        let item = item.clone();
        let ctx = ctx.clone();
        set.spawn(async move { (idx, check_one(&item, &ctx).await) });
    }
    let mut slots: Vec<Option<UnifiedItemStatus>> = (0..items.len()).map(|_| None).collect();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((idx, status)) => slots[idx] = Some(status),
            Err(e) => eprintln!("[unified-check] task failed: {e}"),
        }
    }
    slots.into_iter().flatten().collect()
}

async fn check_one(item: &UnifiedItem, ctx: &CheckCtx) -> UnifiedItemStatus {
    let (is_ok, message, override_top_bar) = check_item(&item.check, ctx).await;
    let buttons = effective_buttons(item)
        .iter()
        .enumerate()
        .filter_map(|(button_idx, btn)| {
            resolve_button_label(&btn.label, is_ok)
                .map(|label| UnifiedButtonStatus { button_idx, label })
        })
        .collect();
    let mut bar_readout = None;
    if item.bar_display != BarDisplay::Off {
        for rule in &item.event_rules {
            if let Some(matched) = match_event_rule(rule, &item.name, is_ok, &message).await {
                bar_readout = Some(matched);
                break;
            }
        }
    }
    UnifiedItemStatus {
        name: item.name.clone(),
        is_ok,
        message,
        override_top_bar,
        buttons,
        bar_display: item.bar_display,
        bar_readout,
    }
}

async fn check_item(check: &UnifiedCheck, ctx: &CheckCtx) -> (bool, String, bool) {
    let (ok, msg) = match check {
        UnifiedCheck::Process { name } => {
            let ok = ctx.proc_names().contains(name);
            (
                ok,
                if ok {
                    String::new()
                } else {
                    format!("{} not running", name)
                },
            )
        }
        UnifiedCheck::PortOpen { port } => {
            let ok = port_open(*port).await;
            (
                ok,
                if ok {
                    String::new()
                } else {
                    format!("port {} closed", port)
                },
            )
        }
        UnifiedCheck::SystemdActive { unit } => match systemd_state(unit).await {
            Ok(state) => {
                let ok = state == "active";
                (ok, if ok { String::new() } else { state })
            }
            Err(e) => (false, truncate_chars(&e, 40)),
        },
        UnifiedCheck::SystemdInactive { unit } => match systemd_state(unit).await {
            Ok(state) => {
                let ok = state == "inactive" || state == "failed";
                (ok, if ok { String::new() } else { state })
            }
            Err(e) => (false, truncate_chars(&e, 40)),
        },
        UnifiedCheck::File { path } => {
            let ok = std::path::Path::new(path).is_file();
            (
                ok,
                if ok {
                    String::new()
                } else {
                    format!("missing: {}", path)
                },
            )
        }
        UnifiedCheck::Directory { path } => {
            let ok = std::path::Path::new(path).is_dir();
            (
                ok,
                if ok {
                    String::new()
                } else {
                    format!("no dir: {}", path)
                },
            )
        }
        UnifiedCheck::Mounted { path } => {
            let ok = is_mounted(ctx.mounts.as_deref().unwrap_or(""), path);
            (
                ok,
                if ok {
                    "mounted".to_string()
                } else {
                    "unmounted".to_string()
                },
            )
        }
        UnifiedCheck::Command { command } => return run_shell_check(command).await,
    };
    (ok, msg, true)
}

pub async fn trigger_button(item: &UnifiedItem, button_idx: usize) -> Result<(), String> {
    if item.buttons.is_empty() {
        if button_idx == 0 && item.toggle.is_some() {
            return toggle_item(item).await;
        }
        let open_idx = if item.toggle.is_some() { 1 } else { 0 };
        if button_idx == open_idx
            && item
                .open_cmd
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
        {
            return open_item(item).await;
        }
        return Err("button out of range".into());
    }

    let Some(btn) = item.buttons.get(button_idx) else {
        return Err("button out of range".into());
    };

    let else_trimmed = btn
        .else_command
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let chosen = if let Some(else_cmd) = else_trimmed {
        let (is_ok, _, _) = check_item(&item.check, &CheckCtx::new()).await;
        if is_ok {
            btn.command.trim()
        } else {
            else_cmd
        }
    } else {
        btn.command.trim()
    };

    run_command_target(chosen).await
}

/// Run a button command. A directory opens in the file manager, a missing
/// path is an error, anything else goes to the shell.
pub async fn run_command_target(chosen: &str) -> Result<(), String> {
    if chosen.is_empty() {
        return Ok(());
    }
    if chosen.starts_with('/') || chosen == "~" || chosen.starts_with("~/") {
        let expanded = crate::libraries::util::expand_tilde(chosen)
            .to_string_lossy()
            .into_owned();
        let p = std::path::Path::new(&expanded);
        if p.is_dir() {
            return open_path_target(chosen);
        }
        if !p.exists() && !chosen.contains(char::is_whitespace) {
            return Err(format!("not found: {}", expanded));
        }
    }
    run_shell_toggle(chosen).await
}

pub fn open_path_target(raw: &str) -> Result<(), String> {
    let expanded = crate::libraries::util::expand_tilde(raw)
        .to_string_lossy()
        .into_owned();
    if !std::path::Path::new(&expanded).exists() {
        return Err(format!("not found: {}", expanded));
    }
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(&expanded)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    crate::libraries::process::spawn_and_reap(&mut cmd)
        .map_err(|e| format!("xdg-open failed: {e}"))?;
    Ok(())
}

pub async fn open_item(item: &UnifiedItem) -> Result<(), String> {
    let Some(raw) = item
        .open_cmd
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Err("no open path or command".into());
    };
    if raw.starts_with('/') || raw == "~" || raw.starts_with("~/") {
        return open_path_target(raw);
    }
    run_shell_toggle(raw).await
}

pub async fn toggle_item(item: &UnifiedItem) -> Result<(), String> {
    let Some(toggle) = &item.toggle else {
        return Err("no toggle".into());
    };
    match toggle {
        UnifiedToggle::Systemctl { action, unit } => {
            let method = match action.as_str() {
                "start" => "StartUnit",
                "stop" => "StopUnit",
                "restart" => "RestartUnit",
                "reload" => "ReloadUnit",
                _ => return Err(format!("unknown action: {}", action)),
            };
            let conn = zbus::Connection::system()
                .await
                .map_err(|e| e.to_string())?;
            let mgr = zbus::Proxy::new(
                &conn,
                "org.freedesktop.systemd1",
                "/org/freedesktop/systemd1",
                "org.freedesktop.systemd1.Manager",
            )
            .await
            .map_err(|e| e.to_string())?;
            mgr.call_method(method, &(unit.as_str(), "replace"))
                .await
                .map_err(|e| e.to_string())?;
            Ok(())
        }
        UnifiedToggle::Podman { action, container } => {
            let status = tokio::process::Command::new("podman")
                .args([action.as_str(), container.as_str()])
                .status()
                .await
                .map_err(|e| e.to_string())?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("podman {} failed", action))
            }
        }
        UnifiedToggle::Docker { action, container } => {
            let status = tokio::process::Command::new("docker")
                .args([action.as_str(), container.as_str()])
                .status()
                .await
                .map_err(|e| e.to_string())?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("docker {} failed", action))
            }
        }
        UnifiedToggle::Command { command } => run_shell_toggle(command).await,
    }
}

async fn run_shell_check(command: &str) -> (bool, String, bool) {
    let mut cmd = crate::libraries::process::shell_command(command);

    match timeout(Duration::from_secs(3), cmd.output()).await {
        Ok(Ok(o)) => {
            let ok = o.status.success();
            let out_str = String::from_utf8_lossy(&o.stdout);
            let first_out = out_str.lines().map(str::trim).find(|l| !l.is_empty());
            if let Some(line) = first_out {
                let (display, override_top_bar) = if ok {
                    let lower = line.to_ascii_lowercase();
                    let stripped = if lower.starts_with("tooltip:") {
                        Some(&line["tooltip:".len()..])
                    } else if lower.starts_with("info:") {
                        Some(&line["info:".len()..])
                    } else {
                        None
                    };
                    match stripped {
                        Some(rest) => (rest.trim(), false),
                        None => (line, true),
                    }
                } else {
                    (line, true)
                };
                return (ok, truncate_chars(display, 64), override_top_bar);
            }
            if !ok {
                let err_str = String::from_utf8_lossy(&o.stderr);
                let first_err = err_str.lines().map(str::trim).find(|l| !l.is_empty());
                return (
                    false,
                    first_err.map(|l| truncate_chars(l, 24)).unwrap_or_default(),
                    true,
                );
            }
            (true, String::new(), true)
        }
        Ok(Err(e)) => (false, truncate_chars(&e.to_string(), 24), true),
        Err(_) => (false, "check timed out".to_string(), true),
    }
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn ensure_sudo_askpass_env() -> Option<(std::path::PathBuf, std::path::PathBuf, std::path::PathBuf)>
{
    use std::os::unix::fs::PermissionsExt as _;
    let bin_dir = crate::libraries::process::mbs_subdir("mbs-bin");
    let askpass_path = bin_dir.join("askpass");
    let sudo_path = bin_dir.join("sudo");
    let exe = crate::libraries::process::resolve_exe();
    let tmp_dir = crate::libraries::process::mbs_tmp_dir();

    let mut askpass_script = String::from("#!/bin/sh\n");
    for var in [
        "HOME",
        "USER",
        "XDG_RUNTIME_DIR",
        "WAYLAND_DISPLAY",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_DATA_DIRS",
        "DBUS_SESSION_BUS_ADDRESS",
        "LD_LIBRARY_PATH",
        "VK_ICD_FILENAMES",
        "LIBGL_DRIVERS_PATH",
    ] {
        if let Ok(val) = std::env::var(var) {
            if !val.is_empty() {
                askpass_script.push_str(&format!("export {}={}\n", var, sh_quote(&val)));
            }
        }
    }
    askpass_script.push_str(&format!(
        "TMPDIR={}\nmkdir -p \"$TMPDIR\"\nLOCK=\"$TMPDIR/askpass-active-$$\"\nOUT=\"$TMPDIR/askpass-out-$$\"\ntrap 'rm -f \"$LOCK\" \"$OUT\"' EXIT\n: > \"$LOCK\"\n{} --askpass-out \"$OUT\" \"$*\" 1>&2 || exit 1\nrm -f \"$LOCK\"\ncat \"$OUT\"\n",
        sh_quote(&tmp_dir.to_string_lossy()),
        sh_quote(&exe.to_string_lossy()),
    ));

    let sudo_script = concat!(
        "#!/bin/sh\n",
        "REAL_SUDO=/run/wrappers/bin/sudo\n",
        "[ -x \"$REAL_SUDO\" ] || REAL_SUDO=/usr/bin/sudo\n",
        "[ -x \"$REAL_SUDO\" ] || REAL_SUDO=/bin/sudo\n",
        "for arg in \"$@\"; do\n",
        "    case \"$arg\" in\n",
        "        -n|--non-interactive|-A|--askpass) exec \"$REAL_SUDO\" \"$@\" ;;\n",
        "    esac\n",
        "done\n",
        "exec \"$REAL_SUDO\" -A \"$@\"\n"
    );

    crate::libraries::process::private_write_file(&askpass_path, askpass_script.as_bytes()).ok()?;
    std::fs::set_permissions(&askpass_path, std::fs::Permissions::from_mode(0o700)).ok()?;
    crate::libraries::process::private_write_file(&sudo_path, sudo_script.as_bytes()).ok()?;
    std::fs::set_permissions(&sudo_path, std::fs::Permissions::from_mode(0o700)).ok()?;
    Some((bin_dir, askpass_path, exe))
}

fn askpass_popup_active() -> bool {
    let dir = crate::libraries::process::mbs_tmp_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        e.file_name()
            .to_str()
            .is_some_and(|n| n.starts_with("askpass-active-"))
    })
}

pub async fn run_shell_toggle(command: &str) -> Result<(), String> {
    use std::process::Stdio;
    use tokio::io::AsyncReadExt as _;

    let base_path = crate::libraries::process::augmented_path();

    let mut cmd = crate::libraries::process::shell_command(command);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    if let Some((bin_dir, askpass_path, exe)) = ensure_sudo_askpass_env() {
        cmd.env("PATH", format!("{}:{}", bin_dir.display(), base_path))
            .env("SUDO_ASKPASS", &askpass_path)
            .env("MBS_ASKPASS_EXE", &exe);
    } else {
        cmd.env("PATH", base_path);
    }

    eprintln!("[unified-toggle] sh -c {:?}", command);
    let mut child = cmd.spawn().map_err(|e| format!("spawn failed: {e}"))?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    // Drain both pipes while the child runs, or a command that prints more
    // than the pipe buffer would block forever before exiting.
    let out_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stdout_pipe.take() {
            let _ = pipe.read_to_end(&mut buf).await;
        }
        buf
    });
    let err_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stderr_pipe.take() {
            let _ = pipe.read_to_end(&mut buf).await;
        }
        buf
    });

    let started = std::time::Instant::now();
    let mut post_auth_ms = 0u64;
    let mut saw_askpass = false;
    let mut timed_out = false;
    let status_opt = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if started.elapsed() > Duration::from_secs(120) {
                    timed_out = true;
                    break None;
                }
                if askpass_popup_active() {
                    saw_askpass = true;
                    post_auth_ms = 0;
                } else {
                    post_auth_ms += 100;
                    // Only AFTER an askpass popup was seen may the shell be
                    // left behind (a detached privileged command). A plain
                    // long command is never reported as success early.
                    if saw_askpass && post_auth_ms >= 4000 {
                        break None;
                    }
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(e) => return Err(format!("wait failed: {e}")),
        }
    };

    if let Some(status) = status_opt {
        let out_buf = timeout(Duration::from_secs(1), out_task)
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or_default();
        let err_buf = timeout(Duration::from_secs(1), err_task)
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or_default();
        let out_msg = String::from_utf8_lossy(&out_buf).trim().to_string();
        let err_msg = String::from_utf8_lossy(&err_buf).trim().to_string();
        eprintln!(
            "[unified-toggle] exit={:?} stdout={:?} stderr={:?}",
            status.code(),
            out_msg,
            err_msg
        );
        if status.success() {
            Ok(())
        } else if !err_msg.is_empty() {
            Err(truncate_chars(&err_msg, 120))
        } else if !out_msg.is_empty() {
            Err(truncate_chars(&out_msg, 120))
        } else {
            Err(format!("exit code {:?}", status.code()))
        }
    } else if timed_out {
        let _ = child.kill().await;
        let _ = child.wait().await;
        out_task.abort();
        err_task.abort();
        Err("command timed out".to_string())
    } else {
        // Askpass finished and the privileged command is still running in
        // the background; keep reaping it without blocking the toggle.
        out_task.abort();
        err_task.abort();
        tokio::spawn(async move {
            let _ = child.wait().await;
        });
        Ok(())
    }
}

struct CheckCtx {
    proc_names: std::sync::OnceLock<std::collections::HashSet<String>>,
    mounts: Option<String>,
}

impl CheckCtx {
    fn new() -> Self {
        Self {
            proc_names: std::sync::OnceLock::new(),
            mounts: std::fs::read_to_string("/proc/mounts").ok(),
        }
    }

    fn proc_names(&self) -> &std::collections::HashSet<String> {
        self.proc_names.get_or_init(scan_proc_names)
    }
}

fn scan_proc_names() -> std::collections::HashSet<String> {
    let mut set = std::collections::HashSet::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return set;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str() else {
            continue;
        };
        if !pid.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(comm) = std::fs::read_to_string(format!("/proc/{}/comm", pid)) {
            let comm = comm.trim();
            if !comm.is_empty() {
                set.insert(comm.to_string());
            }
        }
        // /proc/<pid>/comm is cut at 15 bytes. Also record argv[0] and its
        // basename from cmdline so longer process names still match.
        if let Ok(cmdline) = std::fs::read(format!("/proc/{}/cmdline", pid)) {
            if let Some(argv0) = cmdline.split(|b| *b == 0).next() {
                if !argv0.is_empty() {
                    let argv0 = String::from_utf8_lossy(argv0);
                    set.insert(argv0.to_string());
                    if let Some(base) = std::path::Path::new(argv0.as_ref())
                        .file_name()
                        .and_then(|n| n.to_str())
                    {
                        set.insert(base.to_string());
                    }
                }
            }
        }
    }
    set
}

async fn port_open(port: u16) -> bool {
    let addr = format!("127.0.0.1:{}", port);
    timeout(Duration::from_millis(500), TcpStream::connect(&addr))
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
}

static SYSTEM_BUS: tokio::sync::OnceCell<zbus::Connection> = tokio::sync::OnceCell::const_new();

async fn systemd_conn() -> Result<&'static zbus::Connection, String> {
    SYSTEM_BUS
        .get_or_try_init(zbus::Connection::system)
        .await
        .map_err(|e| e.to_string())
}

async fn systemd_state(unit: &str) -> Result<String, String> {
    let conn = systemd_conn().await?;
    let mgr = zbus::Proxy::new(
        conn,
        "org.freedesktop.systemd1",
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
    )
    .await
    .map_err(|e| e.to_string())?;

    let reply = mgr
        .call_method("GetUnit", &(unit,))
        .await
        .map_err(|e| e.to_string())?;
    let unit_path: zbus::zvariant::OwnedObjectPath =
        reply.body().deserialize().map_err(|e| format!("{:?}", e))?;

    let unit_proxy = zbus::Proxy::new(
        conn,
        "org.freedesktop.systemd1",
        unit_path.as_str(),
        "org.freedesktop.systemd1.Unit",
    )
    .await
    .map_err(|e| e.to_string())?;

    let state: String = unit_proxy
        .get_property("ActiveState")
        .await
        .map_err(|e| e.to_string())?;
    Ok(state)
}

fn normalize_mount_path(p: &str) -> &str {
    let t = p.trim();
    if t == "/" {
        "/"
    } else {
        t.trim_end_matches('/')
    }
}

fn is_mounted(mounts: &str, path: &str) -> bool {
    let target = normalize_mount_path(path);
    mounts
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some(target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_button_label_branches_and_hides_empty_side() {
        assert_eq!(
            resolve_button_label("Umount|Mount", true).as_deref(),
            Some("Umount")
        );
        assert_eq!(
            resolve_button_label("Umount|Mount", false).as_deref(),
            Some("Mount")
        );
        assert_eq!(resolve_button_label("Open|", true).as_deref(), Some("Open"));
        assert_eq!(resolve_button_label("Open|", false), None);
        assert_eq!(
            resolve_button_label("Reload", false).as_deref(),
            Some("Reload")
        );
        assert_eq!(resolve_button_label("", true).as_deref(), Some("Run"));
    }

    #[test]
    fn format_readout_template_substitutes_name_and_output() {
        assert_eq!(
            format_readout_template("{name}: {output}", "Borg", "42%"),
            "Borg: 42%"
        );
        assert_eq!(
            format_readout_template("Borg Backing Up", "Borg", ""),
            "Borg Backing Up"
        );
        assert_eq!(format_readout_template("", "Borg", "Idle"), "Borg: Idle");
        assert_eq!(format_readout_template("", "Borg", ""), "Borg");
    }
}
