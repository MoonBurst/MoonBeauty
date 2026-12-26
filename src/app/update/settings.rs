//! Settings-related update handlers, extracted from `app/update.rs`.
//!
//! Covers `Message::Settings(msg)` — the entire settings overlay dispatch.

use super::*;

/// Profile name turned into one safe path component for the avatar folder.
fn sanitize_avatar_component(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() || clean.chars().all(|c| c == '.') {
        "profile".to_string()
    } else {
        clean
    }
}

/// Run ImageMagick (or the `convert` binary on older installs) and report
/// whether a valid image was produced.
fn run_avatar_convert(src: &std::path::Path, args: &[&str], dest: &std::path::Path) -> bool {
    for bin in ["magick", "convert"] {
        match std::process::Command::new(bin)
            .arg(src)
            .args(args)
            .arg(dest)
            .status()
        {
            Ok(status) if status.success() => return true,
            Ok(status) => eprintln!("[avatar-picker] {bin} exited with {status}"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => eprintln!("[avatar-picker] {bin} failed: {e}"),
        }
    }
    false
}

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

        if matches!(msg, SettingsMessage::ToggleNotifications) {
            if self.is_standalone {
                // Standalone Settings has no toast surface: update the mirror
                // for immediate feedback, then let the bar toggle runtime DND
                // and release held toasts.
                self.settings.notifications.notifications_enabled =
                    !self.settings.notifications.notifications_enabled;
                let _ = self.settings.save();
                tokio::spawn(async {
                    let _ = send_client_command(IpcCommand::ToggleNotifications).await;
                });
                return Command::none();
            }
            return self.toggle_notification_dnd();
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
                    let name_clone = sanitize_avatar_component(&p.name);
                    return Command::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                let av_dir = crate::libraries::process::data_dir()
                                    .join("moonbeauty")
                                    .join("avatars")
                                    .join(&name_clone);
                                let _ = std::fs::create_dir_all(&av_dir);
                                let dest_path = av_dir.join(format!("{}.png", name_clone));
                                let args = [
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
                                ];
                                let ok = run_avatar_convert(&src_path, &args, &dest_path);
                                if !ok {
                                    eprintln!(
                                        "[avatar-picker] could not convert {}",
                                        src_path.display()
                                    );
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

        let live_tick = msg.is_live_tick();
        // Editing a tooltip's size shows that tooltip at once, so the change
        // is always visible while dragging.
        let edit_tip_id = match &msg {
            SettingsMessage::SizeDrag { id, .. } | SettingsMessage::ResetTooltipSize(id) => {
                Some(id.clone())
            }
            _ => None,
        };
        let sync_tip = matches!(
            msg,
            SettingsMessage::SizeDrag { .. }
                | SettingsMessage::SizeCommit { .. }
                | SettingsMessage::ResetTooltipSize(_)
        );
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
                | SettingsMessage::SetCapsulePlacement(_, _, _)
                | SettingsMessage::DropOnCapsule(_)
                | SettingsMessage::DropOnRow(_)
                | SettingsMessage::DropOnSecondPlacement(_)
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
            let prev_bar_h = self.settings.bar_total_height();
            let apply_magnifier = matches!(
                &msg,
                SettingsMessage::MagnifierZoom(_)
                    | SettingsMessage::MagnifierRadius(_)
                    | SettingsMessage::ResetMagnifier
            );
            self.settings_ui.update(msg, &mut self.settings);
            if apply_magnifier {
                let zoom = self.settings.overlay.magnifier_zoom;
                let radius = self.settings.overlay.magnifier_radius;
                std::thread::spawn(move || {
                    moonbeauty::libraries::magnifier::apply_settings(zoom, radius);
                });
            }
            self.reload_theme();

            if refresh_custom_streams && !self.is_standalone && !self.is_notif_surface {
                self.sync_active_custom_streams();
            }

            if self.is_standalone && !live_tick {
                tokio::spawn(async {
                    let _ = send_client_command(IpcCommand::ReloadSettings).await;
                });
            }
            let mut cmds = Vec::new();
            if self.burn_in_out_of_range() {
                cmds.push(self.reset_burn_in_shift());
            }
            if self.settings.bar_total_height() != prev_bar_h {
                cmds.push(self.bar_height_resize_cmd(prev_bar_h));
            }
            if !self.is_standalone
                && (self.settings.notifications.notif_screen_name != prev_screen
                    || self.settings.notifications.notif_corner != prev_corner)
            {
                cmds.push(self.recreate_notif_layer());
            }
            if !self.is_standalone {
                let new_ov_size = self.overlay_surface_size(&OverlayTarget::Settings);
                if new_ov_size != prev_ov_size {
                    // A surface that tracked the old card size follows the
                    // resize request; a full-output one keeps its size.
                    if self.overlay_surface_px == Some((prev_ov_size.0, prev_ov_size.1)) {
                        self.overlay_surface_px = Some((new_ov_size.0, new_ov_size.1));
                    }
                    if let Some(wid) = self.overlays.window() {
                        cmds.push(Command::done(Message::ResizeNotifSurface(
                            Some(wid),
                            new_ov_size.0,
                            new_ov_size.1,
                        )));
                        if matches!(self.overlays.target(), Some(OverlayTarget::Settings)) {
                            if let Some(cmd) =
                                self.settings_input_region_cmd(wid, new_ov_size.0, new_ov_size.1)
                            {
                                cmds.push(cmd);
                            }
                        }
                    }
                }
            }
            if let Some(id) = edit_tip_id.filter(|id| {
                !self.is_standalone
                    && !self.is_notif_surface
                    && moonbeauty::bar::capsules::Capsule::opens_tooltip(id)
            }) {
                let current = self.tooltip_placement.as_ref().map(|p| p.id.clone());
                let closing = self.in_bar_tooltip.as_ref().is_some_and(|t| t.is_closing());
                if closing {
                    if self.pending_tooltip.as_deref() != Some(id.as_str()) {
                        self.pending_tooltip = Some(id.clone());
                    }
                    if let Some(tip) = self.in_bar_tooltip.as_mut() {
                        tip.hasten_close();
                    }
                } else if current.as_deref() != Some(id.as_str()) {
                    cmds.push(self.toggle_tooltip(&id));
                }
            }
            if sync_tip {
                cmds.push(self.sync_in_bar_tooltip());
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
