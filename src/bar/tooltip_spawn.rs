//! Tooltip child process spawning.
//!
//! Height calculation, offset bias env helpers, and Wayland output lookup.

use crate::libraries::backend::UnifiedTelemetry;
use crate::libraries::config::ShellSettings;


/// Compute the popup height for a given tooltip id.
///
/// Priority:
///   1. If `settings.tooltip_sizes` contains an entry for this id, return
///      its height (produced by dragging the resize box in Settings → Bar Layout).
///   2. Otherwise, derive height from current telemetry content size
///      (weather forecast line count, CPU/GPU/RAM process count, etc.).
pub fn compute_height(id: &str, settings: &ShellSettings, telemetry: &UnifiedTelemetry) -> u32 {
    // User-dragged override wins.
    if let Some((w, h)) = settings.tooltip_sizes.get(id) {
        eprintln!(
            "[compute-h] id={} EXPLICIT OVERRIDE {}x{} (from tooltip_sizes)",
            id, w, h
        );
        return *h;
    }

    // No override: derive from content.
    let bar_h = settings.bar_height;
    let content_h: u32 = match id {
        "weather" => {
            let lines = telemetry
                .weather
                .as_ref()
                .map(|w| w.tooltip_lines.len().min(15) as u32)
                .unwrap_or(1);
            lines * 24 + 40
        }
        "calendar" => {
            use chrono::Datelike;
            let now = chrono::Local::now();
            let first =
                chrono::NaiveDate::from_ymd_opt(now.year(), now.month(), 1).unwrap_or_default();
            let (ny, nm) = if now.month() == 12 {
                (now.year() + 1, 1)
            } else {
                (now.year(), now.month() + 1)
            };
            let next = chrono::NaiveDate::from_ymd_opt(ny, nm, 1).unwrap_or_default();
            let days = next.signed_duration_since(first).num_days() as u32;
            let offset = first.weekday().num_days_from_sunday();
            let weeks = (offset + days).div_ceil(7);
            40 + 36 + 24 + weeks * 32 + 130
        }
        "cpu" => telemetry.cpu.top_procs.len().min(10) as u32 * 24 + 100,
        "gpu" => telemetry.gpu.top_procs.len().min(10) as u32 * 24 + 100,
        "ram" => telemetry.ram.top_procs.len().min(10) as u32 * 24 + 100,
        "net" => 450,
        "music" => 520,
        "unified" => {
            let extra: u32 = settings
                .unified_items
                .iter()
                .map(|it| {
                    let btn_count = if !it.buttons.is_empty() {
                        it.buttons.len()
                    } else {
                        usize::from(it.toggle.is_some())
                            + usize::from(
                                it.open_cmd.as_deref().is_some_and(|s| !s.trim().is_empty()),
                            )
                    };
                    if btn_count > 1 { 68 } else { 34 }
                })
                .sum();
            (180 + extra).clamp(180, 760)
        }
        "custom" => 300,
        "clock" => 320,
        _ if id.starts_with("custom:") => {
            let btn_h = settings
                .custom_module(id)
                .map(|m| if m.buttons.is_empty() { 0 } else { 44 })
                .unwrap_or(0);
            let lines = telemetry
                .custom_modules
                .get(id)
                .map(|s| s.tooltip_text.lines().count().clamp(1, 14) as u32)
                .unwrap_or(4);
            (lines * 24 + 90 + btn_h).clamp(200, 680)
        }
        _ => 400,
    };
    let total = content_h + bar_h + 20;
    eprintln!(
        "[compute-h] id={} DEFAULT content_h={} bar_h={} total={} (no override)",
        id, content_h, bar_h, total
    );
    total
}

// Wayland output lookup — resolve primary/focused output and screen width.

#[derive(Clone)]
struct OutputsCacheEntry {
    fetched_at: std::time::Instant,
    primary_or_focused: Option<String>,
    widths: std::collections::HashMap<String, u32>,
    focused_width: u32,
}

fn cached_outputs() -> OutputsCacheEntry {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<OutputsCacheEntry>>> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Some(entry) = &*cache.lock().unwrap() {
        if entry.fetched_at.elapsed().as_secs() < 60 { return entry.clone(); }
    }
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
        widths.insert(out.name, w);
        if out.focused {
            focused_width = w;
        }
    }
    let entry = OutputsCacheEntry { fetched_at: std::time::Instant::now(), primary_or_focused: primary_name.or(focused_name), widths, focused_width };
    *cache.lock().unwrap() = Some(entry.clone());
    entry
}

pub fn resolve_primary_output() -> Option<String> {
    cached_outputs().primary_or_focused
}

/// Output the bar is drawn on, which is the coordinate space its tooltips
/// must be measured and placed in. This is `bar_monitor`, not the notification
/// screen: with the two on different monitors the dropdowns used to open on
/// the wrong one, offset by the difference in screen width.
pub fn bar_output(settings: &crate::libraries::config::ShellSettings) -> Option<String> {
    match settings.bar_monitor.trim() {
        "" | "All" => resolve_primary_output(),
        name => Some(name.to_string()),
    }
}

/// Output the pointer is on right now.
///
/// Tooltips are spawned on the output whose capsule was just clicked, so the
/// margin maths must use that output's width — anchoring them to the
/// notification screen shifts them by the difference between the two screens.
/// Queried fresh because focus moves far faster than the cache's 60 s.
pub fn focused_output_now() -> Option<String> {
    crate::libraries::compositor::list_outputs()
        .into_iter()
        .find(|o| o.focused)
        .map(|o| o.name)
}

pub fn get_screen_width_for(output: Option<&str>) -> u32 {
    let snap = cached_outputs();
    output.and_then(|n| snap.widths.get(n).copied()).unwrap_or(snap.focused_width)
}
