use super::*;

impl MoonBeautyApp {
    pub fn close_tray(&mut self) {
        eprintln!(
            "[close-tray] invoked: expanded={} width={:.1} target_set={} (settings.tray_width)",
            self.tray_expanded, self.tray_anim_width, self.settings.tray_width
        );
        if self.tray_expanded {
            self.tray_expanded = false;
            self.tray_anim_start_width = self.tray_anim_width;
            self.tray_anim_started_at = std::time::Instant::now();
            self.tray_target_width = self.settings.tray_width as f32;
            self.tray_anim_duration_ms = 180;
        }
    }

    pub fn kill_standalone(&mut self) {
        if let Some((target, mut child)) = self.standalone_child.take() {
            // For lockscreen, SIGKILL bypasses the coordinator's clean exit,
            // leaving orphan --lockscreen-instance children holding dead sockets.
            if matches!(target, OverlayTarget::Lockscreen) {
                let _ = std::process::Command::new("pkill")
                    .args([
                        "-KILL",
                        "-f",
                        "--",
                        "(^|/)(moonbeauty) --lockscreen-instance( .*)?$",
                    ])
                    .status();
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Animate the open in-bar tooltip away; `None` when none is open.
    pub(crate) fn dismiss_in_bar_tooltip(&mut self) -> Option<Command<Message>> {
        let tip = self.in_bar_tooltip.as_mut()?;
        Some(match tip {
            InBarTooltip::Weather(app) => app
                .update(moonbeauty::bar::weather::tooltip::Message::Dismiss)
                .map(Message::InBarWeatherTip),
            InBarTooltip::System(app) => app
                .update(moonbeauty::overlays::system_tooltip::Message::Dismiss)
                .map(Message::InBarSysTip),
            InBarTooltip::Info(app) => app
                .update(moonbeauty::overlays::info_tooltip::Message::Dismiss)
                .map(Message::InBarInfoTip),
        })
    }

    pub(crate) fn dismiss_tooltip_child(&mut self) -> Command<Message> {
        self.in_bar_tooltip = None;
        self.tooltip_placement = None;
        // Tearing a dropdown down by other means (an overlay, a right-click)
        // also drops a hand-over that was waiting for it to finish.
        self.pending_tooltip = None;
        if let Some(wid) = self.tooltip_window_id.take() {
            self.closing_tooltip_id = Some(wid);
            return Command::done(Message::CloseNotifLayer(wid));
        }
        Command::none()
    }

    /// Everything the dropdown layer needs, measured from the same capsule
    /// spec the bar draws with. Used when the dropdown opens and again every
    /// time the bar re-lays-out.
    pub(crate) fn tooltip_config(
        &self,
        id: &str,
        spec: &moonbeauty::bar::capsules::TooltipSpec,
    ) -> moonbeauty::overlays::tooltip_common::InBarTooltipConfig {
        moonbeauty::overlays::tooltip_common::InBarTooltipConfig {
            id: id.to_string(),
            w: spec.width,
            h: spec.height,
            cx: spec.cx,
            sw: spec.sw,
            cap_w: spec.cap_w,
            grow_right: spec.grow_right,
            slant_l: spec.slant_l,
            slant_r: spec.slant_r,
            is_keystone: spec.is_keystone,
            drop_ms: self.settings.tooltip_drop_ms as f32,
            expand_ms: self.settings.tooltip_expand_ms as f32,
            pause_ms: self.settings.tooltip_pause_ms as f32,
            bar_hits: self.bar_hits_in_tooltip(id, spec),
            cap_h: spec.cap_h,
            surface_w: spec.surface_w as f32,
        }
    }

    /// The bar modules an open dropdown's surface covers, in surface pixels.
    ///
    /// The dropdown is drawn as a layer surface over the bar row, as wide as
    /// its body is ever going to be, so its top strip sits in front of every
    /// module within that span. Recording those boxes lets a press on the strip
    /// go to the module under the pointer instead of dismissing the dropdown.
    fn bar_hits_in_tooltip(
        &self,
        id: &str,
        spec: &moonbeauty::bar::capsules::TooltipSpec,
    ) -> Vec<moonbeauty::overlays::tooltip_common::BarHit> {
        let surface_w = spec.surface_w as f32;
        let origin = if spec.is_keystone {
            (surface_w - spec.cap_w) * 0.5
        } else if spec.grow_right {
            0.0
        } else {
            surface_w - spec.cap_w
        };
        // Bar coordinates of the surface's left edge.
        let surface_left = spec.cx as f32 - spec.cap_w * 0.5 - origin;
        let sw = moonbeauty::bar::tooltip_spawn::get_screen_width_for(spec.output.as_deref());
        let mut hits = Vec::new();
        for row in [
            &self.settings.bar_left,
            &self.settings.bar_center,
            &self.settings.bar_right,
        ] {
            for other in row {
                if other == id
                    || !self
                        .settings
                        .visible_capsules
                        .get(other)
                        .copied()
                        .unwrap_or(true)
                {
                    continue;
                }
                let cx = moonbeauty::bar::geometry::capsule_center_x(&self.settings, sw, other);
                let w = moonbeauty::bar::geometry::capsule_actual_width(other);
                let left = cx as f32 - w * 0.5 - surface_left;
                let right = left + w;
                if right > 0.5 && left < surface_w - 0.5 {
                    hits.push(moonbeauty::overlays::tooltip_common::BarHit {
                        left: left.max(0.0),
                        right: right.min(surface_w),
                        id: other.clone(),
                    });
                }
            }
        }
        hits.sort_by(|a, b| a.left.total_cmp(&b.left));
        moonbeauty::dbg_log!(
            "[tooltip-hits] id={} sw={} cap_cx={} cap_w={:.0} surface_w={:.0} surface_left={:.0} hits={:?}",
            id,
            sw,
            spec.cx,
            spec.cap_w,
            surface_w,
            surface_left,
            hits.iter()
                .map(|h| (
                    (surface_left + h.left).round() as i32,
                    (surface_left + h.right).round() as i32,
                    h.id.as_str()
                ))
                .collect::<Vec<_>>()
        );
        hits
    }

    /// Keep an open dropdown under its bar module.
    ///
    /// The bar re-lays-out on every telemetry update: a label that grows with
    /// its number ("9%" → "12%", a net rate) or the tray expanding moves every
    /// module after it. The dropdown is its own surface, placed once when it
    /// opened, so re-measure it from the bar's current geometry and move the
    /// surface when it drifted. The body's height stays as it was when it
    /// opened, so the panel does not resize under the pointer when a process
    /// list changes length.
    pub(crate) fn sync_in_bar_tooltip(&mut self) -> Command<Message> {
        let Some(place) = self.tooltip_placement.clone() else {
            return Command::none();
        };
        if self.in_bar_tooltip.is_none() || self.tooltip_window_id != Some(place.window) {
            self.tooltip_placement = None;
            return Command::none();
        }

        let cap = moonbeauty::bar::capsules::Capsule::of(&place.id);
        let spec = cap.tooltip(&self.settings, &self.theme, &self.telemetry);
        let cfg = self.tooltip_config(&place.id, &spec);
        // Give the dropdown the new numbers before the surface moves, so the
        // frame it draws after the move already has the capsule in place.
        match self.in_bar_tooltip.as_mut() {
            Some(InBarTooltip::Weather(app)) => app.shell.set_geometry(&cfg),
            Some(InBarTooltip::System(app)) => app.shell.set_geometry(&cfg),
            Some(InBarTooltip::Info(app)) => app.shell.set_geometry(&cfg),
            None => {}
        }

        let (anchor, margin) = moonbeauty::overlays::tooltip_common::layer_anchor_and_margin_for(
            &self.settings,
            spec.cap_w,
            spec.cx,
            spec.sw as i32,
            spec.grow_right,
            spec.surface_w as f32,
            spec.is_keystone,
        );
        // Only the width follows the module; the height stays as it opened.
        let size = (spec.surface_w, place.size.1);
        if anchor == place.anchor && margin == place.margin && size == place.size {
            return Command::none();
        }

        let mut cmds = Vec::new();
        if anchor != place.anchor {
            cmds.push(Command::done(Message::AnchorNotifLayer(
                place.window,
                anchor,
            )));
        }
        if margin != place.margin {
            cmds.push(Command::done(Message::MoveNotifLayer(
                place.window,
                margin,
            )));
        }
        if size != place.size {
            cmds.push(Command::done(Message::ResizeNotifSurface(
                Some(place.window),
                size.0,
                size.1,
            )));
        }
        self.tooltip_placement = Some(TooltipPlacement {
            anchor,
            margin,
            size,
            ..place
        });
        Command::batch(cmds)
    }

    /// Toggle the tooltip for `id` (bar capsule click handler):
    /// toggle-off if already open, compute placement and slant, and open
    /// the in-bar layer surface.
    pub fn toggle_tooltip(&mut self, id: &str) -> Command<Message> {
        let id = id.to_string();
        if self.in_bar_tooltip.is_some() {
            let current = self.tooltip_placement.as_ref().map(|p| p.id.clone());
            if current.as_deref() == Some(id.as_str()) {
                eprintln!("[tooltip] Already open in-bar; toggling (animate)");
                // This press is about the dropdown on screen, so any hand-over
                // that was waiting for it to finish is called off.
                self.pending_tooltip = None;
                return self.dismiss_in_bar_tooltip().unwrap_or_else(Command::none);
            }
            // Another capsule: let the dropdown on screen retract first, then
            // open this one from its own capsule, so the two never overlap.
            eprintln!("[tooltip] {:?} open; handing over to {:?}", current, id);
            self.pending_tooltip = Some(id.clone());
            let cmd = if self.in_bar_tooltip.as_ref().is_some_and(|t| t.is_closing()) {
                Command::none()
            } else {
                self.dismiss_in_bar_tooltip().unwrap_or_else(Command::none)
            };
            // The wait is for the space, not for the animation: finish the
            // retraction briskly so the hand-over feels like one gesture.
            if let Some(tip) = self.in_bar_tooltip.as_mut() {
                tip.hasten_close();
            }
            return cmd;
        }
        // One object owns the capsule's bar geometry, its dropdown program and
        // the dropdown's size/placement, so bar and tooltip can't drift apart.
        let cap = moonbeauty::bar::capsules::Capsule::of(&id);
        // The capsule measures itself against the bar's screen and reports the
        // output to place its dropdown on.
        let spec = cap.tooltip(&self.settings, &self.theme, &self.telemetry);
        let cfg = self.tooltip_config(&id, &spec);
        let (anchor, margin) = moonbeauty::overlays::tooltip_common::layer_anchor_and_margin_for(
            &self.settings,
            spec.cap_w,
            spec.cx,
            spec.sw as i32,
            spec.grow_right,
            spec.surface_w as f32,
            spec.is_keystone,
        );
        let (tip_state, init_cmd) = match spec.program {
            moonbeauty::bar::capsules::TooltipProgram::Weather => {
                let (app, cmd) = moonbeauty::bar::weather::tooltip::App::new_in_bar(&cfg);
                (InBarTooltip::Weather(app), cmd.map(Message::InBarWeatherTip))
            }
            moonbeauty::bar::capsules::TooltipProgram::Info => {
                let (app, cmd) = moonbeauty::overlays::info_tooltip::App::new_in_bar(&cfg);
                (InBarTooltip::Info(app), cmd.map(Message::InBarInfoTip))
            }
            moonbeauty::bar::capsules::TooltipProgram::System => {
                let (app, cmd) = moonbeauty::overlays::system_tooltip::App::new_in_bar(&cfg);
                (InBarTooltip::System(app), cmd.map(Message::InBarSysTip))
            }
        };
        let win_id = iced::window::Id::unique();
        let ns = format!("mbs-inbar-tip-{}", id);
        let surface_h = spec.cap_h.ceil() as u32 + spec.height;
        let layer_settings = iced_layershell::reexport::NewLayerShellSettings {
            // The surface holds the capsule's own box and the dropdown body.
            size: Some((spec.surface_w, surface_h)),
            layer: iced_layershell::reexport::Layer::Overlay,
            anchor,
            exclusive_zone: Some(-1),
            margin: Some(margin),
            keyboard_interactivity:
                iced_layershell::reexport::KeyboardInteractivity::Exclusive,
            output_option: match &spec.output {
                Some(name) => {
                    iced_layershell::reexport::OutputOption::TargetScreen(name.clone())
                }
                None => iced_layershell::reexport::OutputOption::None,
            },
            events_transparent: false,
            namespace: Some(ns),
        };
        self.in_bar_tooltip = Some(tip_state);
        self.tooltip_window_id = Some(win_id);
        // Remembered so the bar can be checked against it while the dropdown
        // is open and the surface moved if the module drifted.
        self.tooltip_placement = Some(TooltipPlacement {
            id: id.clone(),
            window: win_id,
            anchor,
            margin,
            size: (spec.surface_w, surface_h),
        });
        let ov_close = if self.overlay_window_id.is_some() {
            self.close_in_process_overlay()
        } else {
            Command::none()
        };
        Command::batch([
            ov_close,
            Command::done(Message::OpenNotifLayer(win_id, layer_settings)),
            init_cmd,
        ])
    }

    /// Handle a bar capsule action (bar-side click handler dispatch).
    pub fn handle_capsule_action(&mut self, act: CapsuleAction) -> Command<Message> {
        match act {
            CapsuleAction::OpenOverlay(id) => {
                eprintln!("[topbar-action] OpenOverlay: id = {:?}", id);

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
                        self.active_overlay = Some(target);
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
                eprintln!("[topbar] CancelTooltip: {}", id);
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
                    let current = &self.settings.gpu_selected_id;
                    let next_idx = gpus
                        .iter()
                        .position(|g| &g.card_id == current)
                        .map(|i| (i + 1) % gpus.len())
                        .unwrap_or(0);
                    self.settings.gpu_selected_id = gpus[next_idx].card_id.clone();
                    let _ = self.settings.save();
                    eprintln!(
                        "[bar] right-click GPU: switched to {}",
                        self.settings.gpu_selected_id
                    );
                    return Command::done(Message::TickHardware);
                }
            }
        }
        Command::none()
    }

    pub fn spawn_standalone(&mut self, target: OverlayTarget) {
        self.kill_standalone();
        moonbeauty::libraries::process::prune_standalone_logs();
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
        if let Some(sf) = stderr_file {
            cmd.stderr(sf);
        }
        if let Some(of) = stdout_file {
            cmd.stdout(of);
        }

        match cmd.spawn() {
            Ok(c) => {
                eprintln!(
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

    pub fn compute_toast_rects(&self) -> Vec<(i32, i32, i32, i32)> {
        let s = &self.settings;
        let is_right = s.notif_corner.contains("right");
        let is_top = s.notif_corner.contains("top");

        let card_w = s.notif_card_width as i32;
        let card_h = s.notif_card_height as i32;
        let margin_x = s.notif_margin_x.max(16);
        let baseline = s.notif_baseline_y;
        let surface_w = (s.notif_card_width as i32 + 2 * s.notif_margin_x + 100).max(200);

        let pad_top = if is_top { baseline } else { 0 };
        let pad_left = if is_right { 0 } else { margin_x };
        let pad_right = if is_right { margin_x } else { 0 };

        let peek = s.notif_stack_overlap.abs().max(4);
        let drop_dist = s.notif_drop_distance_px as i32;
        let fixed_base = drop_dist + 4 * peek;

        let x_surface = if is_right {
            surface_w - pad_right - card_w
        } else {
            pad_left
        };

        let n = self.notifs.active_toasts.len();
        let mut rects = Vec::with_capacity(n);
        for i in 0..n {
            let y_surface = pad_top + fixed_base - (i as i32) * peek;
            rects.push((x_surface, y_surface, card_w, card_h));
        }
        rects
    }
}

/// Run a standalone-overlay copy to completion, then exit the process.
/// On runtime creation failure, logs a diagnostic and exits anyway so
/// the overlay still closes.
pub(crate) fn run_then_exit<F>(future: F) -> !
where
    F: std::future::Future<Output = ()>,
{
    match tokio::runtime::Runtime::new() {
        Ok(rt) => rt.block_on(future),
        Err(e) => eprintln!(
            "[standalone-copy] failed to create tokio runtime: {e} \
             (copy skipped, exiting anyway)"
        ),
    }
    std::process::exit(0)
}

impl MoonBeautyApp {
    pub fn build_notif_layer_settings(&self) -> iced_layershell::reexport::NewLayerShellSettings {
        use iced_layershell::reexport::{
            Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption,
        };
        let corner = &self.settings.notif_corner;
        let is_top = corner.contains("top");
        let is_right = corner.contains("right");
        let anchor = match (is_top, is_right) {
            (true, true) => Anchor::Top | Anchor::Right,
            (true, false) => Anchor::Top | Anchor::Left,
            (false, true) => Anchor::Bottom | Anchor::Right,
            (false, false) => Anchor::Bottom | Anchor::Left,
        };
        let target = self.settings.notif_screen_name.trim();
        let output_option =
            if !target.is_empty() && target != "Auto" && target != "Auto (Primary)" {
                OutputOption::TargetScreen(target.to_string())
            } else if let Some(primary) = moonbeauty::bar::tooltip_spawn::resolve_primary_output()
            {
                OutputOption::TargetScreen(primary)
            } else {
                OutputOption::None
            };
        NewLayerShellSettings {
            size: Some((1, 1)),
            exclusive_zone: Some(-1),
            anchor,
            layer: Layer::Overlay,
            margin: None,
            keyboard_interactivity: KeyboardInteractivity::None,
            output_option,
            events_transparent: false,
            namespace: Some("mbs-notif-surface".to_string()),
        }
    }

    pub(crate) fn recreate_notif_layer(&mut self) -> Command<Message> {
        let mut cmds = Vec::new();
        if let Some(old_id) = self.notif_window_id.take() {
            self.closing_notif_id = Some(old_id);
            cmds.push(Command::done(Message::CloseNotifLayer(old_id)));
        }
        let new_id = iced::window::Id::unique();
        self.notif_window_id = Some(new_id);
        self.notif_surface_size = (1, 1);
        self.last_toast_count = 0;
        cmds.push(Command::done(Message::OpenNotifLayer(
            new_id,
            self.build_notif_layer_settings(),
        )));
        Command::batch(cmds)
    }

    pub(crate) fn reset_overlay_state(&mut self) {
        self.launcher = AppLauncher::new_empty();
        self.clipboard = ClipboardOverlay::new();
        self.email = EmailOverlay::empty();
        self.pass = PassOverlay::empty();
        self.dict = DictionaryOverlay::empty();
        self.notes = NotesOverlay::empty();
        self.todo = TodoOverlay::empty();
        self.calendar = CalendarOverlay::empty();
        self.reminders = RemindersOverlay::empty();
        self.settings_ui = SettingsOverlay::empty();
        self.unified_editor = UnifiedEditorOverlay::empty();
        self.annotator = AnnotatorOverlay::new();
        self.custom_overlay = CustomModuleOverlay::empty();
        self.custom_editor = CustomEditorOverlay::empty();
        #[cfg(target_os = "linux")]
        #[allow(unsafe_code)]
        unsafe {
            libc::malloc_trim(0);
        }
    }

    pub(crate) fn overlay_surface_size(&self, target: &OverlayTarget) -> (u32, u32) {
        overlay_surface_size_for(target, &self.settings)
    }

    pub(crate) fn build_overlay_init_cmd(&mut self, target: &OverlayTarget) -> Command<Message> {
        match target {
            OverlayTarget::Launcher => {
                self.launcher = AppLauncher::new();
                after_layout(
                    iced::widget::operation::focus("launcher_search").map(Message::Launcher),
                    Message::Launcher(LauncherMessage::Refocus),
                )
            }
            OverlayTarget::Calc => {
                self.calc = if let Ok(expr) = std::env::var("MBS_CALC_EXPR") {
                    CalculatorOverlay::new_with_input(&expr)
                } else {
                    CalculatorOverlay::new()
                };
                after_layout(
                    iced::widget::operation::focus(moonbeauty::overlays::calc::CALC_INPUT_ID)
                        .map(Message::Calc),
                    Message::Calc(CalcMessage::Refocus),
                )
            }
            OverlayTarget::Calendar => {
                self.calendar = CalendarOverlay::new();
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::calendar::CALENDAR_TITLE_ID,
                    )
                    .map(Message::Calendar),
                    Message::Calendar(CalendarMessage::Refocus),
                )
            }
            OverlayTarget::Pass => {
                self.pass = PassOverlay::new();
                after_layout(
                    iced::widget::operation::focus(moonbeauty::overlays::pass::PASS_SEARCH_ID)
                        .map(Message::Pass),
                    Message::Pass(PassMessage::Refocus),
                )
            }
            OverlayTarget::Dictionary => {
                self.dict = DictionaryOverlay::new();
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::dictionary::DICT_SEARCH_ID,
                    )
                    .map(Message::Dict),
                    Message::Dict(DictMessage::Refocus),
                )
            }
            OverlayTarget::Clipboard => {
                self.clipboard = ClipboardOverlay::new();
                Command::perform(ClipboardOverlay::reload(), |entries| {
                    Message::Clipboard(ClipboardMessage::Reloaded(entries))
                })
            }
            OverlayTarget::Notes => {
                self.notes = NotesOverlay::new();
                after_layout(
                    iced::widget::operation::focus(moonbeauty::overlays::notes::NOTES_INPUT_ID)
                        .map(Message::Notes),
                    Message::Notes(NotesMessage::Refocus),
                )
            }
            OverlayTarget::Todo => {
                self.todo = TodoOverlay::new();
                after_layout(
                    iced::widget::operation::focus(moonbeauty::overlays::todo::TODO_INPUT_ID)
                        .map(Message::Todo),
                    Message::Todo(TodoMessage::Refocus),
                )
            }
            OverlayTarget::Unicode => {
                self.unicode = UnicodeOverlay::new();
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::unicode::UNICODE_INPUT_ID,
                    )
                    .map(Message::Unicode),
                    Message::Unicode(UnicodeMessage::Refocus),
                )
            }
            OverlayTarget::Unified => {
                self.unified_editor = UnifiedEditorOverlay::new(&self.settings);
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::unified_editor::UNIFIED_NAME_ID,
                    )
                    .map(Message::UnifiedEditor),
                    Message::UnifiedEditor(UnifiedEditorMessage::Refocus),
                )
            }
            OverlayTarget::CustomEditor => {
                self.custom_editor = CustomEditorOverlay::new(&self.settings);
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::custom_editor::CUSTOM_EDITOR_NAME_ID,
                    )
                    .map(Message::CustomEditor),
                    Message::CustomEditor(CustomEditorMessage::Refocus),
                )
            }
            OverlayTarget::Custom(id) => {
                self.custom_overlay = CustomModuleOverlay::new(id, &self.settings);
                let mut cmds = Vec::new();
                if self.custom_overlay.has_input() {
                    cmds.push(after_layout(
                        iced::widget::operation::focus(
                            moonbeauty::overlays::custom_overlay::CUSTOM_OVERLAY_INPUT_ID,
                        )
                        .map(Message::CustomOverlay),
                        Message::CustomOverlay(CustomOverlayMessage::Refocus),
                    ));
                }
                if let Some(def) = self.settings.custom_module(id).cloned() {
                    cmds.push(Command::perform(
                        moonbeauty::libraries::backend::custom::load_custom_overlay_data(def),
                        |(body, items, err)| {
                            Message::CustomOverlay(CustomOverlayMessage::Loaded { body, items, err })
                        },
                    ));
                }
                Command::batch(cmds)
            }
            OverlayTarget::Email => {
                self.email = EmailOverlay::new();
                Command::batch([
                    Command::done(Message::Email(EmailMessage::SetLoading)),
                    Command::perform(
                        async {
                            moonbeauty::libraries::backend::email::client::fetch_folder_list().await
                        },
                        |res| match res {
                            Ok(folders) => Message::Email(EmailMessage::FoldersLoaded(folders)),
                            Err(_) => Message::Email(EmailMessage::SyncDone),
                        },
                    ),
                    Command::perform(
                        async {
                            moonbeauty::libraries::backend::email::client::load_envelopes_cached(
                                "INBOX",
                            )
                        },
                        |envs| {
                            Message::Email(EmailMessage::EnvelopesLoaded(
                                "INBOX".to_string(),
                                envs,
                            ))
                        },
                    ),
                ])
            }
            OverlayTarget::Reminders => {
                self.reminders = RemindersOverlay::new();
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::reminders::REMINDER_TASK_ID,
                    )
                    .map(Message::Reminders),
                    Message::Reminders(ReminderMessage::InitialFocus),
                )
            }
            OverlayTarget::NotificationsHistory => {
                self.notifs.sync_history_from_disk_if_changed();
                if self.notifs.selected_history_id.is_none() {
                    self.notifs.selected_history_id = self.notifs.history.first().map(|t| t.id);
                }
                after_layout(
                    iced::widget::operation::scroll_to(
                        iced::widget::Id::new("history_list"),
                        iced::widget::scrollable::AbsoluteOffset {
                            x: 0.0,
                            y: f32::MAX,
                        },
                    ),
                    Message::Notif(NotifMessage::HistoryScrollTo(f32::MAX)),
                )
            }
            OverlayTarget::Settings => {
                self.settings_ui = SettingsOverlay::new(&self.settings);
                Command::none()
            }
            OverlayTarget::Power => {
                self.power = PowerOverlay::new();
                Command::none()
            }
            OverlayTarget::Web => {
                self.web = WebSearchOverlay::new();
                Command::none()
            }
            OverlayTarget::Amogus => {
                self.amogus = AmogusOverlay::new();
                Command::none()
            }
            OverlayTarget::Rng => {
                self.rng = RngOverlay::new();
                Command::none()
            }
            OverlayTarget::Annotator | OverlayTarget::Lockscreen => Command::none(),
        }
    }

    pub(crate) fn open_in_process_overlay(&mut self, target: OverlayTarget) -> Command<Message> {
        if matches!(target, OverlayTarget::Lockscreen) {
            return self.start_lockscreen_service();
        }
        let tip_cmd = self.dismiss_tooltip_child();
        if !matches!(target, OverlayTarget::Annotator) {
            self.reset_overlay_state();
        }
        let init_cmd = self.build_overlay_init_cmd(&target);
        self.active_overlay = Some(target.clone());
        let mut cmds = vec![tip_cmd, init_cmd];
        let (surf_w, surf_h) = self.overlay_surface_size(&target);
        if self.overlay_window_id.is_none() {
            use iced_layershell::reexport::{
                Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption,
            };
            let wid = iced::window::Id::unique();
            self.overlay_window_id = Some(wid);
            let layer_settings = NewLayerShellSettings {
                size: Some((surf_w, surf_h)),
                exclusive_zone: Some(-1),
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                layer: Layer::Overlay,
                margin: None,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                output_option: OutputOption::None,
                events_transparent: false,
                namespace: Some(format!("mbs-overlay-{}", target.as_arg())),
            };
            cmds.push(Command::done(Message::OpenNotifLayer(wid, layer_settings)));
        } else if let Some(wid) = self.overlay_window_id {
            cmds.push(Command::done(Message::ResizeNotifSurface(Some(wid), surf_w, surf_h)));
        }
        Command::batch(cmds)
    }

    pub(crate) fn close_in_process_overlay(&mut self) -> Command<Message> {
        if matches!(
            self.active_overlay,
            Some(OverlayTarget::Settings | OverlayTarget::Unified | OverlayTarget::CustomEditor)
        ) {
            let _ = self.settings.save();
        }
        self.active_overlay = None;
        self.reset_overlay_state();
        if let Some(wid) = self.overlay_window_id.take() {
            self.closing_overlay_id = Some(wid);
            return Command::done(Message::CloseNotifLayer(wid));
        }
        Command::none()
    }

    pub(crate) fn close_or_exit(&mut self) -> Command<Message> {
        if self.is_standalone {
            std::process::exit(0);
        }
        self.close_in_process_overlay()
    }

    pub(crate) fn run_and_close_or_exit(
        &mut self,
        future: impl std::future::Future<Output = ()> + Send + 'static,
    ) -> Command<Message> {
        if self.is_standalone {
            run_then_exit(future);
        }
        let close_cmd = self.close_in_process_overlay();
        Command::batch([close_cmd, Command::perform(future, |_| Message::Noop)])
    }

    pub(crate) fn sync_active_custom_streams(&self) {
        let active_streams: Vec<_> = self
            .settings
            .custom_modules
            .iter()
            .filter(|m| self.settings.is_capsule_active(&m.id))
            .cloned()
            .collect();
        moonbeauty::libraries::backend::custom::sync_stream_workers(&active_streams);
    }

    pub(crate) fn toggle_in_process_overlay(&mut self, target: OverlayTarget) -> Command<Message> {
        if self.active_overlay.as_ref() == Some(&target) && self.overlay_window_id.is_some() {
            self.close_in_process_overlay()
        } else {
            self.open_in_process_overlay(target)
        }
    }
}

/// Run `cmd`, then dispatch `late` once the new layer surface has been
/// mapped (~100 ms). Iced clears focus on map, so a focus request issued
/// during init would otherwise be lost.
fn after_layout(cmd: Command<Message>, late: Message) -> Command<Message> {
    Command::batch([
        cmd,
        Command::perform(
            async {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            },
            move |_| late.clone(),
        ),
    ])
}

/// Fixed layer-surface size for an overlay target.
///
/// Shared by in-process overlays and standalone `--overlay` children so a
/// target keeps the same size whichever path launched it.
pub(crate) fn overlay_surface_size_for(
    target: &OverlayTarget,
    settings: &ShellSettings,
) -> (u32, u32) {
    let (w, h) = match target {
        // The annotator and the lock screen are separate surfaces with their
        // own geometry, not launcher overlays.
        OverlayTarget::Annotator | OverlayTarget::Lockscreen => (1600.0, 1000.0),
        OverlayTarget::Dictionary => settings.get_window_size("dictionary", 0, 0),
        _ => settings.get_window_size(target.as_arg().as_ref(), 0, 0),
    };
    ((w.round() as u32).max(200), (h.round() as u32).max(200))
}
