use chrono::{Datelike as _, Local};
use iced::widget::{button, column, container, row, scrollable, text, text_input, Stack};
use iced::{Alignment, Element, Length, Padding};

use crate::libraries::backend::clock::{
    CalendarEventKind, CalendarViewData, ClockBackend, UpcomingCalendarEvent,
};
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{AngledHexGeometry, ShapeBox, ShapeType};
use crate::libraries::style::TextExt;

pub const CALENDAR_TITLE_ID: &str = "calendar_title_input";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarFilter {
    All,
    Birthdays,
    Holidays,
    SelectedDay,
}

#[derive(Debug, Clone)]
pub enum CalendarMessage {
    PrevMonth,
    NextMonth,
    JumpToday,
    SelectDay(u32, u32),
    TitleChanged(String),
    MonthChanged(String),
    DayChanged(String),
    KindSelected(CalendarEventKind),
    ToggleNotifyOffset(u32),
    NotifyInputChanged(String),
    SaveEvent,
    DeleteEvent(u64),
    SetFilter(CalendarFilter),
    Refocus,
    Dismiss,
}

pub struct CalendarOverlay {
    pub view_year: i32,
    pub view_month: u32,
    pub selected_month: u32,
    pub selected_day: u32,
    pub title_input: String,
    pub month_input: String,
    pub day_input: String,
    pub kind: CalendarEventKind,
    pub notify_input: String,
    pub filter: CalendarFilter,
    pub error: Option<String>,
    pub status: Option<String>,
    pub view_data: CalendarViewData,
    pub all_upcoming: Vec<UpcomingCalendarEvent>,
}

impl Default for CalendarOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl CalendarOverlay {
    pub fn empty() -> Self {
        let now = Local::now().date_naive();
        Self {
            view_year: now.year(),
            view_month: now.month(),
            selected_month: now.month(),
            selected_day: now.day(),
            title_input: String::new(),
            month_input: now.month().to_string(),
            day_input: now.day().to_string(),
            kind: CalendarEventKind::Birthday,
            notify_input: "0, 1, 7".to_string(),
            filter: CalendarFilter::All,
            error: None,
            status: None,
            view_data: ClockBackend::compute_calendar_with_events(
                now.year(),
                now.month(),
                now,
                "",
                &[],
            ),
            all_upcoming: Vec::new(),
        }
    }

    pub fn new() -> Self {
        let now = Local::now().date_naive();
        let (mut view_year, mut view_month, mut sel_day) = (now.year(), now.month(), now.day());
        if let Ok(raw) = std::env::var("MBS_CALENDAR_DATE") {
            let parts: Vec<u32> = raw
                .split(':')
                .filter_map(|p| p.trim().parse::<u32>().ok())
                .collect();
            if parts.len() == 3 {
                if parts[0] > 0 {
                    view_year = parts[0] as i32;
                }
                if (1..=12).contains(&parts[1]) {
                    view_month = parts[1];
                }
                if (1..=31).contains(&parts[2]) {
                    sel_day = parts[2];
                }
            } else if parts.len() == 2 && (1..=12).contains(&parts[0]) {
                view_month = parts[0];
                if (1..=31).contains(&parts[1]) {
                    sel_day = parts[1];
                }
            }
        }
        let mut ov = Self {
            view_year,
            view_month,
            selected_month: view_month,
            selected_day: sel_day,
            title_input: String::new(),
            month_input: view_month.to_string(),
            day_input: sel_day.to_string(),
            kind: CalendarEventKind::Birthday,
            notify_input: "0, 1, 7".to_string(),
            filter: CalendarFilter::All,
            error: None,
            status: None,
            view_data: ClockBackend::compute_calendar(view_year, view_month),
            all_upcoming: ClockBackend::upcoming_events(366),
        };
        ov.refresh();
        ov
    }

    pub fn refresh(&mut self) {
        self.view_data = ClockBackend::compute_calendar(self.view_year, self.view_month);
        self.all_upcoming = ClockBackend::upcoming_events(366);
    }

    pub fn parse_notify_days(raw: &str) -> Result<Vec<u32>, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for tok in trimmed.split(|c: char| c == ',' || c.is_whitespace()) {
            if tok.is_empty() {
                continue;
            }
            let n = tok
                .parse::<u32>()
                .map_err(|_| "Notify offsets must be numbers (e.g. 0, 1, 7)".to_string())?;
            if n > 365 {
                return Err("Notify offsets must be 0–365 days".into());
            }
            out.push(n);
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    pub fn update(&mut self, message: CalendarMessage) {
        match message {
            CalendarMessage::PrevMonth => {
                if self.view_month <= 1 {
                    self.view_year -= 1;
                    self.view_month = 12;
                } else {
                    self.view_month -= 1;
                }
                self.refresh();
            }
            CalendarMessage::NextMonth => {
                if self.view_month >= 12 {
                    self.view_year += 1;
                    self.view_month = 1;
                } else {
                    self.view_month += 1;
                }
                self.refresh();
            }
            CalendarMessage::JumpToday => {
                let now = Local::now().date_naive();
                self.view_year = now.year();
                self.view_month = now.month();
                self.selected_month = now.month();
                self.selected_day = now.day();
                self.month_input = now.month().to_string();
                self.day_input = now.day().to_string();
                self.error = None;
                self.refresh();
            }
            CalendarMessage::SelectDay(month, day) => {
                self.selected_month = month;
                self.selected_day = day;
                self.month_input = month.to_string();
                self.day_input = day.to_string();
                self.error = None;
                self.status = None;
            }
            CalendarMessage::TitleChanged(s) => {
                self.title_input = s;
                self.error = None;
                self.status = None;
            }
            CalendarMessage::MonthChanged(s) => {
                self.month_input = s;
                if let Ok(m) = self.month_input.trim().parse::<u32>() {
                    if (1..=12).contains(&m) {
                        self.selected_month = m;
                    }
                }
                self.error = None;
            }
            CalendarMessage::DayChanged(s) => {
                self.day_input = s;
                if let Ok(d) = self.day_input.trim().parse::<u32>() {
                    if (1..=31).contains(&d) {
                        self.selected_day = d;
                    }
                }
                self.error = None;
            }
            CalendarMessage::KindSelected(k) => {
                self.kind = k;
            }
            CalendarMessage::ToggleNotifyOffset(offset) => {
                let mut cur = Self::parse_notify_days(&self.notify_input).unwrap_or_default();
                if let Some(pos) = cur.iter().position(|&x| x == offset) {
                    cur.remove(pos);
                } else {
                    cur.push(offset);
                    cur.sort_unstable();
                }
                self.notify_input = cur
                    .iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                self.error = None;
            }
            CalendarMessage::NotifyInputChanged(s) => {
                self.notify_input = s;
                self.error = None;
            }
            CalendarMessage::SaveEvent => {
                let m = match self.month_input.trim().parse::<u32>() {
                    Ok(v) if (1..=12).contains(&v) => v,
                    _ => {
                        self.error = Some("Month must be 1–12".into());
                        return;
                    }
                };
                let d = match self.day_input.trim().parse::<u32>() {
                    Ok(v) if (1..=31).contains(&v) => v,
                    _ => {
                        self.error = Some("Day must be 1–31".into());
                        return;
                    }
                };
                let offsets = match Self::parse_notify_days(&self.notify_input) {
                    Ok(v) => v,
                    Err(e) => {
                        self.error = Some(e);
                        return;
                    }
                };
                match ClockBackend::add_event(
                    self.title_input.clone(),
                    m,
                    d,
                    self.kind,
                    offsets,
                ) {
                    Ok(ev) => {
                        self.title_input.clear();
                        self.error = None;
                        self.status = Some(format!(
                            "Saved \"{}\" ({}/{}, repeats yearly)",
                            ev.title, ev.month, ev.day
                        ));
                        self.view_month = m;
                        self.selected_month = m;
                        self.selected_day = d;
                        self.refresh();
                    }
                    Err(e) => {
                        self.error = Some(e);
                    }
                }
            }
            CalendarMessage::DeleteEvent(id) => {
                if ClockBackend::delete_event(id) {
                    self.status = Some("Event removed".into());
                    self.error = None;
                    self.refresh();
                }
            }
            CalendarMessage::SetFilter(f) => {
                self.filter = f;
            }
            CalendarMessage::Refocus | CalendarMessage::Dismiss => {}
        }
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, CalendarMessage> {
        let (win_w, win_h) = settings.get_window_size("calendar", 1120, 740);
        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let pad_top = 20.0_f32;
        let pad_bottom = 20.0_f32;
        let (header_inset, body_inset, footer_inset) =
            AngledHexGeometry::new(win_w, win_h, cut_f, angle_deg).standard_insets();

        let fs = theme.font_size_overlay as f32;
        let fs_sm = (fs * 0.82).max(11.0);
        let fs_xs = (fs * 0.72).max(10.0);
        let c = &self.view_data;

        let today_btn = button(text("Today").size(fs_sm).bold().color(theme.text))
            .on_press(CalendarMessage::JumpToday)
            .padding([6, 12])
            .style(move |_t, _s| button::Style {
                background: Some(iced::Background::Color(theme.surface_alt)),
                border: iced::Border {
                    color: theme.border,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            });

        let close_btn = button(text("✕").size(fs).bold().color(theme.danger))
            .on_press(CalendarMessage::Dismiss)
            .padding([4, 10])
            .style(|_t, _s| button::Style {
                background: None,
                ..Default::default()
            });

        let header_row = container(
            row![
                text("📅 PERPETUAL CALENDAR & EVENTS")
                    .size(fs * 1.1)
                    .bold()
                    .color(theme.text),
                iced::widget::space::horizontal(),
                today_btn,
                close_btn,
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: header_inset,
            bottom: 0.0,
            left: header_inset,
        });

        // ── Left Pane: Interactive Month Grid ──
        let nav_btn = |lbl: &'static str, msg: CalendarMessage| -> Element<'a, CalendarMessage> {
            button(text(lbl).size(fs).bold().color(theme.text))
                .on_press(msg)
                .padding([6, 14])
                .style(move |_t, _s| button::Style {
                    background: Some(iced::Background::Color(theme.surface_alt)),
                    border: iced::Border {
                        color: theme.border,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                })
                .into()
        };

        let month_bar = row![
            nav_btn("<", CalendarMessage::PrevMonth),
            text(&c.month_label)
                .size(fs * 1.1)
                .bold()
                .color(theme.text)
                .width(Length::Fill)
                .align_x(Alignment::Center),
            nav_btn(">", CalendarMessage::NextMonth),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let mut dow_row = row![].spacing(6).width(Length::Fill);
        for name in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] {
            dow_row = dow_row.push(
                text(name)
                    .size(fs_sm)
                    .bold()
                    .color(theme.muted)
                    .width(Length::FillPortion(1))
                    .align_x(Alignment::Center),
            );
        }

        let mut day = 1;
        let mut grid_col = column![].spacing(6).width(Length::Fill).height(Length::Fill);
        for _r in 0..6 {
            let mut week_row = row![].spacing(6).width(Length::Fill).height(Length::FillPortion(1));
            for col_idx in 0..7 {
                if _r == 0 && col_idx < c.first_day_offset {
                    week_row = week_row.push(
                        container(text(""))
                            .width(Length::FillPortion(1))
                            .height(Length::Fill),
                    );
                } else if day <= c.days_in_month {
                    let d = day;
                    let is_today = d == c.today_day;
                    let is_sel = self.selected_month == c.month && self.selected_day == d;
                    let day_evs = c.month_events.get(&d);
                    let has_bday = day_evs.is_some_and(|evs| {
                        evs.iter().any(|e| e.kind == CalendarEventKind::Birthday)
                    });
                    let has_hol = day_evs.is_some_and(|evs| {
                        evs.iter().any(|e| e.kind == CalendarEventKind::Holiday)
                    });

                    let day_col = if is_today {
                        theme.danger
                    } else if has_bday {
                        theme.warning
                    } else if has_hol {
                        theme.success
                    } else {
                        theme.text
                    };
                    let border_col = if is_sel {
                        theme.focus
                    } else if is_today {
                        theme.danger
                    } else if has_bday {
                        theme.warning
                    } else if has_hol {
                        theme.success
                    } else {
                        theme.border
                    };
                    let bg_col = if is_sel || is_today {
                        theme.surface_alt
                    } else {
                        theme.background
                    };
                    let bw = if is_sel || is_today { 2.0 } else { 1.0 };

                    let mut cell_col = column![text(d.to_string()).size(fs_sm).bold().color(day_col)].spacing(2);
                    if let Some(evs) = day_evs {
                        for ev in evs.iter().take(2) {
                            let icon = match ev.kind {
                                CalendarEventKind::Birthday => "🎂",
                                CalendarEventKind::Holiday => "🎉",
                            };
                            let tag_col = match ev.kind {
                                CalendarEventKind::Birthday => theme.warning,
                                CalendarEventKind::Holiday => theme.success,
                            };
                            cell_col = cell_col.push(
                                text(format!("{} {}", icon, ev.title))
                                    .size(fs_xs)
                                    .color(tag_col)
                                    .wrapping(iced::widget::text::Wrapping::None),
                            );
                        }
                        if evs.len() > 2 {
                            cell_col = cell_col.push(
                                text(format!("+{} more", evs.len() - 2))
                                    .size(fs_xs)
                                    .color(theme.muted),
                            );
                        }
                    }

                    let cell = button(
                        container(cell_col)
                            .padding(6)
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .clip(true),
                    )
                    .on_press(CalendarMessage::SelectDay(c.month, d))
                    .padding(0)
                    .width(Length::FillPortion(1))
                    .height(Length::Fill)
                    .style(move |_t, _s| button::Style {
                        background: Some(iced::Background::Color(bg_col)),
                        border: iced::Border {
                            color: border_col,
                            width: bw,
                            radius: 6.0.into(),
                        },
                        ..Default::default()
                    });
                    week_row = week_row.push(cell);
                    day += 1;
                } else {
                    week_row = week_row.push(
                        container(text(""))
                            .width(Length::FillPortion(1))
                            .height(Length::Fill),
                    );
                }
            }
            grid_col = grid_col.push(week_row);
            if day > c.days_in_month {
                break;
            }
        }

        let left_pane = container(column![month_bar, dow_row, grid_col].spacing(10))
            .width(Length::FillPortion(6))
            .height(Length::Fill);

        // ── Right Pane: Perpetual Event Editor & List ──
        let kind_btn = |lbl: &'static str, kind: CalendarEventKind| -> Element<'a, CalendarMessage> {
            let active = self.kind == kind;
            let bg = if active { theme.text } else { theme.background };
            let fg = if active { theme.background } else { theme.text };
            let bc = if active { theme.text } else { theme.border };
            button(text(lbl).size(fs_sm).bold().color(fg))
                .on_press(CalendarMessage::KindSelected(kind))
                .padding([6, 12])
                .style(move |_t, _s| button::Style {
                    background: Some(iced::Background::Color(bg)),
                    border: iced::Border {
                        color: bc,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                })
                .into()
        };

        let active_offsets = Self::parse_notify_days(&self.notify_input).unwrap_or_default();
        let mut offset_chips = row![text("Alert:").size(fs_sm).color(theme.muted)]
            .spacing(6)
            .align_y(Alignment::Center);
        for off in [0u32, 1, 3, 7, 14] {
            let active = active_offsets.contains(&off);
            let lbl = if off == 0 { "Day of".to_string() } else { format!("{off}d") };
            let bg = if active { theme.success } else { theme.background };
            let fg = if active { theme.background } else { theme.text };
            let bc = if active { theme.success } else { theme.border };
            offset_chips = offset_chips.push(
                button(text(lbl).size(fs_xs).bold().color(fg))
                    .on_press(CalendarMessage::ToggleNotifyOffset(off))
                    .padding([4, 8])
                    .style(move |_t, _s| button::Style {
                        background: Some(iced::Background::Color(bg)),
                        border: iced::Border {
                            color: bc,
                            width: 1.0,
                            radius: 4.0.into(),
                        },
                        ..Default::default()
                    }),
            );
        }

        let mut editor_col = column![
            row![
                text("ADD ANNUAL EVENT")
                    .size(fs_sm)
                    .bold()
                    .color(theme.success),
                iced::widget::space::horizontal(),
                text("Repeats yearly in perpetuity")
                    .size(fs_xs)
                    .color(theme.muted),
            ]
            .align_y(Alignment::Center),
            text_input("Title (e.g. Mom's Birthday, New Year's Day)...", &self.title_input)
                .id(CALENDAR_TITLE_ID)
                .on_input(CalendarMessage::TitleChanged)
                .on_submit(CalendarMessage::SaveEvent)
                .padding(8)
                .size(fs_sm),
            row![
                text("Month:").size(fs_sm).color(theme.muted),
                text_input("MM", &self.month_input)
                    .on_input(CalendarMessage::MonthChanged)
                    .on_submit(CalendarMessage::SaveEvent)
                    .padding(6)
                    .size(fs_sm)
                    .width(Length::Fixed(48.0)),
                text("Day:").size(fs_sm).color(theme.muted),
                text_input("DD", &self.day_input)
                    .on_input(CalendarMessage::DayChanged)
                    .on_submit(CalendarMessage::SaveEvent)
                    .padding(6)
                    .size(fs_sm)
                    .width(Length::Fixed(48.0)),
                iced::widget::space::horizontal(),
                kind_btn("🎂 Birthday", CalendarEventKind::Birthday),
                kind_btn("🎉 Holiday", CalendarEventKind::Holiday),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            offset_chips,
            row![
                text("Days before:").size(fs_xs).color(theme.muted),
                text_input("0, 1, 7", &self.notify_input)
                    .on_input(CalendarMessage::NotifyInputChanged)
                    .on_submit(CalendarMessage::SaveEvent)
                    .padding(6)
                    .size(fs_xs)
                    .width(Length::Fill),
                button(text("+ Add Event").size(fs_sm).bold().color(theme.background))
                    .on_press(CalendarMessage::SaveEvent)
                    .padding([6, 14])
                    .style(move |_t, _s| button::Style {
                        background: Some(iced::Background::Color(theme.success)),
                        border: iced::Border {
                            color: theme.success,
                            width: 1.0,
                            radius: 4.0.into(),
                        },
                        ..Default::default()
                    }),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        if let Some(ref err) = self.error {
            editor_col = editor_col.push(text(err).size(fs_xs).color(theme.danger));
        } else if let Some(ref st) = self.status {
            editor_col = editor_col.push(text(st).size(fs_xs).color(theme.success));
        }

        let editor_box = container(editor_col)
            .padding(12)
            .width(Length::Fill)
            .style(move |_t| container::Style {
                background: Some(iced::Background::Color(theme.surface_alt)),
                border: iced::Border {
                    color: theme.border,
                    width: 1.5,
                    radius: 6.0.into(),
                },
                ..Default::default()
            });

        let filter_btn = |lbl: &'static str, f: CalendarFilter| -> Element<'a, CalendarMessage> {
            let active = self.filter == f;
            let bg = if active { theme.text } else { theme.surface_alt };
            let fg = if active { theme.background } else { theme.text };
            let bc = if active { theme.text } else { theme.border };
            button(text(lbl).size(fs_xs).bold().color(fg))
                .on_press(CalendarMessage::SetFilter(f))
                .padding([4, 10])
                .style(move |_t, _s| button::Style {
                    background: Some(iced::Background::Color(bg)),
                    border: iced::Border {
                        color: bc,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                })
                .into()
        };

        let filter_row = row![
            filter_btn("All", CalendarFilter::All),
            filter_btn("Birthdays", CalendarFilter::Birthdays),
            filter_btn("Holidays", CalendarFilter::Holidays),
            filter_btn("Selected Day", CalendarFilter::SelectedDay),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let filtered_events: Vec<&UpcomingCalendarEvent> = self
            .all_upcoming
            .iter()
            .filter(|up| match self.filter {
                CalendarFilter::All => true,
                CalendarFilter::Birthdays => up.event.kind == CalendarEventKind::Birthday,
                CalendarFilter::Holidays => up.event.kind == CalendarEventKind::Holiday,
                CalendarFilter::SelectedDay => {
                    up.event.month == self.selected_month && up.event.day == self.selected_day
                }
            })
            .collect();

        let mut list_col = column![].spacing(6).width(Length::Fill);
        if filtered_events.is_empty() {
            list_col = list_col.push(
                container(
                    text("No matching annual events.")
                        .size(fs_sm)
                        .color(theme.muted),
                )
                .padding(16)
                .width(Length::Fill)
                .center_x(Length::Fill),
            );
        } else {
            for up in filtered_events {
                let ev = &up.event;
                let icon = match ev.kind {
                    CalendarEventKind::Birthday => "🎂",
                    CalendarEventKind::Holiday => "🎉",
                };
                let kind_col = match ev.kind {
                    CalendarEventKind::Birthday => theme.warning,
                    CalendarEventKind::Holiday => theme.success,
                };
                let when = match up.days_until {
                    0 => "Today".to_string(),
                    1 => "Tomorrow".to_string(),
                    n => format!("in {n}d"),
                };
                let alerts_str = if ev.notify_days_before.is_empty() {
                    "No alerts".to_string()
                } else {
                    let joined = ev
                        .notify_days_before
                        .iter()
                        .map(|n| format!("{n}d"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("Alerts: {joined}")
                };
                let sub = format!(
                    "{} · Yearly · {} · {}",
                    up.date.format("%b %d"),
                    when,
                    alerts_str
                );
                let row_item = container(
                    row![
                        text(icon).size(fs),
                        column![
                            text(&ev.title).size(fs_sm).bold().color(theme.text),
                            text(sub).size(fs_xs).color(kind_col),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(text("✕").size(fs_sm).bold().color(theme.danger))
                            .on_press(CalendarMessage::DeleteEvent(ev.id))
                            .padding([4, 8])
                            .style(|_t, _s| button::Style {
                                background: None,
                                ..Default::default()
                            }),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(move |_t| container::Style {
                    background: Some(iced::Background::Color(theme.surface_alt)),
                    border: iced::Border {
                        color: theme.border,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                });
                list_col = list_col.push(row_item);
            }
        }

        let right_pane = column![
            editor_box,
            filter_row,
            scrollable(list_col).height(Length::Fill).width(Length::Fill),
        ]
        .spacing(10)
        .width(Length::FillPortion(5))
        .height(Length::Fill);

        let body_row = container(
            row![left_pane, right_pane]
                .spacing(16)
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: body_inset,
            bottom: 0.0,
            left: body_inset,
        });

        let footer_row = container(
            text("Click any day to select date  •  Enter saves  •  ESC dismisses")
                .size(fs_xs)
                .color(theme.muted)
                .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: footer_inset,
            bottom: 0.0,
            left: footer_inset,
        });

        let card_bg = ShapeBox::new()
            .shape(ShapeType::AngledHexagon {
                cut: cut_f,
                angle_deg,
            })
            .background(theme.background)
            .border(theme.border, theme.border_width)
            .size(Length::Fixed(win_w), Length::Fixed(win_h));

        let card_content = container(
            column![header_row, body_row, footer_row]
                .spacing(12)
                .padding(Padding {
                    top: pad_top,
                    right: 0.0,
                    bottom: pad_bottom,
                    left: 0.0,
                }),
        )
        .width(Length::Fixed(win_w))
        .height(Length::Fixed(win_h));

        let card = Stack::new().push(card_bg.view()).push(card_content);

        container(card)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    }
}
