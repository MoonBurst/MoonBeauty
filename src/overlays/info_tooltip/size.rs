//! Content-derived sizes for the bar's info dropdowns.
//!
//! Each dropdown used to take its height from a fixed table and its width from
//! the configured tooltip size, so a couple of processes, an empty module list
//! or a short month left a mostly empty panel and a long one clipped. These
//! functions mirror the row arithmetic of the matching renderer, so the panel
//! ends up exactly as big as the rows it is about to draw.

use crate::libraries::backend::{ClockBackend, MprisTrack, UnifiedTelemetry, WorldZoneColumn};
use crate::libraries::config::settings::CustomModuleDef;
use crate::libraries::config::ShellSettings;
use crate::libraries::style::{header_h, small_fs, text_row_h, GAP, V_PAD};
use crate::overlays::tooltip_common::{proc_h, PROC_GAP, SEARCH_H};

/// Inset every renderer leaves between the body's edge and its rows.
pub(super) const SAFE: f32 = 16.0;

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
pub(super) struct Stack {
    heights: Vec<f32>,
}

impl Stack {
    pub(super) fn new() -> Self {
        Self {
            heights: Vec::new(),
        }
    }

    pub(super) fn row(mut self, h: f32) -> Self {
        self.heights.push(h);
        self
    }

    pub(super) fn height(&self) -> f32 {
        let n = self.heights.len();
        V_PAD * 2.0 + self.heights.iter().sum::<f32>() + GAP * n.saturating_sub(1) as f32
    }
}

/// Turn a content width into a panel size: the rows' width plus their insets.
pub(super) fn panel(content_w: f32, safe: f32, settings: &ShellSettings, h: f32) -> TipSize {
    let border = settings.bar.control_border_width;
    let w = (content_w + 2.0 * safe + 2.0 * border + 8.0)
        .ceil()
        .max(0.0) as u32;
    TipSize {
        // The rows decide the width; the clamp only keeps a tiny panel readable.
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
) -> Option<TipSize> {
    match id {
        "music" => Some(music_size(settings, telemetry.mpris.as_ref())),
        "net" => Some(net_size(settings)),
        "unified" => Some(unified_size(settings, &telemetry.unified_items)),
        "clock" => Some(clock_size(settings, &ClockBackend::get_world_matrix())),
        "custom" => Some(custom_hub_size(settings)),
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
                Some(def) => custom_module_size(settings, def, &body),
                None => custom_hub_size(settings),
            })
        }
        _ => None,
    }
}

fn music_size(settings: &ShellSettings, track: Option<&MprisTrack>) -> TipSize {
    use super::music::{
        ACT_H, CARD_H, CTRL_H, RESULTS_H, SEARCH_H as FIELD_H, SEEK_H, SOURCES_H, VOL_H,
    };

    let fs = settings.bar.tooltip_font_size as f32;
    let (title, artist) = match track {
        Some(t) => (t.title.as_str(), t.artist.as_str()),
        None => ("No Track", "No Artist"),
    };
    // The music renderer insets its rows by an extra 20 px so widgets clear the
    // diagonal edges.
    let safe = SAFE + 20.0;
    let h = Stack::new()
        .row(header_h(settings.bar.tooltip_font_size)) // header
        .row(CARD_H) // track card
        .row(SEEK_H) // seek
        .row(VOL_H) // volume
        .row(CTRL_H) // playback controls
        .row(ACT_H) // folder / trash
        .row(FIELD_H) // search field
        // the local search results, which appear after the panel is open
        .row(RESULTS_H)
        .row(SOURCES_H) // sources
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
    panel(content, safe, settings, h)
}

fn net_size(settings: &ShellSettings) -> TipSize {
    let fs = settings.bar.tooltip_font_size as f32;
    // The dropdown samples its own bandwidth over a second once it opens, so
    // bar telemetry rarely has the same process list: size for the full table.
    let procs = super::net::PROCS_SHOWN as f32;
    let stack = Stack::new()
        .row(super::net::HEADER_H) // header
        .row(text_row_h(settings.bar.tooltip_font_size)) // interface + rates
        .row(SEARCH_H) // search field
        .row(procs * proc_h(settings.bar.tooltip_font_size) + (procs - 1.0) * PROC_GAP); // the process table
                                                                                         // A process row: truncated name, its metric, and the kill button.
    let content = text_w(22, fs) + super::net::METRIC_W + 44.0 + 16.0;
    panel(content, SAFE, settings, stack.height())
}

fn unified_size(
    settings: &ShellSettings,
    items: &[crate::libraries::backend::unified::checks::UnifiedItemStatus],
) -> TipSize {
    let fs = settings.bar.tooltip_font_size as f32;
    let row_h = super::unified::row_h(settings.bar.tooltip_font_size);
    let mut stack = Stack::new().row(header_h(settings.bar.tooltip_font_size));
    let mut content = text_w(8, fs) + 60.0 + 40.0;
    if items.is_empty() {
        stack = stack.row(text_row_h(settings.bar.tooltip_font_size));
        content = content.max(text_w(31, fs - 2.0));
    } else {
        for item in items {
            stack = stack.row(row_h);
            let mut w = text_w(1, fs)
                + text_w(item.name.chars().count(), fs - 1.0)
                + text_w(
                    item.message.chars().count().min(super::unified::MSG_CHARS) + 3,
                    fs - 3.0,
                )
                + 24.0;
            if item.buttons.len() == 1 {
                // The action button keeps up to its own slot in the row.
                w += super::unified::BTN_SLOT;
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
    panel(content, SAFE, settings, stack.height())
}

fn clock_size(settings: &ShellSettings, cols: &[WorldZoneColumn]) -> TipSize {
    let fs = settings.bar.tooltip_font_size as f32;
    // Each zone is its name over its code, with the time beside them, in a box
    // the renderer draws this tall, and the zone column spaces every entry by
    // 6 px under the column title.
    let zone_h = super::clock::zone_h(settings.bar.tooltip_font_size);
    // As many zones as the fullest column holds, a little slack per row for
    // layout rounding, and room under the last one.
    let slots = cols.iter().map(|c| c.zones.len()).max().unwrap_or(1).max(1) as f32;
    let grid_h = (fs - 1.0) + 6.0 + slots * (zone_h + 8.0) + 16.0;
    let h = Stack::new()
        .row(header_h(settings.bar.tooltip_font_size)) // header
        .row(grid_h) // the three zone columns
        .height();
    let mut content = 0.0;
    for (i, c) in cols.iter().enumerate() {
        let mut col_w = text_w(c.title.chars().count(), fs - 1.0);
        for (name, code, time, _) in &c.zones {
            // A zone is its name and code on the left and the time beside it.
            let label =
                text_w(name.chars().count(), fs - 2.0).max(text_w(code.chars().count(), fs - 3.0));
            // The name and time are drawn bold in the monospace shell font,
            // with a gap between them and slant padding around the bubble.
            // Leave enough room so they cannot collide.
            col_w = col_w.max(label * 1.12 + text_w(time.chars().count(), fs + 1.0) * 1.05 + 88.0);
        }
        if i > 0 {
            content += 12.0; // the grid's spacing
        }
        content += col_w;
    }
    panel(content, SAFE, settings, h)
}

fn custom_hub_size(settings: &ShellSettings) -> TipSize {
    let fs = settings.bar.tooltip_font_size as f32;
    let h = Stack::new()
        .row(header_h(settings.bar.tooltip_font_size)) // header
        .height();
    let content = text_w("CUSTOM MODULE".chars().count(), fs);
    panel(content, SAFE, settings, h)
}

fn custom_module_size(settings: &ShellSettings, def: &CustomModuleDef, body: &str) -> TipSize {
    let fs = settings.bar.tooltip_font_size as f32;
    let fs_sm = small_fs(settings.bar.tooltip_font_size) as f32;
    let line_h = text_row_h(settings.bar.tooltip_font_size);
    let lines: Vec<&str> = body.lines().take(super::custom::MAX_LINES).collect();
    let mut stack = Stack::new().row(header_h(settings.bar.tooltip_font_size));
    if lines.is_empty() {
        stack = stack.row(text_row_h(settings.bar.tooltip_font_size));
    } else {
        stack = stack.row(lines.len() as f32 * line_h + (lines.len() - 1) as f32 * 2.0);
    }
    if !def.buttons.is_empty() {
        stack = stack.row(super::unified::row_h(settings.bar.tooltip_font_size));
    }
    let mut content = lines
        .iter()
        .map(|l| mono_w(l.chars().count(), fs_sm))
        .fold(0.0, f32::max);
    let edit_h = (header_h(settings.bar.tooltip_font_size) - 4.0).max(20.0);
    let edit_w = super::custom::edit_button_width(
        settings.bar.tooltip_font_size,
        edit_h * 0.45,
    );
    content = content.max(text_w(def.name.chars().count(), fs) + edit_w + 40.0);
    panel(content, SAFE, settings, stack.height())
}
