//! Compositor-agnostic window-manager queries.
//!
//! This shell is a wlr-layer-shell client, so the surfaces themselves work on
//! any compositor that implements that protocol (sway, Hyprland, niri,
//! dwl/mango, river, labwc, …). A few features still need compositor IPC,
//! because Wayland exposes no equivalent:
//!
//!   * output geometry — bar width, tooltip placement, screenshot rects, and
//!     one lock surface per monitor;
//!   * the focused window's app id — so clicking a notification only focuses
//!     its app instead of always spawning a second instance;
//!   * focusing that window, and logging out.
//!
//! Each query asks the detected compositor first, then falls back to
//! `wlr-randr` (wlr-output-management, widely implemented by wlroots
//! compositors). Every failure path yields an empty list or `None`, so callers
//! degrade gracefully instead of breaking — nothing here panics or connects to
//! a socket directly, and no compositor is required for the shell to start.

use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compositor {
    Sway,
    Hyprland,
    Niri,
    /// Anything else: assume wlroots and use the generic fallbacks.
    Other,
}

fn runtime_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)
}

/// First runtime-dir entry whose name starts with `prefix`
/// (`sway-ipc.*.sock`, `niri.wayland-*.sock`).
fn runtime_socket(prefix: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(runtime_dir()?).ok()?;
    let mut hits: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix))
        })
        .collect();
    hits.sort();
    hits.into_iter().next()
}

/// Hyprland instance signature, if a live instance socket exists.
fn hyprland_session() -> Option<String> {
    let mut bases = vec![PathBuf::from("/tmp/hypr")];
    if let Some(rt) = runtime_dir() {
        bases.insert(0, rt.join("hypr"));
    }
    for base in bases {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.path().join(".socket.sock").exists() {
                if let Some(sig) = entry.file_name().to_str() {
                    return Some(sig.to_string());
                }
            }
        }
    }
    None
}

/// Socket env a compositor CLI needs, for sessions whose environment was not
/// imported (typical of systemd user units started before
/// `systemctl --user import-environment`).
pub(crate) fn session_env() -> Vec<(&'static str, std::ffi::OsString)> {
    let mut env = Vec::new();
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        if let Some(sig) = hyprland_session() {
            env.push(("HYPRLAND_INSTANCE_SIGNATURE", sig.into()));
        }
    }
    if std::env::var_os("NIRI_SOCKET").is_none() {
        if let Some(p) = runtime_socket("niri.") {
            env.push(("NIRI_SOCKET", p.into_os_string()));
        }
    }
    if std::env::var_os("SWAYSOCK").is_none() {
        if let Some(p) = runtime_socket("sway-ipc.") {
            env.push(("SWAYSOCK", p.into_os_string()));
        }
    }
    env
}

/// Which compositor this process is talking to. Checks the session env first,
/// then falls back to finding the running compositor's socket.
pub fn detect() -> Compositor {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        Compositor::Hyprland
    } else if std::env::var_os("NIRI_SOCKET").is_some() {
        Compositor::Niri
    } else if std::env::var_os("SWAYSOCK").is_some() {
        Compositor::Sway
    } else if hyprland_session().is_some() {
        Compositor::Hyprland
    } else if runtime_socket("niri.").is_some() {
        Compositor::Niri
    } else if runtime_socket("sway-ipc.").is_some() {
        Compositor::Sway
    } else {
        Compositor::Other
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Output is enabled and mapped (not merely plugged in).
    pub active: bool,
    pub primary: bool,
    pub focused: bool,
}

fn run_json(prog: &str, args: &[&str]) -> Option<Value> {
    let out = Command::new(prog)
        .args(args)
        .envs(session_env())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

fn run_status(prog: &str, args: &[&str]) -> bool {
    Command::new(prog)
        .args(args)
        .envs(session_env())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn command_exists(prog: &str) -> bool {
    crate::libraries::process::find_bin(prog, &[]).is_some()
}

/// All known outputs, in compositor order.
pub fn list_outputs() -> Vec<Output> {
    let mut outs = match detect() {
        Compositor::Sway => {
            run_json("swaymsg", &["-t", "get_outputs", "-r"]).map(|v| parse_sway_outputs(&v))
        }
        Compositor::Hyprland => {
            run_json("hyprctl", &["-j", "monitors"]).map(|v| parse_hyprland_outputs(&v))
        }
        Compositor::Niri => {
            run_json("niri", &["msg", "--json", "outputs"]).map(|v| parse_niri_outputs(&v))
        }
        Compositor::Other => None,
    }
    .unwrap_or_default();

    if outs.is_empty() {
        // Generic wlroots fallback: works on dwl/mango, river, labwc, sway
        // without `swaymsg`, and niri without `niri` in PATH.
        outs = run_json("wlr-randr", &["--json"])
            .map(|v| parse_wlr_randr_outputs(&v))
            .unwrap_or_default();
    }
    outs
}

fn parse_sway_outputs(v: &Value) -> Vec<Output> {
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    let mut outs: Vec<Output> = arr
        .iter()
        .filter_map(|o| {
            let name = o.get("name")?.as_str()?.to_string();
            if name.is_empty() {
                return None;
            }
            let rect = o.get("rect");
            let num = |key: &str| rect.and_then(|r| r.get(key)).and_then(|v| v.as_i64());
            Some(Output {
                name,
                x: num("x").unwrap_or(0) as i32,
                y: num("y").unwrap_or(0) as i32,
                width: num("width").unwrap_or(0).max(0) as u32,
                height: num("height").unwrap_or(0).max(0) as u32,
                active: o.get("active").and_then(|b| b.as_bool()).unwrap_or(true),
                primary: o.get("primary").and_then(|b| b.as_bool()).unwrap_or(false),
                focused: o.get("focused").and_then(|b| b.as_bool()).unwrap_or(false),
            })
        })
        .collect();
    ensure_focused(&mut outs);
    outs
}

fn parse_hyprland_outputs(v: &Value) -> Vec<Output> {
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    let mut outs: Vec<Output> = arr
        .iter()
        .filter_map(|m| {
            let name = m.get("name")?.as_str()?.to_string();
            if name.is_empty() {
                return None;
            }
            // `hyprctl monitors` lists enabled outputs; `disabled` only shows
            // up when the caller asked for `monitors all`.
            let disabled = m.get("disabled").and_then(|b| b.as_bool()).unwrap_or(false);
            Some(Output {
                name,
                x: m.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                y: m.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                width: m.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                height: m.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                active: !disabled,
                primary: false,
                focused: m.get("focused").and_then(|b| b.as_bool()).unwrap_or(false),
            })
        })
        .collect();
    ensure_focused(&mut outs);
    outs
}

fn parse_niri_outputs(v: &Value) -> Vec<Output> {
    let Some(map) = v.as_object() else {
        return Vec::new();
    };
    let mut outs: Vec<Output> = map
        .iter()
        .filter_map(|(name, o)| {
            // `logical` is null for an output that is disabled or not mapped.
            let logical = o.get("logical").filter(|l| l.is_object())?;
            let num = |key: &str| logical.get(key).and_then(|v| v.as_i64());
            Some(Output {
                name: name.clone(),
                x: num("x").unwrap_or(0) as i32,
                y: num("y").unwrap_or(0) as i32,
                width: num("width").unwrap_or(0).max(0) as u32,
                height: num("height").unwrap_or(0).max(0) as u32,
                active: o.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true),
                primary: false,
                focused: o
                    .get("is_focused")
                    .and_then(|b| b.as_bool())
                    .unwrap_or(false),
            })
        })
        .collect();
    ensure_focused(&mut outs);
    outs
}

fn parse_wlr_randr_outputs(v: &Value) -> Vec<Output> {
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    let mut outs: Vec<Output> = arr
        .iter()
        .filter_map(|o| {
            let name = o.get("name")?.as_str()?.to_string();
            if name.is_empty() {
                return None;
            }
            let pos = o.get("position");
            let scale = o
                .get("scale")
                .and_then(|s| s.as_f64())
                .filter(|s| *s > 0.0)
                .unwrap_or(1.0);
            let modes = o.get("modes").and_then(|m| m.as_array());
            let current = modes.and_then(|m| {
                m.iter()
                    .find(|m| m.get("current").and_then(|c| c.as_bool()) == Some(true))
                    .or_else(|| m.first())
            });
            let dim = |key: &str| {
                current
                    .and_then(|m| m.get(key))
                    .and_then(|v| v.as_u64())
                    .map(|v| (v as f64 / scale).round() as u32)
                    .unwrap_or(0)
            };
            Some(Output {
                name,
                x: pos
                    .and_then(|p| p.get("x"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32,
                y: pos
                    .and_then(|p| p.get("y"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32,
                width: dim("width"),
                height: dim("height"),
                active: o.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true),
                primary: false,
                focused: o.get("focused").and_then(|b| b.as_bool()).unwrap_or(false),
            })
        })
        .collect();
    ensure_focused(&mut outs);
    outs
}

/// Sway marks one output primary; Hyprland, niri and wlr-randr have no such
/// concept. Give callers a deterministic target anyway.
fn ensure_focused(outs: &mut [Output]) {
    if !outs.is_empty() && !outs.iter().any(|o| o.focused) {
        outs[0].focused = true;
    }
}

/// App id (`app_id` / `class`) of the focused window, if the compositor can
/// tell us. `None` means "unknown", never "no window" — callers fall back to
/// treating the app as unfocused.
pub fn focused_app_id() -> Option<String> {
    match detect() {
        Compositor::Sway => {
            let v = run_json("swaymsg", &["-t", "get_tree", "-r"])?;
            walk_sway_tree(&v)
        }
        Compositor::Hyprland => {
            let v = run_json("hyprctl", &["-j", "activewindow"])?;
            ["class", "initialClass"]
                .iter()
                .find_map(|k| v.get(*k).and_then(|c| c.as_str()))
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        }
        Compositor::Niri => {
            let v = run_json("niri", &["msg", "--json", "focused-window"])?;
            v.get("app_id")
                .and_then(|a| a.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        }
        Compositor::Other => None,
    }
}

fn walk_sway_tree(node: &Value) -> Option<String> {
    if node.get("focused").and_then(|f| f.as_bool()) == Some(true) {
        if let Some(app_id) = node.get("app_id").and_then(|a| a.as_str()) {
            if !app_id.is_empty() {
                return Some(app_id.to_string());
            }
        }
    }
    for key in ["nodes", "floating_nodes"] {
        if let Some(nodes) = node.get(key).and_then(|n| n.as_array()) {
            for child in nodes {
                if let Some(r) = walk_sway_tree(child) {
                    return Some(r);
                }
            }
        }
    }
    None
}

/// Focus an existing window by app id. Returns whether a focus command was
/// issued successfully; the caller re-checks whether the app is focused now.
pub fn activate_app(app_id: &str) -> bool {
    if !crate::libraries::process::is_safe_app_id(app_id) {
        return false;
    }
    match detect() {
        Compositor::Sway => run_status(
            "swaymsg",
            &["-t", "command", &format!("[app_id=\"{}\"] focus", app_id)],
        ),
        // Class regex is anchored; app ids are restricted to [A-Za-z0-9._-]
        // so no regex metacharacter other than `.` can appear.
        Compositor::Hyprland => run_status(
            "hyprctl",
            &["dispatch", "focuswindow", &format!("class:^({})$", app_id)],
        ),
        Compositor::Niri => niri_focus_by_app_id(app_id),
        Compositor::Other => {
            if command_exists("wlrctl") {
                run_status("wlrctl", &["window", "focus", app_id])
            } else {
                false
            }
        }
    }
}

fn niri_focus_by_app_id(app_id: &str) -> bool {
    let Some(v) = run_json("niri", &["msg", "--json", "windows"]) else {
        return false;
    };
    let Some(windows) = v.as_array() else {
        return false;
    };
    let id = windows
        .iter()
        .find(|w| w.get("app_id").and_then(|a| a.as_str()) == Some(app_id))
        .and_then(|w| w.get("id"))
        .and_then(|id| id.as_u64());
    match id {
        Some(id) => {
            let id = id.to_string();
            run_status(
                "niri",
                &["msg", "action", "focus-window", "--id", id.as_str()],
            )
        }
        None => false,
    }
}

/// Ask the compositor to end the session. Falls back to logind when the
/// compositor is unknown or refuses.
pub fn logout() {
    let compositor_ok = match detect() {
        Compositor::Hyprland => run_status("hyprctl", &["dispatch", "exit"]),
        Compositor::Niri => run_status("niri", &["msg", "action", "quit"]),
        Compositor::Sway => run_status("swaymsg", &["exit"]),
        Compositor::Other => false,
    };
    if compositor_ok {
        return;
    }
    // `loginctl terminate-session self` is not a valid session id; use our
    // real session id when the compositor provided one.
    match std::env::var("XDG_SESSION_ID")
        .ok()
        .filter(|s| !s.is_empty())
    {
        Some(id) => {
            let _ = run_status("loginctl", &["terminate-session", id.as_str()]);
        }
        None => {
            if let Ok(user) = std::env::var("USER") {
                let _ = run_status("loginctl", &["terminate-user", user.as_str()]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sway_outputs_parse_geometry_and_flags() {
        let v: Value = serde_json::from_str(
            r#"[
              {"name":"DP-2","active":true,"primary":false,"focused":true,
               "rect":{"x":0,"y":0,"width":1920,"height":1080}},
              {"name":"HDMI-A-2","active":true,"primary":true,"focused":false,
               "rect":{"x":1920,"y":0,"width":2560,"height":1080}}
            ]"#,
        )
        .unwrap();
        let outs = parse_sway_outputs(&v);
        assert_eq!(outs.len(), 2);
        assert_eq!(outs[0].name, "DP-2");
        assert!(outs[0].focused && !outs[0].primary);
        assert!(outs[1].primary);
        assert_eq!(outs[1].x, 1920);
        assert_eq!(outs[1].width, 2560);
    }

    #[test]
    fn hyprland_outputs_parse_geometry_and_flags() {
        let v: Value = serde_json::from_str(
            r#"[
              {"id":0,"name":"eDP-1","width":3024,"height":1964,"x":0,"y":0,
               "scale":2.0,"transform":0,"focused":true,"dpmsStatus":true,
               "activeWorkspace":{"id":2,"name":"2"},"reserved":[0,32,0,0]},
              {"id":1,"name":"DP-3","width":2560,"height":1440,"x":1512,"y":0,
               "scale":1.0,"focused":false,"disabled":true}
            ]"#,
        )
        .unwrap();
        let outs = parse_hyprland_outputs(&v);
        assert_eq!(outs.len(), 2);
        assert!(outs[0].focused && outs[0].active);
        assert_eq!(outs[1].x, 1512);
        assert!(!outs[1].active, "disabled monitors must not be locked");
    }

    #[test]
    fn niri_outputs_skip_unmapped_and_use_logical_geometry() {
        let v: Value = serde_json::from_str(
            r#"{
              "eDP-1": {"name":"eDP-1","logical":{"x":0,"y":0,"width":1920,"height":1200,"scale":1.0,"transform":"normal"},"is_focused":true},
              "DP-2": {"name":"DP-2","logical":null,"is_focused":false}
            }"#,
        )
        .unwrap();
        let outs = parse_niri_outputs(&v);
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].name, "eDP-1");
        assert_eq!((outs[0].width, outs[0].height), (1920, 1200));
        assert!(outs[0].focused);
    }

    #[test]
    fn wlr_randr_divides_by_scale_and_picks_current_mode() {
        let v: Value = serde_json::from_str(
            r#"[{"name":"DP-1","enabled":true,"position":{"x":1920,"y":0},"scale":2.0,
                 "modes":[{"width":1920,"height":1080,"refresh":60.0,"current":false},
                          {"width":3840,"height":2160,"refresh":60.0,"current":true}]}]"#,
        )
        .unwrap();
        let outs = parse_wlr_randr_outputs(&v);
        assert_eq!(outs.len(), 1);
        assert_eq!((outs[0].width, outs[0].height), (1920, 1080));
        assert_eq!((outs[0].x, outs[0].y), (1920, 0));
        assert!(outs[0].active);
    }

    #[test]
    fn missing_focus_flag_marks_first_output() {
        let v: Value = serde_json::from_str(
            r#"[{"name":"WL-1","enabled":true,"position":{"x":0,"y":0},
                 "modes":[{"width":1280,"height":720,"current":true}]}]"#,
        )
        .unwrap();
        let outs = parse_wlr_randr_outputs(&v);
        assert!(outs[0].focused, "callers need a deterministic target");
    }

    #[test]
    fn malformed_payloads_yield_empty_not_panic() {
        for raw in ["null", "{}", "[]", "3"] {
            let v: Value = serde_json::from_str(raw).unwrap();
            assert!(parse_sway_outputs(&v).is_empty());
            assert!(parse_hyprland_outputs(&v).is_empty());
            assert!(parse_niri_outputs(&v).is_empty());
            assert!(parse_wlr_randr_outputs(&v).is_empty());
        }
    }
}
