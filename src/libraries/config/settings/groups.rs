//! Nested field groups for [`ShellSettings`].
//!
//! Every group is `#[serde(flatten)]`ed into `ShellSettings`, so the JSON keys
//! stay exactly as they were before the nesting.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::super::theme::Base16Palette;
use super::{CustomModuleDef, GpuThresholds, ScreenshotSaveFormat, UnifiedItem, WindowDim};

/// Largest anti-burn-in pixel step the settings allow.
pub const BURN_IN_MAX_SHIFT_PX: u32 = 8;
/// Largest anti-burn-in color turn the settings allow, in degrees.
pub const BURN_IN_MAX_COLOR_SHIFT_DEG: u32 = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BarSettings {
    // ── Bar, typography and spacing ───────────────────────────────────────
    #[serde(default = "super::default_bar_height", alias = "barHeight")]
    pub bar_height: u32,
    #[serde(default = "super::default_font_size", alias = "globalFontSize")]
    pub global_font_size: u16,
    #[serde(
        default = "super::default_overlay_font_size",
        alias = "overlayFontSize"
    )]
    pub overlay_font_size: u16,
    #[serde(
        default = "super::default_tooltip_font_size",
        alias = "tooltipFontSize"
    )]
    pub tooltip_font_size: u16,
    #[serde(default = "super::default_slant_width", alias = "slantWidth")]
    pub slant_width: f32,
    #[serde(default = "super::default_slant_mode", alias = "slantStyleMode")]
    pub slant_mode: String,
    #[serde(default = "super::default_bar_shape", alias = "barShapeStyle")]
    pub bar_shape: String,
    /// Path to a still image or animated GIF drawn behind the bar. Empty
    /// uses the palette background colour.
    #[serde(default, alias = "barBackground")]
    pub bar_background: String,
    #[serde(default = "super::default_bar_shape", alias = "moduleShapeStyle")]
    pub module_shape: String,
    #[serde(
        default = "super::default_global_border_width",
        alias = "globalBorderWidth"
    )]
    pub global_border_width: f32,
    #[serde(
        default = "super::default_control_border_width",
        alias = "controlBorderWidth"
    )]
    pub control_border_width: f32,
    #[serde(default = "super::default_global_padding", alias = "globalPadding")]
    pub global_padding: u16,
    #[serde(default = "super::default_capsule_spacing", alias = "capsuleSpacing")]
    pub capsule_spacing: i32,
    #[serde(
        default = "super::default_capsule_internal_padding",
        alias = "capsuleInternalPadding"
    )]
    pub capsule_internal_padding: u32,
    #[serde(default = "super::default_tray_width", alias = "trayWidth")]
    pub tray_width: u32,
    #[serde(default = "super::default_tray_timeout", alias = "trayTimeout")]
    pub tray_timeout_sec: u32,
    #[serde(default = "super::default_tray_icon_size", alias = "trayIconSize")]
    pub tray_icon_size: u32,
    #[serde(
        default = "super::default_launcher_icon_size",
        alias = "launcherIconSize"
    )]
    pub launcher_icon_size: u32,
    // ── Anti-burn-in (pixel shift) ───────────────────────────────────────
    #[serde(
        default = "crate::libraries::util::default_true",
        alias = "burnInEnabled"
    )]
    pub burn_in_enabled: bool,
    #[serde(
        default = "super::default_burn_in_interval_sec",
        alias = "burnInIntervalSec"
    )]
    pub burn_in_interval_sec: u64,
    #[serde(default = "super::default_burn_in_shift_px", alias = "burnInShiftPx")]
    pub burn_in_shift_px: u32,
    #[serde(
        default = "super::default_burn_in_color_shift",
        alias = "burnInColorShift"
    )]
    pub burn_in_color_shift: u32,
    // ── Weather location ──────────────────────────────────────────────────
    /// Latitude for the weather capsule. Set both this and
    /// `weather_longitude` to skip the IP lookup; the lookup sends your
    /// address to a third party and can fail when offline.
    #[serde(default, alias = "weatherLatitude")]
    pub weather_latitude: Option<f64>,
    #[serde(default, alias = "weatherLongitude")]
    pub weather_longitude: Option<f64>,
}

impl BarSettings {
    /// Smallest capsule spacing. Slanted modules can interlock and overlap,
    /// down to -50. Other shapes stop at 0.
    pub fn min_capsule_spacing(&self) -> i32 {
        if self.module_shape == "slant" {
            -50
        } else {
            0
        }
    }

    /// Spacing after the safe overlap limit is applied.
    pub fn safe_capsule_spacing(&self) -> i32 {
        self.capsule_spacing.clamp(self.min_capsule_spacing(), 40)
    }
}

impl Default for BarSettings {
    fn default() -> Self {
        Self {
            bar_height: super::default_bar_height(),
            global_font_size: super::default_font_size(),
            overlay_font_size: super::default_overlay_font_size(),
            tooltip_font_size: super::default_tooltip_font_size(),
            slant_width: super::default_slant_width(),
            slant_mode: super::default_slant_mode(),
            bar_shape: super::default_bar_shape(),
            bar_background: String::new(),
            module_shape: "slant".into(),
            global_border_width: super::default_global_border_width(),
            control_border_width: super::default_control_border_width(),
            global_padding: super::default_global_padding(),
            capsule_spacing: super::default_capsule_spacing(),
            capsule_internal_padding: super::default_capsule_internal_padding(),
            tray_width: super::default_tray_width(),
            tray_timeout_sec: super::default_tray_timeout(),
            tray_icon_size: super::default_tray_icon_size(),
            launcher_icon_size: super::default_launcher_icon_size(),
            burn_in_enabled: true,
            burn_in_interval_sec: super::default_burn_in_interval_sec(),
            burn_in_shift_px: super::default_burn_in_shift_px(),
            burn_in_color_shift: super::default_burn_in_color_shift(),
            weather_latitude: None,
            weather_longitude: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TooltipSettings {
    // ── Tooltips ──────────────────────────────────────────────────────────
    #[serde(default = "super::default_tooltip_drop_ms", alias = "tooltipDropMs")]
    pub tooltip_drop_ms: u32,
    #[serde(
        default = "super::default_tooltip_expand_ms",
        alias = "tooltipExpandMs"
    )]
    pub tooltip_expand_ms: u32,
    #[serde(default = "super::default_tooltip_width_px", alias = "tooltipWidthPx")]
    pub tooltip_width_px: u32,
    #[serde(
        default = "super::default_tooltip_height_px",
        alias = "tooltipHeightPx"
    )]
    pub tooltip_height_px: u32,
    #[serde(default = "super::default_tooltip_pause_ms", alias = "tooltipPauseMs")]
    pub tooltip_pause_ms: u32,
    #[serde(default, alias = "tooltipOffsetLeft")]
    pub tooltip_offset_left: Option<i32>,
    #[serde(default, alias = "tooltipOffsetRight")]
    pub tooltip_offset_right: Option<i32>,
    #[serde(default, alias = "tooltipSizes")]
    pub tooltip_sizes: HashMap<String, (u32, u32)>,
}

impl Default for TooltipSettings {
    fn default() -> Self {
        Self {
            tooltip_drop_ms: super::default_tooltip_drop_ms(),
            tooltip_expand_ms: super::default_tooltip_expand_ms(),
            tooltip_width_px: super::default_tooltip_width_px(),
            tooltip_height_px: super::default_tooltip_height_px(),
            tooltip_pause_ms: super::default_tooltip_pause_ms(),
            tooltip_offset_left: None,
            tooltip_offset_right: None,
            tooltip_sizes: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareSettings {
    // ── Hardware thresholds and GPUs ──────────────────────────────────────
    #[serde(default = "super::default_cpu_temp_warn", alias = "cpuTempWarn")]
    pub cpu_temp_warn: u32,
    #[serde(default = "super::default_cpu_temp_danger", alias = "cpuTempDanger")]
    pub cpu_temp_danger: u32,
    #[serde(default = "super::default_cpu_usage_warn", alias = "cpuUsageWarn")]
    pub cpu_usage_warn: u32,
    #[serde(default = "super::default_cpu_usage_danger", alias = "cpuUsageDanger")]
    pub cpu_usage_danger: u32,
    #[serde(default = "super::default_ram_warn_gib", alias = "ramWarnGib")]
    pub ram_warn_gib: u32,
    #[serde(default = "super::default_ram_danger_gib", alias = "ramDangerGib")]
    pub ram_danger_gib: u32,
    #[serde(default, alias = "gpu0")]
    pub gpu0: GpuThresholds,
    #[serde(default = "super::default_gpu1", alias = "gpu1")]
    pub gpu1: GpuThresholds,
    #[serde(
        default = "super::default_gpu_selected_id",
        alias = "gpuSelectedId",
        alias = "gpu_selected"
    )]
    pub gpu_selected_id: String,
    #[serde(
        default = "super::default_poll_interval",
        alias = "hardwarePollInterval",
        alias = "hardware_poll_interval_ms"
    )]
    pub hardware_poll_interval_ms: u64,
}

impl Default for HardwareSettings {
    fn default() -> Self {
        Self {
            cpu_temp_warn: super::default_cpu_temp_warn(),
            cpu_temp_danger: super::default_cpu_temp_danger(),
            cpu_usage_warn: super::default_cpu_usage_warn(),
            cpu_usage_danger: super::default_cpu_usage_danger(),
            ram_warn_gib: super::default_ram_warn_gib(),
            ram_danger_gib: super::default_ram_danger_gib(),
            gpu0: GpuThresholds::default(),
            gpu1: super::default_gpu1(),
            gpu_selected_id: super::default_gpu_selected_id(),
            hardware_poll_interval_ms: super::default_poll_interval(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationSettings {
    // ── Notifications and alarms ──────────────────────────────────────────
    #[serde(
        default = "crate::libraries::util::default_true",
        alias = "notificationsEnabled"
    )]
    pub notifications_enabled: bool,
    #[serde(default = "super::default_notif_hold", alias = "notifHoldDurationSec")]
    pub notif_hold_duration_sec: u64,
    #[serde(default = "super::default_notif_volume", alias = "notifVolume")]
    pub notif_volume: u32,
    #[serde(default, alias = "notifTtsReadBody")]
    pub notif_tts_read_body: bool,
    #[serde(default = "super::default_notif_corner", alias = "notifCorner")]
    pub notif_corner: String,
    #[serde(
        default = "super::default_notif_shape",
        alias = "notificationShapeStyle"
    )]
    pub notif_shape: String,
    #[serde(default = "super::default_notif_screen", alias = "notifScreenName")]
    pub notif_screen_name: String,
    #[serde(default = "super::default_bar_monitor", alias = "barMonitor")]
    pub bar_monitor: String,
    #[serde(default = "super::default_notif_baseline", alias = "notifBaselineY")]
    pub notif_baseline_y: i32,
    #[serde(default = "super::default_notif_margin_x", alias = "notifMarginX")]
    pub notif_margin_x: i32,
    #[serde(default = "super::default_notif_overlap", alias = "notifStackOverlap")]
    pub notif_stack_overlap: i32,
    #[serde(default = "super::default_notif_card_width", alias = "notifCardWidth")]
    pub notif_card_width: u32,
    #[serde(
        default = "super::default_notif_card_height",
        alias = "notifCardHeight"
    )]
    pub notif_card_height: u32,
    #[serde(default = "super::default_slide_in", alias = "notifSlideInDurationMs")]
    pub notif_slide_in_ms: u32,
    #[serde(default = "super::default_drop_pause", alias = "notifDropPauseMs")]
    pub notif_drop_pause_ms: u32,
    #[serde(
        default = "super::default_drop_distance",
        alias = "notifDropDistancePx"
    )]
    pub notif_drop_distance_px: u32,
    #[serde(default = "super::default_summary_size", alias = "textSummarySize")]
    pub notif_summary_size: u16,
    #[serde(default = "super::default_body_size", alias = "textBodySize")]
    pub notif_body_size: u16,
    #[serde(default = "super::default_notif_icon_size", alias = "notifIconSize")]
    pub notif_icon_size: u32,
    #[serde(default = "super::default_excluded", alias = "notifExcludedStr")]
    pub notif_excluded: String,
    #[serde(default, alias = "alarmSound")]
    pub alarm_sound: Option<String>,
    #[serde(
        default = "super::default_alarm_sound_duration",
        alias = "alarmSoundDurationSec"
    )]
    pub alarm_sound_duration_sec: u32,
    #[serde(
        default = "super::default_alarm_sound_volume",
        alias = "alarmSoundVolume"
    )]
    pub alarm_sound_volume: u32,
    #[serde(default, alias = "ttsCommand")]
    pub tts_command: Option<String>,
}

impl NotificationSettings {
    /// App or desktop-entry names listed in `notif_excluded` (comma separated).
    /// Empty entries are skipped, so trailing commas are harmless.
    fn excluded_apps(&self) -> impl Iterator<Item = &str> {
        self.notif_excluded
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
    }

    /// Whether a notification from `app_name` / `desktop_entry` should be
    /// dropped. Matching is a case-insensitive exact name comparison.
    pub fn is_app_excluded(&self, app_name: &str, desktop_entry: Option<&str>) -> bool {
        let excluded = |name: &str| {
            let name = name.trim();
            !name.is_empty()
                && self
                    .excluded_apps()
                    .any(|entry| entry.eq_ignore_ascii_case(name))
        };
        excluded(app_name) || desktop_entry.is_some_and(excluded)
    }
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            notifications_enabled: true,
            notif_hold_duration_sec: super::default_notif_hold(),
            notif_volume: super::default_notif_volume(),
            notif_tts_read_body: false,
            notif_corner: super::default_notif_corner(),
            notif_shape: super::default_notif_shape(),
            notif_screen_name: super::default_notif_screen(),
            bar_monitor: super::default_bar_monitor(),
            notif_baseline_y: super::default_notif_baseline(),
            notif_margin_x: super::default_notif_margin_x(),
            notif_stack_overlap: super::default_notif_overlap(),
            notif_card_width: super::default_notif_card_width(),
            notif_card_height: super::default_notif_card_height(),
            notif_slide_in_ms: super::default_slide_in(),
            notif_drop_pause_ms: super::default_drop_pause(),
            notif_drop_distance_px: super::default_drop_distance(),
            notif_summary_size: super::default_summary_size(),
            notif_body_size: super::default_body_size(),
            notif_icon_size: super::default_notif_icon_size(),
            notif_excluded: super::default_excluded(),
            alarm_sound: None,
            alarm_sound_duration_sec: super::default_alarm_sound_duration(),
            alarm_sound_volume: super::default_alarm_sound_volume(),
            tts_command: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleSettings {
    // ── Bar contents, modules and profiles ────────────────────────────────
    #[serde(
        default = "super::default_bar_left",
        alias = "barLeft",
        alias = "barLeftModules"
    )]
    pub bar_left: Vec<String>,
    #[serde(
        default = "super::default_bar_center",
        alias = "barCenter",
        alias = "barCenterModules"
    )]
    pub bar_center: Vec<String>,
    #[serde(
        default = "super::default_bar_right",
        alias = "barRight",
        alias = "barRightModules"
    )]
    pub bar_right: Vec<String>,
    /// Modules shown on the optional second bar row below the main row.
    #[serde(default, alias = "barBottom", alias = "barBottomModules")]
    pub bar_bottom: Vec<String>,
    /// Per-module placement on the second row: "left", "center" or "right".
    #[serde(default, alias = "barBottomAlign")]
    pub bar_bottom_align: HashMap<String, String>,
    /// Built-in modules that span both bar rows on the left or right side.
    /// Custom modules keep the same option in `CustomModuleDef::span_rows`.
    #[serde(default, alias = "spanRows")]
    pub span_rows: HashMap<String, bool>,
    #[serde(default = "super::default_visible_capsules", alias = "visibleCapsules")]
    pub visible_capsules: HashMap<String, bool>,
    #[serde(default, alias = "unifiedItems")]
    pub unified_items: Vec<UnifiedItem>,
    #[serde(default, alias = "customModules")]
    pub custom_modules: Vec<CustomModuleDef>,
    #[serde(default, alias = "standaloneWindows")]
    pub standalone_windows: HashMap<String, WindowDim>,
}

impl Default for ModuleSettings {
    fn default() -> Self {
        Self {
            bar_left: super::default_bar_left(),
            bar_center: super::default_bar_center(),
            bar_right: super::default_bar_right(),
            bar_bottom: Vec::new(),
            bar_bottom_align: HashMap::new(),
            span_rows: HashMap::new(),
            visible_capsules: super::default_visible_capsules(),
            unified_items: Vec::new(),
            custom_modules: Vec::new(),
            standalone_windows: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlaySettings {
    // ── Overlays, rendering and theme ─────────────────────────────────────
    #[serde(default = "super::default_overlay_width", alias = "overlayWidth")]
    pub overlay_width: u32,
    #[serde(default = "super::default_overlay_height", alias = "overlayHeight")]
    pub overlay_height: u32,
    #[serde(
        default = "super::default_overlay_cut",
        alias = "overlayCut",
        alias = "overlay_cut",
        alias = "launcherCut",
        alias = "launcher_cut"
    )]
    pub overlay_cut: u32,
    #[serde(
        default = "super::default_overlay_angle",
        alias = "overlayAngle",
        alias = "overlay_angle",
        alias = "launcherAngle",
        alias = "launcher_angle"
    )]
    pub overlay_angle: u32,
    #[serde(default, alias = "customColors", alias = "palette")]
    pub palette: Base16Palette,
    /// Which renderer the shell starts with: "auto" (wgpu, tiny-skia if it
    /// cannot start), "wgpu" or "cpu". Read in `main` before iced starts.
    #[serde(default = "super::default_render_mode", alias = "renderMode")]
    pub render_mode: String,
    /// `vendor:device` of the GPU wgpu should use, e.g. "1002:744c".
    /// Empty means let the driver choose.
    #[serde(default, alias = "renderGpu")]
    pub render_gpu: String,
    /// Sway magnifier lens zoom factor (1.0x to 8.0x).
    #[serde(default = "super::default_magnifier_zoom", alias = "magnifierZoom")]
    pub magnifier_zoom: f32,
    /// Sway magnifier lens radius in pixels (32 to 1000).
    #[serde(default = "super::default_magnifier_radius", alias = "magnifierRadius")]
    pub magnifier_radius: u32,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            overlay_width: super::default_overlay_width(),
            overlay_height: super::default_overlay_height(),
            overlay_cut: super::default_overlay_cut(),
            overlay_angle: super::default_overlay_angle(),
            palette: Base16Palette::default(),
            render_mode: super::default_render_mode(),
            render_gpu: String::new(),
            magnifier_zoom: super::default_magnifier_zoom(),
            magnifier_radius: super::default_magnifier_radius(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailSettings {
    // ── Email and media ───────────────────────────────────────────────────
    #[serde(
        default = "crate::libraries::util::default_true",
        alias = "emailHideLabeledFromInbox"
    )]
    pub email_hide_labeled_from_inbox: bool,
    #[serde(default, alias = "emailInboxExcludeFolders")]
    pub email_inbox_exclude_folders: Vec<String>,
    #[serde(default)]
    pub attachment_download_dir: String,
}

impl Default for EmailSettings {
    fn default() -> Self {
        Self {
            email_hide_labeled_from_inbox: true,
            email_inbox_exclude_folders: Vec::new(),
            attachment_download_dir: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MediaSettings {
    #[serde(default, alias = "musicDirs", alias = "musicFolders")]
    pub music_dirs: Vec<String>,
    #[serde(default, alias = "screenshotSaveFormat")]
    pub screenshot_save_format: ScreenshotSaveFormat,
}
