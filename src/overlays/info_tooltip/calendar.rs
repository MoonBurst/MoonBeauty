use super::*;
use crate::libraries::style::{flat_btn, opt_btn, solid_btn};

/// What the calendar body needs for one month.
///
/// The dropdown is sized from this instead of a configured box: every row the
/// month actually shows, its upcoming list, and seven day columns at a
/// comfortable cell size, so the panel is snug around the calendar.
pub struct CalendarSize {
    pub w: u32,
    pub h: u32,
}

/// Week rows a month needs in the calendar grid.
pub fn month_rows(c: &crate::libraries::backend::CalendarViewData) -> usize {
    (c.first_day_offset + c.days_in_month as usize)
        .div_ceil(7)
        .max(1)
}

pub fn body_size(
    settings: &ShellSettings,
    theme: &ShellTheme,
    c: &crate::libraries::backend::CalendarViewData,
) -> CalendarSize {
    let fs = settings.bar.tooltip_font_size;
    let fs_sm = fs.saturating_sub(2).max(10) as f32;
    let vpad = 14.0;
    let gap = 8.0;
    let safe = 16.0;
    let header_h = fs as f32 + 16.0;
    let month_h = fs as f32 + 12.0;
    let dow_h = fs as f32 + 4.0;
    let cell_h = fs as f32 + 10.0;
    let cell_w = (fs as f32 * 3.0).max(36.0);
    let rows = month_rows(c);
    let grid_h = rows as f32 * cell_h + rows.saturating_sub(1) as f32 * 2.0;
    let upcoming = c.upcoming_events.len().min(4);
    // Header, month, weekday row and the grid, plus the upcoming section and
    // one line per event. The column spaces every child by `gap`.
    let mut children = 4usize;
    let mut stacked_h = header_h + month_h + dow_h + grid_h;
    if upcoming > 0 {
        children += 1 + upcoming;
        stacked_h += (fs_sm + 4.0) + upcoming as f32 * (fs_sm + 6.0);
    }
    let h = 2.0 * vpad + stacked_h + gap * (children.saturating_sub(1) as f32) + 4.0;
    // The body's width is the row width: its lean only moves the rows, it does
    // not narrow them (see `SlantedRowSpec::row_insets`).
    let w = 7.0 * cell_w + 2.0 * safe + 2.0 * theme.control_border_width;
    CalendarSize {
        // A few pixels of slack: the rows add their own rounding.
        w: w.ceil() as u32,
        h: (h + 4.0).ceil() as u32,
    }
}

impl App {
    pub(super) fn render_calendar<'a>(
        &'a self,
        c: &'a crate::libraries::backend::CalendarViewData,
        mut col: iced::widget::Column<'a, Message>,
        y_ref: &mut f32,
        t: &ShellTheme,
        settings: &ShellSettings,
        _slant_h: f32,
        _slant_right: bool,
        safe: f32,
        w_f: f32,
        total_h: f32,
        alpha: f32,
    ) -> iced::widget::Column<'a, Message> {
        let mut y = *y_ref;
        let a = move |color: Color| Color {
            a: color.a * alpha,
            ..color
        };
        let text_col = a(t.text);
        let surf_col = a(t.surface_alt);
        let muted = a(t.muted);
        let danger = a(t.danger);
        let warning = a(t.warning);
        let success = a(t.success);
        let border = a(t.border);
        let fs = settings.bar.tooltip_font_size;
        let fs_sm = fs.saturating_sub(2).max(10) as f32;
        let gap = 8.0_f32;

        let header_h = fs as f32 + 16.0;
        let add_btn = button(
            text("+ Add / Edit")
                .size(fs_sm)
                .bold()
                .color(success)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .on_press(Message::CalendarOpenEditor(None))
        .padding([3, 8])
        .style(solid_btn(surf_col, success, 1.0, 4.0));
        let spec = self.shell.row_spec(safe);
        let header = row![
            text("CALENDAR")
                .size((fs.max(14)) as f32)
                .bold()
                .color(text_col)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::space::horizontal(),
            add_btn,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);
        col = spec.push(col, &mut y, header.into(), header_h, gap);

        // Month navigation
        let month_h = fs as f32 + 12.0;
        let nav_btn = |lbl: &'static str, msg: Message| -> Element<'a, Message> {
            button(text(lbl).size(fs as f32).bold().color(text_col))
                .on_press(msg)
                .padding([2, 10])
                .style(solid_btn(surf_col, border, 1.0, 4.0))
                .into()
        };
        let month_btn = button(
            text(&c.month_label)
                .size((fs + 1) as f32)
                .bold()
                .color(text_col)
                .width(Length::Fill)
                .align_x(Alignment::Center)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .on_press(Message::CalendarToday)
        .padding([2, 4])
        .width(Length::Fill)
        .style(flat_btn);
        let month_el = row![
            nav_btn("<", Message::CalendarPrevMonth),
            month_btn,
            nav_btn(">", Message::CalendarNextMonth),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into();
        col = spec.push(col, &mut y, month_el, month_h, gap);

        // A row is laid out across the full body width less its padding; the
        // lean slides the row, it does not shrink it.
        let cell_w = ((w_f - safe * 2.0) / 7.0).max(20.0);
        // The panel is sized to its content, so the grid takes whatever height
        // is left: the cells grow or shrink with it instead of the last week
        // falling out of the bottom of the panel.
        let rows = month_rows(c) as f32;
        let upcoming = c.upcoming_events.len().min(4);
        let mut children = 4usize;
        // (the weekday row's height, `dow_h`, is set below)
        let mut other_h = header_h + month_h + (fs as f32 + 4.0);
        if upcoming > 0 {
            children += 1 + upcoming;
            other_h += (fs_sm + 4.0) + upcoming as f32 * (fs_sm + 6.0);
        }
        let grid_h = total_h - 2.0 * 14.0 - other_h - gap * (children.saturating_sub(1) as f32);
        let cell_h =
            ((grid_h - (rows - 1.0) * 2.0) / rows).clamp(fs as f32 + 6.0, fs as f32 + 26.0);

        // Days of week
        let dow_h = fs as f32 + 4.0;
        let mut dow_row = row![].spacing(0);
        for day_name in ["S", "M", "T", "W", "T", "F", "S"] {
            dow_row = dow_row.push(
                container(text(day_name).size(fs_sm).color(muted))
                    .width(Length::Fixed(cell_w))
                    .align_x(Alignment::Center),
            );
        }
        col = spec.push(col, &mut y, dow_row.into(), dow_h, gap);

        let mut day = 1;
        let mut grid_col = iced::widget::column![].spacing(2.0).width(Length::Fill);
        let mut grid_rows = 0usize;
        for _row in 0..6 {
            let mut row_widgets = row![].spacing(0);
            let row_y = y + (grid_rows as f32) * (cell_h + 2.0);
            for col_idx in 0..7 {
                if _row == 0 && col_idx < c.first_day_offset {
                    row_widgets =
                        row_widgets.push(container(text("")).width(Length::Fixed(cell_w)));
                } else if day <= c.days_in_month {
                    let d = day;
                    let is_today = d == c.today_day;
                    let day_events = c.month_events.get(&d);
                    let has_birthday = day_events.is_some_and(|evs| {
                        evs.iter().any(|e| e.kind == CalendarEventKind::Birthday)
                    });
                    let has_holiday = day_events.is_some_and(|evs| {
                        evs.iter().any(|e| e.kind == CalendarEventKind::Holiday)
                    });
                    let has_event = has_birthday || has_holiday;

                    let fg = if is_today {
                        danger
                    } else if has_birthday {
                        warning
                    } else if has_holiday {
                        success
                    } else {
                        text_col
                    };
                    let cell_bg = if is_today || has_event {
                        Some(surf_col)
                    } else {
                        None
                    };
                    let cell_border = if is_today {
                        danger
                    } else if has_birthday {
                        warning
                    } else if has_holiday {
                        success
                    } else {
                        Color::TRANSPARENT
                    };
                    let bw = if is_today {
                        1.5
                    } else if has_event {
                        1.0
                    } else {
                        0.0
                    };
                    let marker = if has_event { "•" } else { "" };
                    let label = format!("{:>2}{}", d, marker);
                    let txt = if has_event || is_today {
                        text(label).size(fs as f32).bold().color(fg)
                    } else {
                        text(label).size(fs as f32).color(fg)
                    }
                    .wrapping(iced::widget::text::Wrapping::None);

                    let cell = button(
                        container(txt)
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .center_x(Length::Fill)
                            .center_y(Length::Fill),
                    )
                    .on_press(Message::CalendarOpenEditor(Some((c.year, c.month, d))))
                    .padding(0)
                    .width(Length::Fixed(cell_w))
                    .height(Length::Fixed(cell_h))
                    .style(opt_btn(cell_bg, cell_border, bw, 4.0));

                    row_widgets = row_widgets.push(cell);
                    day += 1;
                } else {
                    row_widgets =
                        row_widgets.push(container(text("")).width(Length::Fixed(cell_w)));
                }
            }
            grid_col = grid_col.push(spec.row(row_widgets.into(), row_y + cell_h * 0.5, cell_h));
            grid_rows += 1;
            if day > c.days_in_month {
                break;
            }
        }
        col = col.push(grid_col);
        y += (grid_rows as f32) * cell_h + (grid_rows.saturating_sub(1) as f32) * 2.0 + gap;

        if !c.upcoming_events.is_empty() {
            let sec_h = fs_sm + 4.0;
            col = spec.push(
                col,
                &mut y,
                text("UPCOMING").size(fs_sm).bold().color(muted).into(),
                sec_h,
                4.0,
            );
            let item_h = fs_sm + 6.0;
            for up in c.upcoming_events.iter().take(4) {
                let icon = match up.event.kind {
                    CalendarEventKind::Birthday => "🎂",
                    CalendarEventKind::Holiday => "🎉",
                };
                let col_k = match up.event.kind {
                    CalendarEventKind::Birthday => warning,
                    CalendarEventKind::Holiday => success,
                };
                let when = match up.days_until {
                    0 => "Today".to_string(),
                    1 => "Tomorrow".to_string(),
                    n => format!("{} ({n}d)", up.date.format("%b %d")),
                };
                let line = row![
                    text(format!("{} {}", icon, up.event.title))
                        .size(fs_sm)
                        .color(text_col)
                        .width(Length::Fill)
                        .wrapping(iced::widget::text::Wrapping::None),
                    text(when)
                        .size(fs_sm)
                        .color(col_k)
                        .wrapping(iced::widget::text::Wrapping::None),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill);
                col = spec.push(col, &mut y, line.into(), item_h, 2.0);
            }
        }

        crate::dbg_log!(
            "[calendar-size] rows={} upcoming={} content_bottom={:.1} cell_h={:.1} panel_h={:.1} panel_w={:.1}",
            grid_rows,
            c.upcoming_events.len().min(4),
            y,
            cell_h,
            total_h,
            w_f
        );

        *y_ref = y;
        col
    }
}
