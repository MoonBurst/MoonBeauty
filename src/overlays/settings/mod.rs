use iced::widget::{button, column, container, row, scrollable, slider, text, text_input};
use iced::{Alignment, Color, Element, Length, Padding};

use crate::libraries::backend::system::{GpuInfo, SystemCollector};
use crate::libraries::config::settings::{
    ContentRule, FriendProfile, ScreenshotSaveFormat, ShellSettings,
};

/// The renderer is chosen when the process starts, so a change only lands
/// after the bar has been restarted. The strip's last frame is held on screen
/// for the gap, so the switch does not flash the desktop underneath.
fn restart_for_renderer(settings: &ShellSettings) {
    crate::bar::cover::spawn(settings);
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--restart-bar").spawn();
    }
}

/// Minimum tooltip size per module id, shared with the drag handler so
/// the mapping `x_norm → w` matches the slider range.
fn min_size_for(id: &str) -> (u32, u32) {
    match id {
        "alarm" => (400, 280),
        "calendar" => (380, 260),
        "music" => (380, 280),
        "unified" => (380, 260),
        "net" => (380, 260),
        _ => (280, 200),
    }
}

/// Debug log gated on MBS_DEBUG or MBS_SETTINGS_DEBUG.
///
/// Written under `$XDG_RUNTIME_DIR/mbs-tmp` (0700) rather than a fixed path in
/// `/tmp`, where another local user could pre-create the file or read what the
/// overlay logs. A log that cannot be opened is dropped instead of panicking:
/// diagnostics must never take the shell down.
fn mbs_dbg(msg: &str) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt as _;
    use std::sync::{Mutex, OnceLock};

    if std::env::var_os("MBS_DEBUG").is_none() && std::env::var_os("MBS_SETTINGS_DEBUG").is_none() {
        return;
    }

    static LOG: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
    let slot = LOG.get_or_init(|| {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .map(|d| d.join("mbs-tmp"))
            .unwrap_or_else(std::env::temp_dir);
        let _ = std::fs::create_dir_all(&dir);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(dir.join("mbs-settings-dbg.log"))
            .ok();
        Mutex::new(file)
    });
    if let Ok(mut guard) = slot.lock() {
        if let Some(f) = guard.as_mut() {
            let _ = writeln!(f, "{}", msg);
        }
    }
}
use crate::libraries::config::theme::{hex_to_color, ShellTheme};
use crate::libraries::style::shape_box::{themed_hex_card, AngledHexGeometry};
use crate::libraries::style::TextExt;
use crate::libraries::style::{bordered_box, flat_btn, hover_btn, inset_x, opt_btn, solid_btn};

mod bar_layout;
mod colors_styles;
mod hardware;
mod ipc_commands;
mod notifications;
mod overlays_windows;

pub(super) fn scale_sz(theme: &ShellTheme, factor: f32) -> u16 {
    ((theme.font_size_overlay as f32) * factor).round().max(9.0) as u16
}

pub(super) fn labeled_slider<'a>(
    label: &'a str,
    val_str: String,
    theme: &ShellTheme,
    factor: f32,
    control: impl Into<Element<'a, SettingsMessage>>,
) -> iced::widget::Column<'a, SettingsMessage> {
    let sz = scale_sz(theme, factor) as f32;
    column![
        row![
            text(label).size(sz).bold().color(theme.text),
            row![].width(Length::Fill),
            text(val_str).size(sz).bold().color(theme.text),
        ],
        control.into(),
    ]
    .spacing(2.0 * theme.scale)
}

pub(super) fn select_pill<'a>(
    label: impl Into<String>,
    selected: bool,
    sz: f32,
    pad: [u16; 2],
    theme: &ShellTheme,
    msg: SettingsMessage,
) -> Element<'a, SettingsMessage> {
    let fg = if selected {
        theme.background
    } else {
        theme.text
    };
    let bg = if selected {
        theme.text
    } else {
        Color::TRANSPARENT
    };
    let bc = if selected { theme.text } else { theme.border };
    button(text(label.into()).size(sz).bold().color(fg))
        .on_press(msg)
        .padding(pad)
        .style(solid_btn(bg, bc, 1.0, 4.0))
        .into()
}

/// The scrolling body of a settings tab: fills the overlay, keeps the frame's
/// rounded cut-out clear, and clips the content to it.
pub(super) fn tab_scroll<'a>(
    col: iced::widget::Column<'a, SettingsMessage>,
    settings: &ShellSettings,
) -> Element<'a, SettingsMessage> {
    let cut = (settings.overlay.overlay_cut as f32) + 16.0;
    // The scrollbar overlays the content's right edge, so keep right-aligned
    // values clear of it instead of letting it cover their last glyph.
    let col = col.padding(Padding {
        right: 26.0,
        ..Padding::default()
    });
    container(scrollable(col).height(Length::Fill).width(Length::Fill))
        .padding(Padding {
            top: 0.0,
            right: cut,
            bottom: cut,
            left: cut,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .into()
}

pub(super) fn settings_card<'a>(
    content: impl Into<Element<'a, SettingsMessage>>,
    border_col: Color,
) -> Element<'a, SettingsMessage> {
    container(content)
        .padding([10.0, 14.0])
        .style(bordered_box(
            Color::from_rgb8(18, 20, 26),
            border_col,
            1.5,
            6.0,
        ))
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseMode {
    MusicDir,
    AvatarImage(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Notifications,
    ColorsStyles,
    Hardware,
    BarLayout,
    OverlaysWindows,
    IpcCommands,
}

#[derive(Debug, Clone)]
pub enum SettingsMessage {
    SelectTab(SettingsTab),

    // Sliders
    BarHeight(u32),
    GlobalFontSize(u16),
    OverlayFontSize(u16),
    TooltipFontSize(u16),
    SlantWidth(u32),
    TooltipDropMs(u32),
    TooltipExpandMs(u32),
    TooltipPauseMs(u32),
    TooltipOffsetLeft(i32),
    TooltipOffsetRight(i32),
    TooltipOffsetLeftReset,
    TooltipOffsetRightReset,
    BorderWidth(u32),
    ControlBorderWidth(u32),
    CapsuleSpacing(i32),
    CapsuleInternalPadding(u32),
    TrayWidth(u32),
    TrayIconSize(u32),
    LauncherIconSize(u32),
    TrayTimeout(u32),
    HardwarePollInterval(u64),

    // Bar Geometry
    SelectBarShape(String),
    SelectModuleShape(String),
    SelectSlantMode(String),

    // Notifications
    ToggleNotifications,
    SelectNotifCorner(String),
    SelectNotifShape(String),
    SelectNotifScreen(String),
    NotifHoldDuration(u64),
    NotifVolume(u32),
    NotifBaselineY(i32),
    NotifMarginX(i32),
    NotifStackOverlap(i32),
    NotifCardWidth(u32),
    NotifCardHeight(u32),
    NotifSlideIn(u32),
    NotifDropPause(u32),
    NotifDropDistance(u32),
    NotifSummarySize(u16),
    NotifBodySize(u16),
    NotifIconSize(u32),
    NotifExcludedChanged(String),
    CpuTempWarn(u32),
    CpuTempDanger(u32),
    CpuUsageWarn(u32),
    CpuUsageDanger(u32),
    RamWarnGib(u32),
    RamDangerGib(u32),

    // Custom Pings
    SelectProfile(usize),
    ToggleProfileSound(usize),
    TestProfileSound(usize),
    TestProfileTts(usize),
    ToggleProfileTts(usize),
    ToggleProfileReadBody(usize),
    ProfileSummaryChanged(usize, String),
    ProfileColorChanged(usize, String),
    ProfileSoundPathChanged(usize, String),
    ProfileTtsTemplateChanged(usize, String),
    DeleteProfile(usize),
    AddNewProfile,
    PickAvatar(usize),
    AvatarUpdated,

    // Body Rules
    AddContentRule(usize),
    DeleteContentRule(usize, usize),
    RulePatternChanged(usize, usize, String),
    RuleReadoutChanged(usize, usize, String),

    // Colors
    ColorChanged(String, String),

    // GPU
    GpuTempWarn(u32),
    GpuTempDanger(u32),
    GpuVramWarn(u32),
    GpuVramDanger(u32),

    // Bar Layout
    ToggleCapsuleVisible(String),
    MoveCapsuleTo(String, String),
    MoveCapsuleUp(String),
    MoveCapsuleDown(String),

    // Window Sizing & Geometry
    OverlayWidth(u32),
    OverlayHeight(u32),
    AttachmentDownloadDirChanged(String),
    AddMusicDir,
    PickMusicDir,
    MusicDirPicked(Option<String>),
    MusicDirChanged(usize, String),
    RemoveMusicDir(usize),
    RescanMusicLibrary,
    BrowseNavigate(std::path::PathBuf),
    BrowseSelectCurrent,
    BrowseCancel,
    AvatarFilePicked(usize, std::path::PathBuf),
    OverlayCut(u32),
    OverlayAngle(u32),
    ResetTooltipSize(String),
    SizeDrag {
        id: String,
        x_norm: f32,
        y_norm: f32,
    },
    SizeCommit {
        id: String,
    },
    AlarmSoundChanged(String),
    AlarmSoundDurationChanged(u32),
    AlarmSoundVolumeChanged(u32),
    TestAlarmSound,
    ImportAlarmSound,
    AlarmSoundImported(Option<String>),

    SelectGpuId(String),
    ScreenshotSaveFormat(ScreenshotSaveFormat),
    Gpu1TempWarn(u32),
    Gpu1TempDanger(u32),
    Gpu1VramWarn(u32),
    Gpu1VramDanger(u32),

    TestNotification,
    CopyIpc(String),
    SelectBarMonitor(String),
    SelectRenderMode(String),
    SelectRenderGpu(String),
    OpenUnifiedEditor,
    OpenCustomEditor(Option<String>),
    DeleteCustomModule(String),
    Dismiss,
}

pub struct SettingsOverlay {
    pub active_tab: SettingsTab,
    pub selected_screen: String,
    pub selected_profile: usize,
    last_save: std::time::Instant,
    pub detected_gpus: Vec<GpuInfo>,
    pub browsing_music_dir: Option<std::path::PathBuf>,
    pub browse_entries: Vec<std::path::PathBuf>,
    pub browse_mode: Option<BrowseMode>,
    pub browse_files: Vec<std::path::PathBuf>,
}

impl SettingsOverlay {
    pub fn new(_settings: &ShellSettings) -> Self {
        Self {
            active_tab: SettingsTab::Notifications,
            selected_screen: "Auto (Primary)".into(),
            selected_profile: 0,
            last_save: std::time::Instant::now(),
            detected_gpus: SystemCollector::list_gpus_sync(),
            browsing_music_dir: None,
            browse_entries: Vec::new(),
            browse_mode: None,
            browse_files: Vec::new(),
        }
    }

    pub fn empty() -> Self {
        Self {
            active_tab: SettingsTab::Notifications,
            selected_screen: "Auto (Primary)".into(),
            selected_profile: 0,
            last_save: std::time::Instant::now(),
            detected_gpus: Vec::new(),
            browsing_music_dir: None,
            browse_entries: Vec::new(),
            browse_mode: None,
            browse_files: Vec::new(),
        }
    }

    pub fn update(&mut self, message: SettingsMessage, settings: &mut ShellSettings) {
        mbs_dbg(&format!(
            "[dbg-update-entry] {:?}",
            std::mem::discriminant(&message)
        ));
        let should_persist = matches!(
            &message,
            SettingsMessage::Dismiss
                | SettingsMessage::SelectTab(_)
                | SettingsMessage::ToggleNotifications
                | SettingsMessage::SelectNotifCorner(_)
                | SettingsMessage::SelectNotifShape(_)
                | SettingsMessage::SelectNotifScreen(_)
                | SettingsMessage::SelectBarShape(_)
                | SettingsMessage::SelectModuleShape(_)
                | SettingsMessage::SelectSlantMode(_)
                | SettingsMessage::AddNewProfile
                | SettingsMessage::DeleteProfile(_)
                | SettingsMessage::ToggleProfileSound(_)
                | SettingsMessage::ToggleProfileTts(_)
                | SettingsMessage::ToggleProfileReadBody(_)
                | SettingsMessage::ProfileSummaryChanged(_, _)
                | SettingsMessage::ProfileColorChanged(_, _)
                | SettingsMessage::ProfileSoundPathChanged(_, _)
                | SettingsMessage::ProfileTtsTemplateChanged(_, _)
                | SettingsMessage::AddContentRule(_)
                | SettingsMessage::DeleteContentRule(_, _)
                | SettingsMessage::RulePatternChanged(_, _, _)
                | SettingsMessage::RuleReadoutChanged(_, _, _)
                | SettingsMessage::ToggleCapsuleVisible(_)
                | SettingsMessage::MoveCapsuleTo(_, _)
                | SettingsMessage::MoveCapsuleUp(_)
                | SettingsMessage::MoveCapsuleDown(_)
                | SettingsMessage::ColorChanged(_, _)
                | SettingsMessage::SelectGpuId(_)
                | SettingsMessage::TrayIconSize(_)
                | SettingsMessage::LauncherIconSize(_)
                | SettingsMessage::ScreenshotSaveFormat(_)
                | SettingsMessage::SizeCommit { .. }
                | SettingsMessage::AlarmSoundImported(_)
                | SettingsMessage::AddMusicDir
                | SettingsMessage::MusicDirPicked(_)
                | SettingsMessage::MusicDirChanged(_, _)
                | SettingsMessage::RemoveMusicDir(_)
                | SettingsMessage::BrowseSelectCurrent
                | SettingsMessage::DeleteCustomModule(_)
        );
        match message {
            SettingsMessage::TrayIconSize(v) => settings.bar.tray_icon_size = v.clamp(12, 48),
            SettingsMessage::LauncherIconSize(v) => {
                settings.bar.launcher_icon_size = v.clamp(48, 160)
            }
            SettingsMessage::SelectGpuId(id) => {
                settings.hardware.gpu_selected_id = id;
            }
            SettingsMessage::ScreenshotSaveFormat(fmt) => {
                settings.media.screenshot_save_format = fmt;
            }
            SettingsMessage::Gpu1TempWarn(v) => settings.hardware.gpu1.temp_warn = v,
            SettingsMessage::Gpu1TempDanger(v) => settings.hardware.gpu1.temp_danger = v,
            SettingsMessage::Gpu1VramWarn(v) => settings.hardware.gpu1.vram_warn = v,
            SettingsMessage::Gpu1VramDanger(v) => settings.hardware.gpu1.vram_danger = v,

            SettingsMessage::SelectRenderMode(mode) => {
                settings.overlay.render_mode = mode;
                let _ = settings.save();
                restart_for_renderer(settings);
            }
            SettingsMessage::SelectRenderGpu(id) => {
                settings.overlay.render_gpu = id;
                let _ = settings.save();
                restart_for_renderer(settings);
            }
            SettingsMessage::SelectBarMonitor(s) => {
                settings.notifications.bar_monitor = s.clone();
                let _ = settings.save();
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg("--restart-bar").spawn();
                }
            }
            SettingsMessage::SizeDrag { id, x_norm, y_norm } => {
                let (min_w, min_h) = min_size_for(&id);
                let max_w: u32 = 1200;
                let max_h: u32 = 1000;
                // Map x_norm linearly into [0, max], then clamp to [min, max].
                // This makes the fill's aspect ratio exactly w/h when the
                // track has the aspect ratio of (max_w, max_h).
                let new_w = ((x_norm * max_w as f32).round() as u32).clamp(min_w, max_w);
                let new_h = ((y_norm * max_h as f32).round() as u32).clamp(min_h, max_h);
                settings.tooltip.tooltip_sizes.insert(id, (new_w, new_h));
            }
            SettingsMessage::SizeCommit { .. } => {}
            SettingsMessage::ResetTooltipSize(id) => {
                settings.tooltip.tooltip_sizes.remove(&id);
            }
            SettingsMessage::SelectTab(t) => {
                self.browsing_music_dir = None;
                self.browse_mode = None;
                self.browse_entries.clear();
                self.browse_files.clear();
                self.active_tab = t;
                if t == SettingsTab::Hardware {
                    self.detected_gpus = SystemCollector::list_gpus_sync();
                }
            }

            SettingsMessage::BarHeight(v) => settings.bar.bar_height = v.clamp(28, 90),
            SettingsMessage::GlobalFontSize(v) => settings.bar.global_font_size = v.clamp(8, 32),
            SettingsMessage::OverlayFontSize(v) => settings.bar.overlay_font_size = v.clamp(10, 36),
            SettingsMessage::TooltipFontSize(v) => settings.bar.tooltip_font_size = v.clamp(8, 28),
            SettingsMessage::SlantWidth(v) => {
                settings.bar.slant_width = (v as f32).clamp(0.0, 40.0)
            }
            SettingsMessage::TooltipDropMs(v) => {
                settings.tooltip.tooltip_drop_ms = v.clamp(50, 1000)
            }
            SettingsMessage::TooltipExpandMs(v) => {
                settings.tooltip.tooltip_expand_ms = v.clamp(50, 1000)
            }
            SettingsMessage::TooltipPauseMs(v) => {
                settings.tooltip.tooltip_pause_ms = v.clamp(0, 1000)
            }
            SettingsMessage::TooltipOffsetLeft(v) => {
                settings.tooltip.tooltip_offset_left = Some(v.clamp(-100, 200))
            }
            SettingsMessage::TooltipOffsetRight(v) => {
                settings.tooltip.tooltip_offset_right = Some(v.clamp(-100, 200))
            }
            SettingsMessage::TooltipOffsetLeftReset => settings.tooltip.tooltip_offset_left = None,
            SettingsMessage::TooltipOffsetRightReset => {
                settings.tooltip.tooltip_offset_right = None
            }
            SettingsMessage::BorderWidth(v) => {
                settings.bar.global_border_width = (v as f32).clamp(1.0, 12.0)
            }
            SettingsMessage::ControlBorderWidth(v) => {
                settings.bar.control_border_width = (v as f32).clamp(1.0, 8.0)
            }
            SettingsMessage::CapsuleSpacing(v) => settings.bar.capsule_spacing = v.clamp(-50, 40),
            SettingsMessage::CapsuleInternalPadding(v) => {
                settings.bar.capsule_internal_padding = v.clamp(0, 60)
            }
            SettingsMessage::TrayWidth(v) => settings.bar.tray_width = v.clamp(50, 400),
            SettingsMessage::TrayTimeout(v) => settings.bar.tray_timeout_sec = v.clamp(0, 30),
            SettingsMessage::HardwarePollInterval(v) => {
                settings.hardware.hardware_poll_interval_ms = v.clamp(500, 10000)
            }

            SettingsMessage::SelectBarShape(s) => settings.bar.bar_shape = s,
            SettingsMessage::SelectModuleShape(s) => settings.bar.module_shape = s,
            SettingsMessage::SelectSlantMode(m) => settings.bar.slant_mode = m,

            SettingsMessage::ToggleNotifications => {
                settings.notifications.notifications_enabled =
                    !settings.notifications.notifications_enabled
            }
            SettingsMessage::SelectNotifCorner(c) => settings.notifications.notif_corner = c,
            SettingsMessage::SelectNotifShape(s) => settings.notifications.notif_shape = s,
            SettingsMessage::SelectNotifScreen(s) => {
                self.selected_screen = s.clone();
                settings.notifications.notif_screen_name = s;
            }
            SettingsMessage::NotifHoldDuration(v) => {
                settings.notifications.notif_hold_duration_sec = v.clamp(1, 30)
            }
            SettingsMessage::NotifVolume(v) => {
                settings.notifications.notif_volume = v.clamp(0, 100)
            }
            SettingsMessage::NotifBaselineY(v) => {
                settings.notifications.notif_baseline_y = v.clamp(20, 1200)
            }
            SettingsMessage::NotifMarginX(v) => {
                settings.notifications.notif_margin_x = v.clamp(0, 200)
            }
            SettingsMessage::NotifStackOverlap(v) => {
                settings.notifications.notif_stack_overlap = v.clamp(-100, 100)
            }
            SettingsMessage::NotifCardWidth(v) => {
                settings.notifications.notif_card_width = v.clamp(250, 800)
            }
            SettingsMessage::NotifCardHeight(v) => {
                settings.notifications.notif_card_height = v.clamp(80, 300)
            }
            SettingsMessage::NotifSlideIn(v) => {
                settings.notifications.notif_slide_in_ms = v.clamp(20, 1000)
            }
            SettingsMessage::NotifDropPause(v) => {
                settings.notifications.notif_drop_pause_ms = v.clamp(0, 500)
            }
            SettingsMessage::NotifDropDistance(v) => {
                settings.notifications.notif_drop_distance_px = v.clamp(10, 500)
            }
            SettingsMessage::NotifSummarySize(v) => {
                settings.notifications.notif_summary_size = v.clamp(10, 36)
            }
            SettingsMessage::NotifBodySize(v) => {
                settings.notifications.notif_body_size = v.clamp(8, 32)
            }
            SettingsMessage::NotifIconSize(v) => {
                settings.notifications.notif_icon_size = v.clamp(24, 96)
            }
            SettingsMessage::NotifExcludedChanged(v) => settings.notifications.notif_excluded = v,
            SettingsMessage::CpuTempWarn(v) => settings.hardware.cpu_temp_warn = v,
            SettingsMessage::CpuTempDanger(v) => settings.hardware.cpu_temp_danger = v,
            SettingsMessage::CpuUsageWarn(v) => settings.hardware.cpu_usage_warn = v,
            SettingsMessage::CpuUsageDanger(v) => settings.hardware.cpu_usage_danger = v,
            SettingsMessage::RamWarnGib(v) => settings.hardware.ram_warn_gib = v,
            SettingsMessage::RamDangerGib(v) => settings.hardware.ram_danger_gib = v,

            SettingsMessage::SelectProfile(idx) => self.selected_profile = idx,
            SettingsMessage::TestProfileSound(_) | SettingsMessage::TestProfileTts(_) => {}
            SettingsMessage::ToggleProfileSound(idx) => {
                if let Some(p) = settings.friend_profiles.get_mut(idx) {
                    p.sound = !p.sound;
                }
            }
            SettingsMessage::ToggleProfileTts(idx) => {
                if let Some(p) = settings.friend_profiles.get_mut(idx) {
                    p.tts = !p.tts;
                }
            }
            SettingsMessage::ToggleProfileReadBody(idx) => {
                if let Some(p) = settings.friend_profiles.get_mut(idx) {
                    p.read_body = !p.read_body;
                }
            }
            SettingsMessage::ProfileSummaryChanged(idx, val) => {
                if let Some(p) = settings.friend_profiles.get_mut(idx) {
                    p.summary = val.clone();
                    p.name = val.to_lowercase().replace(' ', "_");
                }
            }
            SettingsMessage::ProfileColorChanged(idx, col) => {
                if let Some(p) = settings.friend_profiles.get_mut(idx) {
                    p.color = col;
                }
            }
            SettingsMessage::ProfileSoundPathChanged(idx, path) => {
                if let Some(p) = settings.friend_profiles.get_mut(idx) {
                    p.sound_path = if path.trim().is_empty() {
                        None
                    } else {
                        Some(path.trim().to_string())
                    };
                }
            }
            SettingsMessage::ProfileTtsTemplateChanged(idx, tpl) => {
                if let Some(p) = settings.friend_profiles.get_mut(idx) {
                    p.default_readout = if tpl.trim().is_empty() {
                        None
                    } else {
                        Some(tpl.trim().to_string())
                    };
                }
            }
            SettingsMessage::DeleteProfile(idx) => {
                if idx < settings.friend_profiles.len() {
                    settings.friend_profiles.remove(idx);
                    if self.selected_profile >= settings.friend_profiles.len() {
                        self.selected_profile = settings.friend_profiles.len().saturating_sub(1);
                    }
                }
            }
            SettingsMessage::PickAvatar(idx) => {
                self.browse_mode = Some(BrowseMode::AvatarImage(idx));
                let start = dirs::picture_dir()
                    .or_else(dirs::home_dir)
                    .unwrap_or_else(|| std::path::PathBuf::from("/"));
                self.refresh_browse_dir(start);
            }
            SettingsMessage::AvatarUpdated | SettingsMessage::AvatarFilePicked(_, _) => {}
            SettingsMessage::AddNewProfile => {
                settings.friend_profiles.push(FriendProfile {
                    name: "new_ping".into(),
                    summary: "New Ping".into(),
                    color: "#38FEDC".into(),
                    sound: true,
                    sound_path: None,
                    tts: true,
                    read_body: false,
                    default_readout: Some("Message from {name}".into()),
                    content_rules: vec![crate::libraries::config::settings::ContentRule {
                        pattern: "logged in".into(),
                        readout: "{name} has logged in".into(),
                        sound_path: None,
                    }],
                });
                self.selected_profile = settings.friend_profiles.len().saturating_sub(1);
            }

            SettingsMessage::AddContentRule(p_idx) => {
                if let Some(p) = settings.friend_profiles.get_mut(p_idx) {
                    p.content_rules.push(ContentRule {
                        pattern: "logged in".into(),
                        readout: "{name} has logged in".into(),
                        sound_path: None,
                    });
                }
            }
            SettingsMessage::DeleteContentRule(p_idx, r_idx) => {
                if let Some(p) = settings.friend_profiles.get_mut(p_idx) {
                    if r_idx < p.content_rules.len() {
                        p.content_rules.remove(r_idx);
                    }
                }
            }
            SettingsMessage::RulePatternChanged(p_idx, r_idx, val) => {
                if let Some(p) = settings.friend_profiles.get_mut(p_idx) {
                    if let Some(r) = p.content_rules.get_mut(r_idx) {
                        r.pattern = val;
                    }
                }
            }
            SettingsMessage::RuleReadoutChanged(p_idx, r_idx, val) => {
                if let Some(p) = settings.friend_profiles.get_mut(p_idx) {
                    if let Some(r) = p.content_rules.get_mut(r_idx) {
                        r.readout = val;
                    }
                }
            }

            SettingsMessage::ColorChanged(slot, hex) => match slot.as_str() {
                "base00" => settings.overlay.palette.base00 = hex,
                "base01" => settings.overlay.palette.base01 = hex,
                "base02" => settings.overlay.palette.base02 = hex,
                "base03" => settings.overlay.palette.base03 = hex,
                "base05" => settings.overlay.palette.base05 = hex,
                "base08" => settings.overlay.palette.base08 = hex,
                "base09" => settings.overlay.palette.base09 = hex,
                "base0c" => settings.overlay.palette.base0c = hex,
                "base0d" => settings.overlay.palette.base0d = hex,
                _ => {}
            },

            SettingsMessage::GpuTempWarn(v) => settings.hardware.gpu0.temp_warn = v,
            SettingsMessage::GpuTempDanger(v) => settings.hardware.gpu0.temp_danger = v,
            SettingsMessage::GpuVramWarn(v) => settings.hardware.gpu0.vram_warn = v,
            SettingsMessage::GpuVramDanger(v) => settings.hardware.gpu0.vram_danger = v,

            SettingsMessage::ToggleCapsuleVisible(id) => {
                let cur = settings.capsule_enabled(&id);
                settings.modules.visible_capsules.insert(id, !cur);
            }
            SettingsMessage::MoveCapsuleTo(id, target) => {
                settings.modules.bar_left.retain(|x| x != &id);
                settings.modules.bar_center.retain(|x| x != &id);
                settings.modules.bar_right.retain(|x| x != &id);
                match target.as_str() {
                    "left" => {
                        settings.modules.bar_left.push(id.clone());
                        settings.modules.visible_capsules.insert(id, true);
                    }
                    "center" => {
                        settings.modules.bar_center.push(id.clone());
                        settings.modules.visible_capsules.insert(id, true);
                    }
                    "right" => {
                        settings.modules.bar_right.push(id.clone());
                        settings.modules.visible_capsules.insert(id, true);
                    }
                    "hidden" => {
                        settings.modules.visible_capsules.insert(id, false);
                    }
                    _ => {}
                }
            }
            SettingsMessage::MoveCapsuleUp(id) => {
                let lists = [
                    &mut settings.modules.bar_left,
                    &mut settings.modules.bar_center,
                    &mut settings.modules.bar_right,
                ];
                for list in lists {
                    if let Some(pos) = list.iter().position(|x| x == &id) {
                        if pos > 0 {
                            list.swap(pos, pos - 1);
                        }
                        break;
                    }
                }
            }
            SettingsMessage::MoveCapsuleDown(id) => {
                let lists = [
                    &mut settings.modules.bar_left,
                    &mut settings.modules.bar_center,
                    &mut settings.modules.bar_right,
                ];
                for list in lists {
                    if let Some(pos) = list.iter().position(|x| x == &id) {
                        if pos < list.len() - 1 {
                            list.swap(pos, pos + 1);
                        }
                        break;
                    }
                }
            }

            SettingsMessage::OverlayWidth(v) => settings.overlay.overlay_width = v.clamp(500, 3000),
            SettingsMessage::OverlayHeight(v) => {
                settings.overlay.overlay_height = v.clamp(500, 2000)
            }
            SettingsMessage::AttachmentDownloadDirChanged(v) => {
                settings.email.attachment_download_dir = v
            }
            SettingsMessage::AddMusicDir => {
                settings.media.music_dirs.push(String::new());
            }
            SettingsMessage::RescanMusicLibrary => {}
            SettingsMessage::PickMusicDir => {
                self.browse_mode = Some(BrowseMode::MusicDir);
                let start = dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("/"));
                self.refresh_browse_dir(start);
            }
            SettingsMessage::BrowseNavigate(dir) => {
                self.refresh_browse_dir(dir);
            }
            SettingsMessage::BrowseSelectCurrent => {
                if let Some(dir) = self.browsing_music_dir.take() {
                    let dir_str = dir.to_string_lossy().into_owned();
                    if !settings.media.music_dirs.contains(&dir_str) {
                        settings.media.music_dirs.push(dir_str);
                    }
                }
                self.browse_mode = None;
                self.browse_entries.clear();
                self.browse_files.clear();
            }
            SettingsMessage::BrowseCancel => {
                self.browsing_music_dir = None;
                self.browse_mode = None;
                self.browse_entries.clear();
                self.browse_files.clear();
            }
            SettingsMessage::MusicDirPicked(Some(dir)) => {
                if !settings.media.music_dirs.contains(&dir) {
                    settings.media.music_dirs.push(dir);
                }
            }
            SettingsMessage::MusicDirPicked(None) => {}
            SettingsMessage::MusicDirChanged(idx, v) => {
                if let Some(entry) = settings.media.music_dirs.get_mut(idx) {
                    *entry = v;
                }
            }
            SettingsMessage::RemoveMusicDir(idx) => {
                if idx < settings.media.music_dirs.len() {
                    settings.media.music_dirs.remove(idx);
                }
            }
            SettingsMessage::OverlayCut(v) => {
                settings.overlay.overlay_cut = v.clamp(0, 200);
            }
            SettingsMessage::OverlayAngle(v) => {
                settings.overlay.overlay_angle = v.clamp(5, 85);
            }
            SettingsMessage::TestNotification => {
                settings.friend_profiles =
                    crate::libraries::config::settings::load_friend_profiles();
            }
            SettingsMessage::AlarmSoundChanged(v) => {
                settings.notifications.alarm_sound =
                    if v.trim().is_empty() { None } else { Some(v) };
            }
            SettingsMessage::AlarmSoundDurationChanged(v) => {
                settings.notifications.alarm_sound_duration_sec = v.clamp(1, 60);
            }
            SettingsMessage::TestAlarmSound => {
                if let Some(sound) = &settings.notifications.alarm_sound {
                    crate::libraries::backend::play_alarm_sound(
                        sound,
                        settings.notifications.alarm_sound_volume,
                        settings.notifications.alarm_sound_duration_sec,
                    );
                }
            }
            SettingsMessage::AlarmSoundVolumeChanged(v) => {
                settings.notifications.alarm_sound_volume = v.clamp(0, 100);
            }

            SettingsMessage::ImportAlarmSound => {
                // Handled in app/update/settings.rs via async rfd::AsyncFileDialog.
            }
            SettingsMessage::AlarmSoundImported(Some(filename)) => {
                settings.notifications.alarm_sound = Some(filename);
            }
            SettingsMessage::AlarmSoundImported(None) => {}
            // CopyIpc is handled in app/update.rs (returns
            // iced::clipboard::write early). This arm only exists for
            // enum exhaustiveness when SettingsOverlay::update is
            // called directly.
            SettingsMessage::CopyIpc(_) => {}
            SettingsMessage::OpenUnifiedEditor => {}
            SettingsMessage::OpenCustomEditor(_) => {}
            SettingsMessage::DeleteCustomModule(id) => {
                settings.modules.custom_modules.retain(|m| m.id != id);
                settings.modules.bar_left.retain(|x| x != &id);
                settings.modules.bar_center.retain(|x| x != &id);
                settings.modules.bar_right.retain(|x| x != &id);
                settings.modules.visible_capsules.remove(&id);
                settings.tooltip.tooltip_sizes.remove(&id);
            }
            SettingsMessage::Dismiss => {}
        }

        // Commit to disk: immediately on explicit save-worthy events, or
        // 300ms after the last slider tick (rate-limited so a full slider
        // drag writes at most ~3×/sec instead of 60×/sec).
        let rate_limited = self.last_save.elapsed() >= std::time::Duration::from_millis(300);
        if should_persist || rate_limited {
            let _ = settings.save();
            self.last_save = std::time::Instant::now();
        }
    }

    fn refresh_browse_dir(&mut self, dir: std::path::PathBuf) {
        let mut dirs_found = Vec::new();
        let mut files_found = Vec::new();
        let want_images = matches!(self.browse_mode, Some(BrowseMode::AvatarImage(_)));
        const IMG_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];

        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let hidden = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.'));
                if hidden {
                    continue;
                }
                if p.is_dir() {
                    dirs_found.push(p);
                } else if want_images
                    && p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|ext| IMG_EXTS.iter().any(|k| ext.eq_ignore_ascii_case(k)))
                {
                    files_found.push(p);
                }
            }
        }
        let sort_by_name = |v: &mut Vec<std::path::PathBuf>| {
            v.sort_by(|a, b| {
                a.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase()
                    .cmp(
                        &b.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_lowercase(),
                    )
            });
        };
        sort_by_name(&mut dirs_found);
        sort_by_name(&mut files_found);

        self.browsing_music_dir = Some(dir);
        self.browse_entries = dirs_found;
        self.browse_files = files_found;
    }

    pub(super) fn view_in_app_browser<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Option<Element<'a, SettingsMessage>> {
        let current_dir = self.browsing_music_dir.as_ref()?;
        let mode = self.browse_mode?;

        let base_sz = theme.font_size_overlay;
        let scale_sz = |factor: f32| -> u16 { ((base_sz as f32) * factor).round().max(9.0) as u16 };
        let fs_lbl = scale_sz(0.85) as f32;

        let text_col = theme.text;
        let bg_col = theme.background;
        let surf_col = theme.surface_alt;
        let border_col = theme.border;
        let success_col = theme.success;
        let danger_col = theme.danger;

        let mut nav_row = row![].spacing(8.0 * theme.scale).align_y(Alignment::Center);

        if let Some(parent) = current_dir.parent() {
            let p_buf = parent.to_path_buf();
            nav_row = nav_row.push(
                button(text("⬆ Up").size(fs_lbl).bold().color(text_col))
                    .on_press(SettingsMessage::BrowseNavigate(p_buf))
                    .padding([4.0 * theme.scale, 10.0 * theme.scale])
                    .style(opt_btn(Some(surf_col), border_col, 1.0, 4.0)),
            );
        }

        if let Some(home) = dirs::home_dir() {
            nav_row = nav_row.push(
                button(text("🏠 Home").size(fs_lbl).bold().color(text_col))
                    .on_press(SettingsMessage::BrowseNavigate(home))
                    .padding([4.0 * theme.scale, 10.0 * theme.scale])
                    .style(opt_btn(Some(surf_col), border_col, 1.0, 4.0)),
            );
        }

        if matches!(mode, BrowseMode::AvatarImage(_)) {
            if let Some(pics) = dirs::picture_dir() {
                if pics.exists() {
                    nav_row = nav_row.push(
                        button(text("🖼 Pictures").size(fs_lbl).bold().color(text_col))
                            .on_press(SettingsMessage::BrowseNavigate(pics))
                            .padding([4.0 * theme.scale, 10.0 * theme.scale])
                            .style(opt_btn(Some(surf_col), border_col, 1.0, 4.0)),
                    );
                }
            }
            if let Some(dl) = dirs::download_dir() {
                if dl.exists() {
                    nav_row = nav_row.push(
                        button(text("📥 Downloads").size(fs_lbl).bold().color(text_col))
                            .on_press(SettingsMessage::BrowseNavigate(dl))
                            .padding([4.0 * theme.scale, 10.0 * theme.scale])
                            .style(opt_btn(Some(surf_col), border_col, 1.0, 4.0)),
                    );
                }
            }
        }

        for quick in ["/", "/mnt", "/run/media"] {
            let qp = std::path::PathBuf::from(quick);
            if qp.exists() {
                nav_row = nav_row.push(
                    button(text(quick).size(fs_lbl).bold().color(text_col))
                        .on_press(SettingsMessage::BrowseNavigate(qp))
                        .padding([4.0 * theme.scale, 10.0 * theme.scale])
                        .style(opt_btn(Some(surf_col), border_col, 1.0, 4.0)),
                );
            }
        }

        nav_row = nav_row.push(row![].width(Length::Fill));

        if matches!(mode, BrowseMode::MusicDir) {
            nav_row = nav_row.push(
                button(text("✓ Add This Folder").size(fs_lbl).bold().color(bg_col))
                    .on_press(SettingsMessage::BrowseSelectCurrent)
                    .padding([5.0 * theme.scale, 12.0 * theme.scale])
                    .style(opt_btn(Some(success_col), success_col, 1.0, 4.0)),
            );
        }

        nav_row = nav_row.push(
            button(text("✕ Cancel").size(fs_lbl).bold().color(danger_col))
                .on_press(SettingsMessage::BrowseCancel)
                .padding([5.0 * theme.scale, 12.0 * theme.scale])
                .style(opt_btn(Some(surf_col), danger_col, 1.0, 4.0)),
        );

        let mut list_col = column![].spacing(6.0 * theme.scale);

        for entry in &self.browse_entries {
            let name = entry
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let nav_target = entry.clone();
            let mut row_item =
                row![
                    button(text(format!("📁 {}", name)).size(fs_lbl).color(text_col))
                        .on_press(SettingsMessage::BrowseNavigate(nav_target))
                        .padding([6.0 * theme.scale, 10.0 * theme.scale])
                        .width(Length::Fill)
                        .style(hover_btn(
                            Some(Color::from_rgb8(18, 20, 26)),
                            Some(surf_col),
                            border_col,
                            1.0,
                            4.0
                        )),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center);

            if matches!(mode, BrowseMode::MusicDir) {
                let add_str = entry.to_string_lossy().into_owned();
                row_item = row_item.push(
                    button(text("+ Add").size(fs_lbl).bold().color(success_col))
                        .on_press(SettingsMessage::MusicDirPicked(Some(add_str)))
                        .padding([6.0 * theme.scale, 10.0 * theme.scale])
                        .style(opt_btn(Some(surf_col), success_col, 1.0, 4.0)),
                );
            }
            list_col = list_col.push(row_item);
        }

        if let BrowseMode::AvatarImage(profile_idx) = mode {
            for img in &self.browse_files {
                let name = img
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();
                let img_path = img.clone();
                list_col = list_col.push(
                    button(
                        row![
                            text(format!("🖼 {}", name)).size(fs_lbl).color(success_col),
                            row![].width(Length::Fill),
                            text("Click to Pick & Auto-Crop")
                                .size(fs_lbl)
                                .color(text_col),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .on_press(SettingsMessage::AvatarFilePicked(profile_idx, img_path))
                    .padding([6.0 * theme.scale, 10.0 * theme.scale])
                    .width(Length::Fill)
                    .style(hover_btn(
                        Some(Color::from_rgb8(18, 20, 26)),
                        Some(surf_col),
                        success_col,
                        1.0,
                        4.0,
                    )),
                );
            }
            if self.browse_entries.is_empty() && self.browse_files.is_empty() {
                list_col = list_col.push(
                    text("(No folders or PNG/JPG/WEBP/GIF images in this directory)")
                        .size(fs_lbl)
                        .color(text_col),
                );
            }
        } else if self.browse_entries.is_empty() {
            list_col = list_col.push(
                text("(No subdirectories — click 'Add This Folder' to add this directory)")
                    .size(fs_lbl)
                    .color(text_col),
            );
        }

        let heading = match mode {
            BrowseMode::MusicDir => "📁 SELECT MUSIC FOLDER",
            BrowseMode::AvatarImage(_) => "🖼 SELECT AVATAR IMAGE",
        };

        Some(
            container(
                column![
                    text(heading).size(base_sz as f32).bold().color(success_col),
                    text(current_dir.to_string_lossy().into_owned())
                        .size(fs_lbl)
                        .bold()
                        .color(text_col),
                    nav_row,
                    scrollable(list_col)
                        .height(Length::Fill)
                        .width(Length::Fill),
                ]
                .spacing(10.0 * theme.scale)
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .padding(iced::Padding {
                top: 0.0,
                right: (settings.overlay.overlay_cut as f32) + 16.0,
                bottom: (settings.overlay.overlay_cut as f32) + 16.0,
                left: (settings.overlay.overlay_cut as f32) + 16.0,
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .into(),
        )
    }

    pub fn view<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        let (card_w, card_h) = settings.get_window_size("settings", 1260, 840);

        let cut_f = settings.overlay.overlay_cut as f32;
        let angle_deg = settings.overlay.overlay_angle as f32;
        let hex = AngledHexGeometry::new(card_w, card_h, cut_f, angle_deg);
        let header_inset = hex.inset_at(22.0, 18.0);
        let tab_inset = hex.inset_at(55.0, 14.0);
        let footer_inset = hex.inset_at(24.0, 18.0);

        let base_sz = theme.font_size_overlay;
        let scale_sz = |factor: f32| -> u16 { ((base_sz as f32) * factor).round().max(9.0) as u16 };

        let tabs = [
            (SettingsTab::Notifications, "Notifications"),
            (SettingsTab::ColorsStyles, "Colors & Styles"),
            (SettingsTab::Hardware, "Hardware"),
            (SettingsTab::BarLayout, "Bar Layout"),
            (SettingsTab::OverlaysWindows, "Overlays & Windows"),
            (SettingsTab::IpcCommands, "Commands & Keys"),
        ];

        let mut tab_row = row![].spacing(4.0 * theme.scale).align_y(Alignment::Center);
        for (tab, label) in tabs {
            let is_sel = self.active_tab == tab;
            let col = if is_sel { theme.background } else { theme.text };
            let bg_col = if is_sel {
                theme.text
            } else {
                Color::TRANSPARENT
            };

            let btn_item = button(
                text(label)
                    .size((scale_sz(0.78)) as f32)
                    .bold()
                    .color(col)
                    .align_x(Alignment::Center),
            )
            .on_press(SettingsMessage::SelectTab(tab))
            .padding([8.0 * theme.scale, 10.0 * theme.scale])
            .style(solid_btn(bg_col, theme.text, 1.5, 4.0));

            tab_row = tab_row.push(btn_item);
        }

        let body_content: Element<'a, SettingsMessage> = match self.active_tab {
            SettingsTab::Notifications => self.view_notifications(settings, theme),
            SettingsTab::ColorsStyles => self.view_colors_styles(settings, theme),
            SettingsTab::Hardware => self.view_hardware(settings, theme),
            SettingsTab::BarLayout => self.view_bar_layout(settings, theme),
            SettingsTab::OverlaysWindows => self.view_overlays_windows(settings, theme),
            SettingsTab::IpcCommands => self.view_ipc_commands(settings, theme),
        };

        let header_row = container(
            row![
                text("⚙ SYSTEM SETTINGS & PREFERENCES")
                    .size((scale_sz(1.15)) as f32)
                    .bold()
                    .color(theme.text),
                row![].width(Length::Fill),
                button(
                    text("✕")
                        .size((scale_sz(0.85)) as f32)
                        .bold()
                        .color(theme.danger)
                )
                .on_press(SettingsMessage::Dismiss)
                .padding([4.0 * theme.scale, 10.0 * theme.scale])
                .style(flat_btn),
            ]
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(inset_x(header_inset));

        let tab_container = container(tab_row.wrap())
            .width(Length::Fill)
            .padding(inset_x(tab_inset));

        let footer_container = container(
            text("ESC or [✕] to dismiss  •  Changes update and save live in real time")
                .size((scale_sz(0.78)) as f32)
                .color(theme.text)
                .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(inset_x(footer_inset));

        themed_hex_card(
            card_w,
            card_h,
            cut_f,
            angle_deg,
            theme,
            column![
                header_row,
                tab_container,
                container(body_content)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(8.0 * theme.scale),
                footer_container,
            ]
            .spacing(12.0 * theme.scale)
            .padding(20.0 * theme.scale),
        )
    }
}

pub fn import_alarm_sound_file_to(
    src: &std::path::Path,
    dest_dir: &std::path::Path,
) -> Result<String, String> {
    if !src.is_file() {
        return Err(format!("sound file does not exist: {}", src.display()));
    }
    let filename = src
        .file_name()
        .and_then(|f| f.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "invalid sound filename".to_string())?;
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("mkdir {}: {e}", dest_dir.display()))?;
    let dest = dest_dir.join(filename);
    std::fs::copy(src, &dest).map_err(|e| format!("copy to {}: {e}", dest.display()))?;
    eprintln!("[alarm-sound] imported {} -> {}", filename, dest.display());
    Ok(filename.to_string())
}

pub fn import_alarm_sound_file(src: &std::path::Path) -> Result<String, String> {
    let dest_dir = dirs::data_dir()
        .map(|d| d.join("moonbeauty").join("sounds"))
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    import_alarm_sound_file_to(src, &dest_dir)
}

#[cfg(test)]
mod tests {
    use super::{import_alarm_sound_file_to, SettingsMessage, SettingsOverlay};
    use crate::libraries::config::settings::ShellSettings;

    #[test]
    fn import_alarm_sound_copies_file_and_updates_setting() {
        let dir = std::env::temp_dir().join(format!(
            "mbs-sound-test-{}",
            crate::libraries::process::random_token()
        ));
        let src_dir = dir.join("src");
        let dest_dir = dir.join("dest");
        std::fs::create_dir_all(&src_dir).unwrap();

        let missing = src_dir.join("missing.ogg");
        assert!(import_alarm_sound_file_to(&missing, &dest_dir).is_err());

        let src_file = src_dir.join("chime.ogg");
        std::fs::write(&src_file, b"OggS-test").unwrap();
        let name = import_alarm_sound_file_to(&src_file, &dest_dir).unwrap();
        assert_eq!(name, "chime.ogg");
        assert_eq!(
            std::fs::read(dest_dir.join("chime.ogg")).unwrap(),
            b"OggS-test"
        );

        let mut settings = ShellSettings::default();
        let mut ov = SettingsOverlay::empty();
        ov.update(
            SettingsMessage::AlarmSoundImported(Some(name)),
            &mut settings,
        );
        assert_eq!(
            settings.notifications.alarm_sound.as_deref(),
            Some("chime.ogg")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
