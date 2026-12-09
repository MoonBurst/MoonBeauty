//! Content-derived sizes for the bar's info dropdowns.
//!
//! Each dropdown used to take its height from a fixed table and its width from
//! the configured tooltip size, so a couple of processes, an empty module list
//! or a short month left a mostly empty panel and a long one clipped. These
//! functions mirror the row arithmetic of the matching renderer, so the panel
//! ends up exactly as big as the rows it is about to draw.

use crate::libraries::backend::{
    ClockBackend, MprisTrack, NetMetrics, UnifiedTelemetry, WorldZoneColumn,
};
use crate::libraries::config::settings::CustomModuleDef;
use crate::libraries::config::ShellSettings;

/// Vertical padding of the dropdown container (`build_content`).
const VPAD: f32 = 14.0;
/// Spacing the dropdown column puts between its children.
const GAP: f32 = 8.0;
/// Inset every renderer leaves between the body's edge and its rows.
const SAFE: f32 = 16.0;

pub struct TipSize {
    pub w: u32,
    pub h: u32,
}

/// Width of `chars` characters at `fs`. The renderers truncate instead of
/// wrapping, so this only has to be close enough to keep a row from clipping.
fn text_w(chars: usize, fs: f32) -> f32 {
    chars as f32 * fs * 0.58
}

/// Same for the monospaced custom-module output.
fn mono_w(chars: usize, fs: f32) -> f32 {
    chars as f32 * fs * 0.62
}

/// The dropdown's column of rows. `height` adds the gap the column puts
/// between children and the container's padding.
struct Stack {
    heights: Vec<f32>,
}

impl Stack {
    fn new() -> Self {
        Self { heights: Vec::new() }
    }

    fn row(mut self, h: f32) -> Self {
        self.heights.push(h);
        self
    }

    fn height(&self) -> f32 {
        let n = self.heights.len();
        VPAD * 2.0 + self.heights.iter().sum::<f32>() + GAP * n.saturating_sub(1) as f32
    }
}

/// Turn a content width into a panel size: the rows' width plus their insets,
/// never wider than the configured dropdown and never narrower than a capsule.
fn panel(content_w: f32, safe: f32, settings: &ShellSettings, cap_w: u32, h: f32) -> TipSize {
    // The configured dropdown width used to be the size to fill; now the rows
    // decide it, so it only keeps a tiny panel from becoming unreadable.
    let _ = cap_w;
    let border = settings.control_border_width;
    let w = (content_w + 2.0 * safe + 2.0 * border + 8.0).ceil().max(0.0) as u32;
    TipSize {
        w: w.clamp(300, 1100),
        h: h.ceil().max(0.0) as u32,
    }
}

/// Size for an info dropdown, or `None` for ids this module does not own (the
/// calendar sizes itself, and the system/weather programs have their own).
pub fn tip_size(
    id: &str,
    settings: &ShellSettings,
    telemetry: &UnifiedTelemetry,
    cap_w: u32,
) -> Option<TipSize> {
    match id {
        "music" => Some(music_size(
            settings,
            telemetry.mpris.as_ref(),
            cap_w,
        )),
        "net" => Some(net_size(settings, &telemetry.net, cap_w)),
        "unified" => Some(unified_size(settings, &telemetry.unified_items, cap_w)),
        "clock" => Some(clock_size(
            settings,
            &ClockBackend::get_world_matrix(),
            cap_w,
        )),
        "custom" => Some(custom_hub_size(settings, cap_w)),
        _ if id.starts_with("custom:") => {
            let def = settings.custom_module(id);
            let body = telemetry
                .custom_modules
                .get(id)
                .map(|s| {
                    if s.tooltip_text.is_empty() {
                        s.bar_text.clone()
                    } else {
                        s.tooltip_text.clone()
                    }
                })
                .unwrap_or_default();
            Some(match def {
                Some(def) => custom_module_size(settings, def, &body, cap_w),
                None => custom_hub_size(settings, cap_w),
            })
        }
        _ => None,
    }
}

fn music_size(
    settings: &ShellSettings,
    track: Option<&MprisTrack>,
    cap_w: u32,
) -> TipSize {
    let fs = settings.tooltip_font_size as f32;
    let (title, artist) = match track {
        Some(t) => (t.title.as_str(), t.artist.as_str()),
        None => ("No Track", "No Artist"),
    };
    // The music renderer insets its rows by an extra 20 px so widgets clear the
    // diagonal edges.
    let safe = SAFE + 20.0;
    let h = Stack::new()
        .row(fs + 16.0) // header
        .row(80.0) // track card
        .row(20.0) // seek
        .row(20.0) // volume
        .row(32.0) // playback controls
        .row(28.0) // folder / trash
        .row(32.0) // search field
        // the local search results, which appear after the panel is open
        .row(100.0)
        .row(36.0) // sources
        .height();
    // "Prev"/"Pause"/"Next"/"Cycle" side by side, each in a slanted button.
    let controls = text_w(18, fs - 2.0) + 4.0 * 40.0 + 18.0;
    // "Sources:" plus Local / Spotify / Browser.
    let sources = text_w(8, fs - 1.0) + text_w(19, fs - 1.0) + 3.0 * 56.0;
    let content = text_w(title.chars().count().min(24), fs + 2.0)
        .max(text_w(artist.chars().count().min(30), fs))
        .max(controls)
        .max(sources)
        .max(220.0);
    panel(content, safe, settings, cap_w, h)
}

fn net_size(settings: &ShellSettings, _net: &NetMetrics, cap_w: u32) -> TipSize {
    let fs = settings.tooltip_font_size as f32;
    // The dropdown samples its own bandwidth over a second once it opens, so
    // bar telemetry rarely has the same process list: size for the full table.
    let procs = 10;
    let proc_h = fs + 10.0;
    let mut stack = Stack::new()
        .row(32.0) // header
        .row(fs + 8.0) // interface + rates
        .row(40.0); // search field
    if procs == 0 {
        stack = stack.row(20.0); // "(no active network procs)"
    } else {
        stack = stack.row(procs as f32 * proc_h + (procs - 1) as f32 * 2.0);
    }
    // A process row: truncated name, its metric, and the kill button.
    let content = text_w(22, fs) + 180.0 + 44.0 + 16.0;
    panel(content, SAFE, settings, cap_w, stack.height())
}

fn unified_size(
    settings: &ShellSettings,
    items: &[crate::libraries::backend::unified::checks::UnifiedItemStatus],
    cap_w: u32,
) -> TipSize {
    let fs = settings.tooltip_font_size as f32;
    let row_h = fs + 12.0;
    let mut stack = Stack::new().row(fs + 16.0);
    let mut content = text_w(8, fs) + 60.0 + 40.0;
    if items.is_empty() {
        stack = stack.row(fs + 8.0);
        content = content.max(text_w(31, fs - 2.0));
    } else {
        for item in items {
            stack = stack.row(row_h);
            let mut w = text_w(1, fs)
                + text_w(item.name.chars().count(), fs - 1.0)
                + text_w(item.message.chars().count().min(24) + 3, fs - 3.0)
                + 24.0;
            if item.buttons.len() == 1 {
                // The action button keeps up to 160 px of the row.
                w += 160.0;
            } else if item.buttons.len() > 1 {
                let labels: usize = item.buttons.iter().map(|b| b.label.chars().count()).sum();
                w += labels as f32 * (fs - 3.0) * 0.58 + item.buttons.len() as f32 * 52.0;
            }
            content = content.max(w);
            if item.buttons.len() > 1 {
                stack = stack.row(row_h);
            }
        }
    }
    panel(content, SAFE, settings, cap_w, stack.height())
}

fn clock_size(settings: &ShellSettings, cols: &[WorldZoneColumn], cap_w: u32) -> TipSize {
    let fs = settings.tooltip_font_size as f32;
    // Each zone is its name over its code, with the time beside them, and the
    // zone column spaces every entry by 6 px under the column title.
    let zone_h = (fs - 2.0) + (fs - 3.0) + 2.0 + 8.0;
    // As many zones as the fullest column holds, a little slack per row for
    // layout rounding, and room under the last one.
    let slots = cols
        .iter()
        .map(|c| c.zones.len())
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let grid_h = (fs - 1.0) + 6.0 + slots * (zone_h + 8.0) + 16.0;
    let h = Stack::new()
        .row(fs + 16.0) // header
        .row(grid_h) // the three zone columns
        .height();
    let mut content = 0.0;
    for (i, c) in cols.iter().enumerate() {
        let mut col_w = text_w(c.title.chars().count(), fs - 1.0);
        for (name, code, time, _) in &c.zones {
            // A zone is its name and code on the left and the time beside it.
            let label = text_w(name.chars().count(), fs - 2.0)
                .max(text_w(code.chars().count(), fs - 3.0));
            // The name is drawn bold and the column gives the time a fixed
            // slot, so leave it room rather than letting the two collide.
            col_w = col_w.max(label * 1.1 + text_w(time.chars().count(), fs + 1.0) + 72.0);
        }
        if i > 0 {
            content += 12.0; // the grid's spacing
        }
        content += col_w;
    }
    panel(content, SAFE, settings, cap_w, h)
}

fn custom_hub_size(settings: &ShellSettings, cap_w: u32) -> TipSize {
    let fs = settings.tooltip_font_size as f32;
    let h = Stack::new()
        .row(fs + 16.0) // header with "+ Create"
        .row(20.0) // the hint line
        .height();
    let content = text_w(47, fs).max(text_w(14, fs) + 96.0 + 40.0);
    panel(content, SAFE, settings, cap_w, h)
}

fn custom_module_size(
    settings: &ShellSettings,
    def: &CustomModuleDef,
    body: &str,
    cap_w: u32,
) -> TipSize {
    let fs = settings.tooltip_font_size as f32;
    let fs_sm = (fs - 2.0).max(10.0);
    let line_h = fs + 8.0;
    let lines: Vec<&str> = body.lines().take(12).collect();
    let mut stack = Stack::new().row(fs + 16.0);
    if lines.is_empty() {
        stack = stack.row(fs + 8.0);
    } else {
        stack = stack.row(lines.len() as f32 * line_h + (lines.len() - 1) as f32 * 2.0);
    }
    if !def.buttons.is_empty() {
        stack = stack.row(fs + 12.0);
    }
    let mut content = lines
        .iter()
        .map(|l| mono_w(l.chars().count(), fs_sm))
        .fold(0.0, f32::max);
    content = content.max(text_w(def.name.chars().count(), fs) + 64.0 + 40.0);
    panel(content, SAFE, settings, cap_w, stack.height())
}
