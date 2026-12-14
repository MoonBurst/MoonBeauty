//! Notification-related update handlers, extracted from `app/update.rs`.
//!
//! Covers:
//!   - `Message::Notif(msg)` — NotifMessage dispatch
//!   - `Message::PollNotifs` — background poll, CLI command, resize, DND
//!   - `Message::TickToasts` — toast animation tick
//!   - `IpcCommand::{DismissLatestNotif, JumpToLatestNotif, ToggleHistory, TestNotification}`
//!   - `CapsuleAction::ToggleNotificationDnd`

#![allow(clippy::collapsible_match)]

use super::*;
use crate::app::keys::focus_notification_app;
use moonbeauty::overlays::notifications::state::{
    notif_cmd_path, send_notif_cmd, take_notif_cmd, NotifRuntimeCmd,
};

/// Action keys that semantically mean "open the app / bring it to front".
/// For these we force-focus the target app, because most notification
/// clients ignore the ActivationToken signal and never raise themselves.
fn action_should_focus(key: &str) -> bool {
    matches!(key, "default" | "open" | "view" | "reply")
}

fn is_notif_surface_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let Ok(bytes) = std::fs::read(format!("/proc/{}/cmdline", pid)) else {
        return false;
    };
    bytes.split(|b| *b == 0).any(|arg| {
        arg == b"--notif-surface" || arg == b"moonbeauty" || arg.ends_with(b"/moonbeauty")
    })
}

fn find_sable_bin() -> std::path::PathBuf {
    let mut fallbacks = vec!["/run/current-system/sw/bin/sable".to_string()];
    fallbacks.push(
        moonbeauty::libraries::process::home_dir()
            .join(".nix-profile/bin/sable")
            .to_string_lossy()
            .into_owned(),
    );
    let refs: Vec<&str> = fallbacks.iter().map(String::as_str).collect();
    moonbeauty::libraries::process::find_bin("sable", &refs)
        .unwrap_or_else(|| std::path::PathBuf::from("sable"))
}

fn is_sable_notification(app_name: &str, desktop_entry: Option<&str>) -> bool {
    // Match the Sable app itself, not any name that merely contains "sable".
    let is_sable = |s: &str| {
        let s = s.trim().to_ascii_lowercase();
        s == "sable"
            || s.starts_with("sable ")
            || s.ends_with(" sable")
            || s.split(['.', '-', '_']).any(|part| part == "sable")
    };
    is_sable(app_name) || desktop_entry.is_some_and(is_sable)
}

fn extract_matrix_uri(
    t: &moonbeauty::overlays::notifications::NotificationToast,
) -> Option<String> {
    t.room_id
        .as_deref()
        .and_then(|rid| {
            moonbeauty::overlays::notifications::build_matrix_room_uri(rid, t.event_id.as_deref())
        })
        .or_else(|| {
            // A client may smuggle a deep link in as an action key; treat it as
            // untrusted input and validate it exactly like a room_id hint.
            t.actions
                .iter()
                .step_by(2)
                .find(|k| k.starts_with("matrix:roomid/") || k.starts_with("matrix:r/"))
                .and_then(|k| {
                    let event = if k.contains("/e/") {
                        None
                    } else {
                        t.event_id.as_deref()
                    };
                    moonbeauty::overlays::notifications::build_matrix_room_uri(k, event)
                })
        })
}

impl MoonBeautyApp {
    fn trigger_toast_handshake(
        &mut self,
        t: moonbeauty::overlays::notifications::NotificationToast,
        action_key: Option<String>,
        force_focus: bool,
    ) -> Command<Message> {
        let nid = t.id;
        let is_resident = t.is_resident;
        let app_name_for_focus = t.app_name.clone();
        let desktop_entry_for_focus = t.desktop_entry.clone();
        let matrix_uri = extract_matrix_uri(&t);
        let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
        let tx = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
        let cb = iced_layershell::actions::ActivationCallback::new(move |token| {
            if let Ok(mut guard) = tx.lock() {
                if let Some(sender) = guard.take() {
                    let _ = sender.send(token);
                }
            }
        });

        let handshake_task = Command::perform(
            async move {
                // Step 1: Wait for the xdg_activation_v1 token minted from the click event.
                let token =
                    match tokio::time::timeout(std::time::Duration::from_millis(500), rx).await {
                        Ok(Ok(tok)) => tok,
                        _ => None,
                    };
                // Steps 2 -> 3 -> 4 (D-Bus):
                // ActivationToken -> ActionInvoked (if registered) -> NotificationClosed(2) (unless resident)
                moonbeauty::overlays::notifications::emit_click_handshake(
                    nid,
                    token.clone(),
                    action_key,
                    is_resident,
                )
                .await;

                // Future-proofing: if a Matrix deep link was supplied over D-Bus,
                // invoke sable directly with it. Only for open-style clicks: a custom
                // action ("mute", "mark read", ...) should not also spawn Sable.
                if let Some(uri) = matrix_uri {
                    if force_focus
                        && is_sable_notification(
                            &app_name_for_focus,
                            desktop_entry_for_focus.as_deref(),
                        )
                    {
                        let sable_bin = find_sable_bin();
                        if let Err(e) = moonbeauty::libraries::process::spawn_and_reap(
                            std::process::Command::new(&sable_bin).arg(&uri),
                        ) {
                            crate::dbg_log!("[matrix] sable deep link failed: {e}");
                        }
                    }
                }

                // Focus after D-Bus handshake so ActionInvoked is processed before
                // Sway raises the window.
                if force_focus {
                    tokio::task::spawn_blocking(move || {
                        focus_notification_app(
                            &app_name_for_focus,
                            desktop_entry_for_focus.as_deref(),
                            token.as_deref(),
                        );
                    })
                    .await
                    .ok();
                }
            },
            move |_| {
                Message::Notif(NotifMessage::FinishToastActivation {
                    id: nid,
                    dismiss: !is_resident,
                })
            },
        );

        Command::batch(vec![
            Command::done(Message::RequestXdgActivation(cb)),
            handshake_task,
        ])
    }

    pub(crate) fn handle_notif(&mut self, msg: NotifMessage) -> Command<Message> {
        match msg {
            NotifMessage::HistorySelectNext | NotifMessage::HistorySelectPrev => {
                self.notifs.update(msg);
                if let Some(y) = self
                    .notifs
                    .scroll_offset_for_selected(&self.theme, &self.settings)
                {
                    return iced::widget::operation::scroll_to(
                        iced::widget::Id::new("history_list"),
                        iced::widget::operation::AbsoluteOffset { x: 0.0, y },
                    );
                }
            }
            NotifMessage::HistoryDeleteSelected => {
                self.notifs.update(msg);
                if let Some(y) = self
                    .notifs
                    .scroll_offset_for_selected(&self.theme, &self.settings)
                {
                    return iced::widget::operation::scroll_to(
                        iced::widget::Id::new("history_list"),
                        iced::widget::operation::AbsoluteOffset { x: 0.0, y },
                    );
                }
            }
            NotifMessage::DismissToast(id) => {
                self.notifs.dismiss_toast_ui(id);
                if self.is_notif_surface || self.notif_window_id.is_some() {
                    self.notifs.mark_history_closed(id);
                    let sync_cmd = self.sync_notif_surface_and_count();
                    return Command::batch([
                        sync_cmd,
                        Command::perform(
                            moonbeauty::overlays::notifications::emit_notification_closed(id, 2),
                            |_| Message::Noop,
                        ),
                    ]);
                }
            }
            NotifMessage::ActivateToast(id) => {
                if let Some(t) = self
                    .notifs
                    .active_toasts
                    .iter()
                    .find(|t| t.id == id && t.exit_started_at.is_none())
                    .cloned()
                {
                    let action_key =
                        moonbeauty::overlays::notifications::preferred_action_key(&t.actions);
                    // Body click -> force-focus.
                    return self.trigger_toast_handshake(t, action_key, true);
                }
            }
            NotifMessage::InvokeToastAction(id, key) => {
                let force_focus = action_should_focus(&key);
                if let Some(t) = self
                    .notifs
                    .active_toasts
                    .iter()
                    .find(|t| t.id == id && t.exit_started_at.is_none())
                    .cloned()
                {
                    let action_key = if t
                        .actions
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .any(|pair| pair[0] == key)
                    {
                        Some(key)
                    } else {
                        None
                    };
                    return self.trigger_toast_handshake(t, action_key, force_focus);
                }
            }
            NotifMessage::FinishToastActivation { id, dismiss } => {
                if dismiss {
                    self.notifs.dismiss_toast_ui(id);
                    if self.is_notif_surface || self.notif_window_id.is_some() {
                        self.notifs.mark_history_closed(id);
                    }
                    return self.sync_notif_surface_and_count();
                }
            }
            NotifMessage::HistoryActivateSelected => {
                let Some(sel_id) = self.notifs.selected_history_id else {
                    return Command::none();
                };
                let Some(t) = self.notifs.history.iter().find(|t| t.id == sel_id).cloned() else {
                    return Command::none();
                };

                let has_default = t
                    .actions
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .any(|pair| pair[0] == "default");
                let live_capable =
                    !t.closed && has_default && is_notif_surface_pid_alive(t.daemon_pid);

                let in_process = self.notif_window_id.is_some();
                if live_capable && in_process {
                    self.notifs.dismiss_toast_ui(t.id);
                }
                let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
                let tx = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
                let cb = iced_layershell::actions::ActivationCallback::new(move |token| {
                    if let Ok(mut guard) = tx.lock() {
                        if let Some(sender) = guard.take() {
                            let _ = sender.send(token);
                        }
                    }
                });

                let jump_task = Command::perform(
                    async move {
                        let token =
                            match tokio::time::timeout(std::time::Duration::from_millis(500), rx)
                                .await
                            {
                                Ok(Ok(tok)) => tok,
                                _ => None,
                            };

                        if live_capable {
                            if in_process {
                                moonbeauty::overlays::notifications::emit_click_handshake(
                                    t.id,
                                    token,
                                    Some("default".to_string()),
                                    true,
                                )
                                .await;
                                return;
                            }
                            let cmd_path = notif_cmd_path();
                            let payload = NotifRuntimeCmd::Activate {
                                id: t.id,
                                token: token.clone(),
                                action_key: Some("default".to_string()),
                                is_resident: t.is_resident,
                                close_notification: false,
                            };
                            if send_notif_cmd(&payload).is_ok() {
                                for _ in 0..20 {
                                    if !cmd_path.exists() {
                                        break;
                                    }
                                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                                }
                                return;
                            }
                        }

                        if let Some(uri) = extract_matrix_uri(&t) {
                            if is_sable_notification(&t.app_name, t.desktop_entry.as_deref()) {
                                let sable_bin = find_sable_bin();
                                if let Err(e) = moonbeauty::libraries::process::spawn_and_reap(
                                    std::process::Command::new(&sable_bin).arg(&uri),
                                ) {
                                    crate::dbg_log!("[matrix] sable deep link failed: {e}");
                                }
                            }
                        }

                        tokio::task::spawn_blocking(move || {
                            focus_notification_app(
                                &t.app_name,
                                t.desktop_entry.as_deref(),
                                token.as_deref(),
                            );
                        })
                        .await
                        .ok();
                    },
                    |_| Message::Notif(NotifMessage::FinishHistoryActivation),
                );

                return Command::batch(vec![
                    Command::done(Message::RequestXdgActivation(cb)),
                    jump_task,
                ]);
            }
            NotifMessage::FinishHistoryActivation => return self.close_or_exit(),
            _ => self.notifs.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_poll_notifs(&mut self) -> Command<Message> {
        if !self.is_notif_surface && self.notif_window_id.is_none() {
            return Command::none();
        }
        if self.is_notif_surface {
            let mtime = std::fs::metadata(ShellSettings::config_path())
                .ok()
                .and_then(|m| m.modified().ok());
            if mtime != self.settings_json_mtime {
                self.settings_json_mtime = mtime;
                self.settings = ShellSettings::load();
                self.theme = ShellTheme::from_settings(&self.settings);
                self.overlay_theme = self.theme.scaled(self.settings.overlay_scale());
            }
        }
        if let Some(cmd) = take_notif_cmd() {
            match cmd {
                NotifRuntimeCmd::DismissOldest => {
                    // Dismiss the oldest active toast first so newer ones remain visible.
                    if let Some(oldest) = self.notifs.oldest_active_toast() {
                        let oid = oldest.id;
                        self.notifs.dismiss_toast_ui(oid);
                        self.notifs.mark_history_closed(oid);
                        return Command::perform(
                            moonbeauty::overlays::notifications::emit_notification_closed(oid, 2),
                            |_| Message::Noop,
                        );
                    }
                }
                NotifRuntimeCmd::ActivateLatest => {
                    if let Some(t) = self.notifs.oldest_active_toast() {
                        let action_key =
                            moonbeauty::overlays::notifications::preferred_action_key(&t.actions);
                        return self.trigger_toast_handshake(t, action_key, true);
                    } else {
                        crate::dbg_log!("[activate-latest] no active toast");
                    }
                }
                NotifRuntimeCmd::Activate {
                    id,
                    token,
                    action_key,
                    is_resident,
                    close_notification,
                } => {
                    self.notifs.dismiss_toast_ui(id);
                    if close_notification && !is_resident {
                        self.notifs.mark_history_closed(id);
                    }
                    let skip_dbus_close = !close_notification || is_resident;
                    return Command::perform(
                        moonbeauty::overlays::notifications::emit_click_handshake(
                            id,
                            token,
                            action_key,
                            skip_dbus_close,
                        ),
                        |_| Message::Noop,
                    );
                }
            }
        }

        let should_release = {
            let state_snapshot = self.notifs.state_reader.read();
            !state_snapshot.dnd_active && !state_snapshot.held_notifs.is_empty()
        };
        if should_release {
            self.release_held_notifs();
        }

        self.sync_notif_surface_and_count()
    }

    pub(crate) fn handle_tick_toasts(&mut self) -> Command<Message> {
        self.notifs.tick_toasts(
            self.settings.notifications.notif_hold_duration_sec,
            self.settings.notifications.notif_volume,
        );
        self.sync_notif_surface_and_count()
    }

    fn sync_notif_surface_and_count(&mut self) -> Command<Message> {
        let big_w = (self.settings.notifications.notif_card_width as i32
            + 2 * self.settings.notifications.notif_margin_x
            + 100)
            .max(200) as u32;
        let big_h = (3 * self.settings.notifications.notif_card_height as i32
            + 2 * self.settings.notifications.notif_margin_x
            + 100)
            .max(300) as u32;
        let want = if self.notifs.active_toasts.is_empty() {
            (1u32, 1u32)
        } else {
            (big_w, big_h)
        };
        let toast_count = self.notifs.active_toasts.len();
        let count_changed = toast_count != self.last_toast_count;
        let active_pending = self.notifs.active_toasts.len() + self.notifs.pending_toasts.len();
        let should_write = match self.last_active_pending_written {
            None => true,
            Some((prev, at)) => {
                prev != active_pending || (self.is_notif_surface && at.elapsed().as_secs() >= 3)
            }
        };
        if should_write {
            moonbeauty::overlays::notifications::write_active_count(active_pending);
            self.last_active_pending_written = Some((active_pending, std::time::Instant::now()));
        }
        if (self.is_notif_surface || self.notif_window_id.is_some())
            && (want != self.notif_surface_size || count_changed)
        {
            self.notif_surface_size = want;
            self.last_toast_count = toast_count;
            let rects = self.compute_toast_rects();
            let target_id = if self.is_notif_surface {
                None
            } else {
                self.notif_window_id
            };
            return Command::batch(vec![
                Command::done(Message::ResizeNotifSurface(target_id, want.0, want.1)),
                Command::done(Message::SetToastInputRegion(target_id, rects)),
            ]);
        }
        Command::none()
    }

    fn release_held_notifs(&mut self) {
        let held = moonbeauty::overlays::notifications::take_held_notifs();
        self.notifs.state_reader.invalidate();
        if !held.is_empty() {
            eprintln!(
                "[dnd] unpaused! releasing {} held toast(s) to screen",
                held.len()
            );
            for mut item in held {
                item.created_at = std::time::Instant::now();
                item.hold_reset_at = Some(std::time::Instant::now());
                item.exit_started_at = None;
                item.slot_shift_start = None;
                const MAX_PENDING_TOASTS: usize = 50;
                if self.notifs.active_toasts.len() < 4 {
                    self.notifs.active_toasts.push(item);
                } else {
                    if self.notifs.pending_toasts.len() >= MAX_PENDING_TOASTS {
                        self.notifs.pending_toasts.pop_front();
                    }
                    self.notifs.pending_toasts.push_back(item);
                }
            }
        }
    }

    pub(crate) fn handle_incoming_notif(
        &mut self,
        n: moonbeauty::overlays::notifications::IncomingNotification,
    ) -> Command<Message> {
        if !self.is_notif_surface && self.notif_window_id.is_none() {
            return Command::none();
        }
        if self
            .settings
            .notifications
            .is_app_excluded(&n.app_name, n.desktop_entry.as_deref())
        {
            crate::dbg_log!("[notif] dropped excluded app={:?}", n.app_name);
            return Command::none();
        }
        let is_test = n.app_name == "Diagnostics";
        self.notifs.push_notification_with_meta(
            n.id,
            &n.app_name,
            &n.summary,
            &n.body,
            n.is_urgent,
            n.is_resident,
            is_test,
            n.desktop_entry.as_deref(),
            n.actions,
            n.room_id,
            n.event_id,
            &self.settings,
        );
        self.sync_notif_surface_and_count()
    }

    pub(crate) fn activate_latest_notif(&mut self) -> Command<Message> {
        if self.notif_window_id.is_some() {
            if let Some(t) = self.notifs.oldest_active_toast() {
                let action_key =
                    moonbeauty::overlays::notifications::preferred_action_key(&t.actions);
                return self.trigger_toast_handshake(t, action_key, true);
            }
            return Command::none();
        }
        if let Err(e) = send_notif_cmd(&NotifRuntimeCmd::ActivateLatest) {
            eprintln!("[ipc] ActivateLatestNotif write failed: {e}");
        }
        Command::none()
    }

    pub(crate) fn dismiss_latest_notif(&mut self) -> Command<Message> {
        if self.notif_window_id.is_some() {
            if let Some(oldest) = self.notifs.oldest_active_toast() {
                let oid = oldest.id;
                self.notifs.dismiss_toast_ui(oid);
                self.notifs.mark_history_closed(oid);
                return Command::batch([
                    self.sync_notif_surface_and_count(),
                    Command::perform(
                        moonbeauty::overlays::notifications::emit_notification_closed(oid, 2),
                        |_| Message::Noop,
                    ),
                ]);
            }
            return Command::none();
        }
        if let Err(e) = send_notif_cmd(&NotifRuntimeCmd::DismissOldest) {
            eprintln!("[ipc] DismissLatestNotif write failed: {e}");
        } else {
            crate::dbg_log!("[ipc] DismissLatestNotif -> notif-surface");
        }
        Command::none()
    }

    pub(crate) fn jump_to_latest_notif(&mut self) -> Command<Message> {
        self.open_in_process_overlay(OverlayTarget::NotificationsHistory)
    }

    pub(crate) fn toggle_history(&mut self) -> Command<Message> {
        self.toggle_in_process_overlay(OverlayTarget::NotificationsHistory)
    }

    pub(crate) fn test_notification(&self) -> Command<Message> {
        for (title, body) in [
            (
                "System Diagnostics #1 (first)",
                "Verification toast successfully routed.",
            ),
            (
                "System Diagnostics #2 (second)",
                "Background worker service nominal.",
            ),
            (
                "System Diagnostics #3 (third)",
                "Telemetry stream established.",
            ),
        ] {
            let _ = moonbeauty::libraries::process::spawn_and_reap(
                std::process::Command::new("notify-send").args([
                    "-a",
                    "Diagnostics",
                    "--",
                    title,
                    body,
                ]),
            );
        }
        Command::none()
    }

    pub(crate) fn toggle_notification_dnd(&mut self) -> Command<Message> {
        let paused = moonbeauty::overlays::notifications::toggle_dnd();
        self.telemetry.notify_paused = paused;
        self.settings.notifications.notifications_enabled = !paused;
        let _ = self.settings.save();
        eprintln!("[dnd] paused={}", paused);
        if !paused && (self.is_notif_surface || self.notif_window_id.is_some()) {
            self.release_held_notifs();
            return self.sync_notif_surface_and_count();
        }

        Command::none()
    }
}
