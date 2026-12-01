use super::*;

impl App {
    pub(super) fn render_unified<'a>(
        &'a self,
        custom_items: &'a [crate::libraries::backend::unified::checks::UnifiedItemStatus],
        mut col: iced::widget::Column<'a, Message>,
        y_ref: &mut f32,
        t: &ShellTheme,
        settings: &ShellSettings,
        total_h: f32,
        slant_h: f32,
        slant_right: bool,
        safe: f32,
        w_f: f32,
        alpha: f32,
    ) -> iced::widget::Column<'a, Message> {
        let mut y = *y_ref;
        let a = move |color: Color| Color {
            a: color.a * alpha,
            ..color
        };
        let text_col = a(t.text);
        let muted = a(t.muted);
        let fs = settings.tooltip_font_size;
        let gap = 8.0_f32;
        let danger = a(t.danger);
        let success = a(t.success);
        let surf_col = a(t.surface_alt);
        let fs_sm = fs.saturating_sub(2).max(10) as f32;

        let header_h = fs as f32 + 16.0;
        let edit_btn = button(
            text("+/-")
                .size(fs_sm)
                .bold()
                .color(success)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .on_press(Message::UnifiedOpenEditor)
        .padding([3, 10])
        .style(move |_t, _s| button::Style {
            background: Some(iced::Background::Color(surf_col)),
            border: iced::Border {
                color: success,
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });

        let header = row![
            text("SYSTEM")
                .size((fs.max(14)) as f32)
                .bold()
                .color(text_col),
            iced::widget::space::horizontal(),
            edit_btn,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);

        col = col.push(slanted_row(
            header.into(),
            y + header_h * 0.5,
            total_h,
            slant_h,
            slant_right,
            safe,
            w_f,
            header_h,
        ));
        y += header_h + gap;

        if custom_items.is_empty() {
            let msg_h = fs as f32 + 8.0;
            let msg: Element<'_, Message> = text("(no modules — click +/- to add)")
                .size((fs - 2) as f32)
                .color(muted)
                .into();
            col = col.push(slanted_row(
                msg,
                y + msg_h * 0.5,
                total_h,
                slant_h,
                slant_right,
                safe,
                w_f,
                msg_h,
            ));
            y += msg_h + gap;
        } else {
            for (idx, item) in custom_items.iter().enumerate() {
                let row_h = fs as f32 + 12.0;
                let dot = if item.is_ok { "●" } else { "○" };
                let dot_color = if item.is_ok { success } else { danger };

                let is_busy_here = self
                    .unified_active_btn
                    .is_some_and(|(item_i, _)| item_i == idx);
                let msg_str = if is_busy_here {
                    " (working...)".to_string()
                } else if item.message.is_empty() {
                    String::new()
                } else {
                    let truncated: String = item.message.chars().take(24).collect();
                    format!(" ({})", truncated)
                };

                let mut row_el = row![
                    text(dot).size((fs) as f32).color(dot_color),
                    text(&item.name)
                        .size((fs - 1) as f32)
                        .color(text_col)
                        .width(Length::Fill),
                    text(msg_str).size((fs - 3) as f32).color(muted),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill);

                let inline_single = item.buttons.len() == 1;
                if inline_single {
                    let btn = &item.buttons[0];
                    let lbl = if self.unified_active_btn == Some((idx, btn.button_idx)) {
                        "…"
                    } else {
                        btn.label.as_str()
                    };
                    let btn_w = ((lbl.chars().count() as f32) * (fs as f32 * 0.58) + 20.0)
                        .clamp(44.0, 140.0);
                    let action_btn = make_slanted_button(
                        lbl.into(),
                        Message::UnifiedAction(idx, btn.button_idx),
                        a(t.background),
                        a(t.text),
                        a(t.text),
                        4.0,
                        fs - 3,
                    );
                    row_el = row_el.push(
                        container(action_btn)
                            .width(Length::Fixed(btn_w))
                            .height(Length::Fixed(row_h - 2.0)),
                    );
                }

                col = col.push(slanted_row(
                    row_el.into(),
                    y + row_h * 0.5,
                    total_h,
                    slant_h,
                    slant_right,
                    safe,
                    w_f,
                    row_h,
                ));
                y += row_h + gap;

                if item.buttons.len() > 1 {
                    let mut btn_row = row![iced::widget::space::horizontal()]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .width(Length::Fill);
                    for btn in &item.buttons {
                        let lbl = if self.unified_active_btn == Some((idx, btn.button_idx)) {
                            "…"
                        } else {
                            btn.label.as_str()
                        };
                        let btn_w = ((lbl.chars().count() as f32) * (fs as f32 * 0.58) + 20.0)
                            .clamp(44.0, 140.0);
                        let action_btn = make_slanted_button(
                            lbl.into(),
                            Message::UnifiedAction(idx, btn.button_idx),
                            a(t.background),
                            a(t.text),
                            a(t.text),
                            4.0,
                            fs - 3,
                        );
                        btn_row = btn_row.push(
                            container(action_btn)
                                .width(Length::Fixed(btn_w))
                                .height(Length::Fixed(row_h - 2.0)),
                        );
                    }
                    col = col.push(slanted_row(
                        btn_row.into(),
                        y + row_h * 0.5,
                        total_h,
                        slant_h,
                        slant_right,
                        safe,
                        w_f,
                        row_h,
                    ));
                    y += row_h + gap;
                }
            }
        }

        if let Some(ref err) = self.unified_toggle_error {
            let err_h = (fs as f32) * 2.4 + 8.0;
            let err_el: Element<'_, Message> = text(format!("⚠ {}", err))
                .size((fs - 3) as f32)
                .color(danger)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .into();
            col = col.push(slanted_row(
                err_el,
                y + err_h * 0.5,
                total_h,
                slant_h,
                slant_right,
                safe,
                w_f,
                err_h,
            ));
            y += err_h + gap;
        }

        *y_ref = y;
        col
    }
}
