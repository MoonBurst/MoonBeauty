use super::*;

impl MoonBeautyApp {
    /// Handle a bar capsule action (bar-side click handler dispatch).
    pub fn handle_capsule_action(&mut self, act: CapsuleAction) -> Command<Message> {
        match act {
            CapsuleAction::OpenOverlay(id) => {
                crate::dbg_log!("[topbar-action] OpenOverlay: id = {:?}", id);

                if let Some(def) = self.settings.custom_module(&id).cloned() {
                    use moonbeauty::libraries::config::settings::CustomOpenMode;
                    match def.open_mode {
                        CustomOpenMode::Tooltip => return self.toggle_tooltip(&id),
                        CustomOpenMode::Overlay => {
                            return self.toggle_in_process_overlay(OverlayTarget::Custom(id));
                        }
                        CustomOpenMode::CommandOnly => {
                            if let Some(cmd) = def.left_click_cmd {
                                return Command::perform(
                                    async move {
                                        let _ = moonbeauty::libraries::backend::unified::checks::run_shell_toggle(&cmd).await;
                                    },
                                    |_| Message::TickHardware,
                                );
                            }
                            return Command::done(Message::TickHardware);
                        }
                    }
                }

                // 1. ALARM — standalone reminders overlay.
                // Handled before the tooltip block so an open tooltip can't
                // hijack the click and "alarm" never falls into sys-tooltip.
                if id == "alarm" {
                    let cmd = self.dismiss_tooltip_child();
                    let ov = self.toggle_in_process_overlay(OverlayTarget::Reminders);
                    return Command::batch([cmd, ov]);
                }

                // 2. DROPDOWN TOOLTIPS
                if matches!(
                    id.as_str(),
                    "weather"
                        | "cpu"
                        | "gpu"
                        | "ram"
                        | "calendar"
                        | "music"
                        | "unified"
                        | "net"
                        | "custom"
                        | "clock"
                ) {
                    return self.toggle_tooltip(&id);
                }
                // 3. FULLSCREEN / STANDALONE OVERLAYS (Settings, History, Power)
                let mapped: Option<OverlayTarget> = match id.as_str() {
                    "notify" => Some(OverlayTarget::NotificationsHistory),
                    "battery" => Some(OverlayTarget::Power),
                    _ => OverlayTarget::from_str(&id),
                };
                if let Some(target) = mapped {
                    if !self.is_standalone && !self.is_notif_surface {
                        return self.open_in_process_overlay(target);
                    }
                    if matches!(
                        target,
                        OverlayTarget::Launcher
                            | OverlayTarget::Clipboard
                            | OverlayTarget::NotificationsHistory
                            | OverlayTarget::Settings
                    ) {
                        self.spawn_standalone(target);
                    } else {
                        self.overlays.set_target(target);
                    }
                }
            }
            CapsuleAction::ToggleSinkMute => {
                return Command::perform(AudioBackend::toggle_sink_mute(), |_| {
                    Message::TopBar(TopBarMessage::Noop)
                });
            }
            CapsuleAction::ToggleNotificationDnd => return self.toggle_notification_dnd(),
            CapsuleAction::CancelTooltip(id) => {
                crate::dbg_log!("[topbar] CancelTooltip: {}", id);
                let cmd = self.dismiss_tooltip_child();
                // Right-click on alarm capsule: wipe active timers
                if id == "alarm" {
                    moonbeauty::overlays::reminders::save_reminders(&[]);
                    self.telemetry.next_alarm_epoch = None;
                    eprintln!("[topbar] cleared active timers");
                }
                return cmd;
            }
            CapsuleAction::CustomRightClick(id) => {
                if let Some(def) = self.settings.custom_module(&id).cloned() {
                    if let Some(cmd) = def.right_click_cmd {
                        return Command::perform(
                            async move {
                                let _ = moonbeauty::libraries::backend::unified::checks::run_shell_toggle(&cmd).await;
                            },
                            |_| Message::TickHardware,
                        );
                    }
                }
                return Command::done(Message::TickHardware);
            }
            CapsuleAction::ToggleSourceMute => {
                return Command::perform(AudioBackend::toggle_source_mute(), |_| {
                    Message::TopBar(TopBarMessage::Noop)
                });
            }
            CapsuleAction::ToggleTrayExpanded => {
                if !self.tray_expanded {
                    // OPENING
                    self.tray_opened_at = std::time::Instant::now();
                    self.tray_expanded = true;
                    self.tray_anim_start_width = self.tray_anim_width;
                    self.tray_anim_started_at = std::time::Instant::now();
                    let expanded_w = moonbeauty::bar::capsules::compute_expanded_visible_width(
                        &self.settings,
                        self.tray_items.len(),
                    );
                    self.tray_target_width = expanded_w;
                    self.tray_anim_duration_ms = 220;

                    return Command::perform(
                        moonbeauty::bar::tray::watcher::fetch_tray_items(self.tray_items.clone()),
                        Message::TrayItemsLoaded,
                    );
                } else {
                    // CLOSING — bump gen to invalidate any pending timer
                    self.close_tray();
                }
            }
            CapsuleAction::TrayActivate(item) => {
                self.close_tray();
                return Command::perform(
                    async move {
                        let _ = moonbeauty::bar::tray::watcher::activate_tray_item(
                            &item.bus, &item.path,
                        )
                        .await;
                    },
                    |_| Message::TopBar(TopBarMessage::Noop),
                );
            }
            CapsuleAction::TrayContextMenu(item) => {
                let item_clone = item.clone();
                return Command::perform(
                    async move {
                        if let Some((menu_path, items)) =
                            moonbeauty::bar::tray::watcher::get_menu_tree(
                                &item_clone.bus,
                                &item_clone.path,
                            )
                            .await
                        {
                            let json = serde_json::to_string(&items).unwrap();
                            let tmp_path = moonbeauty::libraries::process::mbs_unique_tmp(
                                "mbs-tray-menu",
                                "json",
                            );
                            if let Err(e) = moonbeauty::libraries::process::private_write_new(
                                &tmp_path,
                                json.as_bytes(),
                            ) {
                                eprintln!("[tray-menu] write failed: {e}");
                                return;
                            }
                            let exe = resolve_exe();
                            let h = (items.len() as u32 * 36).clamp(100, 600) + 40;
                            let _ = std::process::Command::new(exe)
                                .args([
                                    "--tray-context-menu",
                                    tmp_path.to_str().unwrap_or(""),
                                    &item_clone.bus,
                                    &menu_path,
                                    "250",
                                    &h.to_string(),
                                ])
                                .spawn();
                        }
                    },
                    |_| Message::TopBar(TopBarMessage::Noop),
                );
            }
            CapsuleAction::CycleGpuTarget => {
                let gpus = &self.detected_gpus;
                if !gpus.is_empty() {
                    let current = &self.settings.hardware.gpu_selected_id;
                    let next_idx = gpus
                        .iter()
                        .position(|g| &g.card_id == current)
                        .map(|i| (i + 1) % gpus.len())
                        .unwrap_or(0);
                    self.settings.hardware.gpu_selected_id = gpus[next_idx].card_id.clone();
                    let _ = self.settings.save();
                    eprintln!(
                        "[bar] right-click GPU: switched to {}",
                        self.settings.hardware.gpu_selected_id
                    );
                    return Command::done(Message::TickHardware);
                }
            }
        }
        Command::none()
    }

    pub fn spawn_standalone(&mut self, target: OverlayTarget) {
        self.kill_standalone();
        moonbeauty::libraries::process::prune_mbs_tmp();
        let exe = resolve_exe();
        let tag = target.as_arg();
        let log_path = moonbeauty::libraries::process::mbs_unique_tmp("mbs-standalone", "log");
        let stderr_file = moonbeauty::libraries::process::private_create_new(&log_path).ok();
        let stdout_file = stderr_file.as_ref().and_then(|f| f.try_clone().ok());

        let mut cmd = std::process::Command::new(exe);
        if matches!(target, OverlayTarget::Lockscreen) {
            // Lockscreen requires the coordinator (--lockscreen), which
            // spawns per-output --lockscreen-instance children connected to
            // its socket. Using --overlay lockscreen would omit the coordinator.
            cmd.arg("--lockscreen");
        } else {
            cmd.arg("--overlay");
            cmd.arg(tag.as_ref());
        }
        // The bar's MBS_OUTPUT is the monitor it started on; a fresh overlay
        // child should open where the user is looking instead.
        if let Some(name) = focused_output_name() {
            cmd.env("MBS_OUTPUT", name);
        }
        if let Some(sf) = stderr_file {
            cmd.stderr(sf);
        }
        if let Some(of) = stdout_file {
            cmd.stdout(of);
        }

        match cmd.spawn() {
            Ok(c) => {
                crate::dbg_log!(
                    "[ipc] spawned {:?} pid={} (log: {})",
                    target,
                    c.id(),
                    log_path.display()
                );
                self.standalone_child = Some((target, c));
            }
            Err(e) => eprintln!("[ipc] spawn {:?} failed: {e}", target),
        }
    }
}
