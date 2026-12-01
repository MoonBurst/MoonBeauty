use chrono::{Datelike, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_CALENDAR_EVENTS_BYTES: u64 = 4 * 1024 * 1024;
const DEFAULT_UPCOMING_DAYS: u32 = 30;

#[derive(Debug, Clone)]
pub struct WorldZone {
    pub name: &'static str,
    pub code: &'static str,
    pub offset_hours: f32,
}

#[derive(Debug, Clone)]
pub struct WorldZoneColumn {
    pub title: &'static str,
    pub zones: Vec<(&'static str, &'static str, String, bool)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalendarEventKind {
    Birthday,
    Holiday,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub id: u64,
    pub title: String,
    pub month: u32,
    pub day: u32,
    pub kind: CalendarEventKind,
    #[serde(default)]
    pub notify_days_before: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpcomingCalendarEvent {
    pub event: CalendarEvent,
    pub date: NaiveDate,
    pub days_until: u32,
}

pub fn calendar_events_path() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("moonbeauty").join("calendar_events.json")
}

fn max_day_for_month(month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 29,
        _ => 0,
    }
}

/// Resolve `(month, day)` in `year`. Feb 29 falls back to Feb 28 in non-leap years.
pub fn resolve_event_date(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    if month == 2 && day == 29 {
        NaiveDate::from_ymd_opt(year, 2, 29).or_else(|| NaiveDate::from_ymd_opt(year, 2, 28))
    } else {
        NaiveDate::from_ymd_opt(year, month, day)
    }
}

/// Next occurrence of `(month, day)` on or after `today`.
pub fn next_occurrence(month: u32, day: u32, today: NaiveDate) -> Option<NaiveDate> {
    let this_year = resolve_event_date(today.year(), month, day)?;
    if this_year >= today {
        Some(this_year)
    } else {
        resolve_event_date(today.year() + 1, month, day)
    }
}

pub fn load_events_at(path: &Path) -> Vec<CalendarEvent> {
    crate::libraries::process::read_json_capped::<Vec<CalendarEvent>>(
        path,
        MAX_CALENDAR_EVENTS_BYTES,
    )
    .unwrap_or_default()
}

pub fn save_events_at(path: &Path, events: &[CalendarEvent]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(events).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("tmp");
    crate::libraries::process::private_write_file(&tmp, json.as_bytes())?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub fn add_event_at(
    path: &Path,
    title: String,
    month: u32,
    day: u32,
    kind: CalendarEventKind,
    mut notify_days_before: Vec<u32>,
) -> Result<CalendarEvent, String> {
    let clean_title = title.trim().to_string();
    if clean_title.is_empty() {
        return Err("event title cannot be empty".into());
    }
    let max_day = max_day_for_month(month);
    if max_day == 0 || day == 0 || day > max_day {
        return Err(format!("invalid calendar date {}/{}", month, day));
    }
    notify_days_before.sort_unstable();
    notify_days_before.dedup();

    let mut events = load_events_at(path);
    let now_ms = Utc::now().timestamp_millis().max(1) as u64;
    let max_id = events.iter().map(|e| e.id).max().unwrap_or(0);
    let id = now_ms.max(max_id + 1);

    let ev = CalendarEvent {
        id,
        title: clean_title,
        month,
        day,
        kind,
        notify_days_before,
    };
    events.push(ev.clone());
    save_events_at(path, &events).map_err(|e| format!("save failed: {e}"))?;
    Ok(ev)
}

pub fn delete_event_at(path: &Path, id: u64) -> bool {
    let mut events = load_events_at(path);
    let before = events.len();
    events.retain(|e| e.id != id);
    if events.len() == before {
        return false;
    }
    save_events_at(path, &events).is_ok()
}

pub fn month_events_for(
    events: &[CalendarEvent],
    year: i32,
    month: u32,
) -> HashMap<u32, Vec<CalendarEvent>> {
    let mut by_day: HashMap<u32, Vec<CalendarEvent>> = HashMap::new();
    for ev in events {
        if ev.month != month {
            continue;
        }
        if let Some(resolved) = resolve_event_date(year, ev.month, ev.day) {
            by_day.entry(resolved.day()).or_default().push(ev.clone());
        }
    }
    for list in by_day.values_mut() {
        list.sort_by(|a, b| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });
    }
    by_day
}

pub fn upcoming_events_from(
    events: &[CalendarEvent],
    today: NaiveDate,
    within_days: u32,
) -> Vec<UpcomingCalendarEvent> {
    let mut out = Vec::new();
    for ev in events {
        let Some(date) = next_occurrence(ev.month, ev.day, today) else {
            continue;
        };
        let diff = date.signed_duration_since(today).num_days();
        if diff >= 0 && diff <= within_days as i64 {
            out.push(UpcomingCalendarEvent {
                event: ev.clone(),
                date,
                days_until: diff as u32,
            });
        }
    }
    out.sort_by(|a, b| {
        a.days_until
            .cmp(&b.days_until)
            .then_with(|| a.event.title.to_lowercase().cmp(&b.event.title.to_lowercase()))
            .then_with(|| a.event.id.cmp(&b.event.id))
    });
    out
}

#[derive(Debug, Clone)]
pub struct CalendarViewData {
    pub date_str: String,
    pub month_label: String,
    pub year: i32,
    pub month: u32,
    pub first_day_offset: usize,
    pub days_in_month: u32,
    pub today_day: u32,
    pub month_events: HashMap<u32, Vec<CalendarEvent>>,
    pub upcoming_events: Vec<UpcomingCalendarEvent>,
}

pub struct ClockBackend;

impl ClockBackend {
    pub fn get_bar_time() -> String {
        Local::now().format("%I:%M %p").to_string()
    }

    pub fn get_world_matrix() -> Vec<WorldZoneColumn> {
        let now_utc = Utc::now();
        let local_code = Local::now().format("%Z").to_string();

        let americas = vec![
            ("Pacific Time", "US/PT", -7.0),
            ("Mountain Time", "US/MT", -6.0),
            ("Central Time", "US/CT", -5.0),
            ("Eastern Time", "US/ET", -4.0),
            ("São Paulo", "BRT", -3.0),
        ];

        let europe = vec![
            ("UTC / GMT", "UTC", 0.0),
            ("London", "BST", 1.0),
            ("Berlin / Paris", "CEST", 2.0),
            ("Cairo", "EEST", 3.0),
            ("Moscow", "MSK", 3.0),
        ];

        let asia = vec![
            ("Dubai", "GST", 4.0),
            ("India", "IST", 5.5),
            ("Singapore", "SGT", 8.0),
            ("Tokyo", "JST", 9.0),
            ("Sydney", "AEST", 10.0),
        ];

        let render_column = |title: &'static str, zones: Vec<(&'static str, &'static str, f32)>| {
            let rendered = zones
                .into_iter()
                .map(|(name, code, offset)| {
                    let zone_time = now_utc + chrono::Duration::minutes((offset * 60.0) as i64);
                    let formatted = zone_time.format("%I:%M %p").to_string();
                    let is_me = code == local_code;
                    (name, code, formatted, is_me)
                })
                .collect();

            WorldZoneColumn {
                title,
                zones: rendered,
            }
        };

        vec![
            render_column("AMERICAS", americas),
            render_column("EUROPE & AFRICA", europe),
            render_column("ASIA & PACIFIC", asia),
        ]
    }

    pub fn load_events() -> Vec<CalendarEvent> {
        load_events_at(&calendar_events_path())
    }

    pub fn save_events(events: &[CalendarEvent]) -> std::io::Result<()> {
        save_events_at(&calendar_events_path(), events)
    }

    pub fn add_event(
        title: String,
        month: u32,
        day: u32,
        kind: CalendarEventKind,
        notify_days_before: Vec<u32>,
    ) -> Result<CalendarEvent, String> {
        add_event_at(
            &calendar_events_path(),
            title,
            month,
            day,
            kind,
            notify_days_before,
        )
    }

    pub fn delete_event(id: u64) -> bool {
        delete_event_at(&calendar_events_path(), id)
    }

    pub fn upcoming_events(within_days: u32) -> Vec<UpcomingCalendarEvent> {
        let events = Self::load_events();
        upcoming_events_from(&events, Local::now().date_naive(), within_days)
    }

    pub fn compute_calendar(year: i32, month: u32) -> CalendarViewData {
        let now = Local::now();
        let events = Self::load_events();
        Self::compute_calendar_with_events(
            year,
            month,
            now.date_naive(),
            &now.format("%a, %b %d").to_string(),
            &events,
        )
    }

    pub fn compute_calendar_with_events(
        year: i32,
        month: u32,
        today: NaiveDate,
        date_str: &str,
        events: &[CalendarEvent],
    ) -> CalendarViewData {
        let y = if year > 0 { year } else { today.year() };
        let m = if (1..=12).contains(&month) {
            month
        } else {
            today.month()
        };

        let first_day = NaiveDate::from_ymd_opt(y, m, 1).unwrap_or_default();
        let first_day_offset = first_day.weekday().num_days_from_sunday() as usize;

        let days_in_month = if m == 12 {
            NaiveDate::from_ymd_opt(y + 1, 1, 1)
        } else {
            NaiveDate::from_ymd_opt(y, m + 1, 1)
        }
        .unwrap_or_default()
        .signed_duration_since(first_day)
        .num_days() as u32;

        let today_day = if y == today.year() && m == today.month() {
            today.day()
        } else {
            0
        };

        CalendarViewData {
            date_str: date_str.to_string(),
            month_label: first_day.format("%B %Y").to_string(),
            year: y,
            month: m,
            first_day_offset,
            days_in_month,
            today_day,
            month_events: month_events_for(events, y, m),
            upcoming_events: upcoming_events_from(events, today, DEFAULT_UPCOMING_DAYS),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn persistence_add_load_delete_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "mbs-cal-events-test-{}",
            crate::libraries::process::random_token()
        ));
        let path = dir.join("calendar_events.json");

        assert!(add_event_at(
            &path,
            "   ".into(),
            1,
            1,
            CalendarEventKind::Holiday,
            vec![0]
        )
        .is_err());
        assert!(add_event_at(
            &path,
            "Bad Date".into(),
            2,
            30,
            CalendarEventKind::Birthday,
            vec![0]
        )
        .is_err());
        assert!(add_event_at(
            &path,
            "Apr 31".into(),
            4,
            31,
            CalendarEventKind::Holiday,
            vec![0]
        )
        .is_err());

        let ev1 = add_event_at(
            &path,
            "Alice".into(),
            5,
            14,
            CalendarEventKind::Birthday,
            vec![7, 0, 7, 1],
        )
        .unwrap();
        assert_eq!(ev1.notify_days_before, vec![0, 1, 7]);

        let ev2 = add_event_at(
            &path,
            "New Year".into(),
            1,
            1,
            CalendarEventKind::Holiday,
            vec![1],
        )
        .unwrap();
        assert_ne!(ev1.id, ev2.id);

        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let loaded = load_events_at(&path);
        assert_eq!(loaded.len(), 2);

        assert!(delete_event_at(&path, ev1.id));
        assert!(!delete_event_at(&path, ev1.id));
        let after = load_events_at(&path);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].id, ev2.id);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn leap_year_feb_29_handling() {
        let leap_bday = CalendarEvent {
            id: 1,
            title: "Leap Baby".into(),
            month: 2,
            day: 29,
            kind: CalendarEventKind::Birthday,
            notify_days_before: vec![0, 1],
        };

        assert_eq!(
            resolve_event_date(2024, 2, 29),
            NaiveDate::from_ymd_opt(2024, 2, 29)
        );
        assert_eq!(
            resolve_event_date(2026, 2, 29),
            NaiveDate::from_ymd_opt(2026, 2, 28)
        );
        assert_eq!(
            resolve_event_date(2100, 2, 29),
            NaiveDate::from_ymd_opt(2100, 2, 28)
        );

        let leap_markers = month_events_for(&[leap_bday.clone()], 2024, 2);
        assert!(leap_markers.contains_key(&29));
        assert!(!leap_markers.contains_key(&28));

        let non_leap_markers = month_events_for(&[leap_bday.clone()], 2026, 2);
        assert!(non_leap_markers.contains_key(&28));
        assert!(!non_leap_markers.contains_key(&29));

        let today_leap = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        let up_leap = upcoming_events_from(&[leap_bday.clone()], today_leap, 5);
        assert_eq!(up_leap.len(), 1);
        assert_eq!(up_leap[0].days_until, 0);
        assert_eq!(up_leap[0].date, today_leap);

        let after_leap = NaiveDate::from_ymd_opt(2024, 3, 1).unwrap();
        assert_eq!(
            next_occurrence(2, 29, after_leap),
            NaiveDate::from_ymd_opt(2025, 2, 28)
        );

        let before_non_leap = NaiveDate::from_ymd_opt(2026, 2, 25).unwrap();
        let up_non_leap = upcoming_events_from(&[leap_bday], before_non_leap, 7);
        assert_eq!(up_non_leap.len(), 1);
        assert_eq!(up_non_leap[0].days_until, 3);
        assert_eq!(
            up_non_leap[0].date,
            NaiveDate::from_ymd_opt(2026, 2, 28).unwrap()
        );
    }

    #[test]
    fn year_boundary_dec_to_jan_rollover_and_calendar_view_data() {
        let events = vec![
            CalendarEvent {
                id: 1,
                title: "NYE".into(),
                month: 12,
                day: 31,
                kind: CalendarEventKind::Holiday,
                notify_days_before: vec![0],
            },
            CalendarEvent {
                id: 2,
                title: "Jan Second".into(),
                month: 1,
                day: 2,
                kind: CalendarEventKind::Birthday,
                notify_days_before: vec![0, 5],
            },
            CalendarEvent {
                id: 3,
                title: "Too Far".into(),
                month: 1,
                day: 15,
                kind: CalendarEventKind::Holiday,
                notify_days_before: vec![],
            },
        ];

        let dec28 = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let upcoming = upcoming_events_from(&events, dec28, 7);
        assert_eq!(upcoming.len(), 2);
        assert_eq!(upcoming[0].event.title, "NYE");
        assert_eq!(upcoming[0].days_until, 3);
        assert_eq!(
            upcoming[0].date,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        );
        assert_eq!(upcoming[1].event.title, "Jan Second");
        assert_eq!(upcoming[1].days_until, 5);
        assert_eq!(
            upcoming[1].date,
            NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()
        );

        // Dec 2023 -> Feb 29, 2024 leap year rollover
        let dec20_2023 = NaiveDate::from_ymd_opt(2023, 12, 20).unwrap();
        let leap_ev = vec![CalendarEvent {
            id: 4,
            title: "Leap".into(),
            month: 2,
            day: 29,
            kind: CalendarEventKind::Birthday,
            notify_days_before: vec![0],
        }];
        let cross_leap = upcoming_events_from(&leap_ev, dec20_2023, 80);
        assert_eq!(cross_leap.len(), 1);
        assert_eq!(
            cross_leap[0].date,
            NaiveDate::from_ymd_opt(2024, 2, 29).unwrap()
        );
        assert_eq!(cross_leap[0].days_until, 71);

        let view = ClockBackend::compute_calendar_with_events(
            2026,
            12,
            dec28,
            "Mon, Dec 28",
            &events,
        );
        assert_eq!(view.month_events.get(&31).map(|v| v.len()), Some(1));
        assert_eq!(view.upcoming_events.len(), 3);
    }
}
