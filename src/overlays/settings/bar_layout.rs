use super::*;
use crate::libraries::config::settings::{BURN_IN_MAX_COLOR_SHIFT_DEG, BURN_IN_MAX_SHIFT_PX};
use crate::libraries::style::flat_btn;
use crate::libraries::style::shape_box::{box_cut, hex_box, hex_button};
use iced::mouse;
use iced::widget::{column, MouseArea};

impl SettingsOverlay {
    pub(super) fn view_bar_layout<'a>(
        &'a self,
        settings: &'a ShellSettings,
        telemetry: &'a crate::libraries::backend::UnifiedTelemetry,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        if matches!(
            self.browse_mode,
            Some(BrowseMode::AlarmSound | BrowseMode::BarBackground)
        ) {
            if let Some(browser) = self.view_in_app_browser(settings, theme) {
                return browser;
            }
        }
        let scale = theme.scale;
        let scale_sz = font_scaler(theme);
        let cut = (settings.overlay.overlay_cut as f32) + 16.0;
        let hcut = box_cut(scale);

        let pane_btn = |label: &'static str, active: bool, msg: SettingsMessage| {
            let fg = if active { theme.success } else { theme.text };
            let bg = if active {
                theme.background
            } else {
                theme.surface_alt
            };
            let bc = if active { theme.success } else { theme.border };
            hex_button(
                text(label).size((scale_sz(0.82)) as f32).bold().color(fg),
                Some(msg),
                bg,
                bc,
                1.5,
                hcut,
                Padding::from([5.0 * scale, 12.0 * scale]),
                Length::Shrink,
            )
        };

        let subbar = container(
            row![
                pane_btn(
                    "Layout",
                    !self.bar_layout_style,
                    SettingsMessage::SelectBarLayoutPane(false)
                ),
                pane_btn(
                    "Style & Sizes",
                    self.bar_layout_style,
                    SettingsMessage::SelectBarLayoutPane(true)
                ),
                row![].width(Length::Fill),
                text(format!(
                    "Bar Monitor: {}",
                    settings.notifications.bar_monitor
                ))
                .size((scale_sz(0.72)) as f32)
                .color(theme.text),
            ]
            .spacing(8.0 * scale)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding {
            top: 6.0 * scale,
            bottom: 6.0 * scale,
            left: cut,
            right: cut,
        });

        let body = if self.bar_layout_style {
            self.view_bar_layout_style(settings, theme)
        } else {
            self.view_bar_layout_chips(settings, telemetry, theme)
        };

        column![subbar, body]
            .spacing(4.0 * scale)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_bar_layout_chips<'a>(
        &'a self,
        settings: &'a ShellSettings,
        telemetry: &'a crate::libraries::backend::UnifiedTelemetry,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        let scale = theme.scale;
        let scale_sz = font_scaler(theme);
        let hcut = box_cut(scale);

        let selected = self
            .selected_capsule
            .as_deref()
            .filter(|id| capsule_exists(settings, id));

        let left_ids: Vec<&str> = settings
            .modules
            .bar_left
            .iter()
            .filter(|id| settings.capsule_enabled(id))
            .map(String::as_str)
            .collect();
        let center_ids: Vec<&str> = settings
            .modules
            .bar_center
            .iter()
            .filter(|id| settings.capsule_enabled(id))
            .map(String::as_str)
            .collect();
        let right_ids: Vec<&str> = settings
            .modules
            .bar_right
            .iter()
            .filter(|id| settings.capsule_enabled(id))
            .map(String::as_str)
            .collect();
        let bottom_ids: Vec<&str> = settings
            .modules
            .bar_bottom
            .iter()
            .filter(|id| settings.capsule_enabled(id))
            .map(String::as_str)
            .collect();

        let bottom_left_ids: Vec<&str> = bottom_ids
            .iter()
            .copied()
            .filter(|id| settings.bottom_align(id) == "left")
            .collect();
        let bottom_center_ids: Vec<&str> = bottom_ids
            .iter()
            .copied()
            .filter(|id| settings.bottom_align(id) == "center")
            .collect();
        let bottom_right_ids: Vec<&str> = bottom_ids
            .iter()
            .copied()
            .filter(|id| settings.bottom_align(id) == "right")
            .collect();

        let hidden_ids: Vec<String> = ALL_CAPSULES
            .iter()
            .copied()
            .chain(
                settings
                    .modules
                    .custom_modules
                    .iter()
                    .map(|m| m.id.as_str()),
            )
            .filter(|id| !settings.capsule_enabled(id) || capsule_row(settings, id).is_none())
            .map(str::to_string)
            .collect();

        // ── Interactive preview of the current bar rows ───────────────
        // Capsules in the preview can be dragged to reorder them or to move
        // them between left, center and right. The second row has its own
        // left/center/right drop zones.
        let dragging = self.dragging_capsule.is_some();
        let preview_capsule = |id: &str| -> Element<'a, SettingsMessage> {
            let is_sel = selected == Some(id);
            let bg = if is_sel {
                Color::from_rgb8(42, 37, 8)
            } else {
                theme.text
            };
            let fg = if is_sel { theme.text } else { theme.background };
            let boxed = hex_box(
                text(capsule_display_name(settings, id).to_uppercase())
                    .size((scale_sz(0.5)) as f32)
                    .bold()
                    .color(fg),
                bg,
                theme.text,
                1.0,
                hcut,
                Padding::from([4.0 * scale, 6.0 * scale]),
                Length::Shrink,
                Length::Shrink,
            );
            MouseArea::new(boxed)
                .on_press(SettingsMessage::StartCapsuleDrag(id.to_string()))
                .on_release(SettingsMessage::DropOnCapsule(id.to_string()))
                .interaction(mouse::Interaction::Grab)
                .into()
        };
        let drop_msg = |key: &str| -> SettingsMessage {
            if let Some(place) = key.strip_prefix("second-") {
                SettingsMessage::DropOnSecondPlacement(place.to_string())
            } else {
                SettingsMessage::DropOnRow(key.to_string())
            }
        };
        let preview_group = |ids: &[&str], key: &'static str| -> Element<'a, SettingsMessage> {
            let mut r = row![].spacing(4.0 * scale).align_y(Alignment::Center);
            for id in ids {
                r = r.push(preview_capsule(id));
            }
            if ids.is_empty() && dragging {
                r = r.push(
                    text("Drop here")
                        .size((scale_sz(0.48)) as f32)
                        .color(theme.success),
                );
            }
            let align_x = match key {
                "left" | "second-left" => Alignment::Start,
                "right" | "second-right" => Alignment::End,
                _ => Alignment::Center,
            };
            let border = if dragging {
                theme.success
            } else {
                theme.border
            };
            MouseArea::new(hex_box(
                container(r)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(align_x)
                    .align_y(Alignment::Center),
                theme.background,
                border,
                1.0,
                hcut,
                Padding::from([2.0 * scale, 4.0 * scale]),
                Length::FillPortion(1),
                Length::Fixed(34.0 * scale),
            ))
            .on_release(drop_msg(key))
            .into()
        };
        let preview_rows = row![
            preview_group(&left_ids, "left"),
            preview_group(&center_ids, "center"),
            preview_group(&right_ids, "right"),
        ]
        .spacing(4.0 * scale)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        let preview_bottom = row![
            preview_group(&bottom_left_ids, "second-left"),
            preview_group(&bottom_center_ids, "second-center"),
            preview_group(&bottom_right_ids, "second-right"),
        ]
        .spacing(4.0 * scale)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        let preview = hex_box(
            column![
                row![
                    text("BAR PREVIEW")
                        .size((scale_sz(0.52)) as f32)
                        .color(theme.text),
                    row![].width(Length::Fill),
                    text("Drag capsules to reorder or to move left / center / right")
                        .size((scale_sz(0.48)) as f32)
                        .color(theme.text),
                ]
                .align_y(Alignment::Center),
                preview_rows,
                preview_bottom,
            ]
            .spacing(4.0 * scale)
            .width(Length::Fill),
            theme.background,
            theme.border,
            1.0,
            hcut,
            Padding::from([7.0 * scale, 10.0 * scale]),
            Length::Fill,
            Length::Shrink,
        );

        // ── One chip ──────────────────────────────────────────────────
        let chip = |id: &str, shown: bool| -> Element<'a, SettingsMessage> {
            let is_sel = selected == Some(id);
            let fg = theme.text;
            let border = if is_sel { theme.text } else { theme.border };
            let bg = if is_sel {
                Color::from_rgb8(42, 37, 8)
            } else if shown {
                theme.surface_alt
            } else {
                theme.background
            };
            let eye_col = if shown { theme.success } else { theme.text };
            let label = capsule_display_name(settings, id);
            let chip_row = row![
                text("⋮⋮").size((scale_sz(0.62)) as f32).color(theme.border),
                text(label).size((scale_sz(0.78)) as f32).bold().color(fg),
                button(
                    text(if shown { "◉" } else { "○" })
                        .size((scale_sz(0.68)) as f32)
                        .color(eye_col)
                )
                .on_press(SettingsMessage::ToggleCapsuleVisible(id.to_string()))
                .padding([0.0, 2.0 * scale])
                .style(flat_btn),
            ]
            .spacing(6.0 * scale)
            .align_y(Alignment::Center);
            let boxed = hex_box(
                chip_row,
                bg,
                border,
                1.5,
                hcut,
                Padding::from([4.0 * scale, 8.0 * scale]),
                Length::Shrink,
                Length::Shrink,
            );
            MouseArea::new(boxed)
                .on_press(SettingsMessage::StartCapsuleDrag(id.to_string()))
                .on_release(SettingsMessage::DropOnCapsule(id.to_string()))
                .interaction(mouse::Interaction::Grab)
                .into()
        };

        let section = |title: &'static str,
                       count: usize,
                       danger: bool,
                       drop_row: &'static str,
                       content: Element<'a, SettingsMessage>|
         -> Element<'a, SettingsMessage> {
            let col = if danger { theme.danger } else { theme.success };
            let header = container(
                row![
                    text(title).size((scale_sz(0.78)) as f32).bold().color(col),
                    row![].width(Length::Fill),
                    text(format!("{} modules", count))
                        .size((scale_sz(0.55)) as f32)
                        .color(theme.text),
                ]
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5.0 * scale, 10.0 * scale]))
            .width(Length::Fill);
            let inner = hex_box(
                column![header, content].width(Length::Fill),
                theme.background,
                col,
                1.0,
                hcut,
                Padding::from([0.0, 0.0]),
                Length::Fill,
                Length::Shrink,
            );
            MouseArea::new(inner)
                .on_release(SettingsMessage::DropOnRow(drop_row.to_string()))
                .into()
        };

        let hidden_refs: Vec<&str> = hidden_ids.iter().map(String::as_str).collect();
        let mut hidden_chips = row![].spacing(7.0 * scale).align_y(Alignment::Center);
        for id in &hidden_refs {
            hidden_chips = hidden_chips.push(chip(id, false));
        }
        let hidden_content: Element<'a, SettingsMessage> = if hidden_refs.is_empty() {
            container(
                text("All modules are on the bar.")
                    .size((scale_sz(0.65)) as f32)
                    .color(theme.text),
            )
            .padding(Padding::from([8.0 * scale, 10.0 * scale]))
            .width(Length::Fill)
            .into()
        } else {
            container(hidden_chips.wrap())
                .padding(Padding::from([8.0 * scale, 10.0 * scale]))
                .width(Length::Fill)
                .into()
        };
        let hidden_sec = section(
            "HIDDEN MODULES",
            hidden_ids.len(),
            true,
            "hidden",
            hidden_content,
        );

        let new_custom_btn = hex_button(
            text("+ Create Custom Bar / Overlay Module")
                .size((scale_sz(0.72)) as f32)
                .bold()
                .color(theme.success),
            Some(SettingsMessage::OpenCustomEditor(None)),
            theme.background,
            theme.success,
            1.5,
            hcut,
            Padding::from([6.0 * scale, 12.0 * scale]),
            Length::Shrink,
        );

        let left_col = column![preview, hidden_sec, new_custom_btn,]
            .spacing(10.0 * scale)
            .width(Length::Fill);

        let detail = self.view_capsule_detail(settings, telemetry, theme, selected);

        let content = MouseArea::new(
            row![
                left_col,
                container(detail).width(Length::Fixed(350.0 * scale)),
            ]
            .spacing(16.0 * scale)
            .align_y(Alignment::Start)
            .width(Length::Fill),
        )
        .on_release(SettingsMessage::EndCapsuleDrag);

        tab_scroll(column![content].width(Length::Fill), settings, theme)
    }

    fn view_capsule_detail<'a>(
        &'a self,
        settings: &'a ShellSettings,
        telemetry: &'a crate::libraries::backend::UnifiedTelemetry,
        theme: &'a ShellTheme,
        selected: Option<&str>,
    ) -> Element<'a, SettingsMessage> {
        let scale = theme.scale;
        let scale_sz = font_scaler(theme);
        let hcut = box_cut(scale);

        let Some(id) = selected else {
            return hex_box(
                text("Select a module chip to edit its row, visibility, and size.")
                    .size((scale_sz(0.75)) as f32)
                    .color(theme.text),
                theme.background,
                theme.text,
                1.5,
                hcut,
                Padding::from([14.0 * scale, 14.0 * scale]),
                Length::Fill,
                Length::Shrink,
            );
        };

        let is_shown = settings.capsule_enabled(id) && capsule_row(settings, id).is_some();
        let current_row = capsule_row(settings, id);
        let name = capsule_display_name(settings, id);

        let badge = hex_box(
            text(if is_shown { "SHOWN" } else { "HIDDEN" })
                .size((scale_sz(0.52)) as f32)
                .bold()
                .color(if is_shown {
                    theme.success
                } else {
                    theme.danger
                }),
            theme.background,
            if is_shown {
                theme.success
            } else {
                theme.danger
            },
            1.0,
            hcut,
            Padding::from([2.0 * scale, 7.0 * scale]),
            Length::Shrink,
            Length::Shrink,
        );

        let head = row![
            text(name)
                .size((scale_sz(1.0)) as f32)
                .bold()
                .color(theme.text),
            row![].width(Length::Fill),
            badge,
        ]
        .align_y(Alignment::Center);

        // Row and placement pickers: two small controls instead of one long row.
        let is_second = current_row == Some("bottom");
        let active_placement = match current_row {
            Some("bottom") => settings.bottom_align(id),
            Some(row) if row != "bottom" => row,
            _ => "",
        };
        let chosen_place = if active_placement.is_empty() {
            "center"
        } else {
            active_placement
        };

        let mut row_btns = row![].spacing(4.0 * scale).align_y(Alignment::Center);
        for (row_id, label) in [("first", "First"), ("second", "Second")] {
            let active = current_row.is_some() && ((row_id == "second") == is_second);
            row_btns = row_btns.push(hex_button(
                text(label)
                    .size((scale_sz(0.6)) as f32)
                    .bold()
                    .color(if active { theme.success } else { theme.text }),
                Some(SettingsMessage::SetCapsulePlacement(
                    id.to_string(),
                    row_id.to_string(),
                    chosen_place.to_string(),
                )),
                if active {
                    theme.background
                } else {
                    theme.surface_alt
                },
                if active { theme.success } else { theme.border },
                1.0,
                hcut,
                Padding::from([5.0 * scale, 2.0 * scale]),
                Length::FillPortion(1),
            ));
        }

        let target_row = if is_second { "second" } else { "first" };
        let mut place_btns = row![].spacing(4.0 * scale).align_y(Alignment::Center);
        for (place_id, label) in [("left", "Left"), ("center", "Center"), ("right", "Right")] {
            let active = active_placement == place_id;
            place_btns = place_btns.push(hex_button(
                text(label)
                    .size((scale_sz(0.6)) as f32)
                    .bold()
                    .color(if active { theme.success } else { theme.text }),
                Some(SettingsMessage::SetCapsulePlacement(
                    id.to_string(),
                    target_row.to_string(),
                    place_id.to_string(),
                )),
                if active {
                    theme.background
                } else {
                    theme.surface_alt
                },
                if active { theme.success } else { theme.border },
                1.0,
                hcut,
                Padding::from([5.0 * scale, 2.0 * scale]),
                Length::FillPortion(1),
            ));
        }

        let row_section = column![
            column![
                text("ROW")
                    .size((scale_sz(0.52)) as f32)
                    .bold()
                    .color(theme.text),
                row_btns,
            ]
            .spacing(5.0 * scale),
            column![
                text("PLACEMENT")
                    .size((scale_sz(0.52)) as f32)
                    .bold()
                    .color(theme.text),
                place_btns,
            ]
            .spacing(5.0 * scale),
        ]
        .spacing(8.0 * scale);

        let spans_rows = settings.module_spans_rows(id);
        let rows_lbl = if spans_rows {
            "Rows: Both"
        } else {
            "Rows: One"
        };
        let rows_btn = hex_button(
            row![
                text("Both bar rows")
                    .size((scale_sz(0.72)) as f32)
                    .color(theme.text),
                row![].width(Length::Fill),
                text(rows_lbl)
                    .size((scale_sz(0.72)) as f32)
                    .bold()
                    .color(if spans_rows {
                        theme.success
                    } else {
                        theme.text
                    }),
            ]
            .align_y(Alignment::Center),
            Some(SettingsMessage::ToggleSpanRows(id.to_string())),
            theme.surface_alt,
            theme.border,
            1.5,
            hcut,
            Padding::from([6.0 * scale, 9.0 * scale]),
            Length::Fill,
        );
        let rows_section = column![
            text("BAR ROWS")
                .size((scale_sz(0.52)) as f32)
                .bold()
                .color(theme.text),
            rows_btn,
            text("Rows: Both makes the module use both bar rows on the left or right side.")
                .size((scale_sz(0.5)) as f32)
                .color(theme.text),
        ]
        .spacing(5.0 * scale);

        // Position line + up/down buttons
        let (pos_txt, can_up, can_down) = if let Some(row) = current_row {
            let list = match row {
                "left" => Some(&settings.modules.bar_left),
                "center" => Some(&settings.modules.bar_center),
                "right" => Some(&settings.modules.bar_right),
                "bottom" => Some(&settings.modules.bar_bottom),
                _ => None,
            };
            if let Some(list) = list {
                let pos = list.iter().position(|x| x == id).unwrap_or(0);
                (
                    format!(
                        "Position {} of {} in {}. Drag chips to reorder.",
                        pos + 1,
                        list.len(),
                        capsule_row_label(row)
                    ),
                    pos > 0,
                    pos + 1 < list.len(),
                )
            } else {
                (
                    "Not in a bar row. Pick a row above.".to_string(),
                    false,
                    false,
                )
            }
        } else {
            (
                "Not in a bar row. Pick a row above.".to_string(),
                false,
                false,
            )
        };
        let small_btn = |label: &'static str, enabled: bool, msg: SettingsMessage| {
            hex_button(
                text(label).size((scale_sz(0.65)) as f32).color(if enabled {
                    theme.text
                } else {
                    theme.border
                }),
                if enabled { Some(msg) } else { None },
                theme.surface_alt,
                theme.border,
                1.0,
                hcut,
                Padding::from([2.0 * scale, 6.0 * scale]),
                Length::Shrink,
            )
        };
        let pos_row = row![
            text(pos_txt)
                .size((scale_sz(0.55)) as f32)
                .color(theme.text)
                .width(Length::Fill),
            small_btn("↑", can_up, SettingsMessage::MoveCapsuleUp(id.to_string())),
            small_btn(
                "↓",
                can_down,
                SettingsMessage::MoveCapsuleDown(id.to_string())
            ),
        ]
        .spacing(4.0 * scale)
        .align_y(Alignment::Center);

        // Visibility
        let vis_btn = hex_button(
            row![
                text("Show on bar")
                    .size((scale_sz(0.72)) as f32)
                    .color(theme.text),
                row![].width(Length::Fill),
                text(if is_shown { "◉ On" } else { "○ Off" })
                    .size((scale_sz(0.72)) as f32)
                    .bold()
                    .color(if is_shown { theme.success } else { theme.text }),
            ]
            .align_y(Alignment::Center),
            Some(SettingsMessage::ToggleCapsuleVisible(id.to_string())),
            theme.surface_alt,
            theme.border,
            1.5,
            hcut,
            Padding::from([6.0 * scale, 9.0 * scale]),
            Length::Fill,
        );
        let vis_section = column![
            text("VISIBILITY")
                .size((scale_sz(0.52)) as f32)
                .bold()
                .color(theme.text),
            vis_btn,
        ]
        .spacing(5.0 * scale);

        // Size section. The custom hub and custom modules offer the ring
        // resizer too: content sizing is their starting point, not a lock.
        let custom_tip = id == "custom" || settings.custom_module(id).is_some();
        let content_sized = matches!(id, "alarm" | "calendar" | "music" | "net" | "clock");
        let has_override = settings.tooltip.tooltip_sizes.contains_key(id);
        let mut size_col = column![text("SIZE")
            .size((scale_sz(0.52)) as f32)
            .bold()
            .color(theme.text)]
        .spacing(5.0 * scale);
        if content_sized {
            let mut r = row![
                text("Auto — fits content")
                    .size((scale_sz(0.68)) as f32)
                    .color(theme.text),
                row![].width(Length::Fill),
            ]
            .align_y(Alignment::Center);
            if has_override {
                r = r.push(hex_button(
                    text("↺ Reset")
                        .size((scale_sz(0.6)) as f32)
                        .color(theme.text),
                    Some(SettingsMessage::ResetTooltipSize(id.to_string())),
                    theme.surface_alt,
                    theme.text,
                    1.0,
                    hcut,
                    Padding::from([2.0 * scale, 6.0 * scale]),
                    Length::Shrink,
                ));
            }
            size_col = size_col.push(r);
        } else {
            let (w_val, h_val) = if custom_tip && !has_override {
                crate::overlays::info_tooltip::size::tip_size(id, settings, telemetry)
                    .map(|s| (s.w, s.h))
                    .unwrap_or_else(|| settings.tooltip_size(id))
            } else {
                settings.tooltip_size(id)
            };
            let (min_w, min_h) = min_size_for(id);
            let mut info = row![
                text(format!("{} × {} px", w_val, h_val))
                    .size((scale_sz(0.68)) as f32)
                    .bold()
                    .color(theme.text),
                row![].width(Length::Fill),
                text(if has_override { "Custom" } else { "Auto" })
                    .size((scale_sz(0.55)) as f32)
                    .color(theme.text),
            ]
            .align_y(Alignment::Center);
            if has_override {
                info = info.push(hex_button(
                    text("↺").size((scale_sz(0.68)) as f32).color(theme.text),
                    Some(SettingsMessage::ResetTooltipSize(id.to_string())),
                    theme.surface_alt,
                    theme.text,
                    1.0,
                    hcut,
                    Padding::from([1.0 * scale, 5.0 * scale]),
                    Length::Shrink,
                ));
            }
            let resizer = crate::overlays::size_resizer::SizeResizer {
                id: id.to_string(),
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
                display_w: 180.0 * scale,
                display_h: 120.0 * scale,
                mirror: !crate::bar::capsules::Capsule::grows_right(settings, id),
            };
            size_col = size_col.push(info).push(
                container(resizer.view())
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            );
            let hint = if custom_tip {
                "Drag the box to resize. Use ↺ for the auto size."
            } else {
                "Drag the box to resize. Use ↺ for the default size."
            };
            size_col = size_col.push(
                text(hint)
                    .size((scale_sz(0.5)) as f32)
                    .color(theme.text),
            );
        }

        // Tray controls
        let mut extras = column![].spacing(8.0 * scale).width(Length::Fill);
        if id == "tray" {
            extras = extras.push(
                text("TRAY OPTIONS")
                    .size((scale_sz(0.52)) as f32)
                    .bold()
                    .color(theme.text),
            );
            extras = extras.push(labeled_slider(
                "Width",
                format!("{}px", settings.bar.tray_width),
                theme,
                0.68,
                segmented_slider(
                    theme,
                    30..=400,
                    settings.bar.tray_width,
                    SettingsMessage::TrayWidth,
                )
                .on_release(SettingsMessage::CommitLive)
                .width(Length::Fill),
            ));
            extras = extras.push(labeled_slider(
                "Icon size",
                format!("{}px", settings.bar.tray_icon_size),
                theme,
                0.68,
                segmented_slider(
                    theme,
                    12..=48,
                    settings.bar.tray_icon_size,
                    SettingsMessage::TrayIconSize,
                )
                .on_release(SettingsMessage::CommitLive)
                .width(Length::Fill),
            ));
            extras = extras.push(labeled_slider(
                "Timeout",
                format!("{}s", settings.bar.tray_timeout_sec),
                theme,
                0.68,
                segmented_slider(
                    theme,
                    0..=30,
                    settings.bar.tray_timeout_sec,
                    SettingsMessage::TrayTimeout,
                )
                .on_release(SettingsMessage::CommitLive)
                .width(Length::Fill),
            ));
        }

        if id == "alarm" {
            extras = extras.push(
                text("ALARM OPTIONS")
                    .size((scale_sz(0.52)) as f32)
                    .bold()
                    .color(theme.text),
            );
            extras = extras.push(
                text_input(
                    "filename.mp3",
                    settings.notifications.alarm_sound.as_deref().unwrap_or(""),
                )
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(SettingsMessage::AlarmSoundChanged)
                .padding(4.0 * scale)
                .size((scale_sz(0.65)) as f32)
                .width(Length::Fill)
                .style(overlay_input_style(theme)),
            );
            extras = extras.push(
                row![
                    hex_button(
                        text("Import")
                            .size((scale_sz(0.62)) as f32)
                            .bold()
                            .color(theme.text),
                        Some(SettingsMessage::ImportAlarmSound),
                        theme.background,
                        theme.text,
                        1.0,
                        hcut,
                        Padding::from([4.0 * scale, 8.0 * scale]),
                        Length::Shrink,
                    ),
                    hex_button(
                        text("Test")
                            .size((scale_sz(0.62)) as f32)
                            .bold()
                            .color(theme.text),
                        Some(SettingsMessage::TestAlarmSound),
                        theme.background,
                        theme.text,
                        1.0,
                        hcut,
                        Padding::from([4.0 * scale, 8.0 * scale]),
                        Length::Shrink,
                    ),
                ]
                .spacing(6.0 * scale),
            );
            extras = extras.push(labeled_slider(
                "Duration",
                format!("{}s", settings.notifications.alarm_sound_duration_sec),
                theme,
                0.62,
                segmented_slider(
                    theme,
                    1..=60,
                    settings.notifications.alarm_sound_duration_sec,
                    SettingsMessage::AlarmSoundDurationChanged,
                )
                .on_release(SettingsMessage::CommitLive)
                .width(Length::Fill),
            ));
            extras = extras.push(labeled_slider(
                "Volume",
                format!("{}%", settings.notifications.alarm_sound_volume),
                theme,
                0.62,
                segmented_slider(
                    theme,
                    0..=100,
                    settings.notifications.alarm_sound_volume,
                    SettingsMessage::AlarmSoundVolumeChanged,
                )
                .on_release(SettingsMessage::CommitLive)
                .width(Length::Fill),
            ));
        }

        if id == "unified" {
            extras = extras.push(
                row![
                    text(format!(
                        "Custom readout modules: {}",
                        settings.modules.unified_items.len()
                    ))
                    .size((scale_sz(0.65)) as f32)
                    .color(theme.text),
                    row![].width(Length::Fill),
                    hex_button(
                        text("Edit modules")
                            .size((scale_sz(0.62)) as f32)
                            .bold()
                            .color(theme.success),
                        Some(SettingsMessage::OpenUnifiedEditor),
                        theme.background,
                        theme.success,
                        1.0,
                        hcut,
                        Padding::from([4.0 * scale, 8.0 * scale]),
                        Length::Shrink,
                    ),
                ]
                .align_y(Alignment::Center)
                .width(Length::Fill),
            );
        }

        if id == "custom" {
            extras = extras.push(
                row![
                    text(format!(
                        "Custom modules: {}",
                        settings.modules.custom_modules.len()
                    ))
                    .size((scale_sz(0.65)) as f32)
                    .color(theme.text),
                    row![].width(Length::Fill),
                    hex_button(
                        text("Edit modules")
                            .size((scale_sz(0.62)) as f32)
                            .bold()
                            .color(theme.success),
                        Some(SettingsMessage::OpenCustomEditor(None)),
                        theme.background,
                        theme.success,
                        1.0,
                        hcut,
                        Padding::from([4.0 * scale, 8.0 * scale]),
                        Length::Shrink,
                    ),
                ]
                .align_y(Alignment::Center)
                .width(Length::Fill),
            );
        }

        if let Some(cm) = settings.custom_module(id) {
            extras = extras.push(
                row![
                    text(format!("Custom module ({})", cm.name))
                        .size((scale_sz(0.62)) as f32)
                        .color(theme.text),
                    row![].width(Length::Fill),
                    hex_button(
                        text("Edit")
                            .size((scale_sz(0.62)) as f32)
                            .bold()
                            .color(theme.success),
                        Some(SettingsMessage::OpenCustomEditor(Some(cm.id.clone()))),
                        theme.background,
                        theme.success,
                        1.0,
                        hcut,
                        Padding::from([4.0 * scale, 8.0 * scale]),
                        Length::Shrink,
                    ),
                    hex_button(
                        text("Delete")
                            .size((scale_sz(0.62)) as f32)
                            .bold()
                            .color(theme.danger),
                        Some(SettingsMessage::DeleteCustomModule(cm.id.clone())),
                        theme.background,
                        theme.danger,
                        1.0,
                        hcut,
                        Padding::from([4.0 * scale, 8.0 * scale]),
                        Length::Shrink,
                    ),
                ]
                .align_y(Alignment::Center)
                .width(Length::Fill),
            );
        }

        hex_box(
            column![
                head,
                row_section,
                rows_section,
                pos_row,
                vis_section,
                size_col,
                extras
            ]
                .spacing(14.0 * scale)
                .width(Length::Fill),
            theme.background,
            theme.text,
            1.5,
            hcut,
            Padding::from([12.0 * scale, 12.0 * scale]),
            Length::Fill,
            Length::Shrink,
        )
    }

    fn view_bar_layout_style<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        let scale = theme.scale;
        let scale_sz = font_scaler(theme);
        let hcut = box_cut(scale);

        let mk_toggle = move |label: &'static str, active: bool, msg: SettingsMessage| {
            let bg = if active {
                theme.success
            } else {
                theme.background
            };
            let fg = if active { Color::BLACK } else { theme.text };
            let border = if active { theme.success } else { theme.text };
            hex_button(
                text(label).size((scale_sz(0.7)) as f32).bold().color(fg),
                Some(msg),
                bg,
                border,
                1.0,
                hcut,
                Padding::from([4.0 * scale, 10.0 * scale]),
                Length::Shrink,
            )
        };

        // ── Monitor picker ────────────────────────────────
        let mut mon_row: iced::widget::Row<'a, SettingsMessage> = iced::widget::Row::new()
            .spacing(8.0 * scale)
            .align_y(Alignment::Center)
            .push(
                text("Bar Monitor:")
                    .size((scale_sz(0.85)) as f32)
                    .bold()
                    .color(theme.text),
            );
        let mut monitors = vec!["All".to_string()];
        monitors.extend(crate::bar::tooltip_spawn::cached_output_names());
        let current = settings.notifications.bar_monitor.clone();
        if !current.is_empty() && !monitors.contains(&current) {
            monitors.push(current);
        }
        for m in monitors {
            mon_row = mon_row.push(select_pill(
                m.clone(),
                settings.notifications.bar_monitor == m,
                scale_sz(0.65) as f32,
                [3, 10],
                theme,
                SettingsMessage::SelectBarMonitor(m),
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
        .spacing(8.0 * scale)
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
        .spacing(8.0 * scale)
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
        .spacing(8.0 * scale)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .wrap()
        .into();

        let bg_image_card: Element<'a, SettingsMessage> = hex_box(
            column![
                row![
                    text("BAR BACKGROUND IMAGE")
                        .size((scale_sz(0.85)) as f32)
                        .bold()
                        .color(theme.success),
                    row![].width(Length::Fill),
                    hex_button(
                        text("Clear")
                            .size((scale_sz(0.65)) as f32)
                            .color(if settings.bar.bar_background.is_empty() {
                                theme.muted
                            } else {
                                theme.danger
                            }),
                        (!settings.bar.bar_background.is_empty())
                            .then_some(SettingsMessage::BarBackgroundChanged(String::new())),
                        Color::TRANSPARENT,
                        theme.danger,
                        1.0,
                        hcut,
                        Padding::from([3.0 * scale, 10.0 * scale]),
                        Length::Shrink,
                    ),
                ]
                .spacing(8.0 * scale)
                .align_y(Alignment::Center)
                .width(Length::Fill),
                row![
                    text_input(
                        "Choose a GIF or image (empty = theme colour)",
                        &settings.bar.bar_background,
                    )
                    .font(shell_font(iced::font::Weight::Normal))
                    .on_input(SettingsMessage::BarBackgroundChanged)
                    .padding(6.0 * scale)
                    .size((scale_sz(0.7)) as f32)
                    .width(Length::Fill)
                    .style(overlay_input_style(theme)),
                    hex_button(
                        text("📁 Browse…")
                            .size((scale_sz(0.68)) as f32)
                            .bold()
                            .color(theme.success),
                        Some(SettingsMessage::PickBarBackground),
                        theme.background,
                        theme.success,
                        1.0,
                        hcut,
                        Padding::from([5.0 * scale, 10.0 * scale]),
                        Length::Shrink,
                    ),
                ]
                .spacing(6.0 * scale)
                .align_y(Alignment::Center)
                .width(Length::Fill),
                text("Use Browse… to search your files, or type a path. A GIF plays as the bar background; PNG, JPG and WebP also work. The picture crops to fill the bar and capsule fills become see-through.")
                    .size((scale_sz(0.55)) as f32)
                    .color(theme.muted),
            ]
            .spacing(6.0 * scale)
            .width(Length::Fill),
            Color::from_rgb8(18, 20, 26),
            theme.border,
            1.5,
            hcut,
            Padding::from([10.0 * scale, 14.0 * scale]),
            Length::Fill,
            Length::Shrink,
        );

        let burn_minutes = (settings.bar.burn_in_interval_sec / 60).clamp(1, 60);
        let burn_px = settings.bar.burn_in_shift_px.clamp(1, BURN_IN_MAX_SHIFT_PX);
        let burn_deg = settings
            .bar
            .burn_in_color_shift
            .clamp(0, BURN_IN_MAX_COLOR_SHIFT_DEG);
        let burn_in_card: Element<'a, SettingsMessage> = hex_box(
            column![
                row![
                    text("ANTI-BURN-IN")
                        .size((scale_sz(0.85)) as f32)
                        .bold()
                        .color(theme.success),
                    select_pill(
                        "Off",
                        !settings.bar.burn_in_enabled,
                        scale_sz(0.65) as f32,
                        [3, 10],
                        theme,
                        SettingsMessage::SetBurnInEnabled(false),
                    ),
                    select_pill(
                        "On",
                        settings.bar.burn_in_enabled,
                        scale_sz(0.65) as f32,
                        [3, 10],
                        theme,
                        SettingsMessage::SetBurnInEnabled(true),
                    ),
                    text("Moves the bar a few pixels so bright parts do not stay in one place.")
                        .size((scale_sz(0.55)) as f32)
                        .color(theme.muted),
                ]
                .spacing(8.0 * scale)
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .wrap(),
                row![
                    slider_row!(
                        "Shift Every",
                        format!("{} min", burn_minutes),
                        theme,
                        0.8,
                        1..=60,
                        burn_minutes as u32,
                        |v: u32| SettingsMessage::BurnInInterval(v as u64 * 60),
                    )
                    .width(Length::FillPortion(1)),
                    slider_row!(
                        "Shift Distance",
                        format!("{} px", burn_px),
                        theme,
                        0.8,
                        1..=BURN_IN_MAX_SHIFT_PX,
                        burn_px,
                        SettingsMessage::BurnInShiftPx,
                    )
                    .width(Length::FillPortion(1)),
                    slider_row!(
                        "Color Shift",
                        format!("{}°", burn_deg),
                        theme,
                        0.8,
                        0..=BURN_IN_MAX_COLOR_SHIFT_DEG,
                        burn_deg,
                        SettingsMessage::BurnInColorShift,
                    )
                    .width(Length::FillPortion(1)),
                ]
                .spacing(20.0 * scale)
                .width(Length::Fill),
            ]
            .spacing(10.0 * scale)
            .width(Length::Fill),
            Color::from_rgb8(18, 20, 26),
            theme.border,
            1.5,
            hcut,
            Padding::from([10.0 * scale, 14.0 * scale]),
            Length::Fill,
            Length::Shrink,
        );

        let top_sliders: Element<'a, SettingsMessage> = column![
            row![
                slider_row!(
                    "Top Bar Height",
                    format!("{}px", settings.bar.bar_height),
                    theme,
                    0.8,
                    28..=90,
                    settings.bar.bar_height,
                    SettingsMessage::BarHeight,
                )
                .width(Length::FillPortion(1)),
                slider_row!(
                    "Global Font Size",
                    format!("{}px", settings.bar.global_font_size),
                    theme,
                    0.8,
                    8..=32,
                    settings.bar.global_font_size,
                    SettingsMessage::GlobalFontSize,
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(20.0 * scale)
            .width(Length::Fill),
            row![
                slider_row!(
                    "Capsule Spacing",
                    format!("{}px", settings.bar.safe_capsule_spacing()),
                    theme,
                    0.8,
                    settings.bar.min_capsule_spacing()..=40,
                    settings.bar.safe_capsule_spacing(),
                    SettingsMessage::CapsuleSpacing,
                )
                .width(Length::FillPortion(1)),
                slider_row!(
                    "Capsule Slant Width",
                    format!("{}px", settings.bar.slant_width as u32),
                    theme,
                    0.8,
                    0..=40,
                    settings.bar.slant_width as u32,
                    SettingsMessage::SlantWidth,
                )
                .width(Length::FillPortion(1)),
                slider_row!(
                    "Capsule Internal Padding",
                    format!("{}px", settings.bar.capsule_internal_padding),
                    theme,
                    0.8,
                    0..=60,
                    settings.bar.capsule_internal_padding,
                    SettingsMessage::CapsuleInternalPadding,
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(20.0 * scale)
            .width(Length::Fill),
        ]
        .spacing(12.0 * scale)
        .width(Length::Fill)
        .into();

        // One column per offset slot: slider shows the effective value (auto or
        // override), marks "(auto)" when it is None, and the reset clears it.
        let offset_col = |label: &'static str,
                          auto: bool,
                          eff: i32,
                          on_change: fn(i32) -> SettingsMessage,
                          on_reset: SettingsMessage|
         -> Element<'a, SettingsMessage> {
            let val = if auto {
                format!("{}px (auto)", eff)
            } else {
                format!("{}px", eff)
            };
            column![
                row![
                    text(label)
                        .size((scale_sz(0.8)) as f32)
                        .bold()
                        .color(theme.text),
                    row![].width(Length::Fill),
                    text(val)
                        .size((scale_sz(0.8)) as f32)
                        .bold()
                        .color(theme.text),
                    hex_button(
                        text(if auto { " " } else { "↺" })
                            .size(11.0 * scale)
                            .color(if auto { theme.text } else { theme.warning }),
                        if auto { None } else { Some(on_reset) },
                        if auto {
                            Color::TRANSPARENT
                        } else {
                            theme.surface_alt
                        },
                        if auto {
                            Color::TRANSPARENT
                        } else {
                            theme.warning
                        },
                        if auto { 0.0 } else { 1.0 },
                        hcut,
                        Padding::from([2.0 * scale, 6.0 * scale]),
                        Length::Shrink,
                    ),
                ]
                .spacing(4.0 * scale)
                .align_y(Alignment::Center),
                segmented_slider(theme, -50..=100, eff, on_change)
                    .on_release(SettingsMessage::CommitLive)
                    .width(Length::Fill),
            ]
            .spacing(3.0 * scale)
            .width(Length::FillPortion(1))
            .into()
        };
        let offsets_row: Element<'a, SettingsMessage> = row![
            offset_col(
                "Tooltip Left Offset",
                settings.tooltip.tooltip_offset_left.is_none(),
                settings.effective_tooltip_offset_left(),
                SettingsMessage::TooltipOffsetLeft,
                SettingsMessage::TooltipOffsetLeftReset,
            ),
            offset_col(
                "Tooltip Right Offset",
                settings.tooltip.tooltip_offset_right.is_none(),
                settings.effective_tooltip_offset_right(),
                SettingsMessage::TooltipOffsetRight,
                SettingsMessage::TooltipOffsetRightReset,
            ),
        ]
        .spacing(20.0 * scale)
        .width(Length::Fill)
        .into();
        let anim_sliders: Element<'a, SettingsMessage> = column![
            row![
                slider_row!(
                    "Tooltip Drop Speed",
                    format!("{}ms", settings.tooltip.tooltip_drop_ms),
                    theme,
                    0.8,
                    5..=100,
                    (settings.tooltip.tooltip_drop_ms / 10).clamp(5, 100),
                    |v: u32| SettingsMessage::TooltipDropMs(v * 10),
                )
                .width(Length::FillPortion(1)),
                slider_row!(
                    "Tooltip Expand Speed",
                    format!("{}ms", settings.tooltip.tooltip_expand_ms),
                    theme,
                    0.8,
                    5..=100,
                    (settings.tooltip.tooltip_expand_ms / 10).clamp(5, 100),
                    |v: u32| SettingsMessage::TooltipExpandMs(v * 10),
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(20.0 * scale)
            .width(Length::Fill),
            row![
                slider_row!(
                    "Tooltip Pause Time",
                    format!("{}ms", settings.tooltip.tooltip_pause_ms),
                    theme,
                    0.8,
                    0..=100,
                    (settings.tooltip.tooltip_pause_ms / 10).min(100),
                    |v: u32| SettingsMessage::TooltipPauseMs(v * 10),
                )
                .width(Length::FillPortion(1)),
                slider_row!(
                    "Tooltip Text Size",
                    format!("{}px", settings.bar.tooltip_font_size),
                    theme,
                    0.8,
                    8..=28,
                    settings.bar.tooltip_font_size,
                    SettingsMessage::TooltipFontSize,
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(20.0 * scale)
            .width(Length::Fill),
            offsets_row,
        ]
        .spacing(12.0 * scale)
        .width(Length::Fill)
        .into();

        tab_scroll(
            column![
                text("BAR GEOMETRY, SHAPES & TOOLTIPS")
                    .size((scale_sz(1.0)) as f32)
                    .bold()
                    .color(theme.success),
                mon_row.wrap(),
                bg_bar_row,
                module_slants_row,
                module_shape_row,
                bg_image_card,
                burn_in_card,
                top_sliders,
                anim_sliders,
            ]
            .spacing(16.0 * scale)
            .width(Length::Fill),
            settings,
            theme,
        )
    }
}
