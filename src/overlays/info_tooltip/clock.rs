use super::*;
use iced::widget::column;

/// Height of one zone box: its name over its code, with room around them. The
/// sizer reads the same height.
pub(super) fn zone_h(fs: u16) -> f32 {
    crate::libraries::style::line_h(fs as f32 - 2.0, 1)
        + crate::libraries::style::line_h(fs as f32 - 3.0, 1)
        + 12.0
}

impl App {
    pub(super) fn render_clock<'a>(
        &'a self,
        cols: &'a Vec<crate::libraries::backend::WorldZoneColumn>,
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
        let success = a(t.success);
        // Each zone's bubble is drawn in the module's own shape.
        let bubble = self.shell.bubbles();
        // One zone column inside the body: the grid spaces three of them.
        let item_w = ((spec.inner_w() - 24.0) / 3.0).max(60.0);
        let item_h = zone_h(fs);

        let header_h = crate::libraries::style::header_h(fs);
        let header = header_row("WORLD CLOCK", text_col, fs, None);
        col = spec.push(col, &mut y, header, header_h, gap);

        let mut grid_row = row![].spacing(12).width(Length::Fill);
        for c in cols {
            let mut col_widget = column![].spacing(6).width(Length::FillPortion(1));
            col_widget = col_widget.push(
                text(c.title)
                    .size((fs - 1) as f32)
                    .bold()
                    .color(muted)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            );
            for (name, code, time, is_me) in &c.zones {
                let t_color = if *is_me { success } else { text_col };
                let is_me_val = *is_me;
                let bg = if is_me_val {
                    Some(a(t.surface_alt))
                } else {
                    None
                };
                let border_c = if is_me_val {
                    success
                } else {
                    Color::TRANSPARENT
                };

                let item_style = BubbleStyle {
                    border_width: if is_me_val { 1.0 } else { 0.0 },
                    ..bubble
                };
                let item = shaped_bubble(
                    item_style,
                    bg.unwrap_or(Color::TRANSPARENT),
                    border_c,
                    item_w,
                    item_h,
                    6.0,
                    row![
                        column![
                            text(*name)
                                .size((fs - 2) as f32)
                                .bold()
                                .color(t_color)
                                .wrapping(iced::widget::text::Wrapping::None),
                            text(*code)
                                .size((fs - 3) as f32)
                                .color(muted)
                                .wrapping(iced::widget::text::Wrapping::None),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        text(time)
                            .size((fs + 1) as f32)
                            .bold()
                            .color(t_color)
                            .wrapping(iced::widget::text::Wrapping::None),
                    ]
                    .align_y(Alignment::Center),
                );
                col_widget = col_widget.push(item);
            }
            grid_row = grid_row.push(col_widget);
        }

        // The panel is sized to the fullest zone column, so the grid takes the
        // room under the header instead of a fixed five rows.
        let grid_h =
            (spec.total_h - crate::libraries::style::V_PAD * 2.0 - header_h - gap).max(120.0);
        col = col.push(spec.row(grid_row.into(), y + grid_h * 0.5, grid_h));
        *y_ref = y;
        col
    }
}
