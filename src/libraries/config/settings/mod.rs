use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::theme::Base16Palette;

mod cache;
mod friends;

use cache::{SettingsCacheHandle, file_sig, invalidate_settings_cache, lock_cache, settings_cache};
use friends::read_friend_profiles;
pub use friends::{
    FriendProfile, find_friend_profiles_path, load_friend_profiles, save_friend_profiles,
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ContentRule {
    #[serde(default)]
    pub pattern: String,
    #[serde(default)]
    pub readout: String,
    #[serde(default)]
    pub sound_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UnifiedCheck {
    Process { name: String },
    PortOpen { port: u16 },
    SystemdActive { unit: String },
    SystemdInactive { unit: String },
    File { path: String },
    Directory { path: String },
    Mounted { path: String },
    Command { command: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UnifiedToggle {
    Systemctl { action: String, unit: String },
    Podman { action: String, container: String },
    Docker { action: String, container: String },
    Command { command: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedButton {
    pub label: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub else_command: Option<String>,
}

impl UnifiedButton {
    /// Trim a draft button and reject an empty label or an else-branch with no
    /// command. `ok_hint`/`fail_hint` name the two fields in the error message.
    pub fn from_draft(
        index: usize,
        label: &str,
        command: &str,
        else_command: &str,
        ok_hint: &str,
        fail_hint: &str,
    ) -> Result<Self, String> {
        let label = label.trim().to_string();
        if label.is_empty() {
            return Err(format!("Button {} label cannot be empty", index + 1));
        }
        let command = command.trim().to_string();
        let else_command = else_command.trim().to_string();
        if command.is_empty() && !else_command.is_empty() {
            return Err(format!(
                "Button {:?}: fill '{}' before adding an '{}' branch",
                label, ok_hint, fail_hint
            ));
        }
        Ok(Self {
            label,
            command,
            else_command: (!else_command.is_empty()).then_some(else_command),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadoutTrigger {
    #[default]
    Command,
    WhenOk,
    WhenFail,
    OutputContains,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadoutSeverity {
    #[default]
    Success,
    Warning,
    Danger,
    Normal,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UnifiedEventRule {
    #[serde(default)]
    pub trigger: ReadoutTrigger,
    #[serde(default)]
    pub condition: String,
    #[serde(default)]
    pub readout: String,
    #[serde(default)]
    pub severity: ReadoutSeverity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarDisplay {
    #[default]
    WhenOk,
    Always,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedItem {
    pub name: String,
    pub check: UnifiedCheck,
    #[serde(default)]
    pub toggle: Option<UnifiedToggle>,
    #[serde(default)]
    pub toggle_label: Option<String>,
    #[serde(default)]
    pub open_cmd: Option<String>,
    #[serde(default)]
    pub buttons: Vec<UnifiedButton>,
    #[serde(default)]
    pub bar_display: BarDisplay,
    #[serde(default)]
    pub event_rules: Vec<UnifiedEventRule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomExecMode {
    #[default]
    Poll,
    Stream,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomOpenMode {
    #[default]
    Tooltip,
    Overlay,
    CommandOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CustomModuleDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub exec: String,
    #[serde(default)]
    pub exec_mode: CustomExecMode,
    #[serde(default = "default_custom_poll_ms")]
    pub poll_ms: u64,
    #[serde(default)]
    pub json_output: bool,
    #[serde(default)]
    pub fixed_width_px: Option<u32>,
    #[serde(default)]
    pub open_mode: CustomOpenMode,
    #[serde(default)]
    pub left_click_cmd: Option<String>,
    #[serde(default)]
    pub right_click_cmd: Option<String>,
    #[serde(default)]
    pub body_cmd: Option<String>,
    #[serde(default)]
    pub input_prompt: Option<String>,
    #[serde(default)]
    pub input_cmd: Option<String>,
    #[serde(default)]
    pub list_cmd: Option<String>,
    #[serde(default)]
    pub list_action_cmd: Option<String>,
    #[serde(default)]
    pub buttons: Vec<UnifiedButton>,
}

fn default_custom_poll_ms() -> u64 {
    2000
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum ScreenshotSaveFormat {
    /// Fast: ~0.5s for 4K, ~15MB. Universally pasteable.
    #[default]
    Png,
    /// Balanced: ~2-4s for 4K, ~4MB.
    JxlFast,
    /// Smallest: ~15-30s for 4K, ~3MB. For archival.
    JxlBest,
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuThresholds {
    #[serde(default = "default_temp_warn", alias = "tempWarn", alias = "temp_warn")]
    pub temp_warn: u32,
    #[serde(
        default = "default_temp_danger",
        alias = "tempDanger",
        alias = "temp_danger"
    )]
    pub temp_danger: u32,
    #[serde(default = "default_vram_warn", alias = "vramWarn", alias = "vram_warn")]
    pub vram_warn: u32,
    #[serde(
        default = "default_vram_danger",
        alias = "vramDanger",
        alias = "vram_danger"
    )]
    pub vram_danger: u32,
}

fn default_temp_warn() -> u32 {
    70
}
fn default_temp_danger() -> u32 {
    80
}
fn default_vram_warn() -> u32 {
    4
}
fn default_vram_danger() -> u32 {
    2
}

/// The second GPU runs hotter by design (smaller die, shared airflow), so its
/// out-of-the-box thresholds differ from [`GpuThresholds::default`].
fn default_gpu1() -> GpuThresholds {
    GpuThresholds {
        temp_warn: 65,
        temp_danger: 75,
        vram_warn: 1,
        vram_danger: 0,
    }
}

impl Default for GpuThresholds {
    fn default() -> Self {
        Self {
            temp_warn: default_temp_warn(),
            temp_danger: default_temp_danger(),
            vram_warn: default_vram_warn(),
            vram_danger: default_vram_danger(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowDim {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellSettings {
    // ── Bar, typography and spacing ───────────────────────────────────────
    #[serde(default = "default_bar_height", alias = "barHeight")]
    pub bar_height: u32,
    #[serde(default = "default_font_size", alias = "globalFontSize")]
    pub global_font_size: u16,
    #[serde(default = "default_overlay_font_size", alias = "overlayFontSize")]
    pub overlay_font_size: u16,
    #[serde(default = "default_tooltip_font_size", alias = "tooltipFontSize")]
    pub tooltip_font_size: u16,
    #[serde(default = "default_slant_width", alias = "slantWidth")]
    pub slant_width: f32,
    #[serde(default = "default_slant_mode", alias = "slantStyleMode")]
    pub slant_mode: String,
    #[serde(default = "default_bar_shape", alias = "barShapeStyle")]
    pub bar_shape: String,
    #[serde(default = "default_bar_shape", alias = "moduleShapeStyle")]
    pub module_shape: String,
    #[serde(default = "default_global_border_width", alias = "globalBorderWidth")]
    pub global_border_width: f32,
    #[serde(default = "default_control_border_width", alias = "controlBorderWidth")]
    pub control_border_width: f32,
    #[serde(default = "default_global_padding", alias = "globalPadding")]
    pub global_padding: u16,
    #[serde(default = "default_capsule_spacing", alias = "capsuleSpacing")]
    pub capsule_spacing: i32,
    #[serde(
        default = "default_capsule_internal_padding",
        alias = "capsuleInternalPadding"
    )]
    pub capsule_internal_padding: u32,
    #[serde(default = "default_tray_width", alias = "trayWidth")]
    pub tray_width: u32,
    #[serde(default = "default_tray_timeout", alias = "trayTimeout")]
    pub tray_timeout_sec: u32,
    #[serde(default = "default_tray_icon_size", alias = "trayIconSize")]
    pub tray_icon_size: u32,
    #[serde(default = "default_launcher_icon_size", alias = "launcherIconSize")]
    pub launcher_icon_size: u32,
    #[serde(
        default = "default_clipboard_thumbnail_size",
        alias = "clipboardThumbnailSize"
    )]
    pub clipboard_thumbnail_size: u32,
    #[serde(
        default = "default_poll_interval",
        alias = "hardwarePollInterval",
        alias = "hardware_poll_interval_ms"
    )]
    pub hardware_poll_interval_ms: u64,

    // ── Tooltips ──────────────────────────────────────────────────────────
    #[serde(default = "default_tooltip_drop_ms", alias = "tooltipDropMs")]
    pub tooltip_drop_ms: u32,
    #[serde(default = "default_tooltip_expand_ms", alias = "tooltipExpandMs")]
    pub tooltip_expand_ms: u32,
    #[serde(default = "default_tooltip_width_px", alias = "tooltipWidthPx")]
    pub tooltip_width_px: u32,
    #[serde(default = "default_tooltip_height_px", alias = "tooltipHeightPx")]
    pub tooltip_height_px: u32,
    #[serde(default = "default_tooltip_pause_ms", alias = "tooltipPauseMs")]
    pub tooltip_pause_ms: u32,
    #[serde(default, alias = "tooltipOffsetLeft")]
    pub tooltip_offset_left: Option<i32>,
    #[serde(default, alias = "tooltipOffsetRight")]
    pub tooltip_offset_right: Option<i32>,
    #[serde(default, alias = "tooltipSizes")]
    pub tooltip_sizes: HashMap<String, (u32, u32)>,

    // ── Hardware thresholds and GPUs ──────────────────────────────────────
    #[serde(default = "default_cpu_temp_warn", alias = "cpuTempWarn")]
    pub cpu_temp_warn: u32,
    #[serde(default = "default_cpu_temp_danger", alias = "cpuTempDanger")]
    pub cpu_temp_danger: u32,
    #[serde(default = "default_cpu_usage_warn", alias = "cpuUsageWarn")]
    pub cpu_usage_warn: u32,
    #[serde(default = "default_cpu_usage_danger", alias = "cpuUsageDanger")]
    pub cpu_usage_danger: u32,
    #[serde(default = "default_ram_warn_gib", alias = "ramWarnGib")]
    pub ram_warn_gib: u32,
    #[serde(default = "default_ram_danger_gib", alias = "ramDangerGib")]
    pub ram_danger_gib: u32,
    #[serde(default, alias = "gpu0")]
    pub gpu0: GpuThresholds,
    #[serde(default = "default_gpu1", alias = "gpu1")]
    pub gpu1: GpuThresholds,
    #[serde(
        default = "default_gpu_selected_id",
        alias = "gpuSelectedId",
        alias = "gpu_selected"
    )]
    pub gpu_selected_id: String,

    // ── Notifications and alarms ──────────────────────────────────────────
    #[serde(default = "crate::libraries::util::default_true", alias = "notificationsEnabled")]
    pub notifications_enabled: bool,
    #[serde(default = "default_notif_hold", alias = "notifHoldDurationSec")]
    pub notif_hold_duration_sec: u64,
    #[serde(default = "default_notif_volume", alias = "notifVolume")]
    pub notif_volume: u32,
    #[serde(default, alias = "notifTtsReadBody")]
    pub notif_tts_read_body: bool,
    #[serde(default = "default_notif_corner", alias = "notifCorner")]
    pub notif_corner: String,
    #[serde(default = "default_notif_shape", alias = "notificationShapeStyle")]
    pub notif_shape: String,
    #[serde(default = "default_notif_screen", alias = "notifScreenName")]
    pub notif_screen_name: String,
    #[serde(default = "default_bar_monitor", alias = "barMonitor")]
    pub bar_monitor: String,
    #[serde(default = "default_notif_baseline", alias = "notifBaselineY")]
    pub notif_baseline_y: i32,
    #[serde(default = "default_notif_margin_x", alias = "notifMarginX")]
    pub notif_margin_x: i32,
    #[serde(default = "default_notif_overlap", alias = "notifStackOverlap")]
    pub notif_stack_overlap: i32,
    #[serde(default = "default_notif_card_width", alias = "notifCardWidth")]
    pub notif_card_width: u32,
    #[serde(default = "default_notif_card_height", alias = "notifCardHeight")]
    pub notif_card_height: u32,
    #[serde(default = "default_slide_in", alias = "notifSlideInDurationMs")]
    pub notif_slide_in_ms: u32,
    #[serde(default = "default_drop_pause", alias = "notifDropPauseMs")]
    pub notif_drop_pause_ms: u32,
    #[serde(default = "default_drop_distance", alias = "notifDropDistancePx")]
    pub notif_drop_distance_px: u32,
    #[serde(default = "default_summary_size", alias = "textSummarySize")]
    pub notif_summary_size: u16,
    #[serde(default = "default_body_size", alias = "textBodySize")]
    pub notif_body_size: u16,
    #[serde(default = "default_notif_icon_size", alias = "notifIconSize")]
    pub notif_icon_size: u32,
    #[serde(default = "default_excluded", alias = "notifExcludedStr")]
    pub notif_excluded: String,
    #[serde(default, alias = "alarmSound")]
    pub alarm_sound: Option<String>,
    #[serde(
        default = "default_alarm_sound_duration",
        alias = "alarmSoundDurationSec"
    )]
    pub alarm_sound_duration_sec: u32,
    #[serde(default = "default_alarm_sound_volume", alias = "alarmSoundVolume")]
    pub alarm_sound_volume: u32,

    // ── Bar contents, modules and profiles ────────────────────────────────
    #[serde(
        default = "default_bar_left",
        alias = "barLeft",
        alias = "barLeftModules"
    )]
    pub bar_left: Vec<String>,
    #[serde(
        default = "default_bar_center",
        alias = "barCenter",
        alias = "barCenterModules"
    )]
    pub bar_center: Vec<String>,
    #[serde(
        default = "default_bar_right",
        alias = "barRight",
        alias = "barRightModules"
    )]
    pub bar_right: Vec<String>,
    #[serde(default = "default_visible_capsules", alias = "visibleCapsules")]
    pub visible_capsules: HashMap<String, bool>,
    #[serde(default, alias = "unifiedItems")]
    pub unified_items: Vec<UnifiedItem>,
    #[serde(default, alias = "customModules")]
    pub custom_modules: Vec<CustomModuleDef>,
    /// Filled by every load path (`Default` and `load_from_paths`) rather than
    /// by deserialization, so parsing a file never reads the data directory.
    #[serde(default, alias = "friendProfiles")]
    pub friend_profiles: Vec<FriendProfile>,
    #[serde(default, alias = "standaloneWindows")]
    pub standalone_windows: HashMap<String, WindowDim>,

    // ── Overlays, rendering and theme ─────────────────────────────────────
    #[serde(default = "default_overlay_width", alias = "overlayWidth")]
    pub overlay_width: u32,
    #[serde(default = "default_overlay_height", alias = "overlayHeight")]
    pub overlay_height: u32,
    #[serde(
        default = "default_overlay_cut",
        alias = "overlayCut",
        alias = "overlay_cut",
        alias = "launcherCut",
        alias = "launcher_cut"
    )]
    pub overlay_cut: u32,
    #[serde(
        default = "default_overlay_angle",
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
    #[serde(default = "default_render_mode", alias = "renderMode")]
    pub render_mode: String,
    /// `vendor:device` of the GPU wgpu should use, e.g. "1002:744c".
    /// Empty means let the driver choose.
    #[serde(default, alias = "renderGpu")]
    pub render_gpu: String,
    #[serde(default, alias = "screenshotSaveFormat")]
    pub screenshot_save_format: ScreenshotSaveFormat,

    // ── Email and media ───────────────────────────────────────────────────
    /// Emails from a single sender that trigger automatic folder creation.
    /// 0 disables auto-sort entirely.
    #[serde(
        default = "default_email_auto_sort_threshold",
        alias = "emailAutoSortThreshold"
    )]
    pub email_auto_sort_threshold: usize,
    #[serde(
        default = "crate::libraries::util::default_true",
        alias = "emailHideLabeledFromInbox"
    )]
    pub email_hide_labeled_from_inbox: bool,
    #[serde(
        default,
        alias = "emailInboxExcludeFolders"
    )]
    pub email_inbox_exclude_folders: Vec<String>,
    #[serde(default)]
    pub attachment_download_dir: String,
    #[serde(default, alias = "musicDirs", alias = "musicFolders")]
    pub music_dirs: Vec<String>,
    #[serde(default, alias = "ttsCommand")]
    pub tts_command: Option<String>,

}

fn default_bar_height() -> u32 {
    42
}
fn default_font_size() -> u16 {
    14
}
fn default_overlay_font_size() -> u16 {
    16
}
fn default_tooltip_font_size() -> u16 {
    14
}
fn default_slant_width() -> f32 {
    12.0
}
fn default_tooltip_drop_ms() -> u32 {
    180
}
fn default_tooltip_expand_ms() -> u32 {
    162
}
fn default_tooltip_width_px() -> u32 {
    380
}
fn default_tooltip_height_px() -> u32 {
    300
}
fn default_tooltip_pause_ms() -> u32 {
    0
}
fn default_slant_mode() -> String {
    "symmetric".to_string()
}
fn default_bar_shape() -> String {
    "slant".to_string()
}
fn default_global_border_width() -> f32 {
    3.0
}
fn default_control_border_width() -> f32 {
    2.0
}
fn default_global_padding() -> u16 {
    12
}
fn default_capsule_internal_padding() -> u32 {
    20
}
fn default_capsule_spacing() -> i32 {
    2
}
fn default_cpu_temp_warn() -> u32 {
    70
}
fn default_cpu_temp_danger() -> u32 {
    80
}
fn default_cpu_usage_warn() -> u32 {
    75
}
fn default_cpu_usage_danger() -> u32 {
    90
}
fn default_ram_warn_gib() -> u32 {
    8
}
fn default_ram_danger_gib() -> u32 {
    2
}
fn default_tray_width() -> u32 {
    60
}
fn default_tray_timeout() -> u32 {
    3
}
fn default_tray_icon_size() -> u32 {
    20
}
fn default_launcher_icon_size() -> u32 {
    100
}

fn default_clipboard_thumbnail_size() -> u32 {
    64
}
fn default_poll_interval() -> u64 {
    2000
}
fn default_notif_hold() -> u64 {
    3
}
fn default_notif_volume() -> u32 {
    50
}
fn default_notif_corner() -> String {
    "top-right".to_string()
}
fn default_notif_shape() -> String {
    "hex".to_string()
}
fn default_notif_screen() -> String {
    "Auto (Primary)".to_string()
}
fn default_bar_monitor() -> String {
    "All".to_string()
}
fn default_render_mode() -> String {
    "auto".to_string()
}
fn default_notif_baseline() -> i32 {
    340
}
fn default_notif_margin_x() -> i32 {
    0
}
fn default_notif_overlap() -> i32 {
    -20
}
fn default_notif_card_width() -> u32 {
    400
}
fn default_notif_card_height() -> u32 {
    150
}
fn default_slide_in() -> u32 {
    250
}
fn default_drop_pause() -> u32 {
    100
}
fn default_drop_distance() -> u32 {
    50
}
fn default_summary_size() -> u16 {
    24
}
fn default_body_size() -> u16 {
    22
}
fn default_notif_icon_size() -> u32 {
    48
}
fn default_excluded() -> String {
    "greenclip, copyq".to_string()
}
fn default_alarm_sound_duration() -> u32 {
    5
}
fn default_email_auto_sort_threshold() -> usize {
    10
}

fn default_alarm_sound_volume() -> u32 {
    100
}
fn default_gpu_selected_id() -> String {
    "card0".to_string()
}
fn default_overlay_width() -> u32 {
    1200
}
fn default_overlay_height() -> u32 {
    800
}
fn default_overlay_cut() -> u32 {
    24
}
fn default_overlay_angle() -> u32 {
    45
}

fn default_bar_left() -> Vec<String> {
    vec![
        "calendar".into(),
        "music".into(),
        "alarm".into(),
        "weather".into(),
        "unified".into(),
        "notify".into(),
    ]
}
fn default_bar_center() -> Vec<String> {
    vec![
        "audio".into(),
        "clock".into(),
        "mic".into(),
        "custom".into(),
    ]
}
fn default_bar_right() -> Vec<String> {
    vec![
        "tray".into(),
        "ram".into(),
        "gpu".into(),
        "cpu".into(),
        "net".into(),
        "battery".into(),
    ]
}

fn default_visible_capsules() -> HashMap<String, bool> {
    [
        "calendar", "music", "alarm", "weather", "unified", "notify", "clock", "audio", "mic",
        "net", "cpu", "gpu", "ram", "tray", "battery", "custom",
    ]
    .iter()
    .map(|key| (key.to_string(), true))
    .collect()
}

impl Default for ShellSettings {
    fn default() -> Self {
        Self {
            bar_height: default_bar_height(),
            global_font_size: default_font_size(),
            overlay_font_size: default_overlay_font_size(),
            tooltip_font_size: default_tooltip_font_size(),
            slant_width: default_slant_width(),
            tooltip_drop_ms: default_tooltip_drop_ms(),
            tooltip_expand_ms: default_tooltip_expand_ms(),
            tooltip_width_px: default_tooltip_width_px(),
            tooltip_height_px: default_tooltip_height_px(),
            tooltip_pause_ms: default_tooltip_pause_ms(),
            tooltip_offset_left: None,
            tooltip_offset_right: None,
            tooltip_sizes: HashMap::new(),
            slant_mode: default_slant_mode(),
            bar_shape: default_bar_shape(),
            module_shape: "slant".into(),
            global_border_width: default_global_border_width(),
            control_border_width: default_control_border_width(),
            global_padding: default_global_padding(),
            capsule_spacing: default_capsule_spacing(),
            capsule_internal_padding: default_capsule_internal_padding(),
            cpu_temp_warn: default_cpu_temp_warn(),
            cpu_temp_danger: default_cpu_temp_danger(),
            cpu_usage_warn: default_cpu_usage_warn(),
            cpu_usage_danger: default_cpu_usage_danger(),
            ram_warn_gib: default_ram_warn_gib(),
            ram_danger_gib: default_ram_danger_gib(),
            tray_width: default_tray_width(),
            tray_timeout_sec: default_tray_timeout(),
            tray_icon_size: default_tray_icon_size(),
            launcher_icon_size: default_launcher_icon_size(),
            clipboard_thumbnail_size: default_clipboard_thumbnail_size(),
            hardware_poll_interval_ms: default_poll_interval(),
            notifications_enabled: true,
            notif_hold_duration_sec: default_notif_hold(),
            notif_volume: default_notif_volume(),
            notif_tts_read_body: false,
            notif_corner: default_notif_corner(),
            notif_shape: default_notif_shape(),
            notif_screen_name: default_notif_screen(),
            bar_monitor: default_bar_monitor(),
            notif_baseline_y: default_notif_baseline(),
            notif_margin_x: default_notif_margin_x(),
            notif_stack_overlap: default_notif_overlap(),
            notif_card_width: default_notif_card_width(),
            notif_card_height: default_notif_card_height(),
            notif_slide_in_ms: default_slide_in(),
            notif_drop_pause_ms: default_drop_pause(),
            notif_drop_distance_px: default_drop_distance(),
            notif_summary_size: default_summary_size(),
            notif_body_size: default_body_size(),
            notif_icon_size: default_notif_icon_size(),
            notif_excluded: default_excluded(),
            alarm_sound: None,
            alarm_sound_duration_sec: default_alarm_sound_duration(),
            alarm_sound_volume: default_alarm_sound_volume(),
            friend_profiles: load_friend_profiles(),
            unified_items: Vec::new(),
            custom_modules: Vec::new(),
            bar_left: default_bar_left(),
            bar_center: default_bar_center(),
            bar_right: default_bar_right(),
            visible_capsules: default_visible_capsules(),
            standalone_windows: HashMap::new(),
            overlay_width: default_overlay_width(),
            overlay_height: default_overlay_height(),
            gpu0: GpuThresholds::default(),
            gpu1: default_gpu1(),
            gpu_selected_id: default_gpu_selected_id(),
            render_mode: default_render_mode(),
            render_gpu: String::new(),
            palette: Base16Palette::default(),
            tts_command: None,
            attachment_download_dir: String::new(),
            music_dirs: Vec::new(),
            screenshot_save_format: ScreenshotSaveFormat::default(),
            email_auto_sort_threshold: default_email_auto_sort_threshold(),
            email_hide_labeled_from_inbox: true,
            email_inbox_exclude_folders: Vec::new(),
            overlay_cut: default_overlay_cut(),
            overlay_angle: default_overlay_angle(),
        }
    }
}

impl ShellSettings {
    pub fn config_path() -> PathBuf {
        let config_dir = dirs::config_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
        config_dir.join("moonbeauty").join("settings.json")
    }

    pub fn custom_module(&self, id: &str) -> Option<&CustomModuleDef> {
        self.custom_modules.iter().find(|m| m.id == id)
    }

    /// Whether a capsule is enabled, ignoring whether it is placed in a row.
    pub fn capsule_enabled(&self, id: &str) -> bool {
        self.visible_capsules.get(id).copied().unwrap_or(true)
    }

    pub fn is_capsule_active(&self, id: &str) -> bool {
        self.capsule_enabled(id)
            && (self.bar_left.iter().any(|x| x == id)
                || self.bar_center.iter().any(|x| x == id)
                || self.bar_right.iter().any(|x| x == id))
    }

    pub fn tooltip_size(&self, id: &str) -> (u32, u32) {
        self.tooltip_sizes.get(id).copied().unwrap_or(match id {
            "alarm" => (500, 400),
            "clock" => (540, 320),
            _ => (self.tooltip_width_px, self.tooltip_height_px),
        })
    }

    pub fn effective_tooltip_offset_left(&self) -> i32 {
        self.tooltip_offset_left
            .unwrap_or_else(|| self.slant_width as i32 + 20)
    }
    pub fn effective_tooltip_offset_right(&self) -> i32 {
        self.tooltip_offset_right
            .unwrap_or_else(|| self.slant_width as i32 + 20)
    }

    /// Scale overlay UI is drawn at.
    ///
    /// Overlay views are laid out against a 1000 px tall card, so they are
    /// rendered with the theme scaled by this ratio: resizing the overlay then
    /// scales its controls and type together.
    pub fn overlay_scale(&self) -> f32 {
        (self.overlay_height as f32 / 1000.0).clamp(0.6, 2.0)
    }

    pub fn get_window_size(&self, id: &str, _def_w: u32, _def_h: u32) -> (f32, f32) {
        if let Some(win) = self.standalone_windows.get(id) {
            (win.width as f32, win.height as f32)
        } else {
            // Global fallback (the merged slider)
            (self.overlay_width as f32, self.overlay_height as f32)
        }
    }

    pub fn load() -> Self {
        Self::load_with_cache(
            settings_cache(),
            &Self::config_path(),
            &find_friend_profiles_path(),
        )
    }

    /// Cached load: both files are stat'ed every call (cheap), and only a
    /// changed signature re-reads them. Takes its cache by reference so tests
    /// can use a private one instead of the process-wide entry.
    fn load_with_cache(cache: &SettingsCacheHandle, path: &Path, fp_path: &Path) -> Self {
        let sigs = (file_sig(path), file_sig(fp_path));
        if let Some(hit) = lock_cache(cache).get(sigs) {
            return hit;
        }
        // The lock is not held while reading (big files, several callers).
        let loaded = Self::load_from_paths(path, fp_path);
        let new_sigs = (file_sig(path), file_sig(fp_path));
        lock_cache(cache).store(new_sigs, loaded.clone());
        loaded
    }

    /// Read a settings file and its friend-profile file. Split out from
    /// [`Self::load_uncached`] so tests can point it at a scratch directory.
    fn load_from_paths(path: &Path, fp_path: &Path) -> Self {
        // Gate behind MBS_SETTINGS_DEBUG so 60fps view() calls don't spam logs.
        if std::env::var_os("MBS_SETTINGS_DEBUG").is_some() {
            eprintln!(
                "[settings] config_path = {:?} exists={}",
                path,
                path.exists()
            );
        }
        // 2 MB cap on settings.json.
        if let Some(mut settings) =
            crate::libraries::process::read_json_capped::<ShellSettings>(path, 2 * 1024 * 1024)
        {
            // friend_profiles.json wins when it has entries; otherwise keep the
            // copy embedded in settings.json.
            let disk_profiles = read_friend_profiles(fp_path);
            if !disk_profiles.is_empty() {
                settings.friend_profiles = disk_profiles;
            }
            return settings;
        }
        let mut def = Self::default();
        def.friend_profiles = read_friend_profiles(fp_path);
        def
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        if cfg!(test) {
            return Ok(());
        }
        if std::env::var_os("MBS_SETTINGS_DEBUG").is_some() {
            eprintln!(
                "[save] writing tooltip_sizes={:?} bar_monitor={:?}",
                self.tooltip_sizes, self.bar_monitor
            );
        }
        let path = Self::config_path();
        let json = serde_json::to_string_pretty(self)?;
        crate::libraries::process::atomic_write_private(&path, json.as_bytes())?;
        invalidate_settings_cache();

        let _ = save_friend_profiles(&self.friend_profiles);
        if std::env::var_os("MBS_SETTINGS_DEBUG").is_some() {
            eprintln!("[save] OK -> {:?}", path);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
