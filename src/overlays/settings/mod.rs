use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Length, Padding};

use crate::libraries::backend::system::{GpuInfo, SystemCollector};
use crate::libraries::config::settings::{
    ContentRule, FriendProfile, ScreenshotSaveFormat, ShellSettings, BURN_IN_MAX_COLOR_SHIFT_DEG,
    BURN_IN_MAX_SHIFT_PX,
};

/// The renderer is chosen when the process starts, so a change only lands
/// after the bar has been restarted. The strip's last frame is held on screen
/// for the gap, so the switch does not flash the desktop underneath.
fn restart_for_renderer(settings: &ShellSettings) {
    crate::bar::cover::spawn(settings);
    restart_bar();
}

/// Built-in module ids in the order the layout editor lists them.
pub(super) const ALL_CAPSULES: &[&str] = &[
    "calendar", "music", "alarm", "weather", "unified", "notify", "audio", "clock", "mic",
    "custom", "net", "cpu", "gpu", "ram", "battery", "tray",
];

/// Whether `id` is a built-in module or a defined custom module.
pub(super) fn capsule_exists(settings: &ShellSettings, id: &str) -> bool {
    ALL_CAPSULES.contains(&id) || settings.custom_module(id).is_some()
}

/// Which bar row holds `id`, even when the module is currently hidden.
pub(super) fn capsule_row(settings: &ShellSettings, id: &str) -> Option<&'static str> {
    if settings.modules.bar_left.iter().any(|x| x == id) {
        Some("left")
    } else if settings.modules.bar_center.iter().any(|x| x == id) {
        Some("center")
    } else if settings.modules.bar_right.iter().any(|x| x == id) {
        Some("right")
    } else if settings.modules.bar_bottom.iter().any(|x| x == id) {
        Some("bottom")
    } else {
        None
    }
}

pub(super) fn capsule_row_label(row: &str) -> &'static str {
    match row {
        "left" => "Left",
        "center" => "Center",
        "right" => "Right",
        "bottom" => "Second Row",
        _ => "Hidden",
    }
}

pub(super) fn default_selected_capsule(settings: &ShellSettings) -> Option<String> {
    settings
        .modules
        .bar_left
        .iter()
        .chain(settings.modules.bar_center.iter())
        .chain(settings.modules.bar_right.iter())
        .chain(settings.modules.bar_bottom.iter())
        .find(|id| settings.capsule_enabled(id))
        .cloned()
        .or_else(|| settings.modules.bar_left.first().cloned())
        .or_else(|| ALL_CAPSULES.first().map(|id| id.to_string()))
}

pub(super) fn capsule_display_name(settings: &ShellSettings, id: &str) -> String {
    if let Some(cm) = settings.custom_module(id) {
        return cm.name.clone();
    }
    match id {
        "calendar" => "Calendar",
        "music" => "Music",
        "alarm" => "Alarm",
        "weather" => "Weather",
        "unified" => "Unified",
        "notify" => "Notify",
        "audio" => "Audio",
        "clock" => "Clock",
        "mic" => "Mic",
        "custom" => "Custom",
        "net" => "Net",
        "cpu" => "CPU",
        "gpu" => "GPU",
        "ram" => "RAM",
        "battery" => "Battery",
        "tray" => "Tray",
        _ => id,
    }
    .to_string()
}

fn remove_from_bar_lists(settings: &mut ShellSettings, id: &str) {
    settings.modules.bar_left.retain(|x| x != id);
    settings.modules.bar_center.retain(|x| x != id);
    settings.modules.bar_right.retain(|x| x != id);
    settings.modules.bar_bottom.retain(|x| x != id);
}

/// Move `id` to the end of one row (or hide it).
pub(super) fn move_capsule_to_row(settings: &mut ShellSettings, id: &str, target: &str) {
    remove_from_bar_lists(settings, id);
    let shown = match target {
        "left" => {
            settings.modules.bar_left.push(id.to_string());
            Some(true)
        }
        "center" => {
            settings.modules.bar_center.push(id.to_string());
            Some(true)
        }
        "right" => {
            settings.modules.bar_right.push(id.to_string());
            Some(true)
        }
        "bottom" => {
            settings.modules.bar_bottom.push(id.to_string());
            Some(true)
        }
        "hidden" => Some(false),
        _ => None,
    };
    if let Some(shown) = shown {
        settings
            .modules
            .visible_capsules
            .insert(id.to_string(), shown);
    }
    if target != "bottom" {
        settings.modules.bar_bottom_align.remove(id);
    }
}

/// Move `id` to a row ("first" or "second") and a left/center/right placement.
pub(super) fn move_capsule_to_placement(
    settings: &mut ShellSettings,
    id: &str,
    row: &str,
    placement: &str,
) {
    let place = match placement {
        "left" => "left",
        "right" => "right",
        _ => "center",
    };
    if row == "second" {
        settings
            .modules
            .bar_bottom_align
            .insert(id.to_string(), place.to_string());
        if !settings.modules.bar_bottom.iter().any(|x| x == id) {
            remove_from_bar_lists(settings, id);
            settings.modules.bar_bottom.push(id.to_string());
        }
        settings
            .modules
            .visible_capsules
            .insert(id.to_string(), true);
    } else {
        if capsule_row(settings, id) == Some(place) {
            settings
                .modules
                .visible_capsules
                .insert(id.to_string(), true);
        } else {
            move_capsule_to_row(settings, id, place);
        }
    }
}

/// Drop `source` just before `target` in target's row.
pub(super) fn move_capsule_before(settings: &mut ShellSettings, source: &str, target: &str) {
    if source == target {
        return;
    }
    if !(settings.capsule_enabled(target) && capsule_row(settings, target).is_some()) {
        move_capsule_to_row(settings, source, "hidden");
        return;
    }
    let row = capsule_row(settings, target);
    let target_align = if row == Some("bottom") {
        Some(settings.bottom_align(target).to_string())
    } else {
        None
    };
    remove_from_bar_lists(settings, source);
    let list = match row {
        Some("left") => &mut settings.modules.bar_left,
        Some("center") => &mut settings.modules.bar_center,
        Some("right") => &mut settings.modules.bar_right,
        Some("bottom") => &mut settings.modules.bar_bottom,
        _ => return,
    };
    let pos = list.iter().position(|x| x == target).unwrap_or(list.len());
    list.insert(pos, source.to_string());
    settings
        .modules
        .visible_capsules
        .insert(source.to_string(), true);
    if let Some(align) = target_align {
        settings
            .modules
            .bar_bottom_align
            .insert(source.to_string(), align);
    } else {
        settings.modules.bar_bottom_align.remove(source);
    }
}

/// Move `id` one place up or down its own bar list.
fn move_capsule(settings: &mut ShellSettings, id: &str, up: bool) {
    let lists = [
        &mut settings.modules.bar_left,
        &mut settings.modules.bar_center,
        &mut settings.modules.bar_right,
        &mut settings.modules.bar_bottom,
    ];
    for list in lists {
        let Some(pos) = list.iter().position(|x| x == id) else {
            continue;
        };
        let target = if up {
            pos.checked_sub(1)
        } else if pos + 1 < list.len() {
            Some(pos + 1)
        } else {
            None
        };
        if let Some(target) = target {
            list.swap(pos, target);
        }
        break;
    }
}

/// Add `dir` to the music folders, unless it is already listed.
fn add_music_dir(settings: &mut ShellSettings, dir: String) {
    if !settings.media.music_dirs.contains(&dir) {
        settings.media.music_dirs.push(dir);
    }
}

/// Change one friend profile in place, if `idx` is valid.
fn edit_profile(settings: &mut ShellSettings, idx: usize, change: impl FnOnce(&mut FriendProfile)) {
    if let Some(p) = settings.friend_profiles.get_mut(idx) {
        change(p);
    }
}

/// Palette slot keys shown in Colors & Styles, in display order.
fn palette_slot_index(slot: &str) -> Option<usize> {
    Some(match slot {
        "base00" => 0,
        "base01" => 1,
        "base02" => 2,
        "base03" => 3,
        "base05" => 4,
        "base08" => 5,
        "base09" => 6,
        "base0c" => 7,
        "base0d" => 8,
        _ => return None,
    })
}

fn palette_slot(settings: &ShellSettings, idx: usize) -> Option<&String> {
    let p = &settings.overlay.palette;
    Some(match idx {
        0 => &p.base00,
        1 => &p.base01,
        2 => &p.base02,
        3 => &p.base03,
        4 => &p.base05,
        5 => &p.base08,
        6 => &p.base09,
        7 => &p.base0c,
        8 => &p.base0d,
        _ => return None,
    })
}

fn palette_slot_mut(settings: &mut ShellSettings, idx: usize) -> Option<&mut String> {
    let p = &mut settings.overlay.palette;
    Some(match idx {
        0 => &mut p.base00,
        1 => &mut p.base01,
        2 => &mut p.base02,
        3 => &mut p.base03,
        4 => &mut p.base05,
        5 => &mut p.base08,
        6 => &mut p.base09,
        7 => &mut p.base0c,
        8 => &mut p.base0d,
        _ => return None,
    })
}

/// Start a fresh bar process; it replaces the one on screen.
fn restart_bar() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--restart-bar").spawn();
    }
}

/// Minimum tooltip size per module id, shared with the drag handler so
/// the mapping `x_norm → w` matches the slider range.
fn min_size_for(id: &str) -> (u32, u32) {
    match id {
        "calendar" | "unified" | "net" => (380, 260),
        "music" => (380, 280),
        _ => (280, 200),
    }
}

/// Whether the settings debug log is on. Read once, at the first message.
fn dbg_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("MBS_DEBUG").is_some() || std::env::var_os("MBS_SETTINGS_DEBUG").is_some()
    })
}

/// Debug log gated on MBS_DEBUG or MBS_SETTINGS_DEBUG.
///
/// Written under `$XDG_RUNTIME_DIR/mbs-tmp` (0700) rather than a fixed path in
/// `/tmp`, where another local user could pre-create the file or read what the
/// overlay logs. A log that cannot be opened is dropped instead of panicking:
/// diagnostics must never take the shell down.
fn mbs_dbg(msg: &str) {
    if !dbg_on() {
        return;
    }
    let path = crate::libraries::process::mbs_subdir("mbs-tmp").join("mbs-settings-dbg.log");
    let line = format!("{}\n", msg);
    let _ = crate::libraries::process::private_append_file(&path, line.as_bytes());
}
use crate::libraries::config::theme::{hex_to_color, ShellTheme};
use crate::libraries::style::shape_box::{
    box_cut, hex_box, hex_button, inset_row, themed_hex_card, AngledHexGeometry,
};
use crate::libraries::style::TextExt;
use crate::libraries::style::{
    flat_btn, inset_x, overlay_input_style, overlay_scroll_style, shell_font,
};

/// A labeled slider that fills the row width.
macro_rules! slider_row {
    ($label:expr, $val:expr, $theme:expr, $factor:expr, $range:expr, $value:expr, $on_change:expr $(,)?) => {
        $crate::overlays::settings::labeled_slider(
            $label,
            $val,
            $theme,
            $factor,
            $crate::overlays::settings::segmented_slider($theme, $range, $value, $on_change)
                .on_release(SettingsMessage::CommitLive)
                .width(iced::Length::Fill),
        )
    };
}

mod bar_layout;
mod color_picker;
mod colors_styles;
mod hardware;
mod ipc_commands;
mod notifications;
mod overlays_windows;
mod segmented_slider;

pub(super) fn scale_sz(theme: &ShellTheme, factor: f32) -> u16 {
    ((theme.font_size_overlay as f32) * factor).round().max(9.0) as u16
}

/// The same scale, bound to one theme, for the views that use it many times.
pub(super) fn font_scaler(theme: &ShellTheme) -> impl Fn(f32) -> u16 + Copy + '_ {
    move |factor| scale_sz(theme, factor)
}

/// Build a segmented-block slider styled from the theme palette.
pub(super) fn segmented_slider<T: segmented_slider::SliderInt>(
    theme: &ShellTheme,
    range: std::ops::RangeInclusive<T>,
    value: T,
    on_change: impl Fn(T) -> SettingsMessage + 'static,
) -> segmented_slider::SegmentedSlider<T> {
    segmented_slider::SegmentedSlider::new(
        range,
        value,
        on_change,
        hex_to_color(&theme.palette.base0d),
        theme.text,
        Color::from_rgb8(15, 15, 15),
        theme.border,
        theme.scale,
    )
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
    hex_button(
        text(label.into()).size(sz).bold().color(fg),
        Some(msg),
        bg,
        bc,
        1.0,
        box_cut(theme.scale),
        Padding::from([pad[0] as f32, pad[1] as f32]),
        Length::Shrink,
    )
}

/// The scrolling body of a settings tab: fills the overlay, keeps the frame's
/// rounded cut-out clear, and clips the content to it.
pub(super) fn tab_scroll<'a>(
    col: iced::widget::Column<'a, SettingsMessage>,
    settings: &ShellSettings,
    theme: &ShellTheme,
) -> Element<'a, SettingsMessage> {
    let cut = (settings.overlay.overlay_cut as f32) + 16.0;
    // The scrollbar overlays the content's right edge, so keep right-aligned
    // values clear of it instead of letting it cover their last glyph.
    let col = col.padding(Padding {
        right: 26.0,
        ..Padding::default()
    });
    container(
        scrollable(col)
            .height(Length::Fill)
            .width(Length::Fill)
            .style(overlay_scroll_style(theme)),
    )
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
    theme: &ShellTheme,
) -> Element<'a, SettingsMessage> {
    hex_box(
        content,
        Color::from_rgb8(18, 20, 26),
        theme.border,
        1.5,
        box_cut(theme.scale),
        Padding::from([10.0, 14.0]),
        Length::Fill,
        Length::Shrink,
    )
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
    SetBurnInEnabled(bool),
    BurnInInterval(u64),
    BurnInShiftPx(u32),
    BurnInColorShift(u32),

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
    ProfilePickerSv(usize, f32, f32),
    ProfilePickerHue(usize, f32),
    ProfileColorHexInput(usize, String),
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
    PaletteSelect(usize),
    PalettePickerSv(usize, f32, f32),
    PalettePickerHue(usize, f32),

    // GPU
    GpuTempWarn(u32),
    GpuTempDanger(u32),
    GpuVramWarn(u32),
    GpuVramDanger(u32),

    // Bar Layout
    SelectBarLayoutPane(bool),
    ToggleCapsuleVisible(String),
    MoveCapsuleTo(String, String),
    MoveCapsuleUp(String),
    MoveCapsuleDown(String),
    SetCapsulePlacement(String, String, String),
    StartCapsuleDrag(String),
    DropOnCapsule(String),
    DropOnRow(String),
    DropOnSecondPlacement(String),
    EndCapsuleDrag,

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
    MagnifierZoom(f32),
    MagnifierRadius(u32),
    ResetMagnifier,
    ResetTooltipSize(String),
    SizeDrag {
        id: String,
        x_norm: f32,
        y_norm: f32,
    },
    SizeCommit {
        id: String,
    },
    /// End of a slider drag. Saves and reloads once, after the live ticks.
    CommitLive,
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

impl SettingsMessage {
    /// True while a slider or size drag is still moving. These ticks update
    /// the overlay preview only; disk save and shell reload wait for release.
    pub fn is_live_tick(&self) -> bool {
        matches!(
            self,
            SettingsMessage::BarHeight(_)
                | SettingsMessage::GlobalFontSize(_)
                | SettingsMessage::OverlayFontSize(_)
                | SettingsMessage::TooltipFontSize(_)
                | SettingsMessage::SlantWidth(_)
                | SettingsMessage::TooltipDropMs(_)
                | SettingsMessage::TooltipExpandMs(_)
                | SettingsMessage::TooltipPauseMs(_)
                | SettingsMessage::TooltipOffsetLeft(_)
                | SettingsMessage::TooltipOffsetRight(_)
                | SettingsMessage::BorderWidth(_)
                | SettingsMessage::ControlBorderWidth(_)
                | SettingsMessage::CapsuleSpacing(_)
                | SettingsMessage::CapsuleInternalPadding(_)
                | SettingsMessage::TrayWidth(_)
                | SettingsMessage::TrayIconSize(_)
                | SettingsMessage::LauncherIconSize(_)
                | SettingsMessage::TrayTimeout(_)
                | SettingsMessage::MagnifierZoom(_)
                | SettingsMessage::MagnifierRadius(_)
                | SettingsMessage::HardwarePollInterval(_)
                | SettingsMessage::BurnInInterval(_)
                | SettingsMessage::BurnInShiftPx(_)
                | SettingsMessage::BurnInColorShift(_)
                | SettingsMessage::NotifHoldDuration(_)
                | SettingsMessage::NotifVolume(_)
                | SettingsMessage::NotifBaselineY(_)
                | SettingsMessage::NotifMarginX(_)
                | SettingsMessage::NotifStackOverlap(_)
                | SettingsMessage::NotifCardWidth(_)
                | SettingsMessage::NotifCardHeight(_)
                | SettingsMessage::NotifSlideIn(_)
                | SettingsMessage::NotifDropPause(_)
                | SettingsMessage::NotifDropDistance(_)
                | SettingsMessage::NotifSummarySize(_)
                | SettingsMessage::NotifBodySize(_)
                | SettingsMessage::NotifIconSize(_)
                | SettingsMessage::CpuTempWarn(_)
                | SettingsMessage::CpuTempDanger(_)
                | SettingsMessage::CpuUsageWarn(_)
                | SettingsMessage::CpuUsageDanger(_)
                | SettingsMessage::RamWarnGib(_)
                | SettingsMessage::RamDangerGib(_)
                | SettingsMessage::GpuTempWarn(_)
                | SettingsMessage::GpuTempDanger(_)
                | SettingsMessage::GpuVramWarn(_)
                | SettingsMessage::GpuVramDanger(_)
                | SettingsMessage::Gpu1TempWarn(_)
                | SettingsMessage::Gpu1TempDanger(_)
                | SettingsMessage::Gpu1VramWarn(_)
                | SettingsMessage::Gpu1VramDanger(_)
                | SettingsMessage::OverlayWidth(_)
                | SettingsMessage::OverlayHeight(_)
                | SettingsMessage::OverlayCut(_)
                | SettingsMessage::OverlayAngle(_)
                | SettingsMessage::AlarmSoundDurationChanged(_)
                | SettingsMessage::AlarmSoundVolumeChanged(_)
                | SettingsMessage::SizeDrag { .. }
        )
    }
}

pub struct SettingsOverlay {
    pub active_tab: SettingsTab,
    /// False = Layout chips, true = Style & Sizes controls.
    pub bar_layout_style: bool,
    /// Module shown in the right-hand detail panel.
    pub selected_capsule: Option<String>,
    /// Module currently being dragged in the layout editor.
    pub dragging_capsule: Option<String>,
    pub selected_screen: String,
    pub selected_profile: usize,
    last_save: std::time::Instant,
    pub detected_gpus: Vec<GpuInfo>,
    pub browsing_music_dir: Option<std::path::PathBuf>,
    pub browse_entries: Vec<std::path::PathBuf>,
    pub browse_mode: Option<BrowseMode>,
    pub browse_files: Vec<std::path::PathBuf>,
    /// Hue of the tag color picker. Kept separate from the hex color so the
    /// hue handle stays in place when saturation or value is zero.
    pub tag_picker_hue: f32,
    /// Draft hex text while the user edits the tag color hex field.
    tag_hex_draft: Option<(usize, String)>,
    /// Palette row whose HSV picker is open.
    palette_picker_slot: usize,
    /// Hue of the palette color picker.
    palette_picker_hue: f32,
    /// Draft hex text while the user edits a palette color hex field.
    palette_hex_draft: Option<(usize, String)>,
}

impl SettingsOverlay {
    pub fn new(settings: &ShellSettings) -> Self {
        let mut this = Self {
            detected_gpus: SystemCollector::list_gpus_sync(),
            ..Self::empty()
        };
        if this.selected_capsule.is_none() {
            this.selected_capsule = default_selected_capsule(settings);
        }
        this.sync_picker_to_selected(settings);
        this.sync_palette_picker(settings);
        this
    }

    pub fn empty() -> Self {
        Self {
            active_tab: SettingsTab::Notifications,
            bar_layout_style: false,
            selected_capsule: None,
            dragging_capsule: None,
            selected_screen: "Auto (Primary)".into(),
            selected_profile: 0,
            last_save: std::time::Instant::now(),
            detected_gpus: Vec::new(),
            browsing_music_dir: None,
            browse_entries: Vec::new(),
            browse_mode: None,
            browse_files: Vec::new(),
            tag_picker_hue: 0.0,
            tag_hex_draft: None,
            palette_picker_slot: 0,
            palette_picker_hue: 0.0,
            palette_hex_draft: None,
        }
    }

    /// Point the picker at the selected profile's current color and drop any
    /// half-typed hex text.
    fn sync_picker_to_selected(&mut self, settings: &ShellSettings) {
        self.tag_picker_hue = settings
            .friend_profiles
            .get(self.selected_profile)
            .map(|p| color_picker::color_hue(&p.color))
            .unwrap_or(0.0);
        self.tag_hex_draft = None;
    }

    fn sync_palette_picker(&mut self, settings: &ShellSettings) {
        self.palette_picker_hue = palette_slot(settings, self.palette_picker_slot)
            .map(|c| color_picker::color_hue(c))
            .unwrap_or(0.0);
    }

    pub fn update(&mut self, message: SettingsMessage, settings: &mut ShellSettings) {
        // Only build the debug line when the log is on.
        if dbg_on() {
            mbs_dbg(&format!(
                "[dbg-update-entry] {:?}",
                std::mem::discriminant(&message)
            ));
        }
        let live_tick = message.is_live_tick();
        let should_persist = matches!(
            &message,
            SettingsMessage::Dismiss
                | SettingsMessage::SelectTab(_)
                | SettingsMessage::SetBurnInEnabled(_)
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
                | SettingsMessage::ProfilePickerSv(_, _, _)
                | SettingsMessage::ProfilePickerHue(_, _)
                | SettingsMessage::ProfileColorHexInput(_, _)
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
                | SettingsMessage::SetCapsulePlacement(_, _, _)
                | SettingsMessage::DropOnCapsule(_)
                | SettingsMessage::DropOnRow(_)
                | SettingsMessage::DropOnSecondPlacement(_)
                | SettingsMessage::ColorChanged(_, _)
                | SettingsMessage::PalettePickerSv(_, _, _)
                | SettingsMessage::PalettePickerHue(_, _)
                | SettingsMessage::SelectGpuId(_)
                | SettingsMessage::TrayIconSize(_)
                | SettingsMessage::LauncherIconSize(_)
                | SettingsMessage::ScreenshotSaveFormat(_)
                | SettingsMessage::SizeCommit { .. }
                | SettingsMessage::CommitLive
                | SettingsMessage::AlarmSoundImported(_)
                | SettingsMessage::NotifExcludedChanged(_)
                | SettingsMessage::AttachmentDownloadDirChanged(_)
                | SettingsMessage::AlarmSoundChanged(_)
                | SettingsMessage::RescanMusicLibrary
                | SettingsMessage::AddMusicDir
                | SettingsMessage::MusicDirPicked(_)
                | SettingsMessage::MusicDirChanged(_, _)
                | SettingsMessage::RemoveMusicDir(_)
                | SettingsMessage::BrowseSelectCurrent
                | SettingsMessage::DeleteCustomModule(_)
                | SettingsMessage::ResetMagnifier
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
                restart_bar();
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
            SettingsMessage::SizeCommit { .. } | SettingsMessage::CommitLive => {}
            SettingsMessage::ResetTooltipSize(id) => {
                settings.tooltip.tooltip_sizes.remove(&id);
            }
            SettingsMessage::SelectTab(t) => {
                self.close_browser();
                self.active_tab = t;
                if t == SettingsTab::Hardware {
                    self.detected_gpus = SystemCollector::list_gpus_sync();
                }
                if t == SettingsTab::BarLayout {
                    self.bar_layout_style = false;
                    self.dragging_capsule = None;
                    let valid = self
                        .selected_capsule
                        .as_deref()
                        .is_some_and(|id| capsule_exists(settings, id));
                    if !valid {
                        self.selected_capsule = default_selected_capsule(settings);
                    }
                }
            }
            SettingsMessage::SelectBarLayoutPane(style) => {
                self.bar_layout_style = style;
                self.dragging_capsule = None;
            }

            SettingsMessage::BarHeight(v) => settings.bar.bar_height = v.clamp(28, 90),
            SettingsMessage::GlobalFontSize(v) => settings.bar.global_font_size = v.clamp(8, 32),
            SettingsMessage::OverlayFontSize(v) => settings.bar.overlay_font_size = v.clamp(10, 36),
            SettingsMessage::TooltipFontSize(v) => settings.bar.tooltip_font_size = v.clamp(8, 28),
            SettingsMessage::SlantWidth(v) => {
                settings.bar.slant_width = (v as f32).clamp(0.0, 40.0);
                settings.bar.capsule_spacing = settings.bar.safe_capsule_spacing();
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
            SettingsMessage::CapsuleSpacing(v) => {
                settings.bar.capsule_spacing = v.clamp(settings.bar.min_capsule_spacing(), 40)
            }
            SettingsMessage::CapsuleInternalPadding(v) => {
                settings.bar.capsule_internal_padding = v.clamp(0, 60)
            }
            SettingsMessage::TrayWidth(v) => settings.bar.tray_width = v.clamp(50, 400),
            SettingsMessage::TrayTimeout(v) => settings.bar.tray_timeout_sec = v.clamp(0, 30),
            SettingsMessage::HardwarePollInterval(v) => {
                settings.hardware.hardware_poll_interval_ms = v.clamp(500, 10000)
            }
            SettingsMessage::SetBurnInEnabled(on) => settings.bar.burn_in_enabled = on,
            SettingsMessage::BurnInInterval(v) => {
                settings.bar.burn_in_interval_sec = v.clamp(10, 3600)
            }
            SettingsMessage::BurnInShiftPx(v) => {
                settings.bar.burn_in_shift_px = v.clamp(1, BURN_IN_MAX_SHIFT_PX)
            }
            SettingsMessage::BurnInColorShift(v) => {
                settings.bar.burn_in_color_shift = v.clamp(0, BURN_IN_MAX_COLOR_SHIFT_DEG)
            }

            SettingsMessage::SelectBarShape(s) => settings.bar.bar_shape = s,
            SettingsMessage::SelectModuleShape(s) => {
                settings.bar.module_shape = s;
                settings.bar.capsule_spacing = settings.bar.safe_capsule_spacing();
            }
            SettingsMessage::SelectSlantMode(m) => settings.bar.slant_mode = m,

            // Handled by the app through the DND toggle, which updates the
            // runtime state, bar capsule, and held toasts together.
            SettingsMessage::ToggleNotifications => {}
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

            SettingsMessage::SelectProfile(idx) => {
                self.selected_profile = idx;
                self.sync_picker_to_selected(settings);
            }
            SettingsMessage::TestProfileSound(_) | SettingsMessage::TestProfileTts(_) => {}
            SettingsMessage::ToggleProfileSound(idx) => {
                edit_profile(settings, idx, |p| p.sound = !p.sound)
            }
            SettingsMessage::ToggleProfileTts(idx) => {
                edit_profile(settings, idx, |p| p.tts = !p.tts)
            }
            SettingsMessage::ToggleProfileReadBody(idx) => {
                edit_profile(settings, idx, |p| p.read_body = !p.read_body)
            }
            // `name` is the stable identity used for avatars and matching;
            // editing the display summary must not rename the profile.
            SettingsMessage::ProfileSummaryChanged(idx, val) => {
                edit_profile(settings, idx, |p| p.summary = val)
            }
            SettingsMessage::ProfileColorChanged(idx, col) => {
                self.tag_picker_hue = color_picker::color_hue(&col);
                self.tag_hex_draft = None;
                edit_profile(settings, idx, |p| p.color = col);
            }
            SettingsMessage::ProfilePickerSv(idx, s, v) => {
                let hex = color_picker::hsv_to_hex(self.tag_picker_hue, s, v);
                self.tag_hex_draft = None;
                edit_profile(settings, idx, |p| p.color = hex);
            }
            SettingsMessage::ProfilePickerHue(idx, hue) => {
                self.tag_picker_hue = hue.rem_euclid(360.0);
                self.tag_hex_draft = None;
                edit_profile(settings, idx, |p| {
                    let (_, s, v) = color_picker::hex_hsv(&p.color);
                    p.color = color_picker::hsv_to_hex(self.tag_picker_hue, s, v);
                });
            }
            SettingsMessage::ProfileColorHexInput(idx, text) => {
                self.tag_hex_draft = Some((idx, text.clone()));
                if let Some(hex) = color_picker::normalize_hex(&text) {
                    edit_profile(settings, idx, |p| {
                        p.color = hex.clone();
                        self.tag_picker_hue = color_picker::color_hue(&hex);
                    });
                }
            }
            SettingsMessage::ProfileSoundPathChanged(idx, path) => {
                edit_profile(settings, idx, |p| {
                    p.sound_path = if path.trim().is_empty() {
                        None
                    } else {
                        Some(path.trim().to_string())
                    };
                })
            }
            SettingsMessage::ProfileTtsTemplateChanged(idx, tpl) => {
                edit_profile(settings, idx, |p| {
                    p.default_readout = if tpl.trim().is_empty() {
                        None
                    } else {
                        Some(tpl.trim().to_string())
                    };
                })
            }
            SettingsMessage::DeleteProfile(idx) => {
                if idx < settings.friend_profiles.len() {
                    settings.friend_profiles.remove(idx);
                    if self.selected_profile >= settings.friend_profiles.len() {
                        self.selected_profile = settings.friend_profiles.len().saturating_sub(1);
                    }
                    self.sync_picker_to_selected(settings);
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
                self.sync_picker_to_selected(settings);
            }

            SettingsMessage::AddContentRule(p_idx) => edit_profile(settings, p_idx, |p| {
                p.content_rules.push(ContentRule {
                    pattern: "logged in".into(),
                    readout: "{name} has logged in".into(),
                    sound_path: None,
                });
            }),
            SettingsMessage::DeleteContentRule(p_idx, r_idx) => {
                edit_profile(settings, p_idx, |p| {
                    if r_idx < p.content_rules.len() {
                        p.content_rules.remove(r_idx);
                    }
                })
            }
            SettingsMessage::RulePatternChanged(p_idx, r_idx, val) => {
                edit_profile(settings, p_idx, |p| {
                    if let Some(r) = p.content_rules.get_mut(r_idx) {
                        r.pattern = val;
                    }
                });
            }
            SettingsMessage::RuleReadoutChanged(p_idx, r_idx, val) => {
                edit_profile(settings, p_idx, |p| {
                    if let Some(r) = p.content_rules.get_mut(r_idx) {
                        r.readout = val;
                    }
                });
            }

            SettingsMessage::ColorChanged(slot, hex) => {
                if let Some(idx) = palette_slot_index(&slot) {
                    // Keep half-typed text as a draft; only a complete hex
                    // value may change the saved palette.
                    if let Some(valid) = color_picker::normalize_hex(&hex) {
                        self.palette_hex_draft = None;
                        if idx == self.palette_picker_slot {
                            self.palette_picker_hue = color_picker::color_hue(&valid);
                        }
                        if let Some(col) = palette_slot_mut(settings, idx) {
                            *col = valid;
                        }
                    } else {
                        self.palette_hex_draft = Some((idx, hex));
                    }
                }
            }
            SettingsMessage::PaletteSelect(idx) => {
                self.palette_picker_slot = idx;
                self.palette_hex_draft = None;
                self.sync_palette_picker(settings);
            }
            SettingsMessage::PalettePickerSv(idx, s, v) => {
                self.palette_hex_draft = None;
                if let Some(col) = palette_slot_mut(settings, idx) {
                    *col = color_picker::hsv_to_hex(self.palette_picker_hue, s, v);
                }
            }
            SettingsMessage::PalettePickerHue(idx, hue) => {
                self.palette_hex_draft = None;
                self.palette_picker_hue = hue.rem_euclid(360.0);
                if let Some(col) = palette_slot_mut(settings, idx) {
                    let (_, s, v) = color_picker::hex_hsv(col);
                    *col = color_picker::hsv_to_hex(self.palette_picker_hue, s, v);
                }
            }

            SettingsMessage::GpuTempWarn(v) => settings.hardware.gpu0.temp_warn = v,
            SettingsMessage::GpuTempDanger(v) => settings.hardware.gpu0.temp_danger = v,
            SettingsMessage::GpuVramWarn(v) => settings.hardware.gpu0.vram_warn = v,
            SettingsMessage::GpuVramDanger(v) => settings.hardware.gpu0.vram_danger = v,

            SettingsMessage::ToggleCapsuleVisible(id) => {
                let cur = settings.capsule_enabled(&id);
                let next = !cur;
                settings.modules.visible_capsules.insert(id.clone(), next);
                if next && capsule_row(settings, &id).is_none() {
                    settings.modules.bar_center.push(id);
                }
            }
            SettingsMessage::MoveCapsuleTo(id, target) => {
                move_capsule_to_row(settings, &id, &target);
            }
            SettingsMessage::MoveCapsuleUp(id) => move_capsule(settings, &id, true),
            SettingsMessage::MoveCapsuleDown(id) => move_capsule(settings, &id, false),
            SettingsMessage::SetCapsulePlacement(id, row, placement) => {
                move_capsule_to_placement(settings, &id, &row, &placement);
            }
            SettingsMessage::StartCapsuleDrag(id) => {
                self.selected_capsule = Some(id.clone());
                self.dragging_capsule = Some(id);
            }
            SettingsMessage::DropOnCapsule(target) => {
                if let Some(source) = self.dragging_capsule.take() {
                    move_capsule_before(settings, &source, &target);
                    self.selected_capsule = Some(source);
                }
            }
            SettingsMessage::DropOnRow(row) => {
                if let Some(source) = self.dragging_capsule.take() {
                    move_capsule_to_row(settings, &source, &row);
                    self.selected_capsule = Some(source);
                }
            }
            SettingsMessage::DropOnSecondPlacement(place) => {
                if let Some(source) = self.dragging_capsule.take() {
                    move_capsule_to_placement(settings, &source, "second", &place);
                    self.selected_capsule = Some(source);
                }
            }
            SettingsMessage::EndCapsuleDrag => {
                self.dragging_capsule = None;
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
                let start = crate::libraries::process::home_dir();
                self.refresh_browse_dir(start);
            }
            SettingsMessage::BrowseNavigate(dir) => {
                self.refresh_browse_dir(dir);
            }
            SettingsMessage::BrowseSelectCurrent => {
                if let Some(dir) = self.browsing_music_dir.take() {
                    add_music_dir(settings, dir.to_string_lossy().into_owned());
                }
                self.close_browser();
            }
            SettingsMessage::BrowseCancel => self.close_browser(),
            SettingsMessage::MusicDirPicked(Some(dir)) => add_music_dir(settings, dir),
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
            SettingsMessage::MagnifierZoom(v) => {
                settings.overlay.magnifier_zoom = v.clamp(1.0, 8.0);
            }
            SettingsMessage::MagnifierRadius(v) => {
                settings.overlay.magnifier_radius = v.clamp(32, 1000);
            }
            SettingsMessage::ResetMagnifier => {
                settings.overlay.magnifier_zoom = 2.0;
                settings.overlay.magnifier_radius = 140;
            }
            SettingsMessage::TestNotification => {
                settings.friend_profiles =
                    crate::libraries::config::settings::load_friend_profiles();
                self.sync_picker_to_selected(settings);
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
                settings.modules.bar_bottom.retain(|x| x != &id);
                settings.modules.visible_capsules.remove(&id);
                settings.modules.bar_bottom_align.remove(&id);
                settings.tooltip.tooltip_sizes.remove(&id);
                if self.selected_capsule.as_deref() == Some(id.as_str()) {
                    self.selected_capsule = None;
                }
                if self.dragging_capsule.as_deref() == Some(id.as_str()) {
                    self.dragging_capsule = None;
                }
            }
            SettingsMessage::Dismiss => {}
        }

        // Commit to disk: immediately on explicit save-worthy events, or
        // 300ms after the last slider tick (rate-limited so a full slider
        // drag writes at most ~3×/sec instead of 60×/sec).
        let rate_limited = self.last_save.elapsed() >= std::time::Duration::from_millis(300);
        if !live_tick && (should_persist || rate_limited) {
            let _ = settings.save();
            self.last_save = std::time::Instant::now();
        }
    }

    /// Close the folder browser and forget what it was showing.
    fn close_browser(&mut self) {
        self.browsing_music_dir = None;
        self.browse_mode = None;
        self.browse_entries.clear();
        self.browse_files.clear();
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
        // Lower-case each name once, not once per comparison.
        let sort_by_name = |v: &mut Vec<std::path::PathBuf>| {
            v.sort_by_cached_key(|p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase()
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

        let scale_sz = font_scaler(theme);
        let fs_lbl = scale_sz(0.85) as f32;

        let text_col = theme.text;
        let bg_col = theme.background;
        let surf_col = theme.surface_alt;
        let border_col = theme.border;
        let success_col = theme.success;
        let danger_col = theme.danger;
        let cut = box_cut(theme.scale);

        // One button that jumps the browser to a folder.
        let nav_btn = |label: &str, target: std::path::PathBuf| {
            hex_button(
                text(label.to_string()).size(fs_lbl).bold().color(text_col),
                Some(SettingsMessage::BrowseNavigate(target)),
                surf_col,
                border_col,
                1.0,
                cut,
                Padding::from([4.0 * theme.scale, 10.0 * theme.scale]),
                Length::Shrink,
            )
        };

        let mut nav_row = row![].spacing(8.0 * theme.scale).align_y(Alignment::Center);

        if let Some(parent) = current_dir.parent() {
            nav_row = nav_row.push(nav_btn("⬆ Up", parent.to_path_buf()));
        }

        nav_row = nav_row.push(nav_btn("🏠 Home", crate::libraries::process::home_dir()));

        if matches!(mode, BrowseMode::AvatarImage(_)) {
            if let Some(pics) = dirs::picture_dir().filter(|p| p.exists()) {
                nav_row = nav_row.push(nav_btn("🖼 Pictures", pics));
            }
            if let Some(dl) = dirs::download_dir().filter(|p| p.exists()) {
                nav_row = nav_row.push(nav_btn("📥 Downloads", dl));
            }
        }

        for quick in ["/", "/mnt", "/run/media"] {
            let qp = std::path::PathBuf::from(quick);
            if qp.exists() {
                nav_row = nav_row.push(nav_btn(quick, qp));
            }
        }

        nav_row = nav_row.push(row![].width(Length::Fill));

        if matches!(mode, BrowseMode::MusicDir) {
            nav_row = nav_row.push(hex_button(
                text("✓ Add This Folder").size(fs_lbl).bold().color(bg_col),
                Some(SettingsMessage::BrowseSelectCurrent),
                success_col,
                success_col,
                1.0,
                cut,
                Padding::from([5.0 * theme.scale, 12.0 * theme.scale]),
                Length::Shrink,
            ));
        }

        nav_row = nav_row.push(hex_button(
            text("✕ Cancel").size(fs_lbl).bold().color(danger_col),
            Some(SettingsMessage::BrowseCancel),
            surf_col,
            danger_col,
            1.0,
            cut,
            Padding::from([5.0 * theme.scale, 12.0 * theme.scale]),
            Length::Shrink,
        ));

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
                    hex_button(
                        text(format!("📁 {}", name)).size(fs_lbl).color(text_col),
                        Some(SettingsMessage::BrowseNavigate(nav_target)),
                        Color::from_rgb8(18, 20, 26),
                        border_col,
                        1.0,
                        cut,
                        Padding::from([6.0 * theme.scale, 10.0 * theme.scale]),
                        Length::Fill,
                    ),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center);

            if matches!(mode, BrowseMode::MusicDir) {
                let add_str = entry.to_string_lossy().into_owned();
                row_item = row_item.push(hex_button(
                    text("+ Add").size(fs_lbl).bold().color(success_col),
                    Some(SettingsMessage::MusicDirPicked(Some(add_str))),
                    surf_col,
                    success_col,
                    1.0,
                    cut,
                    Padding::from([6.0 * theme.scale, 10.0 * theme.scale]),
                    Length::Shrink,
                ));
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
                list_col = list_col.push(hex_button(
                    row![
                        text(format!("🖼 {}", name)).size(fs_lbl).color(success_col),
                        row![].width(Length::Fill),
                        text("Click to Pick & Auto-Crop")
                            .size(fs_lbl)
                            .color(text_col),
                    ]
                    .align_y(Alignment::Center),
                    Some(SettingsMessage::AvatarFilePicked(profile_idx, img_path)),
                    Color::from_rgb8(18, 20, 26),
                    success_col,
                    1.0,
                    cut,
                    Padding::from([6.0 * theme.scale, 10.0 * theme.scale]),
                    Length::Fill,
                ));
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
                    text(heading)
                        .size(theme.font_size_overlay as f32)
                        .bold()
                        .color(success_col),
                    text(current_dir.to_string_lossy().into_owned())
                        .size(fs_lbl)
                        .bold()
                        .color(text_col),
                    nav_row,
                    scrollable(list_col)
                        .style(overlay_scroll_style(theme))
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

        let scale_sz = font_scaler(theme);
        let cut = box_cut(theme.scale);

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

            let btn_item = hex_button(
                text(label)
                    .size((scale_sz(0.78)) as f32)
                    .bold()
                    .color(col)
                    .align_x(Alignment::Center),
                Some(SettingsMessage::SelectTab(tab)),
                bg_col,
                theme.text,
                1.5,
                cut,
                Padding::from([8.0 * theme.scale, 10.0 * theme.scale]),
                Length::Shrink,
            );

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

        let header_row = inset_row(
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
            header_inset,
        );

        let tab_container = container(tab_row.wrap())
            .width(Length::Fill)
            .padding(inset_x(tab_inset));

        let footer_container = inset_row(
            text("ESC or [✕] to dismiss  •  Changes update and save live in real time")
                .size((scale_sz(0.78)) as f32)
                .color(theme.text)
                .align_x(Alignment::Center),
            footer_inset,
        );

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
                    .padding(6.0 * theme.scale),
                footer_container,
            ]
            .spacing(8.0 * theme.scale)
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
