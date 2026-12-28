use super::*;
use crate::app::keys::*;
use crate::bar::background;
use crate::bar::capsules::custom::{test_cycle_timers, test_cycle_wait_ms, TestCycleTimer};

/// A startup-registered channel consumed by an Iced subscription.
///
/// Both bounded and unbounded tokio receivers implement this, so all
/// channel plumbing lives in `receiver_stream` instead of being copied
/// per channel.
trait SlotReceiver<T>: Clone + Send + 'static {
    fn recv(&self) -> impl std::future::Future<Output = Option<T>> + Send;
}

impl<T: Send + 'static> SlotReceiver<T>
    for std::sync::Arc<tokio::sync::Mutex<tokio::sync::mpsc::Receiver<T>>>
{
    fn recv(&self) -> impl std::future::Future<Output = Option<T>> + Send {
        let rx = self.clone();
        async move {
            let mut guard = rx.lock().await;
            guard.recv().await
        }
    }
}

impl<T: Send + 'static> SlotReceiver<T>
    for std::sync::Arc<tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<T>>>
{
    fn recv(&self) -> impl std::future::Future<Output = Option<T>> + Send {
        let rx = self.clone();
        async move {
            let mut guard = rx.lock().await;
            guard.recv().await
        }
    }
}

/// Drain `slot` into a stream, wrapping each item with `wrap`.
fn receiver_stream<R, T, F>(
    slot: &'static std::sync::OnceLock<R>,
    wrap: F,
) -> impl futures_util::Stream<Item = Message>
where
    R: SlotReceiver<T>,
    T: Send + 'static,
    F: Fn(T) -> Message + Clone + 'static,
{
    let rx = slot.get().expect("receiver slot not initialized").clone();
    futures_util::stream::unfold(rx, move |rx| {
        let wrap = wrap.clone();
        async move {
            let item = rx.recv().await;
            item.map(|item| (wrap(item), rx))
        }
    })
}

pub(crate) static IPC_RX: std::sync::OnceLock<
    std::sync::Arc<tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<IpcCommand>>>,
> = std::sync::OnceLock::new();

fn ipc_stream() -> impl futures_util::Stream<Item = Message> {
    receiver_stream(&IPC_RX, Message::IpcReceived)
}

pub(crate) static NOTIF_RX: std::sync::OnceLock<
    std::sync::Arc<
        tokio::sync::Mutex<
            tokio::sync::mpsc::Receiver<moonbeauty::overlays::notifications::NotificationEvent>,
        >,
    >,
> = std::sync::OnceLock::new();

fn notif_stream() -> impl futures_util::Stream<Item = Message> {
    receiver_stream(&NOTIF_RX, |notif| Message::IncomingNotif(Box::new(notif)))
}

type CustomStreamRx = std::sync::Arc<
    tokio::sync::Mutex<
        tokio::sync::mpsc::Receiver<(
            String,
            moonbeauty::libraries::backend::custom::CustomModuleStatus,
        )>,
    >,
>;

pub(crate) static CUSTOM_STREAM_RX: std::sync::OnceLock<CustomStreamRx> =
    std::sync::OnceLock::new();

fn custom_stream() -> impl futures_util::Stream<Item = Message> {
    receiver_stream(&CUSTOM_STREAM_RX, |(id, status)| {
        Message::CustomStreamFrame(id, status)
    })
}

/// Subscription key for the custom test-cycle redraw stream.
#[derive(Clone, Hash)]
struct TestCycleSchedule(Vec<TestCycleTimer>);

/// Redraw stream for bar custom-module test cycles. It wakes on GIF frame
/// boundaries and cycle steps, so each GIF plays at its own frame delays.
fn custom_test_stream(schedule: &TestCycleSchedule) -> impl futures_util::Stream<Item = Message> {
    let timers = schedule.0.clone();
    futures_util::stream::unfold(timers, |timers| async move {
        let wait_ms = test_cycle_wait_ms(&timers);
        tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
        Some((Message::Noop, timers))
    })
}

/// Subscription key for the animated bar background redraw stream.
#[derive(Clone, Hash)]
struct BarBackgroundTimer(String);

/// Redraw stream for an animated GIF bar background. It wakes at the end of
/// each frame, so the GIF plays at its own frame delays.
fn bar_background_stream(timer: &BarBackgroundTimer) -> impl futures_util::Stream<Item = Message> {
    let path = timer.0.clone();
    futures_util::stream::unfold(path, |path| async move {
        let wait_ms = background::wait_ms(&path);
        tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
        Some((Message::Noop, path))
    })
}

type AudioRx = std::sync::Arc<
    tokio::sync::Mutex<
        tokio::sync::mpsc::Receiver<moonbeauty::libraries::backend::audio::AudioUpdate>,
    >,
>;

pub(crate) static AUDIO_RX: std::sync::OnceLock<AudioRx> = std::sync::OnceLock::new();

fn audio_stream() -> impl futures_util::Stream<Item = Message> {
    receiver_stream(&AUDIO_RX, |(mic, status)| Message::AudioUpdated {
        mic,
        status,
    })
}

fn listen_if(
    cond: bool,
    f: fn(iced::Event, iced::event::Status, iced::window::Id) -> Option<Message>,
) -> iced::Subscription<Message> {
    if cond {
        iced::event::listen_with(f)
    } else {
        iced::Subscription::none()
    }
}

fn every_ms<F>(ms: u64, msg: F) -> iced::Subscription<Message>
where
    F: Fn(std::time::Instant) -> Message + Send + Clone + 'static,
{
    iced::time::every(std::time::Duration::from_millis(ms)).map(msg)
}

impl MoonBeautyApp {
    pub fn subscription(&self) -> iced::Subscription<Message> {
        let is_bar = !self.is_standalone && !self.is_notif_surface;
        let mut subs = Vec::with_capacity(14);

        // The notif surface drives toast animation from its one PollNotifs
        // timer, which also runs the file checks. Only the in-process toast
        // window (bar process) keeps a separate toast-only timer.
        if !self.is_notif_surface
            && self.notif_window_id.is_some()
            && (!self.notifs.active_toasts.is_empty() || !self.notifs.pending_toasts.is_empty())
        {
            let interval = if self.notifs.has_animating_toasts(&self.settings) {
                16
            } else {
                250
            };
            subs.push(every_ms(interval, |_| Message::TickToasts));
        }

        if is_bar {
            subs.push(iced::event::listen_with(|event, _, window| {
                if let iced::Event::Window(iced::window::Event::Opened { size, .. }) = event {
                    Some(Message::TrackWindow(
                        window,
                        (size.width.round() as u32, size.height.round() as u32),
                    ))
                } else {
                    None
                }
            }));
            // Poll interval steps in 250 ms; round old stored values too.
            let raw_ms = self.settings.hardware.hardware_poll_interval_ms;
            let poll_ms = (((raw_ms + 125) / 250) * 250).clamp(500, 10_000);
            subs.push(every_ms(poll_ms, |_| Message::IdleTick));
            // A custom module test cycle advances at its poll boundaries and
            // animated GIF items at their own frame delays.
            if let Some(timers) = test_cycle_timers(&self.settings) {
                subs.push(iced::Subscription::run_with(
                    TestCycleSchedule(timers),
                    custom_test_stream,
                ));
            }
            // The bar background GIF redraws at its own frame boundaries.
            if let Some(path) = background::timer_path(&self.settings) {
                subs.push(iced::Subscription::run_with(
                    BarBackgroundTimer(path),
                    bar_background_stream,
                ));
            }
            if self.settings.bar.burn_in_enabled
                && (self.settings.bar.burn_in_shift_px > 0
                    || self.settings.bar.burn_in_color_shift > 0)
            {
                let secs = self.settings.bar.burn_in_interval_sec.clamp(10, 3600);
                subs.push(every_ms(secs * 1000, |_| Message::BurnInTick));
            }
            subs.push(every_ms(900_000, |_| Message::TickWeather));
            subs.push(iced::Subscription::run(ipc_stream));
            if moonbeauty::libraries::backend::email::client::config_exists() {
                subs.push(every_ms(180_000, |_| Message::TickEmailSync));
            }
            if CUSTOM_STREAM_RX.get().is_some() {
                subs.push(iced::Subscription::run(custom_stream));
            }
            if AUDIO_RX.get().is_some() {
                subs.push(iced::Subscription::run(audio_stream));
            }
            let tray_visible = self.settings.is_capsule_active("tray");
            if tray_visible {
                subs.push(every_ms(15_000, |_| Message::FetchTrayItems));
            }
        }

        if is_bar || self.is_notif_surface {
            subs.push(iced::Subscription::run(notif_stream));
        }
        if self.is_notif_surface {
            let interval = if self.notifs.has_animating_toasts(&self.settings) {
                16
            } else {
                250
            };
            subs.push(every_ms(interval, |_| Message::PollNotifs));
        }

        let tray_animating = (self.tray_anim_width - self.tray_target_width).abs() > 0.01;
        if tray_animating {
            subs.push(every_ms(16, |_| Message::TrayWatchdogTick));
        } else if self.tray_expanded && self.settings.bar.tray_timeout_sec > 0 {
            subs.push(every_ms(500, |_| Message::TrayWatchdogTick));
        }

        if self.annotator.text_editing.is_some() {
            subs.push(iced::event::listen_with(handle_annotator_text_input));
        } else {
            let allow_global_esc = !matches!(
                self.overlays.target(),
                Some(OverlayTarget::Email | OverlayTarget::Lockscreen)
            );
            subs.push(listen_if(allow_global_esc, handle_escape_keypress));

            match self.overlays.target() {
                Some(OverlayTarget::Email) => {
                    subs.push(iced::event::listen_with(handle_email_keypress))
                }
                Some(OverlayTarget::Annotator) => {
                    subs.push(iced::event::listen_with(handle_annotator_keypress))
                }
                Some(OverlayTarget::Clipboard) => {
                    subs.push(iced::event::listen_with(handle_clipboard_keypress))
                }
                Some(OverlayTarget::Power) => {
                    subs.push(iced::event::listen_with(handle_power_keypress))
                }
                Some(OverlayTarget::Todo) => {
                    subs.push(iced::event::listen_with(handle_todo_keypress))
                }
                Some(OverlayTarget::Reminders) => {
                    subs.push(iced::event::listen_with(handle_reminders_keypress));
                    subs.push(every_ms(1000, |_| {
                        Message::Reminders(ReminderMessage::Tick)
                    }));
                }
                Some(OverlayTarget::Rng) => {
                    subs.push(iced::event::listen_with(handle_rng_keypress))
                }
                Some(OverlayTarget::Notes) => {
                    subs.push(iced::event::listen_with(handle_notes_keypress))
                }
                Some(OverlayTarget::Unicode) => {
                    subs.push(iced::event::listen_with(handle_unicode_keypress))
                }
                Some(OverlayTarget::NotificationsHistory) => {
                    subs.push(iced::event::listen_with(handle_history_keypress))
                }
                Some(OverlayTarget::Launcher) => {
                    subs.push(iced::event::listen_with(handle_launcher_keypress));
                    if self.launcher.music_state.is_some()
                        && self
                            .launcher
                            .search_query
                            .trim()
                            .eq_ignore_ascii_case("music")
                    {
                        subs.push(every_ms(1000, |_| {
                            Message::Launcher(LauncherMessage::MusicTick)
                        }));
                    }
                }
                Some(OverlayTarget::Lockscreen) => {
                    subs.push(iced::event::listen_with(handle_lock_keypress));
                    // 30 Hz is imperceptible for typing feedback and halves
                    // the idle wakeups (~62/s → ~31/s) for the whole lock.
                    subs.push(every_ms(33, |_| Message::Lock(LockMessage::PollIpc)));
                    if self.is_standalone {
                        subs.push(every_ms(500, |_| Message::Lock(LockMessage::Tick)));
                    }
                }
                Some(OverlayTarget::Custom(_))
                    if self.custom_overlay.has_list() && !self.custom_overlay.has_input_cmd() =>
                {
                    subs.push(iced::event::listen_with(handle_custom_overlay_keypress));
                }
                _ => {}
            }
        }

        if self.in_bar_tooltip.is_some() {
            // The bar re-lays-out whenever a label's width changes, but the
            // dropdown is its own layer surface. Re-measure its placement 30
            // times a second while it is open, so it moves with the module
            // rather than a beat behind it. 30 Hz is under the eye's flicker
            // limit and halves the idle wakeups. The reactive renderer skips
            // the repaint when the tree is unchanged, so an idle dropdown
            // costs no drawing.
            subs.push(every_ms(33, |_| Message::SyncTooltipPlacement));
        }

        if matches!(
            self.in_bar_tooltip,
            Some(InBarTooltip::Info(ref app)) if app.is_music_search_nav()
        ) {
            subs.push(iced::event::listen_with(handle_in_bar_music_keypress));
        }

        // The address box is a form: what the user types has to reach it even
        // when the bar's window is the one holding the keyboard.
        if matches!(
            self.in_bar_tooltip,
            Some(InBarTooltip::Weather(ref app)) if app.address_open()
        ) {
            subs.push(iced::event::listen_with(handle_weather_address_keypress));
        }

        subs.push(if self.is_standalone {
            iced::event::listen_with(|event, _, _| {
                matches!(event, iced::Event::Window(iced::window::Event::Closed))
                    .then_some(Message::CloseShell)
            })
        } else {
            iced::event::listen_with(|event, _, window| {
                matches!(event, iced::Event::Window(iced::window::Event::Closed))
                    .then_some(Message::WindowClosed(window))
            })
        });

        iced::Subscription::batch(subs)
    }
}
