use super::*;
use crate::libraries::style::{
    close_button, fill_box, flat_btn,
    shape_box::{box_cut, hex_box, hex_button},
};
use iced::widget::column;

impl SettingsOverlay {
    pub(super) fn view_notifications<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        let scale_sz = font_scaler(theme);
        let cut = box_cut(theme.scale);
        let flag_fs = scale_sz(0.5) as f32;
        if matches!(self.browse_mode, Some(BrowseMode::AvatarImage(_))) {
            if let Some(browser) = self.view_in_app_browser(settings, theme) {
                return browser;
            }
        }
        let (card_w, card_h) = settings.get_window_size("settings", 1260, 840);
        let mut pings_col = column![
            text("CUSTOM PINGS")
                .size((scale_sz(0.95)) as f32)
                .bold()
                .color(theme.success),
            row![
                text("ALL:")
                    .size((scale_sz(0.68)) as f32)
                    .bold()
                    .color(theme.text),
                text("Sound")
                    .size((scale_sz(0.68)) as f32)
                    .bold()
                    .color(theme.danger),
                text("TTS")
                    .size((scale_sz(0.68)) as f32)
                    .bold()
                    .color(theme.danger),
                text("Body")
                    .size((scale_sz(0.68)) as f32)
                    .bold()
                    .color(theme.danger),
            ]
            .spacing(6.0 * theme.scale)
            .align_y(Alignment::Center),
        ]
        .spacing(8.0 * theme.scale)
        .width(if card_w < 860.0 {
            Length::Fill
        } else {
            Length::Fixed(430.0 * theme.scale)
        });

        let mut pings_list = column![].spacing(6.0 * theme.scale);
        for (idx, p) in settings.friend_profiles.iter().enumerate() {
            let p_color = hex_to_color(&p.color);
            let is_sound = p.sound;
            let is_tts = p.tts;
            let is_read_body = p.read_body;
            let is_selected = idx == self.selected_profile;

            let flag_btn = |lbl: &'static str, active: bool, msg: SettingsMessage| {
                let fg = if active {
                    Color::BLACK
                } else {
                    Color::from_rgb8(255, 60, 60)
                };
                let bg = if active {
                    Color::from_rgb8(0, 224, 0)
                } else {
                    Color::TRANSPARENT
                };
                let bc = if active {
                    Color::from_rgb8(0, 224, 0)
                } else {
                    Color::from_rgb8(60, 60, 80)
                };
                hex_button(
                    text(lbl).size(flag_fs).bold().color(fg),
                    Some(msg),
                    bg,
                    bc,
                    1.0,
                    cut,
                    Padding::from([
                        1.5 * theme.scale,
                        (flag_fs * 0.5).max(3.0 * theme.scale),
                    ]),
                    Length::Shrink,
                )
            };
            let sound_btn = flag_btn("Sound", is_sound, SettingsMessage::ToggleProfileSound(idx));
            let tts_btn = flag_btn("TTS", is_tts, SettingsMessage::ToggleProfileTts(idx));
            let body_btn = flag_btn(
                "Body",
                is_read_body,
                SettingsMessage::ToggleProfileReadBody(idx),
            );

            let swatch = hex_box(
                text(""),
                p_color,
                Color::WHITE,
                1.0,
                cut,
                Padding::from([0.0, 0.0]),
                Length::Fixed(14.0 * theme.scale),
                Length::Fixed(14.0 * theme.scale),
            );

            let capsule_content = row![
                swatch,
                container(
                    text(p.summary.as_str())
                        .size((scale_sz(0.7)) as f32)
                        .bold()
                        .color(if is_selected {
                            theme.text
                        } else {
                            Color::from_rgb8(200, 200, 200)
                        })
                        // Names are single words more often than not, so allow
                        // breaking inside a glyph instead of clipping the tail.
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                )
                .width(Length::Fill)
                .clip(true),
                row![sound_btn, tts_btn, body_btn]
                    .spacing(3.0 * theme.scale)
                    .align_y(Alignment::Center),
            ]
            .spacing(5.0 * theme.scale)
            .align_y(Alignment::Center);

            let card_btn = hex_button(
                capsule_content,
                Some(SettingsMessage::SelectProfile(idx)),
                if is_selected {
                    Color::from_rgb8(34, 38, 50)
                } else {
                    Color::from_rgb8(18, 20, 26)
                },
                p_color,
                if is_selected { 2.0 } else { 1.5 },
                cut,
                Padding::from([3.0 * theme.scale, 6.0 * theme.scale]),
                Length::Fill,
            );

            pings_list = pings_list.push(card_btn);
        }

        let add_btn = hex_button(
            text("+ Add User / Word")
                .size((scale_sz(0.72)) as f32)
                .bold()
                .color(theme.success)
                .align_x(Alignment::Center),
            Some(SettingsMessage::AddNewProfile),
            Color::from_rgb8(15, 20, 15),
            theme.success,
            1.5,
            cut,
            Padding::from([6.0 * theme.scale, 12.0 * theme.scale]),
            Length::Fill,
        );

        pings_col = pings_col.push(
            scrollable(container(pings_list).padding(Padding {
                top: 0.0,
                right: 12.0,
                bottom: 0.0,
                left: 0.0,
            }))
            .style(overlay_scroll_style(theme))
            .height(Length::Fixed(if card_w < 860.0 {
                220.0
            } else {
                (card_h - 400.0).max(180.0)
            })),
        );
        pings_col = pings_col.push(add_btn);
        let pings_col = container(settings_card(pings_col, theme)).width(if card_w < 860.0 {
            Length::Fill
        } else {
            Length::Shrink
        });

        let notif_on = settings.notifications.notifications_enabled;
        let notif_col = if notif_on {
            theme.success
        } else {
            theme.danger
        };
        let active_pill = hex_button(
            text(if notif_on { "ON" } else { "OFF" })
                .size((scale_sz(0.7)) as f32)
                .bold()
                .color(Color::BLACK),
            Some(SettingsMessage::ToggleNotifications),
            notif_col,
            notif_col,
            1.0,
            cut,
            Padding::from([4.0 * theme.scale, 14.0 * theme.scale]),
            Length::Shrink,
        );

        let test_btn = hex_button(
            text("Test Notification")
                .size((scale_sz(0.72)) as f32)
                .bold()
                .color(theme.text),
            Some(SettingsMessage::TestNotification),
            Color::from_rgb8(20, 22, 28),
            theme.text,
            1.5,
            cut,
            Padding::from([6.0 * theme.scale, 16.0 * theme.scale]),
            Length::Shrink,
        );

        let pill_sz = scale_sz(0.65) as f32;
        let mut scr_row = row![text("Screen:")
            .size((scale_sz(0.78)) as f32)
            .bold()
            .color(theme.text)]
        .spacing(6.0 * theme.scale)
        .align_y(Alignment::Center);
        let mut screens = vec!["Auto (Primary)".to_string()];
        screens.extend(crate::bar::tooltip_spawn::cached_output_names());
        if !self.selected_screen.is_empty() && !screens.contains(&self.selected_screen) {
            screens.push(self.selected_screen.clone());
        }
        for s in screens {
            scr_row = scr_row.push(select_pill(
                s.clone(),
                self.selected_screen == s,
                pill_sz,
                [3, 8],
                theme,
                SettingsMessage::SelectNotifScreen(s),
            ));
        }

        let mut corner_row = row![text("Corner:")
            .size((scale_sz(0.78)) as f32)
            .bold()
            .color(theme.text)]
        .spacing(6.0 * theme.scale)
        .align_y(Alignment::Center);
        for (c_id, c_lbl) in [
            ("top-right", "Top-R"),
            ("top-left", "Top-L"),
            ("bottom-right", "Bot-R"),
            ("bottom-left", "Bot-L"),
        ] {
            corner_row = corner_row.push(select_pill(
                c_lbl,
                settings.notifications.notif_corner == c_id,
                pill_sz,
                [3, 8],
                theme,
                SettingsMessage::SelectNotifCorner(c_id.to_string()),
            ));
        }

        let mut shape_row = row![text("Shape:")
            .size((scale_sz(0.78)) as f32)
            .bold()
            .color(theme.text)]
        .spacing(6.0 * theme.scale)
        .align_y(Alignment::Center);
        for (s_id, s_lbl) in [
            ("round", "Round"),
            ("hex", "Hex"),
            ("slant", "Slant"),
            ("flat", "Flat"),
        ] {
            shape_row = shape_row.push(select_pill(
                s_lbl,
                settings.notifications.notif_shape == s_id,
                pill_sz,
                [3, 8],
                theme,
                SettingsMessage::SelectNotifShape(s_id.to_string()),
            ));
        }

        let col_left_sliders = column![
            slider_row!(
                "Hold Duration",
                format!("{}s", settings.notifications.notif_hold_duration_sec),
                theme,
                0.7,
                1..=20,
                settings.notifications.notif_hold_duration_sec as u32,
                |v| SettingsMessage::NotifHoldDuration(v as u64),
            ),
            slider_row!(
                "Baseline Y Offset",
                format!("{}px", settings.notifications.notif_baseline_y),
                theme,
                0.7,
                20..=800,
                settings.notifications.notif_baseline_y,
                SettingsMessage::NotifBaselineY,
            ),
            slider_row!(
                "Card Stack Overlap",
                format!("{}px", settings.notifications.notif_stack_overlap),
                theme,
                0.7,
                -100..=100,
                settings.notifications.notif_stack_overlap,
                SettingsMessage::NotifStackOverlap,
            ),
            slider_row!(
                "Notification Card Height",
                format!("{}px", settings.notifications.notif_card_height),
                theme,
                0.7,
                90..=240,
                settings.notifications.notif_card_height,
                SettingsMessage::NotifCardHeight,
            ),
            slider_row!(
                "Drop Pause",
                format!("{}ms", settings.notifications.notif_drop_pause_ms),
                theme,
                0.7,
                0..=400,
                settings.notifications.notif_drop_pause_ms,
                SettingsMessage::NotifDropPause,
            ),
            slider_row!(
                "Summary Font Size",
                format!("{}px", settings.notifications.notif_summary_size),
                theme,
                0.7,
                10..=36,
                settings.notifications.notif_summary_size as u32,
                |v| SettingsMessage::NotifSummarySize(v as u16),
            ),
        ]
        .spacing(5.0 * theme.scale)
        .width(Length::FillPortion(1));

        let col_right_sliders = column![
            slider_row!(
                "Sound Volume",
                format!("{}%", settings.notifications.notif_volume),
                theme,
                0.7,
                0..=100,
                settings.notifications.notif_volume,
                SettingsMessage::NotifVolume,
            ),
            slider_row!(
                "Margin X Offset",
                format!("{}px", settings.notifications.notif_margin_x),
                theme,
                0.7,
                0..=150,
                settings.notifications.notif_margin_x,
                SettingsMessage::NotifMarginX,
            ),
            slider_row!(
                "Notification Card Width",
                format!("{}px", settings.notifications.notif_card_width),
                theme,
                0.7,
                250..=650,
                settings.notifications.notif_card_width,
                SettingsMessage::NotifCardWidth,
            ),
            slider_row!(
                "Slide-In Time",
                format!("{}ms", settings.notifications.notif_slide_in_ms),
                theme,
                0.7,
                50..=600,
                settings.notifications.notif_slide_in_ms,
                SettingsMessage::NotifSlideIn,
            ),
            slider_row!(
                "Drop Travel Distance",
                format!("{}px", settings.notifications.notif_drop_distance_px),
                theme,
                0.7,
                10..=400,
                settings.notifications.notif_drop_distance_px,
                SettingsMessage::NotifDropDistance,
            ),
            slider_row!(
                "Body Font Size",
                format!("{}px", settings.notifications.notif_body_size),
                theme,
                0.7,
                8..=32,
                settings.notifications.notif_body_size as u32,
                |v| SettingsMessage::NotifBodySize(v as u16),
            ),
            slider_row!(
                "Notification Icon Size",
                format!("{}px", settings.notifications.notif_icon_size),
                theme,
                0.7,
                24..=96,
                settings.notifications.notif_icon_size,
                SettingsMessage::NotifIconSize,
            ),
        ]
        .spacing(5.0 * theme.scale)
        .width(Length::FillPortion(1));

        let profile_inspector: Element<'a, SettingsMessage> =
            if let Some(p) = settings.friend_profiles.get(self.selected_profile) {
                let sel_idx = self.selected_profile;

                let colors = [
                    "#38FEDC", "#758593", "#8be9fd", "#ED54BA", "#F5F557", "#132ED1", "#C51111",
                    "#EF7D0D", "#117F2D", "#D6E0F0", "#FFFFFF",
                ];
                let mut swatch_row = row![].spacing(6.0 * theme.scale).align_y(Alignment::Center);
                for c_hex in colors {
                    let c_val = hex_to_color(c_hex);
                    let hex_str = c_hex.to_string();
                    let is_active = p.color.eq_ignore_ascii_case(c_hex);
                    let s_btn = button(hex_box(
                        text(""),
                        c_val,
                        if is_active {
                            Color::WHITE
                        } else {
                            Color::TRANSPARENT
                        },
                        if is_active { 2.0 } else { 0.0 },
                        cut,
                        Padding::from([0.0, 0.0]),
                        Length::Fixed(16.0 * theme.scale),
                        Length::Fixed(16.0 * theme.scale),
                    ))
                    .on_press(SettingsMessage::ProfileColorChanged(sel_idx, hex_str))
                    .padding(2.0 * theme.scale)
                    .style(flat_btn);

                    swatch_row = swatch_row.push(s_btn);
                }

                let p_color = hex_to_color(&p.color);
                let (_, cur_sat, cur_val) = super::color_picker::hex_hsv(&p.color);
                let hex_display = match &self.tag_hex_draft {
                    Some((draft_idx, text)) if *draft_idx == sel_idx => text.clone(),
                    _ => p.color.clone(),
                };
                let preview = hex_box(
                    text(""),
                    p_color,
                    Color::WHITE,
                    1.0,
                    cut,
                    Padding::from([0.0, 0.0]),
                    Length::Fixed(22.0 * theme.scale),
                    Length::Fixed(22.0 * theme.scale),
                );
                let picker = super::color_picker::ColorPicker {
                    target: super::color_picker::PickerTarget::Profile(sel_idx),
                    hue: self.tag_picker_hue,
                    sat: cur_sat,
                    val: cur_val,
                    scale: theme.scale,
                    border: theme.border,
                };
                let mut rules_col = column![row![
                    text(format!("BODY RULES ({})", p.content_rules.len()))
                        .size((scale_sz(0.72)) as f32)
                        .bold()
                        .color(theme.success),
                    row![].width(Length::Fill),
                    hex_button(
                        text("+ Add Body Rule")
                            .size((scale_sz(0.68)) as f32)
                            .bold()
                            .color(theme.success),
                        Some(SettingsMessage::AddContentRule(sel_idx)),
                        Color::from_rgb8(20, 25, 20),
                        theme.success,
                        1.0,
                        cut,
                        Padding::from([3.0 * theme.scale, 8.0 * theme.scale]),
                        Length::Shrink,
                    ),
                ]
                .align_y(Alignment::Center),]
                .spacing(6.0 * theme.scale)
                .width(Length::Fill);

                for (r_idx, r) in p.content_rules.iter().enumerate() {
                    rules_col = rules_col.push(
                        row![
                            text("When contains:")
                                .size((scale_sz(0.65)) as f32)
                                .color(theme.text),
                            text_input("pattern", &r.pattern)
                                .font(shell_font(iced::font::Weight::Normal))
                                .on_input(move |v| SettingsMessage::RulePatternChanged(
                                    sel_idx, r_idx, v
                                ))
                                .padding(4.0 * theme.scale)
                                .size((scale_sz(0.68)) as f32)
                                .width(Length::Fixed(140.0 * theme.scale))
                                .style(overlay_input_style(theme)),
                            text("TTS:").size((scale_sz(0.65)) as f32).color(theme.text),
                            text_input("readout", &r.readout)
                                .font(shell_font(iced::font::Weight::Normal))
                                .on_input(move |v| SettingsMessage::RuleReadoutChanged(
                                    sel_idx, r_idx, v
                                ))
                                .padding(4.0 * theme.scale)
                                .size((scale_sz(0.68)) as f32)
                                .width(Length::Fill)
                                .style(overlay_input_style(theme)),
                            close_button(
                                SettingsMessage::DeleteContentRule(sel_idx, r_idx),
                                10.0 * theme.scale,
                                [3.0 * theme.scale, 6.0 * theme.scale],
                                theme.danger,
                            ),
                        ]
                        .spacing(6.0 * theme.scale)
                        .align_y(Alignment::Center),
                    );
                }

                let label_sz = scale_sz(0.72) as f32;
                let label_w = Length::Fixed(150.0 * theme.scale);
                let field_gap = 8.0 * theme.scale;

                let left_fields = column![
                    row![
                        text("Match Tag:")
                            .size(label_sz)
                            .bold()
                            .color(theme.text)
                            .width(label_w),
                        text_input("Name/Tag", &p.summary)
                            .font(shell_font(iced::font::Weight::Normal))
                            .on_input(move |v| SettingsMessage::ProfileSummaryChanged(sel_idx, v))
                            .padding(5.0 * theme.scale)
                            .size(label_sz)
                            .style(overlay_input_style(theme)),
                    ]
                    .spacing(field_gap)
                    .align_y(Alignment::Center),
                    row![
                        text("Sound:")
                            .size(label_sz)
                            .bold()
                            .color(theme.text)
                            .width(label_w),
                        text_input("Sound Path (opt)", p.sound_path.as_deref().unwrap_or(""))
                            .font(shell_font(iced::font::Weight::Normal))
                            .on_input(move |v| SettingsMessage::ProfileSoundPathChanged(sel_idx, v))
                            .padding(5.0 * theme.scale)
                            .size(label_sz)
                            .style(overlay_input_style(theme)),
                        hex_button(
                            text("▶").size((scale_sz(0.7)) as f32).color(theme.success),
                            Some(SettingsMessage::TestProfileSound(sel_idx)),
                            Color::from_rgb8(15, 20, 15),
                            theme.success,
                            1.0,
                            cut,
                            Padding::from([4.0 * theme.scale, 8.0 * theme.scale]),
                            Length::Shrink,
                        ),
                        close_button(
                            SettingsMessage::ProfileSoundPathChanged(sel_idx, "".into()),
                            10.0 * theme.scale,
                            [4.0 * theme.scale, 8.0 * theme.scale],
                            theme.danger,
                        ),
                    ]
                    .spacing(field_gap)
                    .align_y(Alignment::Center),
                    row![
                        text("TTS:")
                            .size(label_sz)
                            .bold()
                            .color(theme.text)
                            .width(label_w),
                        text_input(
                            "Message from {name}",
                            p.default_readout
                                .as_deref()
                                .unwrap_or("Message from {name}"),
                        )
                        .font(shell_font(iced::font::Weight::Normal))
                        .on_input(move |v| SettingsMessage::ProfileTtsTemplateChanged(sel_idx, v))
                        .padding(5.0 * theme.scale)
                        .size(label_sz)
                        .style(overlay_input_style(theme)),
                        hex_button(
                            text("▶").size((scale_sz(0.7)) as f32).color(theme.success),
                            Some(SettingsMessage::TestProfileTts(sel_idx)),
                            Color::from_rgb8(15, 20, 15),
                            theme.success,
                            1.0,
                            cut,
                            Padding::from([4.0 * theme.scale, 8.0 * theme.scale]),
                            Length::Shrink,
                        ),
                    ]
                    .spacing(field_gap)
                    .align_y(Alignment::Center),
                    row![
                        text("Avatar:")
                            .size(label_sz)
                            .bold()
                            .color(theme.text)
                            .width(label_w),
                        hex_button(
                            text("📁 Pick Image & Auto-Crop")
                                .size(label_sz)
                                .color(Color::BLACK),
                            Some(SettingsMessage::PickAvatar(sel_idx)),
                            theme.text,
                            theme.text,
                            1.0,
                            cut,
                            Padding::from([5.0 * theme.scale, 10.0 * theme.scale]),
                            Length::Shrink,
                        ),
                    ]
                    .spacing(field_gap)
                    .align_y(Alignment::Center),
                ]
                .spacing(8.0 * theme.scale)
                .width(Length::FillPortion(1));

                let color_col = column![
                    row![
                        text("Tag Color:").size(label_sz).bold().color(theme.text),
                        preview,
                        text_input("#RRGGBB", &hex_display)
                            .font(shell_font(iced::font::Weight::Normal))
                            .on_input(move |v| SettingsMessage::ProfileColorHexInput(sel_idx, v))
                            .padding(5.0 * theme.scale)
                            .size(label_sz)
                            .width(Length::Fixed(140.0 * theme.scale))
                            .style(overlay_input_style(theme)),
                    ]
                    .spacing(field_gap)
                    .align_y(Alignment::Center),
                    picker.view(),
                    text("Presets:")
                        .size((scale_sz(0.62)) as f32)
                        .color(theme.muted),
                    swatch_row.wrap(),
                ]
                .spacing(6.0 * theme.scale)
                .width(Length::FillPortion(1));

                column![
                    row![
                        text(format!("CONFIGURING PING: {}", p.summary.to_uppercase()))
                            .size((scale_sz(0.8)) as f32)
                            .bold()
                            .color(theme.success),
                        row![].width(Length::Fill),
                        hex_button(
                            text("Delete Rule")
                                .size((scale_sz(0.68)) as f32)
                                .bold()
                                .color(theme.danger),
                            Some(SettingsMessage::DeleteProfile(sel_idx)),
                            Color::from_rgb8(30, 15, 15),
                            theme.danger,
                            1.0,
                            cut,
                            Padding::from([3.0 * theme.scale, 10.0 * theme.scale]),
                            Length::Shrink,
                        ),
                    ]
                    .align_y(Alignment::Center),
                    row![left_fields, color_col]
                        .spacing(20.0 * theme.scale)
                        .align_y(Alignment::Start),
                    container(text(""))
                        .width(Length::Fill)
                        .height(Length::Fixed(1.0 * theme.scale))
                        .style(fill_box(theme.border, 0.0)),
                    rules_col,
                ]
                .spacing(10.0 * theme.scale)
                .into()
            } else {
                column![].into()
            };

        let controls_col = column![
            row![
                text("NOTIFICATION CONTROLS")
                    .size((scale_sz(0.95)) as f32)
                    .bold()
                    .color(theme.success),
                row![].width(Length::Fill),
                test_btn,
            ]
            .align_y(Alignment::Center),
            row![
                text("Notifications Active")
                    .size((scale_sz(0.8)) as f32)
                    .bold()
                    .color(theme.text),
                row![].width(Length::Fill),
                active_pill,
            ]
            .align_y(Alignment::Center),
            scr_row.wrap(),
            corner_row.wrap(),
            shape_row.wrap(),
            row![col_left_sliders, col_right_sliders].spacing(16.0 * theme.scale),
            column![
                text("Excluded Apps (comma separated):")
                    .size((scale_sz(0.72)) as f32)
                    .bold()
                    .color(theme.text),
                text_input("greenclip, copyq", &settings.notifications.notif_excluded)
                    .font(shell_font(iced::font::Weight::Normal))
                    .on_input(SettingsMessage::NotifExcludedChanged)
                    .padding(6.0 * theme.scale)
                    .size((scale_sz(0.75)) as f32)
                    .style(overlay_input_style(theme)),
            ]
            .spacing(4.0 * theme.scale),
        ]
        .spacing(7.0 * theme.scale)
        .width(Length::Fill);

        let controls_col = settings_card(controls_col, theme);
        let inspector_col = settings_card(profile_inspector, theme);

        if card_w < 860.0 {
            let stacked = column![pings_col, controls_col, inspector_col]
                .spacing(10.0 * theme.scale)
                .width(Length::Fill);
            scrollable(container(stacked).padding(Padding {
                top: 0.0,
                right: 16.0,
                bottom: 12.0,
                left: 0.0,
            }))
            .style(overlay_scroll_style(theme))
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
        } else {
            let right_col = column![controls_col, inspector_col]
                .spacing(8.0 * theme.scale)
                .width(Length::Fill);
            let right_scrollable = scrollable(container(right_col).padding(Padding {
                top: 0.0,
                right: 28.0,
                bottom: 12.0,
                left: 0.0,
            }))
            .style(overlay_scroll_style(theme))
            .height(Length::Fixed((card_h - 180.0).max(180.0)))
            .width(Length::Fill);

            row![pings_col, right_scrollable]
                .spacing(20.0 * theme.scale)
                .into()
        }
    }
}
