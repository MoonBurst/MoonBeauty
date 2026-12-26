use super::*;

mod annotator;
mod burn_in;
mod clipboard;
mod dismiss;
mod email;
mod email_sync;
mod hardware;
mod ipc;
mod launcher;
mod lockscreen;
mod music;
mod notifications;
mod overlays;
mod reminders;
mod settings;
mod tooltip;
mod top_bar;
mod tray;
mod window;

impl MoonBeautyApp {
    pub fn update(&mut self, message: Message) -> Command<Message> {
        match message {
            // Intercepted by `try_into`; never reached. Arm kept only to
            // keep the match exhaustive.
            Message::ResizeNotifSurface(..) | Message::SetExclusiveZone(..) => {}
            Message::TrackWindow(id, size) => {
                if self.overlays.is_window(id) {
                    self.overlay_surface_px = Some(size);
                    if matches!(self.overlays.target(), Some(OverlayTarget::Settings)) {
                        let (card_w, card_h) = self.overlay_surface_size(&OverlayTarget::Settings);
                        if let Some(cmd) = self.settings_input_region_cmd(id, card_w, card_h) {
                            return cmd;
                        }
                    }
                } else if self.main_window_id.is_none()
                    && self.notif_window_id != Some(id)
                    && self.tooltip_window_id != Some(id)
                {
                    self.main_window_id = Some(id);
                }
            }
            Message::IdleTick => return self.handle_idle_tick(),
            Message::BurnInTick => return self.handle_burn_in_tick(),

            Message::PollNotifs => return self.handle_poll_notifs(),
            Message::TickClock => return self.handle_tick_clock(),

            Message::TickToasts => return self.handle_tick_toasts(),
            Message::ComposeTabPressed(shift) => return self.handle_compose_tab_pressed(shift),
            Message::TickEmailSync => return self.handle_tick_email_sync(),

            Message::EmailSyncedWithDiff(old, new) => {
                return self.handle_email_synced_with_diff(old, new)
            }

            Message::EmailSynced => return Command::none(),

            Message::TickWeather => return self.handle_tick_weather(),

            Message::WeatherLoaded(w) => return self.handle_weather_loaded(w),

            Message::TickHardware => return self.handle_tick_hardware(),

            Message::MetricsCollected(m) => return self.handle_metrics_collected(*m),
            Message::AudioUpdated { mic, status } => return self.handle_audio_updated(mic, status),

            Message::IpcReceived(cmd) => return self.handle_ipc(cmd),
            Message::IncomingNotif(n) => return self.handle_incoming_notif(*n),
            Message::TopBar(msg) => return self.handle_top_bar(msg),
            Message::Launcher(msg) => return self.handle_launcher(msg),
            Message::Calc(msg) => return self.handle_calc(msg),
            Message::Calendar(msg) => return self.handle_calendar(msg),
            Message::Clipboard(msg) => return self.handle_clipboard(msg),
            Message::Notes(msg) => return self.handle_notes(msg),
            Message::Pass(msg) => return self.handle_pass(msg),
            Message::Power(msg) => return self.handle_power(msg),
            Message::Todo(msg) => return self.handle_todo(msg),
            Message::Reminders(msg) => return self.handle_reminders(msg),
            Message::Dict(msg) => return self.handle_dict(msg),
            Message::Unicode(msg) => return self.handle_unicode(msg),
            Message::Annotator(msg) => return self.handle_annotator(msg),

            Message::Amogus(msg) => return self.handle_amogus(msg),
            Message::Rng(msg) => return self.handle_rng(msg),
            Message::Email(msg) => return self.handle_email(msg),
            Message::Notif(msg) => return self.handle_notif(msg),
            Message::Settings(msg) => return self.handle_settings(msg),
            Message::UnifiedEditor(msg) => return self.handle_unified_editor(msg),
            Message::CustomOverlay(msg) => return self.handle_custom_overlay(msg),
            Message::CustomEditor(msg) => return self.handle_custom_editor(msg),
            Message::CustomStreamFrame(id, status) => {
                return self.handle_custom_stream_frame(id, status);
            }
            Message::Lock(msg) => return self.handle_lock(msg),
            Message::TrayWatchdogTick => return self.handle_tray_watchdog(),
            Message::FetchTrayItems => return self.handle_fetch_tray_items(),
            Message::TrayItemsLoaded(items) => return self.handle_tray_items_loaded(items),
            Message::InBarWeatherTip(m) => return self.handle_in_bar_weather_tip(m),
            Message::InBarSysTip(m) => return self.handle_in_bar_sys_tip(m),
            Message::InBarInfoTip(m) => return self.handle_in_bar_info_tip(m),

            Message::SyncTooltipPlacement => return self.sync_in_bar_tooltip(),

            Message::DismissActiveOverlay => return self.handle_dismiss_active_overlay(),

            Message::MusicCycleDone(new_state) => return self.handle_music_cycle_done(new_state),
            Message::Noop => {}
            Message::SetToastInputRegion(_, _)
            | Message::RequestXdgActivation(_)
            | Message::OpenNotifLayer(_, _)
            | Message::MoveNotifLayer(_, _)
            | Message::AnchorNotifLayer(_, _)
            | Message::CloseNotifLayer(_) => {
                // Intercepted by `try_into` — never reaches update.
            }
            Message::WindowClosed(wid) => return self.handle_window_closed(wid),
            Message::CloseShell => {
                std::process::exit(0);
            }
        }
        Command::none()
    }
}
