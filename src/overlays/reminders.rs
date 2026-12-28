use chrono::{Duration, Local};
use iced::widget::{button, column, container, row, scrollable, text, text_input, Stack};
use iced::{Alignment, Element, Length, Padding};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{
    hex_insets, inset_row, themed_hex_card, ShapeBox, ShapeType,
};
use crate::libraries::style::TextExt;
use crate::libraries::style::{
    box_cut, close_button, flat_btn, hex_button, inset_top_bottom, inset_x, overlay_input_padding,
    overlay_input_style, overlay_scroll_style, shell_font,
};

#[derive(Debug, Clone, Serialize, Deserialize)]

pub struct ReminderEntry {
    pub id: u64,
    pub target_epoch: i64,
    pub text: String,
    pub target_str: String,
    pub alerted: bool,
    #[serde(default = "crate::libraries::util::default_true")]
    pub play_sound: bool,
}

pub const REMINDER_TASK_ID: &str = "rem_task";
pub const REMINDER_WHEN_ID: &str = "rem_when";

#[derive(Debug, Clone)]
pub enum ReminderMessage {
    TaskInputChanged(String),
    WhenInputChanged(String),
    ScrollUp,
    ScrollDown,
    SelectFirst,
    SelectLast,
    FocusNextField,
    FocusPrevField,
    DeleteSelected,
    Tick,
    InitialFocus,
    Refocus,
    AddReminder,
    DeleteReminder(u64),
    ToggleSound(u64),
    ToggleSoundSelected,
}

pub struct RemindersOverlay {
    pub task_text: String,
    pub when_text: String,
    pub entries: Vec<ReminderEntry>,
    pub scroll_y: f32,
    pub active_field: usize, // 0 = task, 1 = when
    pub selected_idx: Option<usize>,
    pub error: Option<String>,
}

impl Default for RemindersOverlay {
    fn default() -> Self {
        Self::new()
    }
}

fn is_ringing(entry: &ReminderEntry) -> bool {
    entry.play_sound && entry.target_epoch <= Local::now().timestamp()
}

impl RemindersOverlay {
    pub fn new() -> Self {
        Self {
            entries: Self::load(),
            ..Self::empty()
        }
    }

    pub fn empty() -> Self {
        Self {
            task_text: String::new(),
            when_text: String::new(),
            entries: Vec::new(),
            scroll_y: 0.0,
            active_field: 0,
            selected_idx: None,
            error: None,
        }
    }

    pub fn storage_path() -> PathBuf {
        crate::libraries::process::mbs_runtime_dir().join("moon_reminders.json")
    }

    pub fn load() -> Vec<ReminderEntry> {
        // 4 MB cap.
        crate::libraries::process::read_json_capped::<Vec<ReminderEntry>>(
            &Self::storage_path(),
            4 * 1024 * 1024,
        )
        .unwrap_or_default()
    }

    pub fn save(&self) {
        save_reminders(&self.entries);
    }

    pub fn parse_when(when_expr: &str) -> Result<(i64, String), String> {
        let now = Local::now();
        let expr = when_expr.trim().to_lowercase();
        if expr.is_empty() {
            return Err("Enter a time, like 15m, 1 hour, or 5pm.".into());
        }

        if let Some(minutes) = Self::relative_minutes(&expr) {
            let target = now + Duration::minutes(minutes);
            return Ok((
                target.timestamp(),
                target.format("%a, %b %d %I:%M %p").to_string(),
            ));
        }

        let is_tomorrow = expr.contains("tomorrow");
        let parts: Vec<&str> = expr.split_whitespace().collect();
        let mut time_token: Option<String> = None;
        for (i, part) in parts.iter().enumerate() {
            let is_ampm = *part == "am" || *part == "pm";
            let has_suffix = part.ends_with("am") || part.ends_with("pm");
            if part.contains(':') || (has_suffix && !is_ampm) {
                let mut token = (*part).to_string();
                if !has_suffix {
                    if let Some(next) = parts.get(i + 1) {
                        if *next == "am" || *next == "pm" {
                            token.push_str(next);
                        }
                    }
                }
                time_token = Some(token);
                break;
            }
            if is_ampm && i > 0 {
                time_token = Some(format!("{}{}", parts[i - 1], part));
                break;
            }
        }
        let Some(time_token) = time_token else {
            return Err("Enter a duration (15m, 1 hour) or a time (5pm, tomorrow 9am).".into());
        };
        let (hour, min) = Self::parse_clock(&time_token)?;

        let resolve = |date: chrono::NaiveDate| {
            date.and_hms_opt(hour, min, 0)
                .and_then(|t| t.and_local_timezone(Local).earliest())
        };
        let mut date = if is_tomorrow {
            now.date_naive() + Duration::days(1)
        } else {
            now.date_naive()
        };
        let mut local_target = resolve(date)
            .ok_or_else(|| "That time does not exist. Try 5pm or 17:00.".to_string())?;
        if !is_tomorrow && local_target.timestamp() <= now.timestamp() {
            date += Duration::days(1);
            local_target = resolve(date)
                .ok_or_else(|| "That time does not exist. Try 5pm or 17:00.".to_string())?;
        }
        Ok((
            local_target.timestamp(),
            local_target.format("%a, %b %d %I:%M %p").to_string(),
        ))
    }

    /// Minutes from a relative duration such as `15m`, `1h 30m`,
    /// `5 minutes`, or `in 2 hours`. `None` means the text is not a duration.
    fn relative_minutes(expr: &str) -> Option<i64> {
        let mut text = expr.trim();
        for prefix in ["in ", "for "] {
            if let Some(rest) = text.strip_prefix(prefix) {
                text = rest.trim();
                break;
            }
        }
        if text.is_empty()
            || text.contains(':')
            || text.contains("am")
            || text.contains("pm")
            || text.contains("tomorrow")
            || !text.chars().any(|c| c.is_ascii_digit())
        {
            return None;
        }
        // Split compact forms ("1h30m") into number and unit tokens.
        let mut spaced = String::with_capacity(text.len() + 4);
        let mut prev_digit: Option<bool> = None;
        for ch in text.chars() {
            if ch.is_whitespace() {
                if !spaced.ends_with(' ') {
                    spaced.push(' ');
                }
                prev_digit = None;
                continue;
            }
            let is_digit = ch.is_ascii_digit();
            if prev_digit.is_some_and(|prev| prev != is_digit) {
                spaced.push(' ');
            }
            spaced.push(ch);
            prev_digit = Some(is_digit);
        }
        let tokens: Vec<&str> = spaced.split_whitespace().collect();
        if tokens.len() < 2 || !tokens.len().is_multiple_of(2) {
            return None;
        }
        let mut total: i64 = 0;
        for pair in tokens.chunks(2) {
            let n: i64 = pair[0].parse().ok()?;
            if n <= 0 {
                return None;
            }
            let unit_minutes: i64 = match pair[1] {
                "d" | "day" | "days" => 1440,
                "h" | "hr" | "hrs" | "hour" | "hours" => 60,
                "m" | "min" | "mins" | "minute" | "minutes" => 1,
                _ => return None,
            };
            total = total.checked_add(n.checked_mul(unit_minutes)?)?;
        }
        (total > 0).then_some(total)
    }

    /// Parse a clock token such as `5pm`, `9:30 am`, or `17:45`.
    fn parse_clock(token: &str) -> Result<(u32, u32), String> {
        let err = || "That time is not valid. Use a form like 5pm, 17:30, or 09:00.".to_string();
        let (body, is_pm, is_am) = if let Some(b) = token.strip_suffix("pm") {
            (b, true, false)
        } else if let Some(b) = token.strip_suffix("am") {
            (b, false, true)
        } else {
            (token, false, false)
        };
        let (hour, min): (u32, u32) = if let Some((h, m)) = body.split_once(':') {
            (h.parse().map_err(|_| err())?, m.parse().map_err(|_| err())?)
        } else {
            (body.parse().map_err(|_| err())?, 0)
        };
        if min > 59 {
            return Err(err());
        }
        let hour = if is_pm {
            if !(1..=12).contains(&hour) {
                return Err(err());
            }
            if hour < 12 {
                hour + 12
            } else {
                hour
            }
        } else if is_am {
            if !(1..=12).contains(&hour) {
                return Err(err());
            }
            if hour == 12 {
                0
            } else {
                hour
            }
        } else {
            if hour > 23 {
                return Err(err());
            }
            hour
        };
        Ok((hour, min))
    }

    pub fn cycle_focus_forward(&mut self) {
        self.active_field = (self.active_field + 1) % 2;
    }

    pub fn cycle_focus_backward(&mut self) {
        self.active_field = if self.active_field == 0 { 1 } else { 0 };
    }

    pub fn update(&mut self, message: ReminderMessage) {
        match message {
            ReminderMessage::TaskInputChanged(txt) => {
                self.task_text = txt;
                self.error = None;
            }
            ReminderMessage::WhenInputChanged(w) => {
                self.when_text = w;
                self.error = None;
            }
            ReminderMessage::AddReminder => {
                let t = self.task_text.trim();
                let w = self.when_text.trim();
                if t.is_empty() && w.is_empty() {
                    // Both inputs empty → Enter means "toggle sound on the
                    // selected reminder", matching the footer hint.
                    self.update(ReminderMessage::ToggleSoundSelected);
                    return;
                }
                if !t.is_empty() && !w.is_empty() {
                    match Self::parse_when(w) {
                        Ok((epoch, str_repr)) => {
                            let max_id = self.entries.iter().map(|e| e.id).max().unwrap_or(0);
                            self.entries.push(ReminderEntry {
                                id: max_id + 1,
                                target_epoch: epoch,
                                text: t.to_string(),
                                target_str: str_repr,
                                alerted: false,
                                play_sound: true,
                            });
                            self.task_text.clear();
                            self.when_text.clear();
                            self.error = None;
                            self.save();
                        }
                        Err(msg) => self.error = Some(msg),
                    }
                }
            }
            ReminderMessage::DeleteReminder(id) => {
                let mut stop_alarm = false;
                self.entries.retain(|e| {
                    if e.id == id {
                        stop_alarm |= is_ringing(e);
                        false
                    } else {
                        true
                    }
                });
                if stop_alarm {
                    crate::libraries::backend::stop_alarm_sound();
                }
                self.save();
            }
            ReminderMessage::ToggleSound(id) => {
                if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
                    e.play_sound = !e.play_sound;
                    self.save();
                }
            }
            ReminderMessage::ToggleSoundSelected => {
                // Guard: only when the input fields are empty, so typing
                // 's' or pressing Enter while composing doesn't toggle the
                // selected reminder's sound.
                if !self.task_text.is_empty() || !self.when_text.is_empty() {
                    return;
                }
                if let Some(idx) = self.selected_idx {
                    if let Some(e) = self.entries.get_mut(idx) {
                        e.play_sound = !e.play_sound;
                        self.save();
                    }
                }
            }
            ReminderMessage::FocusNextField => {
                self.cycle_focus_forward();
            }
            ReminderMessage::FocusPrevField => {
                self.cycle_focus_backward();
            }
            ReminderMessage::InitialFocus => {}
            ReminderMessage::Tick => {}
            ReminderMessage::ScrollDown => {
                // Only navigate the list if the input fields are empty.
                // Otherwise arrows should go to text_input for cursor work.
                if !self.task_text.is_empty() || !self.when_text.is_empty() {
                    return;
                }
                if self.entries.is_empty() {
                    self.selected_idx = None;
                    return;
                }
                self.selected_idx = Some(match self.selected_idx {
                    None => 0,
                    Some(i) => (i + 1) % self.entries.len(),
                });
                // Approximate row step: row height (~60) + gap (8)
                let idx = self.selected_idx.unwrap_or(0) as f32;
                self.scroll_y = (idx * 68.0 - 40.0).max(0.0);
            }
            ReminderMessage::SelectFirst => {
                if !self.task_text.is_empty() || !self.when_text.is_empty() {
                    return;
                }
                if self.entries.is_empty() {
                    self.selected_idx = None;
                    return;
                }
                self.selected_idx = Some(0);
                self.scroll_y = 0.0;
            }
            ReminderMessage::SelectLast => {
                if !self.task_text.is_empty() || !self.when_text.is_empty() {
                    return;
                }
                if self.entries.is_empty() {
                    self.selected_idx = None;
                    return;
                }
                self.selected_idx = Some(self.entries.len() - 1);
                self.scroll_y = ((self.entries.len() - 1) as f32 * 68.0 - 40.0).max(0.0);
            }
            ReminderMessage::ScrollUp => {
                if !self.task_text.is_empty() || !self.when_text.is_empty() {
                    return;
                }
                if self.entries.is_empty() {
                    self.selected_idx = None;
                    return;
                }
                self.selected_idx = Some(match self.selected_idx {
                    None => 0,
                    Some(0) => self.entries.len() - 1,
                    Some(i) => i - 1,
                });
                let idx = self.selected_idx.unwrap_or(0) as f32;
                self.scroll_y = (idx * 68.0 - 40.0).max(0.0);
            }
            ReminderMessage::DeleteSelected => {
                crate::dbg_log!(
                    "[reminders-delete] fired: task_empty={} when_empty={} sel={:?} count={}",
                    self.task_text.is_empty(),
                    self.when_text.is_empty(),
                    self.selected_idx,
                    self.entries.len()
                );
                if !self.task_text.is_empty() || !self.when_text.is_empty() {
                    return;
                }
                if let Some(idx) = self.selected_idx {
                    if idx < self.entries.len() {
                        let id = self.entries[idx].id;
                        let stop_alarm = is_ringing(&self.entries[idx]);
                        self.entries.retain(|e| e.id != id);
                        if stop_alarm {
                            crate::libraries::backend::stop_alarm_sound();
                        }
                        self.save();
                        if self.entries.is_empty() {
                            self.selected_idx = None;
                        } else {
                            self.selected_idx = Some(idx.min(self.entries.len() - 1));
                        }
                    }
                }
            }
            ReminderMessage::Refocus => {}
        }
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, ReminderMessage> {
        let (win_w, win_h) = settings.get_window_size("reminders", 780, 600);

        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let pad_top = 20.0_f32;
        let pad_bottom = 20.0_f32;
        let (header_inset, body_inset, _footer_inset) = hex_insets(cut_f, angle_deg, win_w, win_h);

        let fs = theme.font_size_overlay as f32;
        let fs_sm = fs * 0.85;

        let task_input = text_input("What to be reminded of...", &self.task_text)
            .id(REMINDER_TASK_ID)
            .font(shell_font(iced::font::Weight::Normal))
            .on_input(ReminderMessage::TaskInputChanged)
            .on_submit(ReminderMessage::Refocus) // Jumps to When field on Enter
            .padding(overlay_input_padding(theme))
            .size(fs)
            .style(overlay_input_style(theme));

        let when_input = text_input(
            "When (e.g. 15m, 1h 30m, 5pm, tomorrow 9am)...",
            &self.when_text,
        )
        .id(REMINDER_WHEN_ID)
        .font(shell_font(iced::font::Weight::Normal))
        .on_input(ReminderMessage::WhenInputChanged)
        .on_submit(ReminderMessage::AddReminder)
        .padding(overlay_input_padding(theme))
        .size(fs)
        .style(overlay_input_style(theme));

        let sched_btn = hex_button(
            text("+ Schedule").size(fs_sm).bold().color(theme.success),
            Some(ReminderMessage::AddReminder),
            theme.surface_alt,
            theme.success,
            1.5,
            box_cut(theme.scale),
            Padding::from([14.0 * theme.scale, 20.0 * theme.scale]),
            Length::Shrink,
        );

        let now = Local::now().timestamp();
        let mut list_col = column![].spacing(8.0 * theme.scale);
        for (idx, item) in self.entries.iter().enumerate() {
            let is_sel = self.selected_idx == Some(idx);
            let id = item.id;
            let remaining_s = (item.target_epoch - now).max(0);
            // Format remaining time: due now / Xd Yh / Xh Ym / Xm Ys / Xs
            let rem_label = if remaining_s <= 0 {
                "Due now".to_string()
            } else {
                let d = remaining_s / 86400;
                let h = (remaining_s % 86400) / 3600;
                let m = (remaining_s % 3600) / 60;
                let sec = remaining_s % 60;
                if d > 0 {
                    format!("{}d {}h", d, h)
                } else if h > 0 {
                    format!("{}h {}m", h, m)
                } else if m > 0 {
                    format!("{}m {}s", m, sec)
                } else {
                    format!("{}s", sec)
                }
            };

            let row_item = row![
                text("⏰").size(fs),
                column![
                    text(&item.text).size(fs).bold().color(theme.text),
                    text(&item.target_str).size(fs_sm).color(theme.muted),
                ]
                .width(Length::Fill),
                text(rem_label).size(fs_sm).color(theme.success).bold(),
                button(
                    text(if item.play_sound { "🔔" } else { "🔕" })
                        .size(fs_sm)
                        .color(if item.play_sound {
                            theme.success
                        } else {
                            theme.muted
                        })
                )
                .on_press(ReminderMessage::ToggleSound(id))
                .padding(4.0 * theme.scale)
                .style(flat_btn),
                close_button(
                    ReminderMessage::DeleteReminder(id),
                    fs_sm,
                    [4.0 * theme.scale, 4.0 * theme.scale],
                    theme.danger,
                ),
            ]
            .align_y(Alignment::Center);

            let row_bg = if is_sel {
                theme.background
            } else {
                theme.surface_alt
            };
            let row_border = if is_sel { theme.success } else { theme.border };
            let row_border_w = if is_sel {
                theme.control_border_width * 1.5
            } else {
                1.0
            };

            let row_content = container(row_item)
                .padding([8.0 * theme.scale, 12.0 * theme.scale])
                .width(Length::Fill);
            let row_shape = ShapeBox::new()
                .shape(ShapeType::Hexagon {
                    cut: box_cut(theme.scale),
                })
                .background(row_bg)
                .border(row_border, row_border_w)
                .size(Length::Fill, Length::Fill);
            list_col = list_col.push(Stack::new().push(row_content).push_under(row_shape.view()));
        }

        let header_row = inset_row(
            text("⏰ SCHEDULED CRITICAL REMINDERS")
                .size(fs)
                .bold()
                .color(theme.text),
            header_inset,
        );

        let when_row = row![when_input, sched_btn].align_y(iced::alignment::Vertical::Center);

        let mut input_col = column![task_input, when_row];
        if let Some(err) = &self.error {
            input_col = input_col.push(text(err.as_str()).size(fs_sm).color(theme.danger));
        }
        let input_area = container(input_col)
            .width(Length::Fill)
            .padding(inset_x(body_inset));

        let list_container = container(
            scrollable(list_col)
                .id(iced::widget::Id::new("reminders_list"))
                .style(overlay_scroll_style(theme))
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(inset_x(body_inset));

        let footer = container(
            text("Tab: Next field  •  ↑↓/Home/End: Select  •  Enter/Ctrl+S: Toggle sound  •  Del: Delete  •  Esc: Clear/Dismiss")
                .size(fs_sm * 0.9)
                .color(theme.muted)
                .align_x(Alignment::Center)
        )
        .width(Length::Fill)
        .padding(Padding { top: 8.0, right: header_inset, bottom: 0.0, left: header_inset });

        themed_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme,
            column![header_row, input_area, list_container, footer]
                .padding(inset_top_bottom(pad_top, pad_bottom)),
        )
    }
}

pub fn save_reminders(entries: &[ReminderEntry]) {
    crate::libraries::process::write_json_private(&RemindersOverlay::storage_path(), &entries);
}

#[cfg(test)]
mod tests {
    use super::RemindersOverlay;

    #[test]
    fn relative_times_accept_compact_and_spelled_units() {
        let now = chrono::Local::now().timestamp();
        for (text, minutes) in [
            ("15m", 15),
            ("1h30m", 90),
            ("1h 30m", 90),
            ("5 minutes", 5),
            ("1 hour", 60),
            ("2 hours 15 minutes", 135),
            ("in 10 mins", 10),
            ("for 1 day", 1440),
        ] {
            let (epoch, _) = RemindersOverlay::parse_when(text).unwrap();
            let diff = epoch - now;
            assert!((diff - minutes * 60).abs() <= 2, "{text}: diff={diff}");
        }
    }

    #[test]
    fn bad_times_are_rejected() {
        for text in ["", "soon", "25:00", "13pm", "1 fortnight", "0m"] {
            assert!(RemindersOverlay::parse_when(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_past_clock_time_moves_to_tomorrow() {
        let now = chrono::Local::now();
        let past = now - chrono::Duration::hours(1);
        let text = past.format("%I:%M%p").to_string();
        let (epoch, _) = RemindersOverlay::parse_when(&text).unwrap();
        assert!(epoch > now.timestamp(), "{text} fired in the past");
        assert!(epoch <= now.timestamp() + 25 * 3600, "{text} moved too far");
    }

    #[test]
    fn tomorrow_clock_time_uses_tomorrow() {
        use chrono::TimeZone as _;
        let now = chrono::Local::now();
        let (epoch, _) = RemindersOverlay::parse_when("tomorrow 9am").unwrap();
        let local = chrono::Local.timestamp_opt(epoch, 0).unwrap();
        assert_eq!(
            local.date_naive(),
            now.date_naive() + chrono::Duration::days(1)
        );
        assert_eq!(local.format("%H:%M").to_string(), "09:00");
    }
}
