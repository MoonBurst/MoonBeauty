use super::*;
use moonbeauty::libraries::ipc::IpcCommand;

impl MoonBeautyApp {
    pub(crate) fn handle_ipc(&mut self, cmd: IpcCommand) -> Command<Message> {
        match cmd {
            IpcCommand::Toggle(target) => {
                // Every overlay runs as a standalone child so it gets
                // keyboard=Exclusive from its layer surface. The bar's own
                // layer is KeyboardInteractivity::None, so in-bar overlays
                // cannot receive keystrokes.
                moonbeauty::dbg_log!("[ipc] toggle {:?} (standalone)", target);

                // SECURITY: the lockscreen must NEVER be unlockable via
                // IPC. Before this guard, two rapid Toggle(Lockscreen)
                // calls spawn-then-kill (200ms+ desktop-visible window),
                // and any local script could dismiss the lock by sending
                // two toggles. Lockscreen is now idempotent-spawn: IPC
                // can spawn it, but only password auth removes it.
                if matches!(target, OverlayTarget::Lockscreen) {
                    self.start_lockscreen_service()
                } else {
                    self.toggle_in_process_overlay(target)
                }
            }
            IpcCommand::Open(target, arg) => {
                if matches!(target, OverlayTarget::Lockscreen) {
                    self.start_lockscreen_service()
                } else if matches!(target, OverlayTarget::Annotator) {
                    self.annotator = AnnotatorOverlay::new();
                    if let Some(ref p) = arg {
                        let pb = std::path::PathBuf::from(p);
                        let safe = pb.is_absolute() && !p.contains("..");
                        let in_tmp = moonbeauty::libraries::process::path_is_under_mbs_tmp(&pb);
                        if safe && in_tmp {
                            if let Ok(bytes) = std::fs::read(&pb) {
                                self.annotator.load_image(pb, bytes);
                                crate::dbg_log!("[annotator] loaded capture from {p}");
                            }
                        } else {
                            eprintln!("[annotator] rejecting unsafe path: {:?}", p);
                        }
                    }
                    self.open_in_process_overlay(OverlayTarget::Annotator)
                } else {
                    self.open_in_process_overlay(target)
                }
            }
            IpcCommand::DismissLatestNotif => self.dismiss_latest_notif(),
            IpcCommand::ActivateLatestNotif => self.activate_latest_notif(),
            IpcCommand::ToggleHistory => self.toggle_history(),
            IpcCommand::ToggleNotifications => self.toggle_notification_dnd(),
            IpcCommand::ReloadSettings => {
                let prev_bar_h = self.settings.bar_total_height();
                let prev_screen = self.settings.notifications.notif_screen_name.clone();
                let prev_corner = self.settings.notifications.notif_corner.clone();
                self.settings = ShellSettings::load();
                self.reload_theme();
                let resize = self.bar_height_resize_cmd(prev_bar_h);
                if self.settings.notifications.notif_screen_name != prev_screen
                    || self.settings.notifications.notif_corner != prev_corner
                {
                    Command::batch(vec![self.recreate_notif_layer(), resize])
                } else {
                    resize
                }
            }
            IpcCommand::MusicCycle => self.music_cycle(),
            IpcCommand::MusicNext => self.music_next_track_ipc(),
            IpcCommand::MusicPrevious => self.music_previous_track_ipc(),
            IpcCommand::MusicPlayPause => self.music_toggle_play_pause_ipc(),
        }
    }
}
