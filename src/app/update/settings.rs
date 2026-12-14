//! Settings-related update handlers, extracted from `app/update.rs`.
//!
//! Covers `Message::Settings(msg)` — the entire settings overlay dispatch.

#![allow(clippy::collapsible_match)]

use super::*;

impl MoonBeautyApp {
    pub(crate) fn handle_settings(&mut self, msg: SettingsMessage) -> Command<Message> {
        if let SettingsMessage::TestProfileSound(idx) = msg {
            if let Some(p) = self.settings.friend_profiles.get(idx) {
                if let Some(path) = &p.sound_path {
                    moonbeauty::overlays::notifications::NotificationOverlay::play_sound(
                        path.clone(),
                        self.settings.notifications.notif_volume,
                    );
                }
            }
            return Command::none();
        }

        if let SettingsMessage::TestProfileTts(idx) = msg {
            if let Some(p) = self.settings.friend_profiles.get(idx) {
                moonbeauty::overlays::notifications::tts::speak_tts(
                    "Diagnostics",
                    &p.summary,
                    "Sample message body",
                    p.default_readout.as_deref(),
                    Some(p.name.as_str()),
                    self.settings.notifications.tts_command.clone(),
                    self.settings.notifications.notif_volume,
                    p.read_body,
                );
            }
            return Command::none();
        }

        // Copy command to clipboard. Handled here (not in
        // settings_ui.update) because it returns a Command;
        // settings_ui.update is sync.
        if let SettingsMessage::CopyIpc(cmd) = &msg {
            let cmd = cmd.clone();
            crate::dbg_log!("[settings] copied to clipboard: {}", cmd);
            return iced::clipboard::write(cmd);
        }

        if matches!(msg, SettingsMessage::OpenUnifiedEditor) {
            if self.is_standalone {
                tokio::spawn(async {
                    let _ =
                        send_client_command(IpcCommand::Open(OverlayTarget::Unified, None)).await;
                });
                return Command::none();
            } else {
                return self.open_in_process_overlay(OverlayTarget::Unified);
            }
        }

        if let SettingsMessage::OpenCustomEditor(id_opt) = msg {
            let cmd = self.open_in_process_overlay(OverlayTarget::CustomEditor);
            if let Some(id) = id_opt {
                self.custom_editor.select_by_id(&id, &self.settings);
            }
            return cmd;
        }

        match msg {
            SettingsMessage::AvatarFilePicked(idx, src_path) => {
                self.settings_ui
                    .update(SettingsMessage::BrowseCancel, &mut self.settings);
                if let Some(p) = self.settings.friend_profiles.get(idx) {
                    let name_clone = p.name.clone();
                    return Command::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                let av_dir = crate::libraries::process::data_dir()
                                    .join("moonbeauty")
                                    .join("avatars")
                                    .join(&name_clone);
                                let _ = std::fs::create_dir_all(&av_dir);
                                let dest_path = av_dir.join(format!("{}.png", name_clone));

                                let status = std::process::Command::new("magick")
                                    .arg(&src_path)
                                    .args([
                                        "-trim",
                                        "+repage",
                                        "-resize",
                                        "256x256>",
                                        "-background",
                                        "none",
                                        "-gravity",
                                        "center",
                                        "-extent",
                                        "256x256",
                                    ])
                                    .arg(&dest_path)
                                    .status();

                                if let Err(e) = status {
                                    eprintln!("[avatar-picker] magick failed: {e}");
                                }
                            })
                            .await;
                        },
                        |_| Message::Settings(SettingsMessage::AvatarUpdated),
                    );
                }
                return Command::none();
            }
            SettingsMessage::AvatarUpdated => {
                return Command::none();
            }
            SettingsMessage::ImportAlarmSound => {
                return Command::perform(
                    async move {
                        let file = rfd::AsyncFileDialog::new()
                            .add_filter(
                                "Audio",
                                &["wav", "mp3", "ogg", "flac", "opus", "m4a", "aac"],
                            )
                            .add_filter("All Files", &["*"])
                            .pick_file()
                            .await;
                        let f = file?;
                        let src_path = f.path().to_path_buf();
                        tokio::task::spawn_blocking(move || {
                            moonbeauty::overlays::settings::import_alarm_sound_file(&src_path).ok()
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    |name| Message::Settings(SettingsMessage::AlarmSoundImported(name)),
                );
            }
            /* PickMusicDir handled in settings_ui */
            SettingsMessage::RescanMusicLibrary => {
                return Command::perform(
                    async move {
                        moonbeauty::libraries::backend::music::LocalMusicBackend::rescan_library()
                            .await;
                    },
                    |_| Message::Noop,
                );
            }
            _ => {}
        }

        let is_test = matches!(msg, SettingsMessage::TestNotification);
        let rescan_music = matches!(
            msg,
            SettingsMessage::MusicDirPicked(Some(_))
                | SettingsMessage::RemoveMusicDir(_)
                | SettingsMessage::BrowseSelectCurrent
        );
        let refresh_custom_streams = matches!(
            msg,
            SettingsMessage::ToggleCapsuleVisible(_)
                | SettingsMessage::MoveCapsuleTo(_, _)
                | SettingsMessage::DeleteCustomModule(_)
        );

        if is_test {
            return self.test_notification();
        } else if matches!(msg, SettingsMessage::Dismiss) {
            // Persist before closing / exiting the settings process.
            let _ = self.settings.save();
            return self.close_or_exit();
        } else {
            let prev_screen = self.settings.notifications.notif_screen_name.clone();
            let prev_corner = self.settings.notifications.notif_corner.clone();
            let prev_ov_size = self.overlay_surface_size(&OverlayTarget::Settings);
            self.settings_ui.update(msg, &mut self.settings);
            self.theme = ShellTheme::from_settings(&self.settings);
            self.overlay_theme = self.theme.scaled(self.settings.overlay_scale());

            if refresh_custom_streams && !self.is_standalone && !self.is_notif_surface {
                self.sync_active_custom_streams();
            }

            if self.is_standalone {
                tokio::spawn(async {
                    let _ = send_client_command(IpcCommand::ReloadSettings).await;
                });
            }
            let mut cmds = Vec::new();
            if !self.is_standalone
                && (self.settings.notifications.notif_screen_name != prev_screen
                    || self.settings.notifications.notif_corner != prev_corner)
            {
                self.notif_screen_at_startup =
                    self.settings.notifications.notif_screen_name.clone();
                cmds.push(self.recreate_notif_layer());
            }
            if !self.is_standalone {
                let new_ov_size = self.overlay_surface_size(&OverlayTarget::Settings);
                if new_ov_size != prev_ov_size {
                    if let Some(wid) = self.overlays.window() {
                        cmds.push(Command::done(Message::ResizeNotifSurface(
                            Some(wid),
                            new_ov_size.0,
                            new_ov_size.1,
                        )));
                    }
                }
            }
            if rescan_music {
                cmds.push(Command::perform(
                    async move {
                        moonbeauty::libraries::backend::music::LocalMusicBackend::rescan_library()
                            .await;
                    },
                    |_| Message::Noop,
                ));
            }
            if !cmds.is_empty() {
                return Command::batch(cmds);
            }
        }

        Command::none()
    }
}
