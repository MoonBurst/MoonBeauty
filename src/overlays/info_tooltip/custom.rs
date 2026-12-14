use super::*;
use iced::widget::column;

/// Body lines a custom module shows, and the height of one at `fs`. The sizer
/// reads both.
pub(super) const MAX_LINES: usize = 12;
/// Width of the header's Edit button. `size` reads it too.
pub(super) const EDIT_W: f32 = 64.0;

impl App {
    pub(super) fn render_custom<'a>(
        &'a self,
        mut col: iced::widget::Column<'a, Message>,
        y_ref: &mut f32,
        ctx: TipCtx<'_>,
    ) -> iced::widget::Column<'a, Message> {
        let TipCtx {
            t, spec, fs, alpha, ..
        } = ctx;
        let mut y = *y_ref;
        let a = crate::libraries::style::fade(alpha);
        let text_col = a(t.text);
        let muted = a(t.muted);
        let fs_sm = crate::libraries::style::small_fs(fs);
        let gap = crate::libraries::style::GAP;
        let bubble = self.shell.bubbles();

        let header_h = crate::libraries::style::header_h(fs);
        let btn_h = (header_h - 4.0).max(20.0);
        let create_btn = header_action(
            "+ Create",
            Message::CustomOpenEditor(None),
            t,
            alpha,
            bubble,
            96.0,
            btn_h,
            fs_sm,
        );
        let header = header_row("CUSTOM MODULE", text_col, fs, Some(create_btn));
        col = spec.push(col, &mut y, header, header_h, gap);
        let msg = text("Create standalone capsules & overlays via + Create")
            .size((fs) as f32)
            .color(muted)
            .into();
        col = spec.push(col, &mut y, msg, 20.0, 0.0);
        *y_ref = y;
        col
    }

    pub(super) fn render_custom_module<'a>(
        &'a self,
        def: &'a crate::libraries::config::settings::CustomModuleDef,
        body: &'a str,
        ok: bool,
        mut col: iced::widget::Column<'a, Message>,
        y_ref: &mut f32,
        ctx: TipCtx<'_>,
    ) -> iced::widget::Column<'a, Message> {
        let TipCtx {
            t, spec, fs, alpha, ..
        } = ctx;
        let mut y = *y_ref;
        let a = crate::libraries::style::fade(alpha);
        let text_col = a(t.text);
        let muted = a(t.muted);
        let danger = a(t.danger);
        let fs_sm = crate::libraries::style::small_fs(fs);
        let gap = crate::libraries::style::GAP;

        let header_h = crate::libraries::style::header_h(fs);
        let edit_h = (header_h - 4.0).max(20.0);
        let bubble = self.shell.bubbles();
        let edit_btn = header_action(
            "Edit",
            Message::CustomOpenEditor(Some(def.id.clone())),
            t,
            alpha,
            bubble,
            EDIT_W,
            edit_h,
            fs_sm,
        );
        let header = header_row(
            def.name.to_uppercase(),
            if ok { text_col } else { danger },
            fs,
            Some(edit_btn),
        );
        col = spec.push(col, &mut y, header, header_h, gap);

        let lines: Vec<&str> = body.lines().take(MAX_LINES).collect();
        if lines.is_empty() {
            let msg_h = crate::libraries::style::text_row_h(fs);
            let el: Element<'_, Message> = text("(no output)")
                .size((fs - 2) as f32)
                .color(muted)
                .into();
            col = spec.push(col, &mut y, el, msg_h, gap);
        } else {
            let line_h = crate::libraries::style::text_row_h(fs);
            let mut text_col_w = column![].spacing(2).width(Length::Fill);
            for l in lines {
                let row_el: Element<'_, Message> = text(l)
                    .size(fs_sm as f32)
                    .font(iced::Font::MONOSPACE)
                    .color(text_col)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into();
                text_col_w = spec.push(text_col_w, &mut y, row_el, line_h, 2.0);
            }
            col = col.push(text_col_w);
            y += gap;
        }

        if !def.buttons.is_empty() {
            let row_h = fs as f32 + 12.0;
            let mut btn_row = row![iced::widget::space::horizontal()]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill);
            for (idx, btn) in def.buttons.iter().enumerate() {
                let lbl = if self.custom_active_btn == Some(idx) {
                    "…"
                } else {
                    btn.label.split('|').next().unwrap_or(&btn.label).trim()
                };
                btn_row = btn_row.push(action_button(
                    lbl,
                    Message::CustomAction(idx),
                    t,
                    alpha,
                    &ActionRow { row_h, fs, bubble },
                ));
            }
            col = spec.push(col, &mut y, btn_row.into(), row_h, gap);
        }

        if let Some(ref err) = self.custom_error {
            let err_h = (fs as f32) * 2.0 + 8.0;
            let el: Element<'_, Message> = text(format!("⚠ {}", err))
                .size((fs - 3) as f32)
                .color(danger)
                .into();
            col = spec.push(col, &mut y, el, err_h, gap);
        }

        *y_ref = y;
        col
    }
}
