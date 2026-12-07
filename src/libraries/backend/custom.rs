use crate::libraries::config::settings::{
    CustomExecMode, CustomModuleDef, ReadoutSeverity, UnifiedButton,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Default)]
pub struct CustomModuleStatus {
    pub bar_text: String,
    pub tooltip_text: String,
    pub severity: ReadoutSeverity,
    pub ok: bool,
}

#[derive(Deserialize)]
struct WaybarJson {
    text: Option<String>,
    tooltip: Option<String>,
    class: Option<String>,
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect()
    }
}

use crate::libraries::process::augmented_path;

pub fn parse_module_line(raw: &str, json_output: bool, exit_ok: bool) -> CustomModuleStatus {
    let trimmed = raw.trim();
    if json_output && trimmed.starts_with('{') {
        if let Ok(parsed) = serde_json::from_str::<WaybarJson>(trimmed) {
            let sev = match parsed
                .class
                .as_deref()
                .unwrap_or("")
                .to_lowercase()
                .as_str()
            {
                "danger" | "critical" | "error" => ReadoutSeverity::Danger,
                "warning" | "warn" => ReadoutSeverity::Warning,
                "success" | "ok" | "good" => ReadoutSeverity::Success,
                _ => ReadoutSeverity::Normal,
            };
            return CustomModuleStatus {
                bar_text: truncate_chars(&parsed.text.unwrap_or_default(), 128),
                tooltip_text: truncate_chars(&parsed.tooltip.unwrap_or_default(), 16_384),
                severity: sev,
                ok: exit_ok,
            };
        }
    }
    CustomModuleStatus {
        bar_text: truncate_chars(trimmed, 128),
        tooltip_text: String::new(),
        severity: if exit_ok {
            ReadoutSeverity::Normal
        } else {
            ReadoutSeverity::Danger
        },
        ok: exit_ok,
    }
}

pub async fn run_poll_command(def: &CustomModuleDef) -> CustomModuleStatus {
    let cmd_str = def.exec.trim();
    if cmd_str.is_empty() {
        return CustomModuleStatus {
            bar_text: def.name.clone(),
            ok: true,
            ..Default::default()
        };
    }

    let mut cmd = tokio::process::Command::new("sh");
    cmd.args(["-c", cmd_str])
        .env("PATH", augmented_path())
        .stdin(Stdio::null());

    match tokio::time::timeout(Duration::from_secs(3), cmd.output()).await {
        Ok(Ok(out)) => {
            let ok = out.status.success();
            let stdout = String::from_utf8_lossy(&out.stdout);
            if def.json_output {
                parse_module_line(&stdout, true, ok)
            } else {
                let first = stdout.lines().next().unwrap_or("");
                let mut st = parse_module_line(first, false, ok);
                st.tooltip_text = truncate_chars(stdout.trim(), 16_384);
                st
            }
        }
        Ok(Err(e)) => CustomModuleStatus {
            bar_text: truncate_chars(&e.to_string(), 32),
            severity: ReadoutSeverity::Danger,
            ok: false,
            ..Default::default()
        },
        Err(_) => CustomModuleStatus {
            bar_text: "timeout".into(),
            severity: ReadoutSeverity::Warning,
            ok: false,
            ..Default::default()
        },
    }
}

pub async fn run_command_capture(cmd_str: &str, input: Option<&str>) -> Result<String, String> {
    let trimmed = cmd_str.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let mut cmd = tokio::process::Command::new("sh");
    cmd.args(["-c", trimmed, "--", input.unwrap_or("")])
        .env("PATH", augmented_path())
        .env("MBS_INPUT", input.unwrap_or(""))
        .stdin(Stdio::null());

    let out = tokio::time::timeout(Duration::from_secs(5), cmd.output())
        .await
        .map_err(|_| "command timed out".to_string())?
        .map_err(|e| e.to_string())?;

    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(truncate_chars(&stdout, 16_384))
    } else if !stderr.is_empty() {
        Err(truncate_chars(&stderr, 256))
    } else if !stdout.is_empty() {
        Err(truncate_chars(&stdout, 256))
    } else {
        Err(format!("exit {:?}", out.status.code()))
    }
}

pub async fn load_custom_overlay_data(
    def: CustomModuleDef,
) -> (String, Vec<String>, Option<String>) {
    let mut err: Option<String> = None;
    let body = if let Some(ref bcmd) = def.body_cmd {
        match run_command_capture(bcmd, None).await {
            Ok(out) => out,
            Err(e) => {
                err = Some(e);
                String::new()
            }
        }
    } else if def.exec_mode == CustomExecMode::Poll && !def.exec.trim().is_empty() {
        let st = run_poll_command(&def).await;
        if st.tooltip_text.is_empty() {
            st.bar_text
        } else {
            st.tooltip_text
        }
    } else {
        String::new()
    };

    let items = if let Some(ref lcmd) = def.list_cmd {
        match run_command_capture(lcmd, None).await {
            Ok(out) => out
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .take(500)
                .map(String::from)
                .collect(),
            Err(e) => {
                if err.is_none() {
                    err = Some(e);
                }
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };

    (body, items, err)
}

pub async fn trigger_custom_button(
    def: &CustomModuleDef,
    btn: &UnifiedButton,
) -> Result<(), String> {
    let else_trimmed = btn
        .else_command
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let chosen = if let Some(else_cmd) = else_trimmed {
        let ok = if def.exec_mode == CustomExecMode::Poll && !def.exec.trim().is_empty() {
            run_poll_command(def).await.ok
        } else {
            true
        };
        if ok {
            btn.command.trim()
        } else {
            else_cmd
        }
    } else {
        btn.command.trim()
    };

    if chosen.is_empty() {
        return Ok(());
    }
    if chosen.starts_with('/') || chosen == "~" || chosen.starts_with("~/") {
        let expanded = if chosen == "~" {
            dirs::home_dir()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| chosen.to_string())
        } else if let Some(rest) = chosen.strip_prefix("~/") {
            dirs::home_dir()
                .map(|h| h.join(rest).to_string_lossy().into_owned())
                .unwrap_or_else(|| chosen.to_string())
        } else {
            chosen.to_string()
        };
        let p = std::path::Path::new(&expanded);
        if p.is_dir() {
            return crate::libraries::backend::unified::checks::open_path_target(chosen);
        }
        if !p.exists() && !chosen.contains(char::is_whitespace) {
            return Err(format!("not found: {}", expanded));
        }
    }
    crate::libraries::backend::unified::checks::run_shell_toggle(chosen).await
}

pub async fn poll_due_modules(defs: Vec<CustomModuleDef>) -> HashMap<String, CustomModuleStatus> {
    type PollCache = Mutex<HashMap<String, (Instant, CustomModuleStatus)>>;
    static LAST_POLLED: OnceLock<PollCache> = OnceLock::new();
    let cache = LAST_POLLED.get_or_init(|| Mutex::new(HashMap::new()));

    let mut due = Vec::new();
    let mut out = HashMap::new();
    {
        let g = cache.lock().unwrap();
        for def in defs {
            if def.exec_mode != CustomExecMode::Poll {
                continue;
            }
            let min_age = Duration::from_millis(def.poll_ms.max(250));
            if let Some((at, prev)) = g.get(&def.id) {
                if at.elapsed() < min_age {
                    out.insert(def.id.clone(), prev.clone());
                    continue;
                }
            }
            due.push(def);
        }
    }

    let mut set = tokio::task::JoinSet::new();
    for def in due {
        set.spawn(async move {
            let id = def.id.clone();
            let st = run_poll_command(&def).await;
            (id, st)
        });
    }
    while let Some(Ok((id, st))) = set.join_next().await {
        cache
            .lock()
            .unwrap()
            .insert(id.clone(), (Instant::now(), st.clone()));
        out.insert(id, st);
    }
    out
}

// ── Streaming Supervisor ─────────────────────────────────────────────────────

struct StreamWorker {
    cmd: String,
    json_output: bool,
    stop: tokio::sync::watch::Sender<bool>,
}

static STREAM_TX: OnceLock<mpsc::Sender<(String, CustomModuleStatus)>> = OnceLock::new();

pub fn init_stream_channel() -> mpsc::Receiver<(String, CustomModuleStatus)> {
    let (tx, rx) = mpsc::channel(32);
    let _ = STREAM_TX.set(tx);
    rx
}

fn spawn_stream_child(cmd_str: &str) -> std::io::Result<tokio::process::Child> {
    let mut std_cmd = std::process::Command::new("sh");
    std_cmd
        .args(["-c", cmd_str])
        .env("PATH", augmented_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt as _;
        #[allow(unsafe_code)]
        unsafe {
            std_cmd.pre_exec(|| {
                libc::setpgid(0, 0);
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
    }
    let mut tcmd = tokio::process::Command::from(std_cmd);
    tcmd.kill_on_drop(true);
    tcmd.spawn()
}

fn kill_child_group(child: &mut tokio::process::Child) {
    #[cfg(target_os = "linux")]
    if let Some(pid) = child.id() {
        #[allow(unsafe_code)]
        unsafe {
            libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
        }
    }
    let _ = child.start_kill();
}

pub fn sync_stream_workers(visible_streams: &[CustomModuleDef]) {
    static WORKERS: OnceLock<Mutex<HashMap<String, StreamWorker>>> = OnceLock::new();
    let map = WORKERS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut g = map.lock().unwrap();

    let desired: HashMap<&str, &CustomModuleDef> = visible_streams
        .iter()
        .filter(|d| d.exec_mode == CustomExecMode::Stream && !d.exec.trim().is_empty())
        .map(|d| (d.id.as_str(), d))
        .collect();

    let stale_ids: Vec<String> = g
        .iter()
        .filter(|(id, w)| {
            desired
                .get(id.as_str())
                .is_none_or(|d| d.exec != w.cmd || d.json_output != w.json_output)
        })
        .map(|(id, _)| id.clone())
        .collect();
    for id in stale_ids {
        if let Some(w) = g.remove(&id) {
            let _ = w.stop.send(true);
        }
    }

    for (id, def) in desired {
        if g.contains_key(id) {
            continue;
        }
        let (stop_tx, mut stop_rx) = tokio::sync::watch::channel(false);
        let id_owned = def.id.clone();
        let cmd_str = def.exec.clone();
        let json_out = def.json_output;

        g.insert(
            id_owned.clone(),
            StreamWorker {
                cmd: cmd_str.clone(),
                json_output: json_out,
                stop: stop_tx,
            },
        );

        std::thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async move {
                loop {
                    if *stop_rx.borrow() {
                        break;
                    }
                    let Ok(mut child) = spawn_stream_child(&cmd_str) else {
                        tokio::select! {
                            _ = stop_rx.changed() => break,
                            _ = tokio::time::sleep(Duration::from_secs(2)) => continue,
                        }
                    };
                    let Some(stdout) = child.stdout.take() else {
                        kill_child_group(&mut child);
                        break;
                    };
                    let mut lines = BufReader::new(stdout).lines();

                    loop {
                        tokio::select! {
                            _ = stop_rx.changed() => {
                                kill_child_group(&mut child);
                                let _ = child.wait().await;
                                return;
                            }
                            res = lines.next_line() => {
                                match res {
                                    Ok(Some(line)) => {
                                        let st = parse_module_line(&line, json_out, true);
                                        if let Some(tx) = STREAM_TX.get() {
                                            let _ = tx.try_send((id_owned.clone(), st));
                                        }
                                    }
                                    Ok(None) | Err(_) => {
                                        kill_child_group(&mut child);
                                        let _ = child.wait().await;
                                        break;
                                    }
                                }
                            }
                        }
                    }

                    tokio::select! {
                        _ = stop_rx.changed() => break,
                        _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                    }
                }
            });
        });
    }
}
