use super::*;
use crate::libraries::style::{border_box, flat_btn, opt_btn, opt_btn_text, solid_btn};
use iced::widget::column;

impl SettingsOverlay {
    pub(super) fn view_bar_layout<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        let base_sz = theme.font_size_overlay;
        let scale_sz = |factor: f32| -> u16 { ((base_sz as f32) * factor).round().max(9.0) as u16 };
        let all_capsules = [
            "calendar", "music", "alarm", "weather", "unified", "notify", "audio", "clock", "mic",
            "custom", "net", "cpu", "gpu", "ram", "battery", "tray",
        ];

        let mk_toggle = move |label: &'static str, active: bool, msg: SettingsMessage| {
            let bg = if active {
                theme.success
            } else {
                theme.background
            };
            let fg = if active { Color::BLACK } else { theme.text };
            let border = if active { theme.success } else { theme.text };
            button(text(label).size((scale_sz(0.7)) as f32).bold().color(fg))
                .on_press(msg)
                .padding([4.0 * theme.scale, 10.0 * theme.scale])
                .style(solid_btn(bg, border, 1.0, 4.0))
        };

        // ── Monitor picker ────────────────────────────────
        let mut mon_row: iced::widget::Row<'a, SettingsMessage> = iced::widget::Row::new()
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center)
            .push(
                text("Bar Monitor:")
                    .size((scale_sz(0.85)) as f32)
                    .bold()
                    .color(theme.text),
            );
        for m in ["All", "DP-1", "DP-2", "HDMI-A-1", "HDMI-A-2"] {
            mon_row = mon_row.push(select_pill(
                m,
                settings.notifications.bar_monitor == m,
                scale_sz(0.65) as f32,
                [3, 10],
                theme,
                SettingsMessage::SelectBarMonitor(m.to_string()),
            ));
        }

        let bg_bar_row: Element<'a, SettingsMessage> = row![
            text("Background Bar Shape:")
                .size((scale_sz(0.85)) as f32)
                .bold()
                .color(theme.text),
            mk_toggle(
                "SLANT",
                settings.bar.bar_shape == "slant",
                SettingsMessage::SelectBarShape("slant".into())
            ),
            mk_toggle(
                "HEXAGON",
                settings.bar.bar_shape == "hexagon",
                SettingsMessage::SelectBarShape("hexagon".into())
            ),
            mk_toggle(
                "ROUNDED",
                settings.bar.bar_shape == "rounded",
                SettingsMessage::SelectBarShape("rounded".into())
            ),
            mk_toggle(
                "FLAT",
                settings.bar.bar_shape == "flat",
                SettingsMessage::SelectBarShape("flat".into())
            ),
        ]
        .spacing(8.0 * theme.scale)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .wrap()
        .into();

        let module_slants_row: Element<'a, SettingsMessage> = row![
            text("Module Slants:")
                .size((scale_sz(0.85)) as f32)
                .bold()
                .color(theme.text),
            mk_toggle(
                "LEFT",
                settings.bar.slant_mode == "left",
                SettingsMessage::SelectSlantMode("left".into())
            ),
            mk_toggle(
                "CENTER",
                settings.bar.slant_mode == "center"
                    || settings.bar.slant_mode == "symmetric"
                    || settings.bar.slant_mode == "sym",
                SettingsMessage::SelectSlantMode("center".into())
            ),
            mk_toggle(
                "RIGHT",
                settings.bar.slant_mode == "right",
                SettingsMessage::SelectSlantMode("right".into())
            ),
        ]
        .spacing(8.0 * theme.scale)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .wrap()
        .into();

        let module_shape_row: Element<'a, SettingsMessage> = row![
            text("Module Shape:")
                .size((scale_sz(0.85)) as f32)
                .bold()
                .color(theme.text),
            mk_toggle(
                "SLANT",
                settings.bar.module_shape == "slant",
                SettingsMessage::SelectModuleShape("slant".into())
            ),
            mk_toggle(
                "HEXAGON",
                settings.bar.module_shape == "hexagon",
                SettingsMessage::SelectModuleShape("hexagon".into())
            ),
            mk_toggle(
                "ROUNDED",
                settings.bar.module_shape == "rounded",
                SettingsMessage::SelectModuleShape("rounded".into())
            ),
            mk_toggle(
                "FLAT",
                settings.bar.module_shape == "flat",
                SettingsMessage::SelectModuleShape("flat".into())
            ),
        ]
        .spacing(8.0 * theme.scale)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .wrap()
        .into();

        let top_sliders: Element<'a, SettingsMessage> = column![
            row![
                labeled_slider(
                    "Top Bar Height",
                    format!("{}px", settings.bar.bar_height),
                    theme,
                    0.8,
                    slider(28..=90, settings.bar.bar_height, SettingsMessage::BarHeight)
                        .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
                labeled_slider(
                    "Global Font Size",
                    format!("{}px", settings.bar.global_font_size),
                    theme,
                    0.8,
                    slider(
                        8..=32,
                        settings.bar.global_font_size,
                        SettingsMessage::GlobalFontSize
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(20.0 * theme.scale)
            .width(Length::Fill),
            row![
                labeled_slider(
                    "Capsule Spacing",
                    format!("{}px", settings.bar.capsule_spacing),
                    theme,
                    0.8,
                    slider(
                        -50..=40,
                        settings.bar.capsule_spacing,
                        SettingsMessage::CapsuleSpacing
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
                labeled_slider(
                    "Capsule Slant Width",
                    format!("{}px", settings.bar.slant_width as u32),
                    theme,
                    0.8,
                    slider(
                        0..=40,
                        settings.bar.slant_width as u32,
                        SettingsMessage::SlantWidth
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
                labeled_slider(
                    "Capsule Internal Padding",
                    format!("{}px", settings.bar.capsule_internal_padding),
                    theme,
                    0.8,
                    slider(
                        0..=60,
                        settings.bar.capsule_internal_padding,
                        SettingsMessage::CapsuleInternalPadding
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(20.0 * theme.scale)
            .width(Length::Fill),
        ]
        .spacing(12.0 * theme.scale)
        .width(Length::Fill)
        .into();

        // Per-slot offset columns: slider shows the effective value (auto or override),
        // marks "(auto)" when None, and the reset button clears the override.
        let offset_left_col: Element<'a, SettingsMessage> = {
            let is_auto = settings.tooltip.tooltip_offset_left.is_none();
            let eff = settings.effective_tooltip_offset_left();
            column![
                row![
                    text("Tooltip Left Offset")
                        .size((scale_sz(0.8)) as f32)
                        .bold()
                        .color(theme.text),
                    row![].width(Length::Fill),
                    text(if is_auto {
                        format!("{}px (auto)", eff)
                    } else {
                        format!("{}px", eff)
                    })
                    .size((scale_sz(0.8)) as f32)
                    .bold()
                    .color(theme.text),
                    button(text(if is_auto { " " } else { "↺" }).size(11.0 * theme.scale))
                        .on_press_maybe(if is_auto {
                            None
                        } else {
                            Some(SettingsMessage::TooltipOffsetLeftReset)
                        })
                        .padding([2.0 * theme.scale, 6.0 * theme.scale])
                        .style(opt_btn_text(
                            if is_auto {
                                None
                            } else {
                                Some(theme.surface_alt)
                            },
                            theme.warning,
                            if is_auto { 0.0 } else { 1.0 },
                            3.0,
                            if is_auto { theme.text } else { theme.warning }
                        )),
                ]
                .spacing(4.0 * theme.scale)
                .align_y(Alignment::Center),
                slider(-50..=100, eff, SettingsMessage::TooltipOffsetLeft).width(Length::Fill),
            ]
            .spacing(3.0 * theme.scale)
            .width(Length::FillPortion(1))
            .into()
        };
        let offset_right_col: Element<'a, SettingsMessage> = {
            let is_auto = settings.tooltip.tooltip_offset_right.is_none();
            let eff = settings.effective_tooltip_offset_right();
            column![
                row![
                    text("Tooltip Right Offset")
                        .size((scale_sz(0.8)) as f32)
                        .bold()
                        .color(theme.text),
                    row![].width(Length::Fill),
                    text(if is_auto {
                        format!("{}px (auto)", eff)
                    } else {
                        format!("{}px", eff)
                    })
                    .size((scale_sz(0.8)) as f32)
                    .bold()
                    .color(theme.text),
                    button(text(if is_auto { " " } else { "↺" }).size(11.0 * theme.scale))
                        .on_press_maybe(if is_auto {
                            None
                        } else {
                            Some(SettingsMessage::TooltipOffsetRightReset)
                        })
                        .padding([2.0 * theme.scale, 6.0 * theme.scale])
                        .style(opt_btn_text(
                            if is_auto {
                                None
                            } else {
                                Some(theme.surface_alt)
                            },
                            theme.warning,
                            if is_auto { 0.0 } else { 1.0 },
                            3.0,
                            if is_auto { theme.text } else { theme.warning }
                        )),
                ]
                .spacing(4.0 * theme.scale)
                .align_y(Alignment::Center),
                slider(-50..=100, eff, SettingsMessage::TooltipOffsetRight).width(Length::Fill),
            ]
            .spacing(3.0 * theme.scale)
            .width(Length::FillPortion(1))
            .into()
        };
        let anim_sliders: Element<'a, SettingsMessage> = column![
            row![
                labeled_slider(
                    "Tooltip Drop Speed",
                    format!("{}ms", settings.tooltip.tooltip_drop_ms),
                    theme,
                    0.8,
                    slider(
                        5..=100,
                        (settings.tooltip.tooltip_drop_ms / 10).clamp(5, 100),
                        |v: u32| SettingsMessage::TooltipDropMs(v * 10)
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
                labeled_slider(
                    "Tooltip Expand Speed",
                    format!("{}ms", settings.tooltip.tooltip_expand_ms),
                    theme,
                    0.8,
                    slider(
                        5..=100,
                        (settings.tooltip.tooltip_expand_ms / 10).clamp(5, 100),
                        |v: u32| SettingsMessage::TooltipExpandMs(v * 10)
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(20.0 * theme.scale)
            .width(Length::Fill),
            row![
                labeled_slider(
                    "Tooltip Pause Time",
                    format!("{}ms", settings.tooltip.tooltip_pause_ms),
                    theme,
                    0.8,
                    slider(
                        0..=100,
                        (settings.tooltip.tooltip_pause_ms / 10).min(100),
                        |v: u32| SettingsMessage::TooltipPauseMs(v * 10)
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
                labeled_slider(
                    "Tooltip Text Size",
                    format!("{}px", settings.bar.tooltip_font_size),
                    theme,
                    0.8,
                    slider(
                        8..=28,
                        settings.bar.tooltip_font_size,
                        SettingsMessage::TooltipFontSize
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(20.0 * theme.scale)
            .width(Length::Fill),
            row![offset_left_col, offset_right_col]
                .spacing(20.0 * theme.scale)
                .width(Length::Fill),
        ]
        .spacing(12.0 * theme.scale)
        .width(Length::Fill)
        .into();

        let render_row = |id_str: &str, is_visible: bool| -> Element<'a, SettingsMessage> {
            let id = id_str.to_string();
            let (w_val, h_val) = settings.tooltip_size(id_str);
            let id_reset = id_str.to_string();
            let has_override = settings.tooltip.tooltip_sizes.contains_key(id_str);

            let up = button(text("▲").size((scale_sz(0.6)) as f32).color(theme.text))
                .on_press(SettingsMessage::MoveCapsuleUp(id.clone()))
                .padding([2.0 * theme.scale, 6.0 * theme.scale])
                .style(flat_btn);
            let down = button(text("▼").size((scale_sz(0.6)) as f32).color(theme.text))
                .on_press(SettingsMessage::MoveCapsuleDown(id.clone()))
                .padding([2.0 * theme.scale, 6.0 * theme.scale])
                .style(flat_btn);

            let (min_w, min_h): (u32, u32) = min_size_for(id_str);
            // These dropdowns measure their own rows, so a configured box is
            // ignored: show that instead of a resizer that does nothing.
            let content_sized = matches!(
                id_str,
                "calendar" | "music" | "net" | "unified" | "clock" | "custom"
            ) || settings.custom_module(id_str).is_some();

            let size_controls = if id_str == "tray" {
                row![
                    text("W:").size((scale_sz(0.6)) as f32).color(theme.text),
                    slider(
                        30..=400,
                        settings.bar.tray_width,
                        SettingsMessage::TrayWidth
                    )
                    .width(Length::Fixed(80.0 * theme.scale)),
                    text(format!("{}", settings.bar.tray_width))
                        .size((scale_sz(0.6)) as f32)
                        .color(theme.text)
                        .width(Length::Fixed(25.0 * theme.scale)),
                    text("I:").size((scale_sz(0.6)) as f32).color(theme.text),
                    slider(
                        12..=48,
                        settings.bar.tray_icon_size,
                        SettingsMessage::TrayIconSize
                    )
                    .width(Length::Fixed(80.0 * theme.scale)),
                    text(format!("{}px", settings.bar.tray_icon_size))
                        .size((scale_sz(0.6)) as f32)
                        .color(theme.text)
                        .width(Length::Fixed(25.0 * theme.scale)),
                    text("T:").size((scale_sz(0.6)) as f32).color(theme.text),
                    slider(
                        0..=30,
                        settings.bar.tray_timeout_sec,
                        SettingsMessage::TrayTimeout
                    )
                    .width(Length::Fixed(80.0 * theme.scale)),
                    text(format!("{}s", settings.bar.tray_timeout_sec))
                        .size((scale_sz(0.6)) as f32)
                        .color(theme.text)
                        .width(Length::Fixed(25.0 * theme.scale)),
                ]
                .spacing(4.0 * theme.scale)
                .align_y(Alignment::Center)
            } else if content_sized {
                let mut row = row![text("Fits content")
                    .size((scale_sz(0.6)) as f32)
                    .color(theme.text),]
                .spacing(6.0 * theme.scale)
                .align_y(Alignment::Center);
                // A size saved before this dropdown became content-sized is
                // ignored now, so keep a way to clear it.
                if has_override {
                    row = row.push(
                        button(text("↺").size((scale_sz(0.7)) as f32).color(theme.warning))
                            .on_press(SettingsMessage::ResetTooltipSize(id_reset))
                            .padding([2.0 * theme.scale, 6.0 * theme.scale])
                            .style(opt_btn(Some(theme.background), theme.warning, 1.0, 3.0)),
                    );
                }
                row
            } else {
                let resizer = crate::overlays::size_resizer::SizeResizer {
                    id: id_str.to_string(),
                    w: w_val,
                    h: h_val,
                    min_w,
                    min_h,
                    max_w: 1200,
                    max_h: 1000,
                    bg: theme.background,
                    fg: theme.text,
                    border: theme.border,
                    muted: theme.text,
                    display_w: 180.0,
                    display_h: 150.0,
                };
                row![
                    resizer.view(),
                    button(
                        text(if has_override { "×" } else { "·" })
                            .size((scale_sz(0.7)) as f32)
                            .color(if has_override {
                                theme.danger
                            } else {
                                theme.text
                            })
                    )
                    .on_press(SettingsMessage::ResetTooltipSize(id_reset))
                    .padding([2.0 * theme.scale, 6.0 * theme.scale])
                    .style(opt_btn(
                        Some(theme.background),
                        if has_override {
                            theme.danger
                        } else {
                            theme.border
                        },
                        1.0,
                        3.0
                    )),
                ]
                .spacing(6.0 * theme.scale)
                .align_y(Alignment::Center)
            };

            let btn_text = if is_visible { "HIDE" } else { "SHOW" };
            let btn_bg = if is_visible {
                theme.danger
            } else {
                theme.success
            };
            let toggle_btn = button(
                text(btn_text)
                    .size((scale_sz(0.65)) as f32)
                    .bold()
                    .color(Color::BLACK),
            )
            .on_press(SettingsMessage::ToggleCapsuleVisible(id.clone()))
            .padding([4.0 * theme.scale, 8.0 * theme.scale])
            .style(solid_btn(btn_bg, btn_bg, 1.0, 4.0));
            let mk_move = |lbl: &'static str, target: &'static str| {
                button(text(lbl).size((scale_sz(0.55)) as f32).color(theme.text))
                    .on_press(SettingsMessage::MoveCapsuleTo(id.clone(), target.into()))
                    .padding([2.0 * theme.scale, 4.0 * theme.scale])
                    .style(solid_btn(theme.background, theme.text, 1.0, 3.0))
            };
            let controls = row![
                mk_move("L", "left"),
                mk_move("C", "center"),
                mk_move("R", "right"),
                toggle_btn
            ]
            .spacing(4.0 * theme.scale)
            .align_y(Alignment::Center);

            let base_row = row![
                row![up, down].spacing(4.0 * theme.scale),
                text(id_str.to_uppercase())
                    .size((scale_sz(0.7)) as f32)
                    .bold()
                    .color(theme.text)
                    .width(Length::Fixed(110.0 * theme.scale)),
                size_controls,
                controls
            ]
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center)
            .wrap();

            let mut content_col = column![base_row]
                .spacing(8.0 * theme.scale)
                .width(Length::Fill);

            if id_str == "alarm" {
                let audio_ui = column![
                    row![
                        text("Sound:")
                            .size((scale_sz(0.7)) as f32)
                            .color(theme.text)
                            .width(Length::Fixed(55.0 * theme.scale)),
                        text_input(
                            "filename.mp3",
                            settings.notifications.alarm_sound.as_deref().unwrap_or("")
                        )
                        .on_input(SettingsMessage::AlarmSoundChanged)
                        .padding(4.0 * theme.scale)
                        .size((scale_sz(0.7)) as f32)
                        .width(Length::Fill),
                        button(
                            text("Import")
                                .size((scale_sz(0.65)) as f32)
                                .bold()
                                .color(theme.text)
                        )
                        .on_press(SettingsMessage::ImportAlarmSound)
                        .padding([4.0 * theme.scale, 8.0 * theme.scale])
                        .style(opt_btn(
                            Some(theme.background),
                            theme.text,
                            1.0,
                            4.0
                        )),
                        button(
                            text("Test")
                                .size((scale_sz(0.65)) as f32)
                                .bold()
                                .color(theme.text)
                        )
                        .on_press(SettingsMessage::TestAlarmSound)
                        .padding([4.0 * theme.scale, 8.0 * theme.scale])
                        .style(opt_btn(
                            Some(theme.background),
                            theme.text,
                            1.0,
                            4.0
                        )),
                    ]
                    .spacing(8.0 * theme.scale)
                    .align_y(Alignment::Center),
                    row![
                        text("Duration:")
                            .size((scale_sz(0.7)) as f32)
                            .color(theme.text)
                            .width(Length::Fixed(55.0 * theme.scale)),
                        slider(
                            1..=60,
                            settings.notifications.alarm_sound_duration_sec,
                            SettingsMessage::AlarmSoundDurationChanged
                        )
                        .width(Length::Fill),
                        text(format!(
                            "{}s",
                            settings.notifications.alarm_sound_duration_sec
                        ))
                        .size((scale_sz(0.7)) as f32)
                        .color(theme.text)
                        .width(Length::Fixed(25.0 * theme.scale)),
                    ]
                    .spacing(8.0 * theme.scale)
                    .align_y(Alignment::Center),
                    row![
                        text("Volume:")
                            .size((scale_sz(0.7)) as f32)
                            .color(theme.text)
                            .width(Length::Fixed(55.0 * theme.scale)),
                        slider(
                            0..=100,
                            settings.notifications.alarm_sound_volume,
                            SettingsMessage::AlarmSoundVolumeChanged
                        )
                        .width(Length::Fill),
                        text(format!("{}%", settings.notifications.alarm_sound_volume))
                            .size((scale_sz(0.7)) as f32)
                            .color(theme.text)
                            .width(Length::Fixed(25.0 * theme.scale)),
                    ]
                    .spacing(8.0 * theme.scale)
                    .align_y(Alignment::Center),
                ]
                .spacing(6.0 * theme.scale)
                .width(Length::Fill);

                content_col = content_col.push(audio_ui);
            }

            if id_str == "unified" {
                let custom_count = settings.modules.unified_items.len();
                let bg_col = theme.background;
                let suc_col = theme.success;
                let unified_ui = row![
                    text(format!("Custom Readout Modules: {}", custom_count))
                        .size((scale_sz(0.7)) as f32)
                        .color(theme.text),
                    row![].width(Length::Fill),
                    button(
                        text("+/- Edit Modules")
                            .size((scale_sz(0.68)) as f32)
                            .bold()
                            .color(suc_col)
                    )
                    .on_press(SettingsMessage::OpenUnifiedEditor)
                    .padding([4.0 * theme.scale, 10.0 * theme.scale])
                    .style(solid_btn(bg_col, suc_col, 1.0, 4.0)),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center)
                .width(Length::Fill);
                content_col = content_col.push(unified_ui);
            }

            if let Some(cm) = settings.custom_module(id_str) {
                let cm_id = cm.id.clone();
                let cm_del = cm.id.clone();
                let bg_col = theme.background;
                let suc_col = theme.success;
                let danger_col = theme.danger;
                let mode_lbl = match cm.exec_mode {
                    crate::libraries::config::settings::CustomExecMode::Stream => "Stream",
                    crate::libraries::config::settings::CustomExecMode::Poll => "Poll",
                };
                let custom_ui = row![
                    text(format!("Custom: {} ({})", cm.name, mode_lbl))
                        .size((scale_sz(0.7)) as f32)
                        .color(theme.text),
                    row![].width(Length::Fill),
                    button(
                        text("Edit")
                            .size((scale_sz(0.68)) as f32)
                            .bold()
                            .color(suc_col)
                    )
                    .on_press(SettingsMessage::OpenCustomEditor(Some(cm_id)))
                    .padding([4.0 * theme.scale, 10.0 * theme.scale])
                    .style(solid_btn(bg_col, suc_col, 1.0, 4.0)),
                    button(
                        text("Delete")
                            .size((scale_sz(0.68)) as f32)
                            .bold()
                            .color(danger_col)
                    )
                    .on_press(SettingsMessage::DeleteCustomModule(cm_del))
                    .padding([4.0 * theme.scale, 10.0 * theme.scale])
                    .style(solid_btn(bg_col, danger_col, 1.0, 4.0)),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center)
                .width(Length::Fill);
                content_col = content_col.push(custom_ui);
            }

            container(content_col)
                .padding([8.0 * theme.scale, 10.0 * theme.scale])
                .width(Length::Fill)
                .style(border_box(theme.text, 1.0, 6.0))
                .into()
        };

        let section_header = |title: &'static str, color: Color| {
            container(row![
                text(title)
                    .size((scale_sz(0.85)) as f32)
                    .bold()
                    .color(color),
                row![].width(Length::Fill),
            ])
            .padding([4.0 * theme.scale, 12.0 * theme.scale])
            .style(border_box(color, 1.5, 6.0))
            .width(Length::Fill)
        };

        let mut sections: iced::widget::Column<'a, SettingsMessage> = iced::widget::Column::new()
            .spacing(16.0 * theme.scale)
            .width(Length::Fill);

        sections = sections.push(section_header("LEFT BAR SECTION", theme.success));
        for id in &settings.modules.bar_left {
            if settings.capsule_enabled(id) {
                sections = sections.push(render_row(id, true));
            }
        }
        sections = sections.push(section_header("CENTER BAR SECTION", theme.success));
        for id in &settings.modules.bar_center {
            if settings.capsule_enabled(id) {
                sections = sections.push(render_row(id, true));
            }
        }
        sections = sections.push(section_header("RIGHT BAR SECTION", theme.success));
        for id in &settings.modules.bar_right {
            if settings.capsule_enabled(id) {
                sections = sections.push(render_row(id, true));
            }
        }
        sections = sections.push(section_header("HIDDEN MODULES", theme.danger));
        for id_str in all_capsules.iter().copied().chain(
            settings
                .modules
                .custom_modules
                .iter()
                .map(|m| m.id.as_str()),
        ) {
            let id = id_str.to_string();
            let is_vis = settings.capsule_enabled(&id);
            let in_left = settings.modules.bar_left.contains(&id);
            let in_center = settings.modules.bar_center.contains(&id);
            let in_right = settings.modules.bar_right.contains(&id);
            if !is_vis || (!in_left && !in_center && !in_right) {
                sections = sections.push(render_row(id_str, false));
            }
        }

        let new_custom_btn = button(
            text("+ Create Custom Bar / Overlay Module")
                .size((scale_sz(0.75)) as f32)
                .bold()
                .color(theme.success),
        )
        .on_press(SettingsMessage::OpenCustomEditor(None))
        .padding([6.0 * theme.scale, 14.0 * theme.scale])
        .style(solid_btn(theme.background, theme.success, 1.5, 4.0));

        tab_scroll(
            column![
                text("BAR GEOMETRY, CAPSULE SHAPES & LAYOUT")
                    .size((scale_sz(1.0)) as f32)
                    .bold()
                    .color(theme.success),
                new_custom_btn,
                mon_row.wrap(),
                bg_bar_row,
                module_slants_row,
                module_shape_row,
                top_sliders,
                anim_sliders,
                sections,
            ]
            .spacing(16.0 * theme.scale)
            .width(Length::Fill),
            settings,
        )
    }
}
