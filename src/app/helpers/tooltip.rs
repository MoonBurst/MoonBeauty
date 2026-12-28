use super::*;

impl MoonBeautyApp {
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
            shape: spec.shape,
            drop_ms: self.settings.tooltip.tooltip_drop_ms as f32,
            expand_ms: self.settings.tooltip.tooltip_expand_ms as f32,
            pause_ms: self.settings.tooltip.tooltip_pause_ms as f32,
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
        // Bar coordinates of the surface's left edge. A centred panel is
        // clamped to the output exactly like its layer margin, so a dropdown
        // on the last module still lines its hit boxes up with the bar.
        let surface_left = if spec.shape.centered() {
            (spec.cx as f32 - surface_w * 0.5).clamp(0.0, (spec.sw as f32 - surface_w).max(0.0))
        } else {
            let origin = if spec.grow_right {
                0.0
            } else {
                surface_w - spec.cap_w
            };
            spec.cx as f32 - spec.cap_w * 0.5 - origin
        };
        let sw = moonbeauty::bar::tooltip_spawn::get_screen_width_for(spec.output.as_deref());
        let mut hits = Vec::new();
        // The dropdown's top strip covers the capsule's box. A tall module
        // covers both rows, so compare vertical overlap instead of row ids.
        let target_top = crate::bar::geometry::capsule_box_top_for(&self.settings, id);
        let target_bottom =
            target_top + crate::bar::geometry::capsule_box_height_for(&self.settings, id);
        for row in [
            &self.settings.modules.bar_left,
            &self.settings.modules.bar_center,
            &self.settings.modules.bar_right,
            &self.settings.modules.bar_bottom,
        ] {
            for other in row {
                if other == id || !self.settings.capsule_enabled(other) {
                    continue;
                }
                let other_top = crate::bar::geometry::capsule_box_top_for(&self.settings, other);
                let other_bottom =
                    other_top + crate::bar::geometry::capsule_box_height_for(&self.settings, other);
                if other_top >= target_bottom - 0.5 || other_bottom <= target_top + 0.5 {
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
        // While Settings is open the box is a live size preview, so follow
        // the new body size too. Otherwise keep the height it opened with.
        let live_edit = matches!(self.overlays.target(), Some(OverlayTarget::Settings));
        let (anchor, margin) = moonbeauty::overlays::tooltip_common::layer_anchor_and_margin_for(
            spec.cap_w,
            spec.cx,
            spec.sw as i32,
            spec.grow_right,
            spec.surface_w as f32,
            spec.shape.centered(),
            spec.cap_top,
        );
        // Only the width follows the module; the height stays as it opened,
        // except while Settings is open and the size is being edited live.
        let size = if live_edit {
            (spec.surface_w, spec.cap_h.ceil() as u32 + spec.height)
        } else {
            (spec.surface_w, place.size.1)
        };
        if !live_edit && anchor == place.anchor && margin == place.margin && size == place.size {
            return Command::none();
        }
        let cfg = self.tooltip_config(&place.id, &spec);
        // Give the dropdown the new numbers before the surface moves, so the
        // frame it draws after the move already has the capsule in place.
        match self.in_bar_tooltip.as_mut() {
            Some(InBarTooltip::Weather(app)) if live_edit => app.shell.set_live_size(&cfg),
            Some(InBarTooltip::System(app)) if live_edit => app.shell.set_live_size(&cfg),
            Some(InBarTooltip::Info(app)) if live_edit => app.shell.set_live_size(&cfg),
            Some(InBarTooltip::Weather(app)) => app.shell.set_geometry(&cfg),
            Some(InBarTooltip::System(app)) => app.shell.set_geometry(&cfg),
            Some(InBarTooltip::Info(app)) => app.shell.set_geometry(&cfg),
            None => {}
        }
        if anchor == place.anchor && margin == place.margin && size == place.size {
            // Live size edit only refreshed the dropdown's own numbers.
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
            cmds.push(Command::done(Message::MoveNotifLayer(place.window, margin)));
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
                crate::dbg_log!("[tooltip] Already open in-bar; toggling (animate)");
                // This press is about the dropdown on screen, so any hand-over
                // that was waiting for it to finish is called off.
                self.pending_tooltip = None;
                return self.dismiss_in_bar_tooltip().unwrap_or_else(Command::none);
            }
            // Another capsule: let the dropdown on screen retract first, then
            // open this one from its own capsule, so the two never overlap.
            crate::dbg_log!("[tooltip] {:?} open; handing over to {:?}", current, id);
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
            spec.cap_w,
            spec.cx,
            spec.sw as i32,
            spec.grow_right,
            spec.surface_w as f32,
            spec.shape.centered(),
            spec.cap_top,
        );
        let (tip_state, init_cmd) = match spec.program {
            moonbeauty::bar::capsules::TooltipProgram::Weather => {
                let (app, cmd) = moonbeauty::bar::weather::tooltip::App::new_in_bar(&cfg);
                (
                    InBarTooltip::Weather(Box::new(app)),
                    cmd.map(Message::InBarWeatherTip),
                )
            }
            moonbeauty::bar::capsules::TooltipProgram::Info => {
                let (app, cmd) = moonbeauty::overlays::info_tooltip::App::new_in_bar(&cfg);
                (
                    InBarTooltip::Info(Box::new(app)),
                    cmd.map(Message::InBarInfoTip),
                )
            }
            moonbeauty::bar::capsules::TooltipProgram::System => {
                let (app, cmd) = moonbeauty::overlays::system_tooltip::App::new_in_bar(&cfg);
                (
                    InBarTooltip::System(Box::new(app)),
                    cmd.map(Message::InBarSysTip),
                )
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
            keyboard_interactivity: iced_layershell::reexport::KeyboardInteractivity::Exclusive,
            output_option: match &spec.output {
                Some(name) => iced_layershell::reexport::OutputOption::TargetScreen(name.clone()),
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
        let ov_close = if self.overlays.window().is_some()
            && !matches!(self.overlays.target(), Some(OverlayTarget::Settings))
        {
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
}
