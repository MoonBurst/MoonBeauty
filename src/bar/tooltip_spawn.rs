//! Tooltip child process spawning.
//!
//! Height calculation, offset bias env helpers, and Wayland output lookup.

use crate::libraries::backend::UnifiedTelemetry;
use crate::libraries::config::ShellSettings;

/// Compute the popup height for a given tooltip id.
///
/// Only the System and weather dropdowns use this: the info dropdowns
/// (calendar, music, net, unified, clock, custom) measure their own rows in
/// `overlays::info_tooltip::size` and never reach here.
///
/// Priority:
///   1. If `settings.tooltip.tooltip_sizes` contains an entry for this id, return
///      its height (produced by dragging the resize box in Settings → Bar Layout).
///   2. Otherwise, derive height from current telemetry content size
///      (weather forecast line count, CPU/GPU/RAM process count).
pub fn compute_height(id: &str, settings: &ShellSettings, telemetry: &UnifiedTelemetry) -> u32 {
    // User-dragged override wins.
    if let Some((w, h)) = settings.tooltip.tooltip_sizes.get(id) {
        crate::dbg_log!(
            "[compute-h] id={} EXPLICIT OVERRIDE {}x{} (from tooltip_sizes)",
            id,
            w,
            h
        );
        return *h;
    }

    // No override: derive from content.
    let bar_h = settings.bar.bar_height;
    let content_h: u32 = match id {
        "weather" => {
            // Measured where the rows are drawn: the forecast rows, or the
            // address box that stands in when there is no forecast at all.
            let lines = telemetry
                .weather
                .as_ref()
                .map(|w| w.tooltip_lines.len())
                .unwrap_or(0);
            crate::bar::weather::tooltip::dropdown_height(settings, lines)
        }
        "cpu" => telemetry.cpu.top_procs.len().min(10) as u32 * 24 + 100,
        "gpu" => telemetry.gpu.top_procs.len().min(10) as u32 * 24 + 100,
        "ram" => telemetry.ram.top_procs.len().min(10) as u32 * 24 + 100,
        _ => 400,
    };
    let total = content_h + bar_h + 20;
    crate::dbg_log!(
        "[compute-h] id={} DEFAULT content_h={} bar_h={} total={} (no override)",
        id,
        content_h,
        bar_h,
        total
    );
    total
}

struct OutputsCacheEntry {
    fetched_at: std::time::Instant,
    primary_or_focused: Option<String>,
    names: Vec<String>,
    widths: std::collections::HashMap<String, u32>,
    focused_width: u32,
}

fn outputs_cache() -> &'static std::sync::Mutex<Option<OutputsCacheEntry>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<OutputsCacheEntry>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

fn fetch_outputs() -> OutputsCacheEntry {
    let mut names = Vec::new();
    let mut widths = std::collections::HashMap::new();
    let mut focused_width = 1920u32;
    let mut primary_name: Option<String> = None;
    let mut focused_name: Option<String> = None;
    for out in crate::libraries::compositor::list_outputs() {
        if primary_name.is_none() && out.primary {
            primary_name = Some(out.name.clone());
        }
        if focused_name.is_none() && out.focused {
            focused_name = Some(out.name.clone());
        }
        let w = if out.width > 0 { out.width } else { 1920 };
        names.push(out.name.clone());
        widths.insert(out.name, w);
        if out.focused {
            focused_width = w;
        }
    }
    OutputsCacheEntry {
        fetched_at: std::time::Instant::now(),
        primary_or_focused: primary_name.or(focused_name),
        names,
        widths,
        focused_width,
    }
}

/// Borrow the cached output snapshot, refetching it once it is a minute old.
/// Callers read one number out of it, so this hands out the guard instead of
/// cloning the map the way it used to (the bar asks for this every view).
fn outputs() -> std::sync::MutexGuard<'static, Option<OutputsCacheEntry>> {
    let mut guard = outputs_cache().lock().unwrap();
    let stale = guard
        .as_ref()
        .is_none_or(|e| e.fetched_at.elapsed().as_secs() >= 60);
    if stale {
        *guard = Some(fetch_outputs());
    }
    guard
}

pub fn resolve_primary_output() -> Option<String> {
    outputs()
        .as_ref()
        .and_then(|e| e.primary_or_focused.clone())
}

/// `MBS_OUTPUT` is set once before the app starts and never changes after, so
/// read it once instead of on every view.
fn env_output() -> Option<&'static str> {
    static ENV_OUTPUT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ENV_OUTPUT
        .get_or_init(|| {
            std::env::var("MBS_OUTPUT")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .as_deref()
}

/// Output the bar is drawn on, which is the coordinate space its tooltips
/// must be measured and placed in. This is `bar_monitor`, not the notification
/// screen: with the two on different monitors the dropdowns used to open on
/// the wrong one, offset by the difference in screen width.
pub fn bar_output(settings: &crate::libraries::config::ShellSettings) -> Option<String> {
    let configured = settings.notifications.bar_monitor.trim();
    if matches!(configured, "" | "All" | "Auto" | "Auto (Primary)") {
        // In "All" mode every bar process is bound to its own output; that is
        // the coordinate space for its capsules and dropdowns, not the primary.
        if let Some(name) = env_output() {
            return Some(name.to_string());
        }
        return resolve_primary_output();
    }
    let name = configured;
    let guard = outputs();
    if let Some(entry) = guard.as_ref() {
        if entry.widths.contains_key(name) {
            return Some(name.to_string());
        }
        if let Some(alias) = moonbeauty::libraries::compositor::alias_output_name(name) {
            if entry.widths.contains_key(&alias) {
                return Some(alias);
            }
        }
    }
    Some(name.to_string())
}

/// Width of the output the bar draws on, without cloning the output name.
/// Gives the same answer as `get_screen_width_for(bar_output(settings))`.
pub fn bar_screen_width(settings: &crate::libraries::config::ShellSettings) -> u32 {
    let guard = outputs();
    let Some(entry) = guard.as_ref() else {
        return 1920;
    };
    let configured = settings.notifications.bar_monitor.trim();
    if matches!(configured, "" | "All" | "Auto" | "Auto (Primary)") {
        if let Some(name) = env_output() {
            return entry
                .widths
                .get(name)
                .copied()
                .unwrap_or(entry.focused_width);
        }
        return entry
            .primary_or_focused
            .as_deref()
            .and_then(|name| entry.widths.get(name).copied())
            .unwrap_or(entry.focused_width);
    }
    entry
        .widths
        .get(configured)
        .copied()
        .or_else(|| {
            moonbeauty::libraries::compositor::alias_output_name(configured)
                .and_then(|alias| entry.widths.get(&alias).copied())
        })
        .unwrap_or(entry.focused_width)
}

/// Output names the compositor reports, in compositor order, from the cache.
pub fn cached_output_names() -> Vec<String> {
    outputs()
        .as_ref()
        .map(|e| e.names.clone())
        .unwrap_or_default()
}

pub fn get_screen_width_for(output: Option<&str>) -> u32 {
    let guard = outputs();
    let Some(entry) = guard.as_ref() else {
        return 1920;
    };
    output
        .and_then(|n| entry.widths.get(n).copied())
        .unwrap_or(entry.focused_width)
}
