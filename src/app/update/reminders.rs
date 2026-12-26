//! Reminders-related update handlers, extracted from `app/update.rs`.
//!
//! Covers:
//!   - `Message::Reminders(msg)` — ReminderMessage dispatch
//!   - `Message::TickClock` reminder-alert block — background one-shot
//!     that fires when a reminder's `target_epoch` passes

use super::*;

use chrono::Datelike as _;
use moonbeauty::libraries::backend::clock::{
    calendar_events_path, load_events_at, next_occurrence, CalendarEvent, CalendarEventKind,
};
use moonbeauty::overlays::reminders::{ReminderMessage, RemindersOverlay};

const MAX_FIRED_ALERTS_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct FiredCalendarAlert {
    pub event_id: u64,
    pub year: i32,
    pub days_before: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DueCalendarAlert {
    pub event_id: u64,
    pub year: i32,
    pub days_before: u32,
    pub summary: String,
    pub body: String,
}

pub(crate) fn fired_calendar_alerts_path() -> std::path::PathBuf {
    dirs::data_dir()
        .unwrap_or_else(moonbeauty::libraries::process::mbs_runtime_dir)
        .join("moonbeauty")
        .join("calendar_alerts_fired.json")
}

pub(crate) fn load_fired_calendar_alerts_at(path: &std::path::Path) -> Vec<FiredCalendarAlert> {
    moonbeauty::libraries::process::read_json_capped::<Vec<FiredCalendarAlert>>(
        path,
        MAX_FIRED_ALERTS_BYTES,
    )
    .unwrap_or_default()
}

pub(crate) fn save_fired_calendar_alerts_at(path: &std::path::Path, fired: &[FiredCalendarAlert]) {
    moonbeauty::libraries::process::write_json_private(path, &fired);
}

pub(crate) fn collect_due_calendar_alerts(
    events: &[CalendarEvent],
    today: chrono::NaiveDate,
    fired: &[FiredCalendarAlert],
) -> Vec<DueCalendarAlert> {
    let mut due = Vec::new();
    for ev in events {
        let Some(occ_date) = next_occurrence(ev.month, ev.day, today) else {
            continue;
        };
        let diff = occ_date.signed_duration_since(today).num_days();
        if diff < 0 {
            continue;
        }
        let days_before = diff as u32;
        if !ev.notify_days_before.contains(&days_before) {
            continue;
        }
        let occ_year = occ_date.year();
        let key = FiredCalendarAlert {
            event_id: ev.id,
            year: occ_year,
            days_before,
        };
        if fired.contains(&key) {
            continue;
        }

        let kind_label = match ev.kind {
            CalendarEventKind::Birthday => "🎂 Birthday",
            CalendarEventKind::Holiday => "🎉 Holiday",
        };
        let summary = match days_before {
            0 => format!("{kind_label} Today!"),
            1 => format!("{kind_label} Tomorrow!"),
            n => format!("{kind_label} in {n} days"),
        };
        let body = format!("{} ({})", ev.title, occ_date.format("%b %d"));
        due.push(DueCalendarAlert {
            event_id: ev.id,
            year: occ_year,
            days_before,
            summary,
            body,
        });
    }
    due
}

/// Alerts that are due today and have not been recorded as fired.
/// This does not mark them; call [`record_fired_calendar_alerts`] after the
/// notification has been sent.
pub(crate) fn load_and_collect_due_calendar_alerts(
    events_path: &std::path::Path,
    fired_path: &std::path::Path,
    today: chrono::NaiveDate,
) -> Vec<DueCalendarAlert> {
    let events = load_events_at(events_path);
    if events.is_empty() {
        return Vec::new();
    }
    let fired = load_fired_calendar_alerts_at(fired_path);
    collect_due_calendar_alerts(&events, today, &fired)
}

/// Add delivered alerts to the fired list and drop years that are past.
pub(crate) fn record_fired_calendar_alerts(
    fired_path: &std::path::Path,
    today: chrono::NaiveDate,
    alerts: &[DueCalendarAlert],
) {
    if alerts.is_empty() {
        return;
    }
    let mut fired = load_fired_calendar_alerts_at(fired_path);
    let before_len = fired.len();
    fired.retain(|f| f.year >= today.year());
    let mut changed = fired.len() != before_len;
    for alert in alerts {
        let key = FiredCalendarAlert {
            event_id: alert.event_id,
            year: alert.year,
            days_before: alert.days_before,
        };
        if !fired.contains(&key) {
            fired.push(key);
            changed = true;
        }
    }
    if changed {
        save_fired_calendar_alerts_at(fired_path, &fired);
    }
}

#[cfg(test)]
pub(crate) fn check_calendar_alerts_at(
    events_path: &std::path::Path,
    fired_path: &std::path::Path,
    today: chrono::NaiveDate,
) -> Vec<DueCalendarAlert> {
    let due = load_and_collect_due_calendar_alerts(events_path, fired_path, today);
    record_fired_calendar_alerts(fired_path, today, &due);
    due
}

impl MoonBeautyApp {
    pub(crate) fn handle_reminders(&mut self, msg: ReminderMessage) -> Command<Message> {
        match msg {
            ReminderMessage::InitialFocus => {
                iced::widget::operation::focus(moonbeauty::overlays::reminders::REMINDER_TASK_ID)
                    .map(Message::Reminders)
            }
            ReminderMessage::Refocus => {
                iced::widget::operation::focus(moonbeauty::overlays::reminders::REMINDER_WHEN_ID)
                    .map(Message::Reminders)
            }
            ReminderMessage::FocusNextField => {
                self.reminders.cycle_focus_forward();
                let target = if self.reminders.active_field == 0 {
                    moonbeauty::overlays::reminders::REMINDER_TASK_ID
                } else {
                    moonbeauty::overlays::reminders::REMINDER_WHEN_ID
                };
                iced::widget::operation::focus(target).map(Message::Reminders)
            }
            ReminderMessage::FocusPrevField => {
                self.reminders.cycle_focus_backward();
                let target = if self.reminders.active_field == 0 {
                    moonbeauty::overlays::reminders::REMINDER_TASK_ID
                } else {
                    moonbeauty::overlays::reminders::REMINDER_WHEN_ID
                };
                iced::widget::operation::focus(target).map(Message::Reminders)
            }
            ReminderMessage::ScrollUp
            | ReminderMessage::ScrollDown
            | ReminderMessage::SelectFirst
            | ReminderMessage::SelectLast
            | ReminderMessage::DeleteSelected => {
                self.reminders.update(msg);
                iced::widget::operation::scroll_to(
                    iced::widget::Id::new("reminders_list"),
                    iced::widget::operation::AbsoluteOffset {
                        x: 0.0,
                        y: self.reminders.scroll_y,
                    },
                )
            }
            _ => {
                self.reminders.update(msg);
                Command::none()
            }
        }
    }

    /// Fire notifications + alarm sounds for any reminders whose
    /// `target_epoch` has passed and which haven't fired yet.
    ///
    /// **Only the primary bar process fires reminders.**  The standalone
    /// reminders overlay and the notification surface also run TickClock
    /// every second; without the guard both see `alerted = false`
    /// simultaneously and each fires a notify-send + writes `alerted = true`,
    /// producing duplicate alerts.
    pub(crate) fn check_reminder_alerts(&mut self) -> Command<Message> {
        if self.is_standalone || self.is_notif_surface {
            return Command::none();
        }
        let now = chrono::Local::now().timestamp();
        let rem_path = RemindersOverlay::storage_path();
        let rem_sig = std::fs::metadata(&rem_path)
            .ok()
            .map(|m| (m.modified().ok(), m.len()));
        type RemCache = std::sync::Mutex<
            Option<(
                Option<(Option<std::time::SystemTime>, u64)>,
                Vec<moonbeauty::overlays::reminders::ReminderEntry>,
            )>,
        >;
        static REM_CACHE: std::sync::OnceLock<RemCache> = std::sync::OnceLock::new();
        let rem_cache = REM_CACHE.get_or_init(|| std::sync::Mutex::new(None));
        let mut entries = {
            let g = rem_cache.lock().unwrap();
            match &*g {
                Some((cached_sig, cached_entries)) if *cached_sig == rem_sig => {
                    cached_entries.clone()
                }
                _ => {
                    drop(g);
                    let loaded = RemindersOverlay::load();
                    *rem_cache.lock().unwrap() = Some((rem_sig, loaded.clone()));
                    loaded
                }
            }
        };
        let mut changed = false;
        for e in entries.iter_mut() {
            if e.target_epoch <= now && !e.alerted {
                e.alerted = true;
                changed = true;
                let text = if e.text.is_empty() {
                    "Timer Finished!".into()
                } else {
                    e.text.clone()
                };
                moonbeauty::libraries::util::notify_urgent("Alarm", "⏰ Timer Complete!", &text);
                if e.play_sound {
                    if let Some(sound) = &self.settings.notifications.alarm_sound {
                        moonbeauty::libraries::backend::play_alarm_sound(
                            sound,
                            self.settings.notifications.alarm_sound_volume,
                            self.settings.notifications.alarm_sound_duration_sec,
                        );
                    }
                }
            }
        }
        if changed {
            moonbeauty::overlays::reminders::save_reminders(&entries);
            let new_sig = std::fs::metadata(&rem_path)
                .ok()
                .map(|m| (m.modified().ok(), m.len()));
            *rem_cache.lock().unwrap() = Some((new_sig, entries.clone()));
        }
        self.telemetry.next_alarm_epoch = entries
            .iter()
            .filter(|e| e.target_epoch > now)
            .map(|e| e.target_epoch)
            .min();

        let today = chrono::Local::now().date_naive();
        let events_path = calendar_events_path();
        let events_sig = std::fs::metadata(&events_path)
            .ok()
            .map(|m| (m.modified().ok(), m.len()));
        type CalCheckKey = (
            chrono::NaiveDate,
            Option<(Option<std::time::SystemTime>, u64)>,
        );
        static LAST_CAL_CHECK: std::sync::OnceLock<std::sync::Mutex<Option<CalCheckKey>>> =
            std::sync::OnceLock::new();
        let cal_lock = LAST_CAL_CHECK.get_or_init(|| std::sync::Mutex::new(None));
        let should_check_cal = {
            let mut g = cal_lock.lock().unwrap();
            if *g == Some((today, events_sig)) {
                false
            } else {
                *g = Some((today, events_sig));
                true
            }
        };
        let mut notify_failed = false;
        if should_check_cal {
            let fired_path = fired_calendar_alerts_path();
            let due = load_and_collect_due_calendar_alerts(&events_path, &fired_path, today);
            let mut sent = Vec::new();
            for alert in due {
                if moonbeauty::libraries::util::notify("Calendar", &alert.summary, &alert.body) {
                    sent.push(alert);
                } else {
                    notify_failed = true;
                }
            }
            record_fired_calendar_alerts(&fired_path, today, &sent);
        }
        if notify_failed {
            // Try again on the next tick instead of losing the alert.
            *cal_lock.lock().unwrap() = None;
        }
        Command::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use moonbeauty::libraries::backend::clock::save_events_at;

    fn temp_pair(tag: &str) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "mbs-cal-alerts-{}-{}",
            tag,
            moonbeauty::libraries::process::random_token()
        ));
        let events = dir.join("calendar_events.json");
        let fired = dir.join("calendar_alerts_fired.json");
        (dir, events, fired)
    }

    #[test]
    fn due_calendar_alert_is_recorded_only_after_it_is_sent() {
        let (dir, events_path, fired_path) = temp_pair("record");
        let ev = CalendarEvent {
            id: 5,
            title: "Send Later".into(),
            month: 6,
            day: 15,
            kind: CalendarEventKind::Holiday,
            notify_days_before: vec![0],
        };
        save_events_at(&events_path, &[ev]).unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 6, 15).unwrap();

        let due = load_and_collect_due_calendar_alerts(&events_path, &fired_path, day);
        assert_eq!(due.len(), 1);
        // A failed send leaves the alert due on the next check.
        assert_eq!(
            load_and_collect_due_calendar_alerts(&events_path, &fired_path, day).len(),
            1
        );
        record_fired_calendar_alerts(&fired_path, day, &due);
        assert!(load_and_collect_due_calendar_alerts(&events_path, &fired_path, day).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn calendar_alert_offset_matching_and_dedup() {
        let (dir, events_path, fired_path) = temp_pair("dedup");
        let ev = CalendarEvent {
            id: 42,
            title: "Alice".into(),
            month: 6,
            day: 15,
            kind: CalendarEventKind::Birthday,
            notify_days_before: vec![0, 1, 7],
        };
        save_events_at(&events_path, &[ev]).unwrap();

        // Non-matching offset
        let d_none = NaiveDate::from_ymd_opt(2026, 6, 12).unwrap();
        assert!(check_calendar_alerts_at(&events_path, &fired_path, d_none).is_empty());

        // 7 days before fires once, then deduplicates
        let d7 = NaiveDate::from_ymd_opt(2026, 6, 8).unwrap();
        let a7 = check_calendar_alerts_at(&events_path, &fired_path, d7);
        assert_eq!(a7.len(), 1);
        assert_eq!(a7[0].days_before, 7);
        assert!(check_calendar_alerts_at(&events_path, &fired_path, d7).is_empty());

        // 1 day before and day-of each fire once
        let d1 = NaiveDate::from_ymd_opt(2026, 6, 14).unwrap();
        assert_eq!(
            check_calendar_alerts_at(&events_path, &fired_path, d1).len(),
            1
        );
        assert!(check_calendar_alerts_at(&events_path, &fired_path, d1).is_empty());

        let d0 = NaiveDate::from_ymd_opt(2026, 6, 15).unwrap();
        assert_eq!(
            check_calendar_alerts_at(&events_path, &fired_path, d0).len(),
            1
        );
        assert!(check_calendar_alerts_at(&events_path, &fired_path, d0).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn calendar_alert_year_rollover_and_pruning() {
        let (dir, events_path, fired_path) = temp_pair("rollover");
        let ev = CalendarEvent {
            id: 9,
            title: "Jan Second".into(),
            month: 1,
            day: 2,
            kind: CalendarEventKind::Holiday,
            notify_days_before: vec![0, 5],
        };
        save_events_at(&events_path, &[ev]).unwrap();

        let jan2_2026 = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
        assert_eq!(
            check_calendar_alerts_at(&events_path, &fired_path, jan2_2026).len(),
            1
        );

        // Dec 28, 2026 is 5 days before Jan 2, 2027 (year = 2027)
        let dec28_2026 = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let a5 = check_calendar_alerts_at(&events_path, &fired_path, dec28_2026);
        assert_eq!(a5.len(), 1);
        assert_eq!(a5[0].year, 2027);
        assert_eq!(a5[0].days_before, 5);
        assert!(check_calendar_alerts_at(&events_path, &fired_path, dec28_2026).is_empty());

        // Jan 2, 2027 fires (2027, 0) and prunes stale 2026 entry
        let jan2_2027 = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let a0 = check_calendar_alerts_at(&events_path, &fired_path, jan2_2027);
        assert_eq!(a0.len(), 1);
        assert_eq!(a0[0].year, 2027);
        assert_eq!(a0[0].days_before, 0);

        let persisted = load_fired_calendar_alerts_at(&fired_path);
        assert!(persisted.iter().all(|f| f.year >= 2027));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn calendar_alert_leap_year_feb_29() {
        let (dir, events_path, fired_path) = temp_pair("leap");
        let ev = CalendarEvent {
            id: 77,
            title: "Leap".into(),
            month: 2,
            day: 29,
            kind: CalendarEventKind::Birthday,
            notify_days_before: vec![0, 1],
        };
        save_events_at(&events_path, &[ev]).unwrap();

        // In 2024 (leap year): Feb 28 is 1 day before, Feb 29 is day-of
        let feb28_2024 = NaiveDate::from_ymd_opt(2024, 2, 28).unwrap();
        let a2024_1 = check_calendar_alerts_at(&events_path, &fired_path, feb28_2024);
        assert_eq!(a2024_1.len(), 1);
        assert_eq!(a2024_1[0].days_before, 1);

        let feb29_2024 = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        let a2024_0 = check_calendar_alerts_at(&events_path, &fired_path, feb29_2024);
        assert_eq!(a2024_0.len(), 1);
        assert_eq!(a2024_0[0].days_before, 0);

        // In 2026 (non-leap year): Feb 27 is 1 day before, Feb 28 is day-of
        let feb27_2026 = NaiveDate::from_ymd_opt(2026, 2, 27).unwrap();
        let a2026_1 = check_calendar_alerts_at(&events_path, &fired_path, feb27_2026);
        assert_eq!(a2026_1.len(), 1);
        assert_eq!(a2026_1[0].days_before, 1);

        let feb28_2026 = NaiveDate::from_ymd_opt(2026, 2, 28).unwrap();
        let a2026_0 = check_calendar_alerts_at(&events_path, &fired_path, feb28_2026);
        assert_eq!(a2026_0.len(), 1);
        assert_eq!(a2026_0[0].days_before, 0);
        assert!(check_calendar_alerts_at(&events_path, &fired_path, feb28_2026).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
