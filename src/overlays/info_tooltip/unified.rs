use super::*;

/// Height of one module row, the characters of its status the row shows, and
/// the width its action button is given. `size` reads all three.
pub(super) fn row_h(fs: u16) -> f32 {
    fs as f32 + 12.0
}
pub(super) const MSG_CHARS: usize = 24;
pub(super) const BTN_SLOT: f32 = 160.0;

impl App {
    pub(super) fn render_unified<'a>(
        &'a self,
        custom_items: &'a [crate::libraries::backend::unified::checks::UnifiedItemStatus],
        mut col: iced::widget::Column<'a, Message>,
        y_ref: &mut f32,
        ctx: TipCtx<'_>,
    ) -> iced::widget::Column<'a, Message> {
        let TipCtx {
            t,
            settings,
            spec,
            alpha,
            ..
        } = ctx;
        let mut y = *y_ref;
        let a = crate::libraries::style::fade(alpha);
        let text_col = a(t.text);
        let muted = a(t.muted);
        let fs = settings.bar.tooltip_font_size;
        let gap = crate::libraries::style::GAP;
        let danger = a(t.danger);
        let success = a(t.success);
        let fs_sm = crate::libraries::style::small_fs(fs);
        let bubble = self.shell.bubbles();

        let header_h = crate::libraries::style::header_h(fs);
        let edit_h = (header_h - 4.0).max(20.0);
        let edit_w = (3.0 * (fs_sm as f32 * 0.62) + bubble.pad(edit_h) * 2.0 + 16.0).max(52.0);
        let edit_btn = header_action(
            "+/-",
            Message::UnifiedOpenEditor,
            t,
            alpha,
            bubble,
            edit_w,
            edit_h,
            fs_sm,
        );

        let header = header_row("SYSTEM", text_col, fs, Some(edit_btn));
        col = spec.push(col, &mut y, header, header_h, gap);

        let row_h = row_h(fs);
        if custom_items.is_empty() {
            let msg_h = crate::libraries::style::text_row_h(fs);
            let msg: Element<'_, Message> = text("(no modules — click +/- to add)")
                .size((fs - 2) as f32)
                .color(muted)
                .into();
            col = spec.push(col, &mut y, msg, msg_h, gap);
        } else {
            for (idx, item) in custom_items.iter().enumerate() {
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
                    let truncated: String = item.message.chars().take(MSG_CHARS).collect();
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
                    row_el = row_el.push(action_button(
                        lbl,
                        Message::UnifiedAction(idx, btn.button_idx),
                        t,
                        alpha,
                        &ActionRow { row_h, fs, bubble },
                    ));
                }

                col = spec.push(col, &mut y, row_el.into(), row_h, gap);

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
                        btn_row = btn_row.push(action_button(
                            lbl,
                            Message::UnifiedAction(idx, btn.button_idx),
                            t,
                            alpha,
                            &ActionRow { row_h, fs, bubble },
                        ));
                    }
                    col = spec.push(col, &mut y, btn_row.into(), row_h, gap);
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
            col = spec.push(col, &mut y, err_el, err_h, gap);
        }

        *y_ref = y;
        col
    }
}
