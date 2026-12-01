use super::*;

impl App {
    pub(super) fn render_calendar<'a>(
        &'a self,
        c: &'a crate::libraries::backend::CalendarViewData,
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
        let a = move |color: Color| Color { a: color.a * alpha, ..color };
        let text_col = a(t.text);
        let surf_col = a(t.surface_alt);
        let muted = a(t.muted);
        let danger = a(t.danger);
        let warning = a(t.warning);
        let success = a(t.success);
        let border = a(t.border);
        let fs = settings.tooltip_font_size;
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

        // Month navigation
        let month_h = fs as f32 + 12.0;
        let nav_btn = |lbl: &'static str, msg: Message| -> Element<'a, Message> {
            button(text(lbl).size(fs as f32).bold().color(text_col))
                .on_press(msg)
                .padding([2, 10])
                .style(move |_t, _s| button::Style {
                    background: Some(iced::Background::Color(surf_col)),
                    border: iced::Border {
                        color: border,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                })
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
        .style(|_t, _s| button::Style {
            background: None,
            ..Default::default()
        });
        let month_el = row![
            nav_btn("<", Message::CalendarPrevMonth),
            month_btn,
            nav_btn(">", Message::CalendarNextMonth),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into();
        col = col.push(slanted_row(
            month_el,
            y + month_h * 0.5,
            total_h,
            slant_h,
            slant_right,
            safe,
            w_f,
            month_h,
        ));
        y += month_h + gap;

        // Grid setup: slanted_row reserves (slant_h + 2*safe) horizontally.
        let cell_h = fs as f32 + 10.0;
        let cell_w = ((w_f - slant_h - safe * 2.0) / 7.0).max(20.0);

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
        col = col.push(slanted_row(
            dow_row.into(),
            y + dow_h * 0.5,
            total_h,
            slant_h,
            slant_right,
            safe,
            w_f,
            dow_h,
        ));
        y += dow_h + gap;

        let mut day = 1;
        let mut grid_col = iced::widget::column![].spacing(2.0).width(Length::Fill);
        let mut grid_rows = 0usize;
        for _row in 0..6 {
            let mut row_widgets = row![].spacing(0);
            let row_y = y + (grid_rows as f32) * (cell_h + 2.0);
            for col_idx in 0..7 {
                if _row == 0 && col_idx < c.first_day_offset {
                    row_widgets = row_widgets
                        .push(container(text("")).width(Length::Fixed(cell_w)));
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
                        Some(iced::Background::Color(surf_col))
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
                    let bw = if is_today { 1.5 } else if has_event { 1.0 } else { 0.0 };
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
                    .style(move |_t, _s| button::Style {
                        background: cell_bg,
                        border: iced::Border {
                            color: cell_border,
                            width: bw,
                            radius: 4.0.into(),
                        },
                        ..Default::default()
                    });

                    row_widgets = row_widgets.push(cell);
                    day += 1;
                } else {
                    row_widgets = row_widgets
                        .push(container(text("")).width(Length::Fixed(cell_w)));
                }
            }
            grid_col = grid_col.push(slanted_row(
                row_widgets.into(),
                row_y + cell_h * 0.5,
                total_h,
                slant_h,
                slant_right,
                safe,
                w_f,
                cell_h,
            ));
            grid_rows += 1;
            if day > c.days_in_month {
                break;
            }
        }
        col = col.push(grid_col);
        y += (grid_rows as f32) * cell_h + (grid_rows.saturating_sub(1) as f32) * 2.0 + gap;

        if !c.upcoming_events.is_empty() {
            let sec_h = fs_sm + 4.0;
            col = col.push(slanted_row(
                text("UPCOMING").size(fs_sm).bold().color(muted).into(),
                y + sec_h * 0.5,
                total_h,
                slant_h,
                slant_right,
                safe,
                w_f,
                sec_h,
            ));
            y += sec_h + 4.0;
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
                col = col.push(slanted_row(
                    line.into(),
                    y + item_h * 0.5,
                    total_h,
                    slant_h,
                    slant_right,
                    safe,
                    w_f,
                    item_h,
                ));
                y += item_h + 2.0;
            }
        }

        *y_ref = y;
        col
    }
}
