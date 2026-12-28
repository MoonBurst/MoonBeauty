use super::*;

/// Transparent, fully-sized filler used while a surface is closing or
/// when a slot has nothing to render.
fn blank<'a>() -> Element<'a, Message> {
    container(iced::widget::Space::new())
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

impl MoonBeautyApp {
    fn build_notifs_view(&self) -> Element<'_, Message> {
        let is_right_corner = self.settings.notifications.notif_corner.contains("right");
        let is_top_corner = self.settings.notifications.notif_corner.contains("top");
        let pad_top = if is_top_corner {
            self.settings.notifications.notif_baseline_y as f32
        } else {
            0.0
        };
        let pad_bottom = if !is_top_corner {
            self.settings.notifications.notif_baseline_y as f32
        } else {
            0.0
        };
        let pad_right = if is_right_corner {
            self.settings.notifications.notif_margin_x.max(16) as f32
        } else {
            0.0
        };
        let pad_left = if !is_right_corner {
            self.settings.notifications.notif_margin_x.max(16) as f32
        } else {
            0.0
        };
        container(
            self.notifs
                .view_toasts(&self.theme, &self.settings)
                .map(Message::Notif),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(if is_right_corner {
            iced::alignment::Horizontal::Right
        } else {
            iced::alignment::Horizontal::Left
        })
        .align_y(if is_top_corner {
            iced::alignment::Vertical::Top
        } else {
            iced::alignment::Vertical::Bottom
        })
        .padding(Padding {
            top: pad_top,
            right: pad_right,
            bottom: pad_bottom,
            left: pad_left,
        })
        .style(|_t| iced::widget::container::Style {
            background: None,
            ..Default::default()
        })
        .into()
    }

    fn build_in_bar_tooltip_view(&self) -> Element<'_, Message> {
        match &self.in_bar_tooltip {
            Some(InBarTooltip::Weather(app)) => app.view().map(Message::InBarWeatherTip),
            Some(InBarTooltip::System(app)) => app.view().map(Message::InBarSysTip),
            Some(InBarTooltip::Info(app)) => app.view().map(Message::InBarInfoTip),
            None => blank(),
        }
    }

    pub fn view_window(&self, id: iced::window::Id) -> Element<'_, Message> {
        if self.tooltip_window_id == Some(id) || self.closing_tooltip_id == Some(id) {
            return self.build_in_bar_tooltip_view();
        }
        if self.notif_window_id == Some(id) {
            return self.build_notifs_view();
        }
        if self.closing_notif_id == Some(id) || self.overlays.is_closing(id) {
            return blank();
        }
        if self.overlays.is_window(id) {
            if let Some(overlay) = self.build_overlay_element() {
                return overlay;
            }
            return blank();
        }
        if !self.is_standalone && !self.is_notif_surface {
            return TopBar::view(
                &self.settings,
                &self.bar_theme,
                &self.telemetry,
                self.tray_expanded,
                &self.tray_items,
                self.tray_anim_width,
                self.bar_shift.0,
            )
            .map(Message::TopBar);
        }
        self.view()
    }

    fn build_overlay_element(&self) -> Option<Element<'_, Message>> {
        // Overlay type follows the card size; the bar and notifications keep
        // the base theme so their text never changes with the overlay setting.
        let overlay_theme = &self.overlay_theme;
        match self.overlays.target() {
            Some(OverlayTarget::Launcher) => Some(
                self.launcher
                    .view(overlay_theme, &self.settings)
                    .map(Message::Launcher),
            ),
            Some(OverlayTarget::Calc) => Some(
                self.calc
                    .view(overlay_theme, &self.settings)
                    .map(Message::Calc),
            ),
            Some(OverlayTarget::Calendar) => Some(
                self.calendar
                    .view(overlay_theme, &self.settings)
                    .map(Message::Calendar),
            ),
            Some(OverlayTarget::Clipboard) => Some(
                self.clipboard
                    .view(overlay_theme, &self.settings)
                    .map(Message::Clipboard),
            ),
            Some(OverlayTarget::Notes) => Some(
                self.notes
                    .view(overlay_theme, &self.settings)
                    .map(Message::Notes),
            ),
            Some(OverlayTarget::Pass) => Some(
                self.pass
                    .view(overlay_theme, &self.settings)
                    .map(Message::Pass),
            ),
            Some(OverlayTarget::Power) => Some(
                self.power
                    .view(overlay_theme, &self.settings)
                    .map(Message::Power),
            ),
            Some(OverlayTarget::Todo) => Some(
                self.todo
                    .view(overlay_theme, &self.settings)
                    .map(Message::Todo),
            ),
            Some(OverlayTarget::Reminders) => Some(
                self.reminders
                    .view(overlay_theme, &self.settings)
                    .map(Message::Reminders),
            ),
            Some(OverlayTarget::Dictionary) => Some(
                self.dict
                    .view(overlay_theme, &self.settings)
                    .map(Message::Dict),
            ),
            Some(OverlayTarget::Unicode) => Some(
                self.unicode
                    .view(overlay_theme, &self.settings)
                    .map(Message::Unicode),
            ),
            Some(OverlayTarget::Amogus) => Some(
                self.amogus
                    .view(overlay_theme, &self.settings)
                    .map(Message::Amogus),
            ),
            Some(OverlayTarget::Rng) => Some(
                self.rng
                    .view(overlay_theme, &self.settings)
                    .map(Message::Rng),
            ),
            Some(OverlayTarget::Email) => Some(
                self.email
                    .view(overlay_theme, &self.settings)
                    .map(Message::Email),
            ),
            Some(OverlayTarget::NotificationsHistory) => Some(
                self.notifs
                    .view_history(overlay_theme, &self.settings)
                    .map(Message::Notif),
            ),
            Some(OverlayTarget::Settings) => Some(
                self.settings_ui
                    .view(&self.settings, &self.telemetry, overlay_theme)
                    .map(Message::Settings),
            ),
            Some(OverlayTarget::Unified) => Some(
                self.unified_editor
                    .view(&self.settings, overlay_theme)
                    .map(Message::UnifiedEditor),
            ),
            Some(OverlayTarget::Custom(_)) => Some(
                self.custom_overlay
                    .view(overlay_theme, &self.settings)
                    .map(Message::CustomOverlay),
            ),
            Some(OverlayTarget::CustomEditor) => Some(
                self.custom_editor
                    .view(&self.settings, overlay_theme)
                    .map(Message::CustomEditor),
            ),
            Some(OverlayTarget::Lockscreen) => {
                Some(self.lockscreen.view(&self.theme).map(Message::Lock))
            }
            Some(OverlayTarget::Annotator) => Some(self.annotator.view().map(Message::Annotator)),
            None => None,
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        if self.is_notif_surface {
            return self.build_notifs_view();
        }

        let overlay_element = self.build_overlay_element();

        if self.is_standalone {
            if let Some(overlay) = overlay_element {
                return Stack::new()
                    .push(overlay)
                    .push(self.build_notifs_view())
                    .into();
            } else {
                eprintln!("[FATAL-EXIT] is_standalone=true but overlay_element=None");
                eprintln!("[FATAL-EXIT] active_overlay = {:?}", self.overlays.target());
                eprintln!("[FATAL-EXIT] is_notif_surface = {}", self.is_notif_surface);
                std::process::exit(0);
            }
        }

        let bar_view = TopBar::view(
            &self.settings,
            &self.bar_theme,
            &self.telemetry,
            self.tray_expanded,
            &self.tray_items,
            self.tray_anim_width,
            self.bar_shift.0,
        )
        .map(Message::TopBar);

        let base_content: Element<'_, Message> = bar_view;

        if let Some(overlay) = overlay_element {
            Stack::new().push(base_content).push(overlay).into()
        } else {
            base_content
        }
    }
}
