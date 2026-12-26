use iced::Color;
use serde::{Deserialize, Serialize};

use super::settings::ShellSettings;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Base16Palette {
    #[serde(default = "default_base00", alias = "base00")]
    pub base00: String,
    #[serde(default = "default_base01", alias = "base01")]
    pub base01: String,
    #[serde(default = "default_base02", alias = "base02")]
    pub base02: String,
    #[serde(default = "default_base03", alias = "base03")]
    pub base03: String,
    #[serde(default = "default_base04", alias = "base04")]
    pub base04: String,
    #[serde(default = "default_base05", alias = "base05")]
    pub base05: String,
    #[serde(default = "default_base06", alias = "base06")]
    pub base06: String,
    #[serde(default = "default_base07", alias = "base07")]
    pub base07: String,
    #[serde(default = "default_base08", alias = "base08")]
    pub base08: String,
    #[serde(default = "default_base09", alias = "base09")]
    pub base09: String,
    #[serde(default = "default_base0a", alias = "base0A", alias = "base0a")]
    pub base0a: String,
    #[serde(default = "default_base0b", alias = "base0B", alias = "base0b")]
    pub base0b: String,
    #[serde(default = "default_base0c", alias = "base0C", alias = "base0c")]
    pub base0c: String,
    #[serde(default = "default_base0d", alias = "base0D", alias = "base0d")]
    pub base0d: String,
    #[serde(default = "default_base0e", alias = "base0E", alias = "base0e")]
    pub base0e: String,
    #[serde(default = "default_base0f", alias = "base0F", alias = "base0f")]
    pub base0f: String,
}

/// One list for each palette slot: field name, serde default function and
/// fallback colour.
macro_rules! base16_defaults {
    ($(($field:ident, $default:ident, $value:literal)),* $(,)?) => {
        $(
            fn $default() -> String {
                $value.to_string()
            }
        )*

        impl Default for Base16Palette {
            fn default() -> Self {
                Self { $($field: $default()),* }
            }
        }
    };
}

base16_defaults! {
    (base00, default_base00, "#0f0f0f"),
    (base01, default_base01, "#0f0f0f"),
    (base02, default_base02, "#1a1a1a"),
    (base03, default_base03, "#003399"),
    (base04, default_base04, "#4d4e93"),
    (base05, default_base05, "#f7f700"),
    (base06, default_base06, "#ebdbb2"),
    (base07, default_base07, "#cccccc"),
    (base08, default_base08, "#ff0000"),
    (base09, default_base09, "#fe8019"),
    (base0a, default_base0a, "#fabd2f"),
    (base0b, default_base0b, "#545454"),
    (base0c, default_base0c, "#04f100"),
    (base0d, default_base0d, "#003399"),
    (base0e, default_base0e, "#675ddb"),
    (base0f, default_base0f, "#ff8019"),
}

/// Parse `#RRGGBB` or `#RRGGBBAA` into channels. Invalid text gives white.
fn parse_hex(hex: &str) -> (u8, u8, u8, u8) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.is_ascii() && (clean.len() == 6 || clean.len() == 8) {
        let parse = |a: usize, b: usize| u8::from_str_radix(&clean[a..b], 16);
        if let (Ok(r), Ok(g), Ok(b)) = (parse(0, 2), parse(2, 4), parse(4, 6)) {
            let a = if clean.len() == 8 {
                parse(6, 8).unwrap_or(255)
            } else {
                255
            };
            return (r, g, b, a);
        }
    }
    (255, 255, 255, 255)
}

/// Parse a hex color to its RGB channels, ignoring alpha.
pub fn hex_to_rgb(hex: &str) -> (u8, u8, u8) {
    let (r, g, b, _) = parse_hex(hex);
    (r, g, b)
}

pub fn hex_to_color(hex: &str) -> Color {
    let (r, g, b, a) = parse_hex(hex);
    if a == 255 {
        Color::from_rgb8(r, g, b)
    } else {
        Color::from_rgba8(r, g, b, (a as f32) / 255.0)
    }
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let sat = if max <= f32::EPSILON {
        0.0
    } else {
        delta / max
    };
    (hue.rem_euclid(360.0), sat, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = h.rem_euclid(360.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0).floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        (r + m).clamp(0.0, 1.0),
        (g + m).clamp(0.0, 1.0),
        (b + m).clamp(0.0, 1.0),
    )
}

/// Turn the hue of `color` by `degrees` and keep saturation and alpha.
///
/// Black, white and grey have no hue, so a hue turn alone leaves them the
/// same. Every color also gets a small tint toward a hue set by `degrees`
/// and a small brightness change, so those pixels move too.
/// `COLOR_SHIFT_MAX_DEG` is the largest angle the setting allows; it scales
/// the tint and brightness so a bigger setting gives a bigger change.
pub const COLOR_SHIFT_MAX_DEG: f32 = super::settings::BURN_IN_MAX_COLOR_SHIFT_DEG as f32;

pub fn shift_hue(color: Color, degrees: f32) -> Color {
    let (h, s, v) = rgb_to_hsv(color.r, color.g, color.b);
    let (r, g, b) = hsv_to_rgb(h + degrees, s, v);
    // Tint and brightness follow the angle, in [-1, 1].
    let amount = (degrees / COLOR_SHIFT_MAX_DEG).clamp(-1.0, 1.0);
    // Up to 0.08 (~20/255) of tint and +-12% brightness at the max angle.
    let tint = 0.08 * amount.abs();
    let (tr, tg, tb) = hsv_to_rgb(degrees.rem_euclid(360.0), 1.0, 1.0);
    let bright = 1.0 + 0.12 * amount;
    Color {
        r: (r * bright + tr * tint).clamp(0.0, 1.0),
        g: (g * bright + tg * tint).clamp(0.0, 1.0),
        b: (b * bright + tb * tint).clamp(0.0, 1.0),
        a: color.a,
    }
}

#[derive(Debug, Clone)]
pub struct ShellTheme {
    pub palette: Base16Palette,
    pub background: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub border: Color,
    pub muted: Color,
    pub text: Color,
    pub text_strong: Color,
    pub danger: Color,
    pub warning: Color,
    pub caution: Color,
    pub success: Color,
    pub focus: Color,
    pub font_size_normal: u16,
    pub font_size_overlay: u16,
    pub border_width: f32,
    pub control_border_width: f32,
    pub slant_width: f32,
    pub cpu_temp_warn: u32,
    pub cpu_temp_danger: u32,
    pub cpu_usage_warn: u32,
    pub cpu_usage_danger: u32,
    pub ram_warn_gib: u32,
    pub ram_danger_gib: u32,
    pub gpu0_temp_warn: u32,
    pub gpu0_temp_danger: u32,
    pub gpu0_vram_warn: u32,
    pub gpu0_vram_danger: u32,
    pub overlay_cut: f32,
    pub overlay_angle: f32,
    /// Ratio overlay controls and type are drawn at (1.0 for the bar).
    pub scale: f32,
}

impl ShellTheme {
    /// Copy of this theme with its type sizes multiplied by `f`.
    ///
    /// Overlay views are laid out against a 1000 px tall card, so they render
    /// with `theme.scaled(settings.overlay_scale())`: resizing an overlay then
    /// scales its type with it instead of only moving the edges.
    pub fn scaled(&self, f: f32) -> Self {
        if (f - 1.0).abs() < f32::EPSILON {
            return self.clone();
        }
        let mut scaled = self.clone();
        scaled.scale = f;
        scaled.font_size_normal = ((scaled.font_size_normal as f32) * f).round().max(6.0) as u16;
        scaled.font_size_overlay = ((scaled.font_size_overlay as f32) * f).round().max(6.0) as u16;
        scaled
    }

    /// Copy of this theme with every color hue turned by `degrees`.
    ///
    /// The anti-burn-in color shift uses this. Saturation, brightness and
    /// alpha stay the same, so only the tint changes.
    pub fn with_hue_shift(&self, degrees: f32) -> Self {
        if degrees.abs() < f32::EPSILON {
            return self.clone();
        }
        let mut shifted = self.clone();
        shifted.background = shift_hue(shifted.background, degrees);
        shifted.surface = shift_hue(shifted.surface, degrees);
        shifted.surface_alt = shift_hue(shifted.surface_alt, degrees);
        shifted.border = shift_hue(shifted.border, degrees);
        shifted.muted = shift_hue(shifted.muted, degrees);
        shifted.text = shift_hue(shifted.text, degrees);
        shifted.text_strong = shift_hue(shifted.text_strong, degrees);
        shifted.danger = shift_hue(shifted.danger, degrees);
        shifted.warning = shift_hue(shifted.warning, degrees);
        shifted.caution = shift_hue(shifted.caution, degrees);
        shifted.success = shift_hue(shifted.success, degrees);
        shifted.focus = shift_hue(shifted.focus, degrees);
        shifted
    }

    pub fn from_settings(settings: &ShellSettings) -> Self {
        let palette = &settings.overlay.palette;
        let background = hex_to_color(&palette.base00);
        let surface = hex_to_color(&palette.base01);
        let surface_alt = hex_to_color(&palette.base02);
        let border = hex_to_color(&palette.base03);
        let muted = hex_to_color(&palette.base04);
        let text = hex_to_color(&palette.base05);
        let text_strong = hex_to_color(&palette.base06);
        let danger = hex_to_color(&palette.base08);
        let warning = hex_to_color(&palette.base09);
        let caution = hex_to_color(&palette.base0a);
        let success = hex_to_color(&palette.base0c);
        let focus = hex_to_color(&palette.base0d);

        Self {
            palette: settings.overlay.palette.clone(),
            background,
            surface,
            surface_alt,
            border,
            muted,
            text,
            text_strong,
            danger,
            warning,
            caution,
            success,
            focus,
            font_size_normal: settings.bar.global_font_size,
            font_size_overlay: settings.bar.overlay_font_size,
            border_width: settings.bar.global_border_width,
            control_border_width: settings.bar.control_border_width,
            slant_width: settings.bar.slant_width,
            cpu_temp_warn: settings.hardware.cpu_temp_warn,
            cpu_temp_danger: settings.hardware.cpu_temp_danger,
            cpu_usage_warn: settings.hardware.cpu_usage_warn,
            cpu_usage_danger: settings.hardware.cpu_usage_danger,
            ram_warn_gib: settings.hardware.ram_warn_gib,
            ram_danger_gib: settings.hardware.ram_danger_gib,
            gpu0_temp_warn: settings.hardware.gpu0.temp_warn,
            gpu0_temp_danger: settings.hardware.gpu0.temp_danger,
            gpu0_vram_warn: settings.hardware.gpu0.vram_warn,
            gpu0_vram_danger: settings.hardware.gpu0.vram_danger,
            overlay_cut: settings.overlay.overlay_cut as f32,
            overlay_angle: settings.overlay.overlay_angle as f32,
            scale: 1.0,
        }
    }
}
