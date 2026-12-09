use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::theme::Base16Palette;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendProfile {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default = "default_profile_color")]
    pub color: String,
    #[serde(default)]
    pub sound: bool,
    #[serde(default)]
    pub sound_path: Option<String>,
    #[serde(default)]
    pub tts: bool,
    #[serde(default)]
    pub read_body: bool,
    #[serde(default)]
    pub default_readout: Option<String>,
    #[serde(default)]
    pub content_rules: Vec<ContentRule>,
}

fn default_profile_color() -> String {
    "#f7f700".to_string()
}

pub fn find_friend_profiles_path() -> PathBuf {
    // XDG data only (no cwd-relative fallback).
    let base = dirs::data_dir().expect(
        "XDG_DATA_HOME or HOME must be set; refusing to load friend_profiles.json from cwd",
    );
    let target = base.join("moonbeauty").join("friend_profiles.json");
    // One-shot migration: only when target absent AND source parses as
    // Vec<FriendProfile>. Rejects arbitrary files.
    if !target.exists() {
        let legacy = PathBuf::from("resources/friend_profiles.json");
        if legacy.exists() {
            if let Ok(content) = fs::read_to_string(&legacy) {
                if serde_json::from_str::<Vec<FriendProfile>>(&content).is_ok() {
                    if let Some(parent) = target.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let _ =
                        crate::libraries::process::private_write_file(&target, content.as_bytes());
                }
            }
        }
    }
    target
}

/// Repair friend profiles written by older builds: templates that leaked the
/// placeholder text into the spoken line, and profiles that predate the
/// "logged in" rule.
///
/// Applied on every read (it is idempotent) so a machine with
/// `friend_profiles.json` but no `settings.json` is repaired too.
fn migrate_friend_profiles(profiles: &mut [FriendProfile]) {
    for p in profiles {
        if let Some(ref mut readout) = p.default_readout {
            if readout.contains("a new")
                || readout.contains("voice message")
                || readout.contains("{summary}")
            {
                *readout = "Message from {name}".to_string();
            }
        }
        if !p
            .content_rules
            .iter()
            .any(|r| r.pattern.to_lowercase().contains("logged in"))
        {
            p.content_rules.push(ContentRule {
                pattern: "logged in".into(),
                readout: "{name} has logged in".into(),
                sound_path: None,
            });
        }
    }
}

fn read_friend_profiles(path: &Path) -> Vec<FriendProfile> {
    // 4 MB cap.
    let mut profiles = crate::libraries::process::read_json_capped::<Vec<FriendProfile>>(
        path,
        4 * 1024 * 1024,
    )
    .unwrap_or_default();
    migrate_friend_profiles(&mut profiles);
    profiles
}

pub fn load_friend_profiles() -> Vec<FriendProfile> {
    read_friend_profiles(&find_friend_profiles_path())
}

pub fn save_friend_profiles(profiles: &[FriendProfile]) -> Result<(), std::io::Error> {
    if cfg!(test) {
        return Ok(());
    }
    let path = find_friend_profiles_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(profiles)?;
    crate::libraries::process::private_write_file(&path, json.as_bytes())?;
    invalidate_settings_cache();
    Ok(())
}

type FileSig = Option<(Option<std::time::SystemTime>, u64, u64)>;

fn file_sig(path: &Path) -> FileSig {
    use std::os::unix::fs::MetadataExt as _;
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok(), meta.ino(), meta.len()))
}

/// One parsed settings file (and its friend-profile file), keyed by the
/// signatures of both. Any change to either file invalidates the entry.
#[derive(Default)]
struct SettingsCache(Option<((FileSig, FileSig), ShellSettings)>);

type SettingsCacheHandle = std::sync::Mutex<SettingsCache>;

impl SettingsCache {
    fn get(&self, sigs: (FileSig, FileSig)) -> Option<ShellSettings> {
        match &self.0 {
            Some((cached_sigs, cached)) if *cached_sigs == sigs => Some(cached.clone()),
            _ => None,
        }
    }

    fn store(&mut self, sigs: (FileSig, FileSig), settings: ShellSettings) {
        self.0 = Some((sigs, settings));
    }

    fn clear(&mut self) {
        self.0 = None;
    }
}

fn settings_cache() -> &'static SettingsCacheHandle {
    static CACHE: std::sync::OnceLock<SettingsCacheHandle> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| SettingsCacheHandle::new(SettingsCache::default()))
}

fn invalidate_settings_cache() {
    lock_cache(settings_cache()).clear();
}

/// A poisoned lock still holds a usable cache, so recover the guard rather than
/// silently skipping the cache (and re-reading the files forever).
fn lock_cache(cache: &SettingsCacheHandle) -> std::sync::MutexGuard<'_, SettingsCache> {
    cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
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

    /// Filled by every load path (`Default` and `load_from_paths`) rather than
    /// by deserialization, so parsing a file never reads the data directory.
    #[serde(default, alias = "friendProfiles")]
    pub friend_profiles: Vec<FriendProfile>,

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
    #[serde(default, alias = "unifiedItems")]
    pub unified_items: Vec<UnifiedItem>,
    #[serde(default, alias = "customModules")]
    pub custom_modules: Vec<CustomModuleDef>,
    #[serde(default = "default_visible_capsules", alias = "visibleCapsules")]
    pub visible_capsules: HashMap<String, bool>,
    #[serde(default, alias = "standaloneWindows")]
    pub standalone_windows: HashMap<String, WindowDim>,
    #[serde(default = "default_overlay_width", alias = "overlayWidth")]
    pub overlay_width: u32,
    #[serde(default = "default_overlay_height", alias = "overlayHeight")]
    pub overlay_height: u32,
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
    /// Which renderer the shell starts with: "auto" (wgpu, tiny-skia if it
    /// cannot start), "wgpu" or "cpu". Read in `main` before iced starts.
    #[serde(default = "default_render_mode", alias = "renderMode")]
    pub render_mode: String,
    /// `vendor:device` of the GPU wgpu should use, e.g. "1002:744c".
    /// Empty means let the driver choose.
    #[serde(default, alias = "renderGpu")]
    pub render_gpu: String,
    #[serde(default, alias = "customColors", alias = "palette")]
    pub palette: Base16Palette,
    #[serde(default, alias = "ttsCommand")]
    pub tts_command: Option<String>,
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
    #[serde(default)]
    pub attachment_download_dir: String,
    #[serde(default, alias = "musicDirs", alias = "musicFolders")]
    pub music_dirs: Vec<String>,

    #[serde(default, alias = "screenshotSaveFormat")]
    pub screenshot_save_format: ScreenshotSaveFormat,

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
mod tests {
    use super::*;

    /// `ShellSettings::default()` still reads `friend_profiles` from disk, so it
    /// is cleared before comparing; everything else must be identical to a
    /// machine with no config file.
    fn parsed(json: &str) -> ShellSettings {
        let mut settings: ShellSettings = serde_json::from_str(json).expect("parse settings");
        settings.friend_profiles.clear();
        settings
    }

    fn defaults() -> ShellSettings {
        let mut settings = ShellSettings::default();
        settings.friend_profiles.clear();
        settings
    }

    fn value(settings: &ShellSettings) -> serde_json::Value {
        serde_json::to_value(settings).expect("serialize settings")
    }

    #[test]
    fn empty_config_behaves_like_a_missing_config() {
        assert_eq!(value(&parsed("{}")), value(&defaults()));
    }

    #[test]
    fn unknown_keys_are_ignored() {
        assert_eq!(
            value(&parsed(r#"{"a_field_from_the_future": 3}"#)),
            value(&defaults())
        );
    }

    #[test]
    fn partial_config_keeps_bar_and_second_gpu_defaults() {
        let settings = parsed(r#"{"bar_height": 46}"#);
        assert_eq!(settings.bar_height, 46);
        assert_eq!(settings.bar_left, default_bar_left());
        assert_eq!(settings.bar_center, default_bar_center());
        assert_eq!(settings.bar_right, default_bar_right());
        // The second GPU's thresholds are deliberately tighter than gpu0's,
        // and a file without a "gpu1" block must still get them.
        assert_eq!(settings.gpu1.temp_warn, 65);
        assert_eq!(settings.gpu1.temp_danger, 75);
        assert_eq!(settings.gpu1.vram_warn, 1);
        assert_eq!(settings.gpu1.vram_danger, 0);
        assert!(settings.is_capsule_active("clock"));
    }

    #[test]
    fn legacy_camel_case_keys_still_load() {
        let settings = parsed(
            r#"{"barHeight": 46, "globalFontSize": 21, "notifCorner": "bottom-left", "visibleCapsules": {"clock": false}}"#,
        );
        assert_eq!(settings.bar_height, 46);
        assert_eq!(settings.global_font_size, 21);
        assert_eq!(settings.notif_corner, "bottom-left");
        assert!(!settings.is_capsule_active("clock"));
        assert!(settings.is_capsule_active("cpu"));
    }

    #[test]
    fn a_saved_file_loads_back_unchanged() {
        let original = value(&defaults());
        let reloaded: ShellSettings =
            serde_json::from_value(original.clone()).expect("reload serialized settings");
        assert_eq!(value(&reloaded), original);
    }

    fn profile(readout: Option<&str>, rules: &[&str]) -> FriendProfile {
        FriendProfile {
            name: "Ana".into(),
            summary: "Ana".into(),
            color: default_profile_color(),
            sound: false,
            sound_path: None,
            tts: false,
            read_body: false,
            default_readout: readout.map(str::to_string),
            content_rules: rules
                .iter()
                .map(|pattern| ContentRule {
                    pattern: (*pattern).into(),
                    readout: "{name} pinged".into(),
                    sound_path: None,
                })
                .collect(),
        }
    }

    #[test]
    fn migration_repairs_leaked_readout_placeholders() {
        let mut profiles = vec![
            profile(Some("a new voice message from {sender}"), &[]),
            profile(Some("{summary}: {body}"), &[]),
        ];
        migrate_friend_profiles(&mut profiles);
        assert_eq!(
            profiles[0].default_readout.as_deref(),
            Some("Message from {name}")
        );
        assert_eq!(
            profiles[1].default_readout.as_deref(),
            Some("Message from {name}")
        );
    }

    #[test]
    fn migration_adds_the_logged_in_rule_exactly_once() {
        let mut profiles = vec![profile(None, &["hello"])];
        migrate_friend_profiles(&mut profiles);
        migrate_friend_profiles(&mut profiles);
        let logged_in: Vec<&ContentRule> = profiles[0]
            .content_rules
            .iter()
            .filter(|rule| rule.pattern.to_lowercase().contains("logged in"))
            .collect();
        assert_eq!(logged_in.len(), 1, "the rule must not accumulate on every load");
        assert_eq!(logged_in[0].readout, "{name} has logged in");
        assert!(profiles[0]
            .content_rules
            .iter()
            .any(|rule| rule.pattern == "hello"));
    }

    #[test]
    fn migration_keeps_a_readout_that_is_already_right() {
        let mut profiles = vec![profile(Some("Message from {name}"), &["logged in"])];
        migrate_friend_profiles(&mut profiles);
        assert_eq!(
            profiles[0].default_readout.as_deref(),
            Some("Message from {name}")
        );
        assert_eq!(profiles[0].content_rules.len(), 1);
    }

    /// Scratch directory standing in for the config and data dirs, so the real
    /// `load_from_paths` file path can be exercised without touching either.
    struct Scratch {
        dir: PathBuf,
    }

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "mbs-settings-test-{tag}-{}",
                crate::libraries::process::random_token()
            ));
            std::fs::create_dir_all(&dir).expect("create scratch dir");
            Self { dir }
        }

        fn settings(&self) -> PathBuf {
            self.dir.join("settings.json")
        }

        fn profiles(&self) -> PathBuf {
            self.dir.join("friend_profiles.json")
        }

        fn write(&self, path: &Path, contents: &str) {
            std::fs::write(path, contents).expect("write scratch file");
        }

        fn load(&self) -> ShellSettings {
            ShellSettings::load_from_paths(&self.settings(), &self.profiles())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn missing_files_load_as_defaults() {
        let scratch = Scratch::new("missing");
        let loaded = scratch.load();
        assert!(loaded.friend_profiles.is_empty());
        assert_eq!(value(&loaded), value(&defaults()));
    }

    #[test]
    fn settings_values_win_and_disk_profiles_replace_embedded_ones() {
        let scratch = Scratch::new("precedence");
        scratch.write(
            &scratch.settings(),
            r#"{"bar_height": 46, "friend_profiles": [{"name": "Embedded"}]}"#,
        );
        scratch.write(
            &scratch.profiles(),
            r#"[{"name": "Disk", "default_readout": "a new voice message from {sender}"}]"#,
        );
        let loaded = scratch.load();
        assert_eq!(loaded.bar_height, 46);
        assert_eq!(loaded.friend_profiles.len(), 1);
        assert_eq!(loaded.friend_profiles[0].name, "Disk");
        // Loaded through the same path, so the migration must have run.
        assert_eq!(
            loaded.friend_profiles[0].default_readout.as_deref(),
            Some("Message from {name}")
        );
        assert!(loaded.friend_profiles[0]
            .content_rules
            .iter()
            .any(|rule| rule.pattern.contains("logged in")));
    }

    #[test]
    fn empty_profiles_file_keeps_the_profiles_embedded_in_settings() {
        let scratch = Scratch::new("embedded");
        scratch.write(
            &scratch.settings(),
            r#"{"friend_profiles": [{"name": "Embedded"}]}"#,
        );
        scratch.write(&scratch.profiles(), "[]");
        let loaded = scratch.load();
        assert_eq!(loaded.friend_profiles.len(), 1);
        assert_eq!(loaded.friend_profiles[0].name, "Embedded");
    }

    #[test]
    fn profiles_are_migrated_without_a_settings_file() {
        let scratch = Scratch::new("no-settings");
        scratch.write(
            &scratch.profiles(),
            r#"[{"name": "Ana", "default_readout": "{summary}: {body}"}]"#,
        );
        let loaded = scratch.load();
        assert_eq!(loaded.bar_left, default_bar_left());
        assert_eq!(
            loaded.friend_profiles[0].default_readout.as_deref(),
            Some("Message from {name}")
        );
        assert_eq!(loaded.friend_profiles[0].content_rules.len(), 1);
    }

    #[test]
    fn unreadable_settings_file_falls_back_to_defaults() {
        let scratch = Scratch::new("corrupt");
        scratch.write(&scratch.settings(), "{ this is not json");
        scratch.write(&scratch.profiles(), r#"[{"name": "Ana"}]"#);
        let loaded = scratch.load();
        assert_eq!(loaded.bar_height, default_bar_height());
        assert_eq!(loaded.gpu1.temp_warn, 65);
        assert_eq!(loaded.friend_profiles.len(), 1);
        assert_eq!(loaded.friend_profiles[0].name, "Ana");
    }

    fn scratch_cache() -> SettingsCacheHandle {
        SettingsCacheHandle::new(SettingsCache::default())
    }

    fn load_cached(cache: &SettingsCacheHandle, scratch: &Scratch) -> ShellSettings {
        ShellSettings::load_with_cache(cache, &scratch.settings(), &scratch.profiles())
    }

    /// Replace a file's contents without changing its signature (mtime, inode,
    /// length), to prove a load came from the cache rather than the disk.
    fn overwrite_keeping_sig(path: &Path, contents: &str) {
        let mtime = std::fs::metadata(path)
            .expect("stat before overwrite")
            .modified()
            .expect("mtime before overwrite");
        std::fs::write(path, contents).expect("overwrite scratch file");
        std::fs::File::options()
            .write(true)
            .open(path)
            .expect("reopen scratch file")
            .set_modified(mtime)
            .expect("restore mtime");
    }

    #[test]
    fn cache_serves_the_previous_load_while_the_signature_is_unchanged() {
        let scratch = Scratch::new("cache-hit");
        let cache = scratch_cache();
        scratch.write(&scratch.settings(), r#"{"bar_height": 44}"#);
        assert_eq!(load_cached(&cache, &scratch).bar_height, 44);

        overwrite_keeping_sig(&scratch.settings(), r#"{"bar_height": 46}"#);
        assert_eq!(
            load_cached(&cache, &scratch).bar_height,
            44,
            "an unchanged signature must be answered from the cache"
        );
    }

    #[test]
    fn cache_rereads_when_the_settings_file_changes() {
        let scratch = Scratch::new("cache-miss");
        let cache = scratch_cache();
        scratch.write(&scratch.settings(), r#"{"bar_height": 44}"#);
        assert_eq!(load_cached(&cache, &scratch).bar_height, 44);

        scratch.write(&scratch.settings(), r#"{"bar_height": 460}"#);
        assert_eq!(load_cached(&cache, &scratch).bar_height, 460);
    }

    #[test]
    fn cache_rereads_when_the_profiles_file_changes() {
        let scratch = Scratch::new("cache-profiles");
        let cache = scratch_cache();
        scratch.write(
            &scratch.settings(),
            r#"{"friend_profiles": [{"name": "Embedded"}]}"#,
        );
        assert_eq!(load_cached(&cache, &scratch).friend_profiles[0].name, "Embedded");

        // Creating friend_profiles.json alone must invalidate the entry.
        scratch.write(&scratch.profiles(), r#"[{"name": "Added"}]"#);
        assert_eq!(load_cached(&cache, &scratch).friend_profiles[0].name, "Added");
    }

    #[test]
    fn clearing_the_cache_forces_a_reread() {
        let scratch = Scratch::new("cache-clear");
        let cache = scratch_cache();
        scratch.write(&scratch.settings(), r#"{"bar_height": 44}"#);
        assert_eq!(load_cached(&cache, &scratch).bar_height, 44);

        overwrite_keeping_sig(&scratch.settings(), r#"{"bar_height": 46}"#);
        // What `save` does after writing.
        lock_cache(&cache).clear();
        assert_eq!(load_cached(&cache, &scratch).bar_height, 46);
    }

    #[test]
    fn cpu_thresholds_warn_below_danger() {
        let settings = ShellSettings::default();
        assert!(settings.cpu_temp_warn < settings.cpu_temp_danger);
        assert!(settings.cpu_usage_warn < settings.cpu_usage_danger);
        // RAM thresholds are both free-GiB floors (danger is the lower bound).
        assert!(settings.ram_warn_gib > 0 && settings.ram_danger_gib > 0);
        assert!(settings.bar_height > 0 && settings.global_font_size > 0);
    }
}
