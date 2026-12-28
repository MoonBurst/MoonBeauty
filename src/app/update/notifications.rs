//! Notification-related update handlers, extracted from `app/update.rs`.
//!
//! Covers:
//!   - `Message::Notif(msg)` — NotifMessage dispatch
//!   - `Message::PollNotifs` — background poll, CLI command, resize, DND
//!   - `Message::TickToasts` — toast animation tick
//!   - `IpcCommand::{DismissLatestNotif, ToggleHistory, ToggleNotifications}`
//!   - `CapsuleAction::ToggleNotificationDnd`

use super::*;
use crate::app::keys::focus_notification_app;
use moonbeauty::overlays::notifications::state::{
    notif_cmd_path, send_notif_cmd, take_notif_cmd, NotifRuntimeCmd,
};
use moonbeauty::overlays::notifications::NotificationEvent;

/// Commands that tell D-Bus clients these notifications are closed.
fn notification_closed_commands(ids: Vec<u32>, reason: u32) -> Vec<Command<Message>> {
    ids.into_iter()
        .map(|id| {
            Command::perform(
                moonbeauty::overlays::notifications::emit_notification_closed(id, reason),
                |_| Message::Noop,
            )
        })
        .collect()
}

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
    moonbeauty::libraries::process::find_bin_with_home(
        "sable",
        &["/run/current-system/sw/bin/sable"],
    )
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

fn activation_channel() -> (
    iced_layershell::actions::ActivationCallback,
    tokio::sync::oneshot::Receiver<Option<String>>,
) {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
    let tx = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
    let cb = iced_layershell::actions::ActivationCallback::new(move |token| {
        if let Ok(mut guard) = tx.lock() {
            if let Some(sender) = guard.take() {
                let _ = sender.send(token);
            }
        }
    });
    (cb, rx)
}

async fn wait_activation_token(
    rx: tokio::sync::oneshot::Receiver<Option<String>>,
) -> Option<String> {
    match tokio::time::timeout(std::time::Duration::from_millis(500), rx).await {
        Ok(Ok(tok)) => tok,
        _ => None,
    }
}

fn is_alarm_toast(t: &moonbeauty::overlays::notifications::NotificationToast) -> bool {
    t.app_name.trim().eq_ignore_ascii_case("Alarm") && t.summary.contains("Timer Complete")
}

impl MoonBeautyApp {
    fn trigger_toast_handshake(
        &mut self,
        t: moonbeauty::overlays::notifications::NotificationToast,
        action_key: Option<String>,
        force_focus: bool,
    ) -> Command<Message> {
        if is_alarm_toast(&t) {
            moonbeauty::libraries::backend::stop_alarm_sound();
        }
        let nid = t.id;
        let is_resident = t.is_resident;
        if !is_resident {
            // Start the slide-out at once so the next toast is reachable
            // while the D-Bus handshake and focus work run in the background.
            self.notifs.dismiss_toast_ui(nid);
        }
        let app_name_for_focus = t.app_name.clone();
        let desktop_entry_for_focus = t.desktop_entry.clone();
        let matrix_uri = extract_matrix_uri(&t);
        let (cb, rx) = activation_channel();

        let handshake_task = Command::perform(
            async move {
                // Step 1: Wait for the xdg_activation_v1 token minted from the click event.
                let token = wait_activation_token(rx).await;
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
            NotifMessage::HistorySelectNext
            | NotifMessage::HistorySelectPrev
            | NotifMessage::HistoryDeleteSelected => {
                let step = match msg {
                    NotifMessage::HistorySelectPrev => 1,
                    NotifMessage::HistorySelectNext => -1,
                    _ => 0,
                };
                self.notifs.update(msg);
                if let Some(y) = self.notifs.scroll_offset_to_reveal_selected(
                    step,
                    &self.theme,
                    &self.settings,
                ) {
                    return iced::widget::operation::scroll_to(
                        iced::widget::Id::new("history_list"),
                        iced::widget::operation::AbsoluteOffset { x: 0.0, y },
                    );
                }
            }
            NotifMessage::DismissToast(id) => {
                if self
                    .notifs
                    .active_toasts
                    .iter()
                    .any(|t| t.id == id && is_alarm_toast(t))
                {
                    moonbeauty::libraries::backend::stop_alarm_sound();
                }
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
                    if self
                        .notifs
                        .active_toasts
                        .iter()
                        .any(|t| t.id == id && is_alarm_toast(t))
                    {
                        moonbeauty::libraries::backend::stop_alarm_sound();
                    }
                    self.notifs.dismiss_toast_ui(id);
                    if self.is_notif_surface || self.notif_window_id.is_some() {
                        self.notifs.mark_history_closed(id);
                    }
                    return self.sync_notif_surface_and_count();
                }
            }
            NotifMessage::HistoryActivateSelected => {
                let Some(sel_index) = self.notifs.selected_history_index else {
                    return Command::none();
                };
                let Some(t) = self.notifs.history.get(sel_index).cloned() else {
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
                let skip_close = t.is_resident;
                if live_capable && in_process {
                    self.notifs.dismiss_toast_ui(t.id);
                    if !skip_close {
                        self.notifs.mark_history_closed(t.id);
                    }
                }
                let (cb, rx) = activation_channel();

                let jump_task = Command::perform(
                    async move {
                        let token = wait_activation_token(rx).await;

                        if live_capable {
                            if in_process {
                                moonbeauty::overlays::notifications::emit_click_handshake(
                                    t.id,
                                    token,
                                    Some("default".to_string()),
                                    skip_close,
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
        // Toast timing runs on every tick (60 Hz while animating). The file
        // checks below only need 4 Hz, so they do not add work per frame.
        let expired = self.notifs.tick_toasts(
            self.settings.notifications.notif_hold_duration_sec,
            self.settings.notifications.notif_volume,
        );
        let mut expired_cmds = notification_closed_commands(expired, 1);
        let now = std::time::Instant::now();
        let file_due = self
            .last_notif_file_poll
            .is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_millis(250));
        if !file_due {
            let sync = self.sync_notif_surface_and_count();
            expired_cmds.push(sync);
            return Command::batch(expired_cmds);
        }
        self.last_notif_file_poll = Some(now);
        if self.is_notif_surface {
            let mtime = std::fs::metadata(ShellSettings::config_path())
                .ok()
                .and_then(|m| m.modified().ok());
            if mtime != self.settings_json_mtime {
                self.settings_json_mtime = mtime;
                self.settings = ShellSettings::load();
                self.reload_theme();
            }
        }
        if let Some(cmd) = take_notif_cmd() {
            match cmd {
                NotifRuntimeCmd::DismissOldest => {
                    // Dismiss the front active toast first so newer ones stay
                    // visible; if every visible toast is already exiting, take
                    // the oldest queued one so fast presses are not lost.
                    let stop_alarm = self
                        .notifs
                        .oldest_active_toast()
                        .is_some_and(|t| is_alarm_toast(&t));
                    if let Some(oid) = self.notifs.dismiss_one() {
                        if stop_alarm {
                            moonbeauty::libraries::backend::stop_alarm_sound();
                        }
                        self.notifs.mark_history_closed(oid);
                        let sync = self.sync_notif_surface_and_count();
                        expired_cmds.push(sync);
                        expired_cmds.push(Command::perform(
                            moonbeauty::overlays::notifications::emit_notification_closed(oid, 2),
                            |_| Message::Noop,
                        ));
                        return Command::batch(expired_cmds);
                    }
                }
                NotifRuntimeCmd::ActivateLatest => {
                    if let Some(t) = self.notifs.oldest_active_toast() {
                        let action_key =
                            moonbeauty::overlays::notifications::preferred_action_key(&t.actions);
                        let handshake = self.trigger_toast_handshake(t, action_key, true);
                        expired_cmds.push(handshake);
                        return Command::batch(expired_cmds);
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
                    if self
                        .notifs
                        .active_toasts
                        .iter()
                        .any(|t| t.id == id && is_alarm_toast(t))
                    {
                        moonbeauty::libraries::backend::stop_alarm_sound();
                    }
                    self.notifs.dismiss_toast_ui(id);
                    if close_notification && !is_resident {
                        self.notifs.mark_history_closed(id);
                    }
                    let skip_dbus_close = !close_notification || is_resident;
                    let sync = self.sync_notif_surface_and_count();
                    expired_cmds.push(sync);
                    expired_cmds.push(Command::perform(
                        moonbeauty::overlays::notifications::emit_click_handshake(
                            id,
                            token,
                            action_key,
                            skip_dbus_close,
                        ),
                        |_| Message::Noop,
                    ));
                    return Command::batch(expired_cmds);
                }
            }
        }

        let should_release = {
            let state_snapshot = self.notifs.state_reader.read();
            !state_snapshot.dnd_active && !state_snapshot.held_notifs.is_empty()
        };
        if should_release {
            let dropped = self.release_held_notifs();
            for id in &dropped {
                self.notifs.mark_history_closed(*id);
            }
            expired_cmds.extend(notification_closed_commands(dropped, 1));
        }

        let sync = self.sync_notif_surface_and_count();
        expired_cmds.push(sync);
        Command::batch(expired_cmds)
    }

    pub(crate) fn handle_tick_toasts(&mut self) -> Command<Message> {
        let expired = self.notifs.tick_toasts(
            self.settings.notifications.notif_hold_duration_sec,
            self.settings.notifications.notif_volume,
        );
        let mut cmds = notification_closed_commands(expired, 1);
        cmds.push(self.sync_notif_surface_and_count());
        Command::batch(cmds)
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

    /// Release toasts held by DND. Returns IDs dropped because the pending
    /// queue was full.
    fn release_held_notifs(&mut self) -> Vec<u32> {
        let held = moonbeauty::overlays::notifications::take_held_notifs();
        self.notifs.state_reader.invalidate();
        if held.is_empty() {
            return Vec::new();
        }
        eprintln!(
            "[dnd] unpaused! releasing {} held toast(s) to screen",
            held.len()
        );
        self.notifs.release_held_toasts(held)
    }

    pub(crate) fn handle_incoming_notif(&mut self, event: NotificationEvent) -> Command<Message> {
        if !self.is_notif_surface && self.notif_window_id.is_none() {
            return Command::none();
        }
        let n = match event {
            NotificationEvent::Close(id) => {
                if self
                    .notifs
                    .active_toasts
                    .iter()
                    .any(|t| t.id == id && is_alarm_toast(t))
                {
                    moonbeauty::libraries::backend::stop_alarm_sound();
                }
                let found = self.notifs.close_from_client(id);
                self.notifs.mark_history_closed(id);
                let sync = self.sync_notif_surface_and_count();
                if found {
                    return Command::batch(vec![
                        sync,
                        Command::perform(
                            moonbeauty::overlays::notifications::emit_notification_closed(id, 3),
                            |_| Message::Noop,
                        ),
                    ]);
                }
                return sync;
            }
            NotificationEvent::Notify(n) => n,
        };
        if self
            .settings
            .notifications
            .is_app_excluded(&n.app_name, n.desktop_entry.as_deref())
        {
            crate::dbg_log!("[notif] dropped excluded app={:?}", n.app_name);
            return Command::none();
        }
        let is_test = n.app_name == "Diagnostics";
        let evicted = self.notifs.push_notification_with_meta(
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
        for id in &evicted {
            self.notifs.mark_history_closed(*id);
        }
        let sync = self.sync_notif_surface_and_count();
        if evicted.is_empty() {
            return sync;
        }
        let mut cmds = vec![sync];
        cmds.extend(notification_closed_commands(evicted, 1));
        Command::batch(cmds)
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
            let stop_alarm = self
                .notifs
                .oldest_active_toast()
                .is_some_and(|t| is_alarm_toast(&t));
            if let Some(oid) = self.notifs.dismiss_one() {
                if stop_alarm {
                    moonbeauty::libraries::backend::stop_alarm_sound();
                }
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
            moonbeauty::libraries::util::notify("Diagnostics", title, body);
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
            let dropped = self.release_held_notifs();
            for id in &dropped {
                self.notifs.mark_history_closed(*id);
            }
            let mut cmds = vec![self.sync_notif_surface_and_count()];
            cmds.extend(notification_closed_commands(dropped, 1));
            return Command::batch(cmds);
        }

        Command::none()
    }
}
