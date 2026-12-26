//! App core: Message enum + MoonBeautyApp struct.
//!
//! Part of the library rather than the binary, so the message/update layer is
//! reachable from `cargo test --lib`; `main.rs` only wires it to iced.

pub mod argv;
pub mod helpers;
pub mod keys;
pub mod new_app;
pub mod render_env;
pub mod subscription;
pub mod update;
pub mod view;

// Re-exported so the `use super::*` in the submodules keeps resolving these.
use crate::app::argv::{detect_bar_sibling, detect_notif_surface, detect_standalone_overlay};
use moonbeauty::libraries::process::resolve_exe;

use iced::widget::{container, Stack};
use iced::{Element, Length, Padding, Task as Command};
use moonbeauty::bar::{CapsuleAction, TopBar, TopBarMessage};
use moonbeauty::libraries::backend::UnifiedTelemetry;
use moonbeauty::libraries::backend::*;
use moonbeauty::libraries::config::{ShellSettings, ShellTheme};
use moonbeauty::libraries::ipc::{send_client_command, IpcCommand, OverlayTarget};
use moonbeauty::overlays::*;

#[derive(Debug, Clone)]
pub struct CollectedMetrics {
    pub cpu: CpuMetrics,
    pub ram: RamMetrics,
    pub gpu: GpuMetrics,
    pub mpris: Option<MprisTrack>,
    pub net: NetMetrics,
    pub borg: moonbeauty::libraries::backend::unified::borg::BorgStatus,
    /// `None` on polls that did not refresh the unified checks, so the last
    /// known statuses stay on screen.
    pub unified_items:
        Option<Vec<moonbeauty::libraries::backend::unified::checks::UnifiedItemStatus>>,
    pub custom_modules: std::collections::HashMap<
        String,
        moonbeauty::libraries::backend::custom::CustomModuleStatus,
    >,
}

#[derive(Debug, Clone)]
pub enum Message {
    Noop,
    TickHardware,
    TickWeather,
    TickEmailSync,
    EmailSynced,
    EmailSyncedWithDiff(
        Vec<moonbeauty::libraries::backend::email::client::NativeEnvelope>,
        Vec<moonbeauty::libraries::backend::email::client::NativeEnvelope>,
    ),
    ComposeTabPressed(bool),
    WeatherLoaded(Result<moonbeauty::bar::weather::WeatherData, String>),
    TickClock,
    IdleTick,
    BurnInTick,
    TickToasts,
    MetricsCollected(Box<CollectedMetrics>),
    /// Fresh sink (`mic == false`) or source (`mic == true`) status, sent by
    /// the hardware poll or a mute toggle without waiting for the other
    /// hardware metrics.
    AudioUpdated {
        mic: bool,
        status: AudioStatus,
    },
    IpcReceived(IpcCommand),
    PollNotifs,
    IncomingNotif(Box<moonbeauty::overlays::notifications::NotificationEvent>),
    ResizeNotifSurface(Option<iced::window::Id>, u32, u32),
    SetExclusiveZone(Option<iced::window::Id>, i32),
    TrackWindow(iced::window::Id, (u32, u32)),
    OpenNotifLayer(
        iced::window::Id,
        iced_layershell::reexport::NewLayerShellSettings,
    ),
    CloseNotifLayer(iced::window::Id),
    /// Move an existing layer surface, in `(top, right, bottom, left)` margins.
    MoveNotifLayer(iced::window::Id, (i32, i32, i32, i32)),
    /// Re-anchor an existing layer surface (a dropdown crossing the bar's
    /// middle grows the other way, so its anchor has to flip too).
    AnchorNotifLayer(iced::window::Id, iced_layershell::reexport::Anchor),
    /// Re-measure the open in-bar dropdown against the bar's current layout.
    SyncTooltipPlacement,
    TopBar(TopBarMessage),
    Launcher(LauncherMessage),
    Calc(CalcMessage),
    Calendar(CalendarMessage),
    Clipboard(ClipboardMessage),
    Notes(NotesMessage),
    Pass(PassMessage),
    Power(PowerMessage),
    Todo(TodoMessage),
    Reminders(ReminderMessage),
    Dict(DictMessage),
    Unicode(UnicodeMessage),
    Amogus(AmogusMessage),
    Annotator(AnnotatorMessage),
    Rng(RngMessage),
    Email(EmailMessage),
    Notif(NotifMessage),
    Settings(SettingsMessage),
    UnifiedEditor(UnifiedEditorMessage),
    CustomOverlay(CustomOverlayMessage),
    CustomEditor(CustomEditorMessage),
    CustomStreamFrame(
        String,
        moonbeauty::libraries::backend::custom::CustomModuleStatus,
    ),
    Lock(LockMessage),
    DismissActiveOverlay,
    CloseShell,
    /// Background fetch of tray items — fires on startup and
    /// every 15s so the first open animates straight to the right width.
    FetchTrayItems,
    TrayItemsLoaded(Vec<moonbeauty::bar::tray::TrayItem>),
    TrayWatchdogTick,
    InBarWeatherTip(moonbeauty::bar::weather::tooltip::Message),
    InBarSysTip(moonbeauty::overlays::system_tooltip::Message),
    InBarInfoTip(moonbeauty::overlays::info_tooltip::Message),
    /// Pre-computed toast rectangles (surface-local coords) emitted
    /// whenever the toast count changes so `SetInputRegion` shrinks the
    /// layer surface's click target to just the visible toasts.
    SetToastInputRegion(Option<iced::window::Id>, Vec<(i32, i32, i32, i32)>),
    RequestXdgActivation(iced_layershell::actions::ActivationCallback),
    /// Music cycle press completed — carries the updated state so
    /// subsequent presses continue from the right position.
    MusicCycleDone(moonbeauty::libraries::backend::MusicCycleState),
    WindowClosed(iced::window::Id),
}

impl TryInto<iced_layershell::actions::LayershellCustomActionWithId> for Message {
    type Error = Message;
    fn try_into(
        self,
    ) -> Result<iced_layershell::actions::LayershellCustomActionWithId, Self::Error> {
        match self {
            Message::ResizeNotifSurface(id, w, h) => {
                Ok(iced_layershell::actions::LayershellCustomActionWithId::new(
                    id,
                    iced_layershell::actions::LayershellCustomAction::SizeChange((w, h)),
                ))
            }
            Message::SetExclusiveZone(id, zone) => {
                Ok(iced_layershell::actions::LayershellCustomActionWithId::new(
                    id,
                    iced_layershell::actions::LayershellCustomAction::ExclusiveZoneChange(zone),
                ))
            }
            Message::SetToastInputRegion(id, rects) => {
                Ok(iced_layershell::actions::LayershellCustomActionWithId::new(
                    id,
                    iced_layershell::actions::LayershellCustomAction::SetInputRegion(
                        iced_layershell::actions::ActionCallback::new(move |region| {
                            for (x, y, w, h) in &rects {
                                region.add(*x, *y, *w, *h);
                            }
                        }),
                    ),
                ))
            }
            Message::OpenNotifLayer(id, settings) => {
                Ok(iced_layershell::actions::LayershellCustomActionWithId::new(
                    None,
                    iced_layershell::actions::LayershellCustomAction::NewLayerShell {
                        settings,
                        id,
                    },
                ))
            }
            Message::CloseNotifLayer(id) => {
                Ok(iced_layershell::actions::LayershellCustomActionWithId::new(
                    Some(id),
                    iced_layershell::actions::LayershellCustomAction::RemoveWindow,
                ))
            }
            Message::MoveNotifLayer(id, margin) => {
                Ok(iced_layershell::actions::LayershellCustomActionWithId::new(
                    Some(id),
                    iced_layershell::actions::LayershellCustomAction::MarginChange(margin),
                ))
            }
            Message::AnchorNotifLayer(id, anchor) => {
                Ok(iced_layershell::actions::LayershellCustomActionWithId::new(
                    Some(id),
                    iced_layershell::actions::LayershellCustomAction::AnchorChange(anchor),
                ))
            }
            Message::RequestXdgActivation(cb) => {
                Ok(iced_layershell::actions::LayershellCustomActionWithId::new(
                    None,
                    iced_layershell::actions::LayershellCustomAction::RequestActivationToken(cb),
                ))
            }
            other => Err(other),
        }
    }
}

/// At most one dropdown is open at a time, so the variants are boxed: the
/// three app states differ in size by kilobytes and would otherwise set the
/// size of every `Option<InBarTooltip>` in the app.
pub enum InBarTooltip {
    Weather(Box<moonbeauty::bar::weather::tooltip::App>),
    System(Box<moonbeauty::overlays::system_tooltip::App>),
    Info(Box<moonbeauty::overlays::info_tooltip::App>),
}

impl InBarTooltip {
    /// Whether this dropdown is playing its close right now.
    pub fn is_closing(&self) -> bool {
        match self {
            InBarTooltip::Weather(app) => app.shell.closing_at.is_some(),
            InBarTooltip::System(app) => app.shell.closing_at.is_some(),
            InBarTooltip::Info(app) => app.shell.closing_at.is_some(),
        }
    }

    /// Bring a running close to an end in a fixed span (a hand-over is
    /// waiting for the surface).
    pub fn hasten_close(&mut self) {
        match self {
            InBarTooltip::Weather(app) => app.shell.hasten_close(),
            InBarTooltip::System(app) => app.shell.hasten_close(),
            InBarTooltip::Info(app) => app.shell.hasten_close(),
        }
    }
}

/// Where an open in-bar dropdown's surface currently sits.
///
/// The bar and the dropdown are separate layer surfaces: the dropdown's
/// placement is measured from the bar's geometry when it opens. The bar keeps
/// re-laying itself out (a label grows, the tray opens), so this snapshot is
/// what the open dropdown is compared against and moved with.
#[derive(Debug, Clone)]
pub struct TooltipPlacement {
    pub id: String,
    pub window: iced::window::Id,
    pub anchor: iced_layershell::reexport::Anchor,
    pub margin: (i32, i32, i32, i32),
    pub size: (u32, u32),
}

pub use moonbeauty::libraries::overlay_surface::OverlaySurface;

pub struct MoonBeautyApp {
    pub settings: ShellSettings,
    pub theme: ShellTheme,
    /// The theme the bar draws with: `theme` with the anti-burn-in hue
    /// shift applied. Overlays keep `theme` unchanged.
    pub bar_theme: ShellTheme,
    /// `theme` with its type sizes scaled to the overlay size; used for
    /// overlay views so resizing an overlay scales its type with it.
    pub overlay_theme: ShellTheme,
    pub telemetry: UnifiedTelemetry,
    /// In-process overlay surface and the window that shows it.
    pub overlays: OverlaySurface,
    /// Logical size of the mapped overlay surface, from its Opened event.
    pub overlay_surface_px: Option<(u32, u32)>,
    pub is_standalone: bool,
    pub system_collector: std::sync::Arc<std::sync::Mutex<SystemCollector>>,
    pub standalone_child: Option<(OverlayTarget, std::process::Child)>,
    pub is_notif_surface: bool,
    /// An extra bar for one more output under "All monitors". Only the first
    /// bar may own the IPC socket, the tray name and the toast surface.
    pub is_bar_sibling: bool,
    pub settings_json_mtime: Option<std::time::SystemTime>,
    /// The bar's own layer window, so resize actions target it and not the
    /// notification layer that shares this process.
    pub main_window_id: Option<iced::window::Id>,
    /// Anti-burn-in pixel shift in force now, as (sideways, down) pixels
    /// from the bar's normal place.
    pub bar_shift: (i32, i32),
    /// Xorshift state that picks each new burn-in shift.
    pub burn_in_rng: u64,
    /// Hue angle the bar's colors are turned by right now, in degrees.
    pub burn_in_hue: f32,
    pub notif_surface_size: (u32, u32),
    pub notif_window_id: Option<iced::window::Id>,
    pub closing_notif_id: Option<iced::window::Id>,
    pub in_bar_tooltip: Option<InBarTooltip>,
    pub tooltip_window_id: Option<iced::window::Id>,
    pub closing_tooltip_id: Option<iced::window::Id>,
    pub tooltip_placement: Option<TooltipPlacement>,
    /// A capsule clicked while another dropdown was retracting. It opens as
    /// soon as that surface is gone, so two dropdowns never overlap on screen.
    pub pending_tooltip: Option<String>,
    /// Month (and optional day) the calendar tooltip asked the calendar
    /// overlay to open on. Consumed by `build_overlay_init_cmd`.
    pub pending_calendar_date: Option<(i32, u32, Option<u32>)>,
    pub tray_expanded: bool,
    pub tray_items: Vec<moonbeauty::bar::tray::TrayItem>,
    pub tray_anim_width: f32,
    pub tray_target_width: f32,
    pub tray_anim_start_width: f32,
    pub tray_anim_started_at: std::time::Instant,
    pub tray_anim_duration_ms: u64,
    /// When the tray was last opened. Used by the TrayWatchdogTick
    /// subscription to close the tray when `settings.bar.tray_timeout_sec`
    /// expires. Independent from `tray_anim_started_at` because the
    /// latter is reset by TrayItemsLoaded when item count changes.
    pub tray_opened_at: std::time::Instant,
    pub detected_gpus: Vec<moonbeauty::libraries::backend::GpuInfo>,

    pub launcher: AppLauncher,
    pub calc: CalculatorOverlay,
    pub calendar: CalendarOverlay,
    pub clipboard: ClipboardOverlay,
    pub notes: NotesOverlay,
    pub pass: PassOverlay,
    pub power: PowerOverlay,
    pub todo: TodoOverlay,
    pub reminders: RemindersOverlay,
    pub dict: DictionaryOverlay,
    pub unicode: UnicodeOverlay,
    pub amogus: AmogusOverlay,
    pub annotator: AnnotatorOverlay,
    pub rng: RngOverlay,
    pub email: EmailOverlay,
    pub notifs: NotificationOverlay,
    pub settings_ui: SettingsOverlay,
    pub unified_editor: UnifiedEditorOverlay,
    pub custom_overlay: CustomModuleOverlay,
    pub custom_editor: CustomEditorOverlay,
    pub lockscreen: LockscreenOverlay,
    /// Music cycle state — which player to target next, and which we
    /// most recently started (for pause priority when multiple are playing).
    pub music_cycle_state: moonbeauty::libraries::backend::MusicCycleState,
    pub is_cycling: bool,

    /// Last observed active-toast count. Changes trigger a fresh
    /// SetToastInputRegion emit so the click target tracks the toasts.
    pub last_toast_count: usize,
    /// (count, written_at) for the active+pending count file. Write on
    /// change; heartbeat every 3s so the file's mtime stays fresh and
    /// the bar's staleness check never trips while we're alive.
    pub last_active_pending_written: Option<(usize, std::time::Instant)>,
    /// Last time the notif surface checked files (settings mtime, CLI cmd,
    /// state). Throttled to 4x/s while toasts animate at 60 Hz.
    pub last_notif_file_poll: Option<std::time::Instant>,
}

pub mod restart;
