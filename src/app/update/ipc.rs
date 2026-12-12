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
                    return self.start_lockscreen_service();
                } else {
                    return self.toggle_in_process_overlay(target);
                }
            }
            IpcCommand::Open(target, arg) => {
                if matches!(target, OverlayTarget::Lockscreen) {
                    return self.start_lockscreen_service();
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
                    return self.open_in_process_overlay(OverlayTarget::Annotator);
                } else {
                    return self.open_in_process_overlay(target);
                }
            }
            IpcCommand::Close(target) => {
                // SECURITY: the lockscreen cannot be closed via IPC.
                // Unlocking requires password auth handled by the
                // coordinator; the only exit path is the coordinator's
                // own SIGTERM handler after successful auth (exit 0,
                // which systemd's Restart=on-failure honors).
                if matches!(target, OverlayTarget::Lockscreen) {
                    eprintln!("[ipc] Close(Lockscreen) refused — requires auth via coordinator");
                } else if self.overlays.target() == Some(&target) {
                    return self.close_in_process_overlay();
                }
            }
            IpcCommand::DismissLatestNotif => return self.dismiss_latest_notif(),
            IpcCommand::ActivateLatestNotif => return self.activate_latest_notif(),
            IpcCommand::JumpToLatestNotif => return self.jump_to_latest_notif(),
            IpcCommand::ToggleHistory => return self.toggle_history(),
            IpcCommand::ReloadSettings => {
                let prev_screen = self.settings.notifications.notif_screen_name.clone();
                let prev_corner = self.settings.notifications.notif_corner.clone();
                self.settings = ShellSettings::load();
                self.theme = ShellTheme::from_settings(&self.settings);
                self.overlay_theme = self.theme.scaled(self.settings.overlay_scale());
                if self.settings.notifications.notif_screen_name != prev_screen
                    || self.settings.notifications.notif_corner != prev_corner
                {
                    self.notif_screen_at_startup =
                        self.settings.notifications.notif_screen_name.clone();
                    return self.recreate_notif_layer();
                }
            }
            IpcCommand::TestNotification => return self.test_notification(),
            IpcCommand::MusicCycle => return self.music_cycle(),
            IpcCommand::MusicNext => return self.music_next_track_ipc(),
            IpcCommand::MusicPrevious => return self.music_previous_track_ipc(),
            IpcCommand::MusicPlayPause => return self.music_toggle_play_pause_ipc(),
        };
        Command::none()
    }
}
