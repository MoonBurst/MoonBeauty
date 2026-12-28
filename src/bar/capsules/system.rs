//! System capsules (CPU, GPU, RAM).
//!
//! The three are one unit: they share a renderer shape, they are served by the
//! same tooltip program (`overlays::system_tooltip`), and the tooltip geometry
//! that is specific to a capsule lives here next to its bar rendering.
//!
//! Animation is not part of this module: the tooltip program wraps itself in
//! `TooltipShell`, which owns the drop/expand playback per window.

use super::{label, CapsuleAction};
use crate::libraries::backend::UnifiedTelemetry;
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use iced::{Color, Element};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Cpu,
    Gpu,
    Ram,
}

impl Kind {
    /// Which system capsule an id names, if any. This is the registry entry
    /// that ties the id to its renderer, its tooltip program and its geometry.
    pub fn of(id: &str) -> Option<Self> {
        match id {
            "cpu" => Some(Self::Cpu),
            "gpu" => Some(Self::Gpu),
            "ram" => Some(Self::Ram),
            _ => None,
        }
    }

    /// Minimum width the system tooltip asks for (0 = no minimum).
    pub fn tooltip_min_width(self) -> u32 {
        match self {
            Self::Ram => 540,
            _ => 0,
        }
    }

    /// Minimum height the system tooltip asks for (0 = no minimum).
    pub fn tooltip_min_height(self) -> u32 {
        match self {
            Self::Ram => 480,
            _ => 0,
        }
    }
}

fn status_col(theme: &ShellTheme, danger: bool, warn: bool) -> Color {
    if danger {
        theme.danger
    } else if warn {
        theme.warning
    } else {
        theme.text
    }
}

/// Colour for the filler digits of a system readout. With a bar background
/// set, capsules are clear and the fillers are invisible instead of showing
/// the palette colour.
fn pad_color(settings: &ShellSettings, theme: &ShellTheme) -> Color {
    if crate::bar::background::enabled(settings) {
        Color::TRANSPARENT
    } else {
        theme.background
    }
}

/// Push `val` zero-padded to `width` characters followed by `suffix`.
///
/// The padding is drawn in `pad_col` so the digits stay right-aligned
/// without a visible filler.
fn push_num(
    segments: &mut Vec<(String, Color)>,
    pad_col: Color,
    val: u32,
    width: usize,
    suffix: &str,
    col: Color,
    space_col: Color,
) {
    let s = val.to_string();
    let pad = width.saturating_sub(s.len());
    segments.push((" ".to_string(), space_col));
    if pad > 0 {
        segments.push(("0".repeat(pad), pad_col));
    }
    segments.push((format!("{}{}", s, suffix), col));
}

fn render_cpu<'a, Message: 'a>(
    telemetry: &'a UnifiedTelemetry,
    theme: &ShellTheme,
    settings: &ShellSettings,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let danger = telemetry.cpu.temp_c >= theme.cpu_temp_danger
        || u32::from(telemetry.cpu.usage_pct) >= theme.cpu_usage_danger;
    let warn = telemetry.cpu.temp_c >= theme.cpu_temp_warn
        || u32::from(telemetry.cpu.usage_pct) >= theme.cpu_usage_warn;
    let val_col = status_col(theme, danger, warn);
    let border_col = if val_col == theme.text {
        theme.border
    } else {
        val_col
    };

    let usage = telemetry.cpu.usage_pct.to_string();
    let pad = 3usize.saturating_sub(usage.len());
    let mut segments: Vec<(String, Color)> = vec![
        ("CPU:".to_string(), theme.success),
        (" ".to_string(), theme.success),
    ];
    if pad > 0 {
        segments.push(("0".repeat(pad), pad_color(settings, theme)));
    }
    segments.push((format!("{}% {}°C", usage, telemetry.cpu.temp_c), val_col));
    (
        label::<Message>(segments, theme.font_size_normal),
        CapsuleAction::OpenOverlay("cpu".into()),
        border_col,
    )
}

fn render_gpu<'a, Message: 'a>(
    telemetry: &'a UnifiedTelemetry,
    theme: &ShellTheme,
    settings: &ShellSettings,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let (temp_warn, temp_danger, vram_warn, vram_danger) = if telemetry.gpu_selected_idx == 0 {
        (
            theme.gpu0_temp_warn,
            theme.gpu0_temp_danger,
            theme.gpu0_vram_warn,
            theme.gpu0_vram_danger,
        )
    } else {
        (
            settings.hardware.gpu1.temp_warn,
            settings.hardware.gpu1.temp_danger,
            settings.hardware.gpu1.vram_warn,
            settings.hardware.gpu1.vram_danger,
        )
    };
    let temp_col = status_col(
        theme,
        telemetry.gpu.temp_c >= temp_danger,
        telemetry.gpu.temp_c >= temp_warn,
    );
    let vram_col = status_col(
        theme,
        telemetry.gpu.vram_free_gib <= vram_danger,
        telemetry.gpu.vram_free_gib <= vram_warn,
    );
    let usage_danger = telemetry.gpu.usage_pct >= 90;
    let usage_warn = telemetry.gpu.usage_pct >= 75;
    let usage_col = status_col(theme, usage_danger, usage_warn);
    let val_col = if telemetry.gpu.temp_c >= temp_danger
        || telemetry.gpu.vram_free_gib <= vram_danger
        || usage_danger
    {
        theme.danger
    } else if telemetry.gpu.temp_c >= temp_warn
        || telemetry.gpu.vram_free_gib <= vram_warn
        || usage_warn
    {
        theme.warning
    } else {
        theme.text
    };

    let name = if telemetry.gpu.name.is_empty() {
        "GPU".to_string()
    } else {
        telemetry.gpu.name.clone()
    };
    let mut segments: Vec<(String, Color)> = vec![(format!("{}:", name), theme.success)];
    let pad_col = pad_color(settings, theme);
    push_num(
        &mut segments,
        pad_col,
        telemetry.gpu.usage_pct as u32,
        3,
        "%",
        usage_col,
        val_col,
    );
    push_num(
        &mut segments,
        pad_col,
        telemetry.gpu.temp_c,
        3,
        "°C",
        temp_col,
        val_col,
    );
    push_num(
        &mut segments,
        pad_col,
        telemetry.gpu.power_w,
        3,
        "W",
        val_col,
        val_col,
    );
    push_num(
        &mut segments,
        pad_col,
        telemetry.gpu.vram_free_gib,
        2,
        "GiB",
        vram_col,
        val_col,
    );

    let border_col = if val_col == theme.text {
        theme.border
    } else {
        val_col
    };
    (
        label::<Message>(segments, theme.font_size_normal),
        CapsuleAction::OpenOverlay("gpu".into()),
        border_col,
    )
}

fn render_ram<'a, Message: 'a>(
    telemetry: &'a UnifiedTelemetry,
    theme: &ShellTheme,
    settings: &ShellSettings,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let display = if telemetry.ram.effective_avail_gib > 0.0 {
        telemetry.ram.effective_avail_gib
    } else {
        telemetry.ram.available_gib
    };
    let warn_gib = theme.ram_warn_gib as f32;
    let danger_gib = theme.ram_danger_gib as f32;
    let val_col = status_col(theme, display <= danger_gib, display <= warn_gib);

    let mut segments: Vec<(String, Color)> = vec![("RAM:".to_string(), theme.success)];
    if display == 0.0 {
        segments.push((" -- GiB".to_string(), val_col));
    } else {
        let num = format!("{:.1}", display);
        let (int_part, frac_part) = num.split_once('.').unwrap_or((num.as_str(), ""));
        let pad = 2usize.saturating_sub(int_part.len());
        segments.push((" ".to_string(), val_col));
        if pad > 0 {
            segments.push(("0".repeat(pad), pad_color(settings, theme)));
        }
        segments.push((format!("{}.{} GiB", int_part, frac_part), val_col));
    }
    let border_col = if display <= danger_gib {
        theme.danger
    } else if display <= warn_gib {
        theme.warning
    } else {
        theme.border
    };
    (
        label::<Message>(segments, theme.font_size_normal),
        CapsuleAction::OpenOverlay("ram".into()),
        border_col,
    )
}

pub(super) fn render<'a, Message: 'a>(
    id: &str,
    telemetry: &'a UnifiedTelemetry,
    theme: &ShellTheme,
    settings: &ShellSettings,
) -> Option<(Element<'a, Message>, CapsuleAction, Color)> {
    Some(match Kind::of(id)? {
        Kind::Cpu => render_cpu(telemetry, theme, settings),
        Kind::Gpu => render_gpu(telemetry, theme, settings),
        Kind::Ram => render_ram(telemetry, theme, settings),
    })
}

#[cfg(test)]
mod tests {
    use super::Kind;

    #[test]
    fn ids_map_to_system_capsules() {
        assert_eq!(Kind::of("cpu"), Some(Kind::Cpu));
        assert_eq!(Kind::of("gpu"), Some(Kind::Gpu));
        assert_eq!(Kind::of("ram"), Some(Kind::Ram));
        assert_eq!(Kind::of("weather"), None);
        assert_eq!(Kind::of("custom:foo"), None);
    }

    /// These are the sizes the tooltip windows were pinned to before the
    /// capsules owned their geometry; a change here changes the animation's
    /// target size.
    #[test]
    fn tooltip_geometry_is_unchanged() {
        assert_eq!(Kind::Cpu.tooltip_min_width(), 0);
        assert_eq!(Kind::Gpu.tooltip_min_width(), 0);
        assert_eq!(Kind::Ram.tooltip_min_width(), 540);
        assert_eq!(Kind::Cpu.tooltip_min_height(), 0);
        assert_eq!(Kind::Gpu.tooltip_min_height(), 0);
        assert_eq!(Kind::Ram.tooltip_min_height(), 480);
    }
}
