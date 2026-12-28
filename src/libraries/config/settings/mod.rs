use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

mod cache;
mod friends;
mod groups;

use cache::{file_sig, invalidate_settings_cache, lock_cache, settings_cache, SettingsCacheHandle};
use friends::read_friend_profiles;
pub use friends::{
    find_friend_profiles_path, load_friend_profiles, save_friend_profiles, FriendProfile,
};
pub use groups::{
    BarSettings, EmailSettings, HardwareSettings, MediaSettings, ModuleSettings,
    NotificationSettings, OverlaySettings, TooltipSettings, BURN_IN_MAX_COLOR_SHIFT_DEG,
    BURN_IN_MAX_SHIFT_PX,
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
    /// Bar test cycle: items separated by `|`. `image:` or `img:` marks an
    /// image path; other items are text. Empty turns the test cycle off.
    #[serde(default)]
    pub test_cycle: String,
    /// Draw the module across both bar rows when it is on the left or right
    /// side and the second bar row is visible.
    #[serde(default)]
    pub span_rows: bool,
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

/// One item in a custom module's bar test cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomTestItem {
    Text(String),
    Image(String),
}

impl CustomModuleDef {
    /// Items for the bar test cycle, in order. Empty items are ignored.
    pub fn test_cycle_items(&self) -> Vec<CustomTestItem> {
        parse_test_cycle(&self.test_cycle)
    }
}

fn test_cycle_image_path(item: &str) -> Option<&str> {
    item.strip_prefix("image:")
        .or_else(|| item.strip_prefix("img:"))
        .map(str::trim)
}

/// Split a test cycle on `|` into text and image items.
pub fn parse_test_cycle(spec: &str) -> Vec<CustomTestItem> {
    spec.split('|')
        .filter_map(|raw| {
            let item = raw.trim();
            if item.is_empty() {
                return None;
            }
            match test_cycle_image_path(item) {
                Some("") => None,
                Some(path) => Some(CustomTestItem::Image(path.to_string())),
                None => Some(CustomTestItem::Text(item.to_string())),
            }
        })
        .collect()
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
    #[serde(flatten)]
    pub bar: BarSettings,
    #[serde(flatten)]
    pub tooltip: TooltipSettings,
    #[serde(flatten)]
    pub hardware: HardwareSettings,
    #[serde(flatten)]
    pub notifications: NotificationSettings,
    #[serde(flatten)]
    pub modules: ModuleSettings,
    #[serde(flatten)]
    pub overlay: OverlaySettings,
    #[serde(flatten)]
    pub email: EmailSettings,
    #[serde(flatten)]
    pub media: MediaSettings,

    /// Runtime profile list loaded from friend_profiles.json. Older settings
    /// files may still carry an embedded copy; read it as a fallback, but
    /// never write it back so the profiles have only one home on disk.
    #[serde(default, skip_serializing, alias = "friendProfiles")]
    pub friend_profiles: Vec<FriendProfile>,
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
fn default_burn_in_interval_sec() -> u64 {
    300
}
fn default_burn_in_shift_px() -> u32 {
    3
}
fn default_burn_in_color_shift() -> u32 {
    6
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
fn default_magnifier_zoom() -> f32 {
    2.0
}
fn default_magnifier_radius() -> u32 {
    140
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
            bar: BarSettings::default(),
            tooltip: TooltipSettings::default(),
            hardware: HardwareSettings::default(),
            notifications: NotificationSettings::default(),
            modules: ModuleSettings::default(),
            overlay: OverlaySettings::default(),
            email: EmailSettings::default(),
            media: MediaSettings::default(),
            friend_profiles: load_friend_profiles(),
        }
    }
}

impl ShellSettings {
    pub fn config_path() -> PathBuf {
        crate::libraries::process::config_dir()
            .join("moonbeauty")
            .join("settings.json")
    }

    pub fn custom_module(&self, id: &str) -> Option<&CustomModuleDef> {
        self.modules.custom_modules.iter().find(|m| m.id == id)
    }

    pub fn custom_module_mut(&mut self, id: &str) -> Option<&mut CustomModuleDef> {
        self.modules.custom_modules.iter_mut().find(|m| m.id == id)
    }

    /// Drop bar, visibility, span and tooltip entries that point at a custom
    /// module id after the module itself is removed.
    pub fn remove_custom_module_references(&mut self, id: &str) {
        self.modules.bar_left.retain(|x| x != id);
        self.modules.bar_center.retain(|x| x != id);
        self.modules.bar_right.retain(|x| x != id);
        self.modules.bar_bottom.retain(|x| x != id);
        self.modules.visible_capsules.remove(id);
        self.modules.bar_bottom_align.remove(id);
        self.modules.span_rows.remove(id);
        self.tooltip.tooltip_sizes.remove(id);
    }

    /// Whether the module spans both bar rows on a left or right side.
    pub fn module_spans_rows(&self, id: &str) -> bool {
        match self.custom_module(id) {
            Some(def) => def.span_rows,
            None => self
                .modules
                .span_rows
                .get(id)
                .copied()
                .unwrap_or(false),
        }
    }

    /// Set the two-row option for a built-in or custom module.
    pub fn set_module_spans_rows(&mut self, id: &str, on: bool) {
        if let Some(def) = self.custom_module_mut(id) {
            def.span_rows = on;
        } else if on {
            self.modules.span_rows.insert(id.to_string(), true);
        } else {
            self.modules.span_rows.remove(id);
        }
    }

    /// Whether a capsule is enabled, ignoring whether it is placed in a row.
    pub fn capsule_enabled(&self, id: &str) -> bool {
        self.modules
            .visible_capsules
            .get(id)
            .copied()
            .unwrap_or(true)
    }

    pub fn is_capsule_active(&self, id: &str) -> bool {
        self.capsule_enabled(id)
            && (self.modules.bar_left.iter().any(|x| x == id)
                || self.modules.bar_center.iter().any(|x| x == id)
                || self.modules.bar_right.iter().any(|x| x == id)
                || self.modules.bar_bottom.iter().any(|x| x == id))
    }

    /// Placement of a module on the second row: "left", "center" or "right".
    pub fn bottom_align(&self, id: &str) -> &str {
        match self.modules.bar_bottom_align.get(id).map(String::as_str) {
            Some("left") => "left",
            Some("right") => "right",
            _ => "center",
        }
    }

    /// True when the optional second bar row has at least one visible module.
    pub fn has_second_bar_row(&self) -> bool {
        self.modules
            .bar_bottom
            .iter()
            .any(|id| self.capsule_enabled(id))
    }

    /// Total layer height: one bar row, or two when the second row is in use.
    pub fn bar_total_height(&self) -> u32 {
        let h = self.bar.bar_height.max(1);
        if self.has_second_bar_row() {
            h.saturating_mul(2)
        } else {
            h
        }
    }

    pub fn tooltip_size(&self, id: &str) -> (u32, u32) {
        self.tooltip
            .tooltip_sizes
            .get(id)
            .copied()
            .unwrap_or(match id {
                "alarm" => (500, 400),
                "clock" => (540, 320),
                _ => (
                    self.tooltip.tooltip_width_px,
                    self.tooltip.tooltip_height_px,
                ),
            })
    }

    fn effective_tooltip_offset(&self, configured: Option<i32>) -> i32 {
        configured.unwrap_or_else(|| self.bar.slant_width as i32 + 20)
    }
    pub fn effective_tooltip_offset_left(&self) -> i32 {
        self.effective_tooltip_offset(self.tooltip.tooltip_offset_left)
    }
    pub fn effective_tooltip_offset_right(&self) -> i32 {
        self.effective_tooltip_offset(self.tooltip.tooltip_offset_right)
    }

    /// Scale overlay UI is drawn at.
    ///
    /// Overlay views are laid out against a 1000 px tall card, so they are
    /// rendered with the theme scaled by this ratio: resizing the overlay then
    /// scales its controls and type together.
    pub fn overlay_scale(&self) -> f32 {
        (self.overlay.overlay_height as f32 / 1000.0).clamp(0.6, 2.0)
    }

    pub fn get_window_size(&self, id: &str, _def_w: u32, _def_h: u32) -> (f32, f32) {
        if let Some(win) = self.modules.standalone_windows.get(id) {
            (win.width as f32, win.height as f32)
        } else {
            // Global fallback (the merged slider)
            (
                self.overlay.overlay_width as f32,
                self.overlay.overlay_height as f32,
            )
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
        // Only cache when nothing changed during the read; otherwise the old
        // content would be stored under the new file signature.
        let new_sigs = (file_sig(path), file_sig(fp_path));
        if new_sigs == sigs {
            lock_cache(cache).store(sigs, loaded.clone());
        }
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
            // friend_profiles.json wins when it has entries. Older files may
            // still embed the profiles; migrate those to the data file once
            // and then stop writing them into settings.json.
            let disk_profiles = read_friend_profiles(fp_path);
            if !disk_profiles.is_empty() {
                settings.friend_profiles = disk_profiles;
            } else if !settings.friend_profiles.is_empty() {
                let _ = save_friend_profiles(&settings.friend_profiles);
            }
            // The web search overlay was merged into the launcher; drop the
            // geometry that was saved under its old window id.
            settings.modules.standalone_windows.remove("web");
            settings.bar.capsule_spacing = settings.bar.safe_capsule_spacing();
            return settings;
        }
        // A file that is present but unreadable is not a fresh install. Move
        // it aside first: otherwise the user's layout is silently replaced by
        // defaults and then overwritten by the next save, with no way back.
        if path.exists() {
            Self::quarantine_unreadable(path);
        }
        Self {
            friend_profiles: read_friend_profiles(fp_path),
            ..Self::default()
        }
    }

    /// Move an unparseable settings file to `settings.json.corrupt`, leaving
    /// the original path free for the next save. Best effort: a failed rename
    /// only costs the backup, and the defaults still load.
    fn quarantine_unreadable(path: &Path) {
        let backup = path.with_extension("json.corrupt");
        match std::fs::rename(path, &backup) {
            Ok(()) => eprintln!(
                "[settings] unreadable config moved aside to {}; starting from defaults",
                backup.display()
            ),
            Err(e) => eprintln!(
                "[settings] unreadable config at {} could not be moved aside: {e}",
                path.display()
            ),
        }
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        if cfg!(test) {
            return Ok(());
        }
        if std::env::var_os("MBS_SETTINGS_DEBUG").is_some() {
            eprintln!(
                "[save] writing tooltip_sizes={:?} bar_monitor={:?}",
                self.tooltip.tooltip_sizes, self.notifications.bar_monitor
            );
        }
        let path = Self::config_path();
        let json = serde_json::to_string_pretty(self)?;
        // Serialize whole-file saves from the bar and overlay processes so
        // two concurrent saves cannot interleave or lose the newer write.
        let _save_lock = {
            use std::os::unix::io::AsRawFd as _;
            let lock_path = path.with_extension("lock");
            std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&lock_path)
                .ok()
                .inspect(|f| unsafe {
                    libc::flock(f.as_raw_fd(), libc::LOCK_EX);
                })
        };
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
