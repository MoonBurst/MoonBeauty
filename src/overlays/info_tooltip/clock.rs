use super::*;
use iced::widget::column;

/// Height of one zone box: its name over its code, with room around them. The
/// sizer reads the same height.
pub(super) fn zone_h(fs: u16) -> f32 {
    crate::libraries::style::line_h(fs.saturating_sub(2) as f32, 1)
        + crate::libraries::style::line_h(fs.saturating_sub(3) as f32, 1)
        + 12.0
}

const COLUMN_GAP: f32 = 12.0;
const LABEL_TIME_GAP: f32 = 10.0;

impl App {
    pub(super) fn render_clock<'a>(
        &'a self,
        cols: &'a [crate::libraries::backend::WorldZoneColumn],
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
        // Each zone column gets an equal share of the grid, with room for the
        // gaps between the columns.
        let col_count = cols.len().max(1) as f32;
        let item_w = ((spec.inner_w() - COLUMN_GAP * (col_count - 1.0)) / col_count).max(60.0);
        let item_h = zone_h(fs);
        let title_fs = fs.saturating_sub(1);
        let label_fs = fs.saturating_sub(2);
        let code_fs = fs.saturating_sub(3);

        let header_h = crate::libraries::style::header_h(fs);
        let header = header_row("WORLD CLOCK", text_col, fs, None);
        col = spec.push(col, &mut y, header, header_h, gap);

        let mut grid_row = row![].spacing(COLUMN_GAP).width(Length::Fill);
        for c in cols {
            let mut col_widget = column![].spacing(6).width(Length::FillPortion(1));
            col_widget = col_widget.push(
                text(c.title)
                    .size(title_fs as f32)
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
                let label = container(
                    column![
                        text(*name)
                            .size(label_fs as f32)
                            .bold()
                            .color(t_color)
                            .wrapping(iced::widget::text::Wrapping::None),
                        text(*code)
                            .size(code_fs as f32)
                            .color(muted)
                            .wrapping(iced::widget::text::Wrapping::None),
                    ]
                    .spacing(2),
                )
                .width(Length::Fill)
                .clip(true);
                let item = shaped_bubble(
                    item_style,
                    bg.unwrap_or(Color::TRANSPARENT),
                    border_c,
                    item_w,
                    item_h,
                    6.0,
                    row![
                        label,
                        text(time)
                            .size((fs + 1) as f32)
                            .bold()
                            .color(t_color)
                            .wrapping(iced::widget::text::Wrapping::None),
                    ]
                    .spacing(LABEL_TIME_GAP)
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
        *y_ref = y + grid_h;
        col
    }
}
