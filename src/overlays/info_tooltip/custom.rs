use super::*;
use iced::widget::column;

impl App {
    pub(super) fn render_custom<'a>(
        &'a self,
        mut col: iced::widget::Column<'a, Message>,
        y_ref: &mut f32,
        t: &ShellTheme,
        settings: &ShellSettings,
        total_h: f32,
        slant_h: f32,
        slant_right: bool,
        safe: f32,
        _w_f: f32,
        alpha: f32,
    ) -> iced::widget::Column<'a, Message> {
        let mut y = *y_ref;
        let a = move |color: Color| Color { a: color.a * alpha, ..color };
        let text_col = a(t.text);
        let muted = a(t.muted);
        let fs = settings.tooltip_font_size;
        let fs_sm = fs.saturating_sub(2).max(10);
        let gap = 8.0_f32;
        let slant_side = if slant_right {
            SlantSide::Right
        } else {
            SlantSide::Left
        };

        let header_h = fs as f32 + 16.0;
        let btn_h = (header_h - 4.0).max(20.0);
        let btn_slant = slant_h * (btn_h / total_h.max(1.0));
        let create_btn = container(make_slanted_button_styled(
            "+ Create".into(),
            Message::CustomOpenEditor(None),
            a(t.surface_alt),
            a(t.success),
            a(t.success),
            t.control_border_width,
            btn_slant,
            slant_side,
            fs_sm,
        ))
        .width(Length::Fixed(96.0))
        .height(Length::Fixed(btn_h));

        let spec = self.shell.row_spec(safe);
        let header = row![
            text("CUSTOM MODULE")
                .size((fs) as f32)
                .bold()
                .color(text_col),
            iced::widget::space::horizontal(),
            create_btn,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);
        col = spec.push(col, &mut y, header.into(), header_h, gap);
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
        t: &ShellTheme,
        settings: &ShellSettings,
        total_h: f32,
        slant_h: f32,
        slant_right: bool,
        safe: f32,
        _w_f: f32,
        alpha: f32,
    ) -> iced::widget::Column<'a, Message> {
        let mut y = *y_ref;
        let a = move |color: Color| Color {
            a: color.a * alpha,
            ..color
        };
        let text_col = a(t.text);
        let muted = a(t.muted);
        let danger = a(t.danger);
        let success = a(t.success);
        let fs = settings.tooltip_font_size;
        let fs_sm = fs.saturating_sub(2).max(10);
        let gap = 8.0_f32;
        let slant_side = if slant_right {
            SlantSide::Right
        } else {
            SlantSide::Left
        };

        let header_h = fs as f32 + 16.0;
        let edit_h = (header_h - 4.0).max(20.0);
        let edit_slant = slant_h * (edit_h / total_h.max(1.0));
        let edit_btn = container(make_slanted_button_styled(
            "Edit".into(),
            Message::CustomOpenEditor(Some(def.id.clone())),
            a(t.surface_alt),
            success,
            success,
            t.control_border_width,
            edit_slant,
            slant_side,
            fs_sm,
        ))
        .width(Length::Fixed(64.0))
        .height(Length::Fixed(edit_h));

        let spec = self.shell.row_spec(safe);
        let header = row![
            text(def.name.to_uppercase())
                .size((fs.max(14)) as f32)
                .bold()
                .color(if ok { text_col } else { danger }),
            iced::widget::space::horizontal(),
            edit_btn,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);
        col = spec.push(col, &mut y, header.into(), header_h, gap);

        let lines: Vec<&str> = body.lines().take(12).collect();
        if lines.is_empty() {
            let msg_h = fs as f32 + 8.0;
            let el: Element<'_, Message> = text("(no output)")
                .size((fs - 2) as f32)
                .color(muted)
                .into();
            col = spec.push(col, &mut y, el, msg_h, gap);
        } else {
            let line_h = fs as f32 + 8.0;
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
                let btn_h = (row_h - 2.0).max(18.0);
                let btn_slant = slant_h * (btn_h / total_h.max(1.0));
                let btn_w = ((lbl.chars().count() as f32) * (fs as f32 * 0.58)
                    + btn_slant * 2.0
                    + 16.0)
                    .clamp(48.0, 160.0);
                let action_btn = make_slanted_button_styled(
                    lbl.into(),
                    Message::CustomAction(idx),
                    a(t.background),
                    a(t.text),
                    a(t.text),
                    t.control_border_width,
                    btn_slant,
                    slant_side,
                    fs - 3,
                );
                btn_row = btn_row.push(
                    container(action_btn)
                        .width(Length::Fixed(btn_w))
                        .height(Length::Fixed(btn_h)),
                );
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
