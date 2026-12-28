use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Utc, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX_CALENDAR_EVENTS_BYTES: u64 = 4 * 1024 * 1024;
const DEFAULT_UPCOMING_DAYS: u32 = 30;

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
    crate::libraries::process::data_path("calendar_events.json")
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
    let json = serde_json::to_string_pretty(events).map_err(std::io::Error::other)?;
    crate::libraries::process::atomic_write_private(path, json.as_bytes())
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
        list.sort_by_cached_key(|e| (e.title.to_lowercase(), e.id));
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
    out.sort_by_cached_key(|e| (e.days_until, e.event.title.to_lowercase(), e.event.id));
    out
}

#[derive(Debug, Clone)]
pub struct CalendarViewData {
    pub month_label: String,
    pub year: i32,
    pub month: u32,
    pub first_day_offset: usize,
    pub days_in_month: u32,
    pub today_day: u32,
    pub month_events: HashMap<u32, Vec<CalendarEvent>>,
    pub upcoming_events: Vec<UpcomingCalendarEvent>,
}

#[derive(Clone, Copy)]
enum DstRule {
    None,
    Us,
    Eu,
    Cairo,
    Sydney,
}

struct ZoneSpec {
    name: &'static str,
    ids: &'static [&'static str],
    std_offset_min: i32,
    std_abbr: &'static str,
    dst_abbr: &'static str,
    rule: DstRule,
}

impl ZoneSpec {
    const fn fixed(
        name: &'static str,
        ids: &'static [&'static str],
        offset_min: i32,
        abbr: &'static str,
    ) -> Self {
        Self {
            name,
            ids,
            std_offset_min: offset_min,
            std_abbr: abbr,
            dst_abbr: abbr,
            rule: DstRule::None,
        }
    }

    const fn dst(
        name: &'static str,
        ids: &'static [&'static str],
        std_offset_min: i32,
        std_abbr: &'static str,
        dst_abbr: &'static str,
        rule: DstRule,
    ) -> Self {
        Self {
            name,
            ids,
            std_offset_min,
            std_abbr,
            dst_abbr,
            rule,
        }
    }
}

struct ZoneColumnSpec {
    title: &'static str,
    zones: &'static [ZoneSpec],
}

static WORLD_COLUMNS: &[ZoneColumnSpec] = &[
    ZoneColumnSpec {
        title: "AMERICAS",
        zones: &[
            ZoneSpec::dst(
                "Pacific Time",
                &["America/Los_Angeles"],
                -480,
                "PST",
                "PDT",
                DstRule::Us,
            ),
            ZoneSpec::dst(
                "Mountain Time",
                &["America/Denver"],
                -420,
                "MST",
                "MDT",
                DstRule::Us,
            ),
            ZoneSpec::dst(
                "Central Time",
                &["America/Chicago"],
                -360,
                "CST",
                "CDT",
                DstRule::Us,
            ),
            ZoneSpec::dst(
                "Eastern Time",
                &["America/New_York"],
                -300,
                "EST",
                "EDT",
                DstRule::Us,
            ),
            ZoneSpec::fixed("São Paulo", &["America/Sao_Paulo"], -180, "BRT"),
        ],
    },
    ZoneColumnSpec {
        title: "EUROPE & AFRICA",
        zones: &[
            ZoneSpec::fixed("UTC / GMT", &["UTC", "Etc/UTC", "Etc/GMT"], 0, "UTC"),
            ZoneSpec::dst("London", &["Europe/London"], 0, "GMT", "BST", DstRule::Eu),
            ZoneSpec::dst(
                "Berlin / Paris",
                &["Europe/Berlin", "Europe/Paris"],
                60,
                "CET",
                "CEST",
                DstRule::Eu,
            ),
            ZoneSpec::dst(
                "Cairo",
                &["Africa/Cairo"],
                120,
                "EET",
                "EEST",
                DstRule::Cairo,
            ),
            ZoneSpec::fixed("Moscow", &["Europe/Moscow"], 180, "MSK"),
        ],
    },
    ZoneColumnSpec {
        title: "ASIA & PACIFIC",
        zones: &[
            ZoneSpec::fixed("Dubai", &["Asia/Dubai"], 240, "GST"),
            ZoneSpec::fixed("India", &["Asia/Kolkata", "Asia/Calcutta"], 330, "IST"),
            ZoneSpec::fixed("Singapore", &["Asia/Singapore"], 480, "SGT"),
            ZoneSpec::fixed("Tokyo", &["Asia/Tokyo"], 540, "JST"),
            ZoneSpec::dst(
                "Sydney",
                &["Australia/Sydney"],
                600,
                "AEST",
                "AEDT",
                DstRule::Sydney,
            ),
        ],
    },
];

fn utc_at(year: i32, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> Option<DateTime<Utc>> {
    Utc.with_ymd_and_hms(year, month, day, hour, min, sec)
        .single()
}

fn nth_weekday(year: i32, month: u32, weekday: Weekday, nth: u32) -> Option<NaiveDate> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    let delta = (weekday.num_days_from_monday() + 7 - first.weekday().num_days_from_monday()) % 7;
    NaiveDate::from_ymd_opt(year, month, 1 + delta + 7 * (nth - 1))
}

fn last_weekday(year: i32, month: u32, weekday: Weekday) -> Option<NaiveDate> {
    let next_month = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)?
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)?
    };
    let last = next_month.pred_opt()?;
    let delta = (last.weekday().num_days_from_monday() + 7 - weekday.num_days_from_monday()) % 7;
    Some(last - Duration::days(delta as i64))
}

fn rule_is_dst(rule: DstRule, utc: DateTime<Utc>, std_offset_min: i32) -> bool {
    let year = utc.year();
    match rule {
        DstRule::None => false,
        DstRule::Us => {
            // DST starts at 02:00 standard time on the second Sunday in March
            // and ends at 02:00 daylight time on the first Sunday in November.
            let Some(start_day) = nth_weekday(year, 3, Weekday::Sun, 2) else {
                return false;
            };
            let Some(end_day) = nth_weekday(year, 11, Weekday::Sun, 1) else {
                return false;
            };
            let start = utc_at(
                start_day.year(),
                start_day.month(),
                start_day.day(),
                2,
                0,
                0,
            )
            .map(|t| t - Duration::minutes(std_offset_min as i64));
            let end = utc_at(end_day.year(), end_day.month(), end_day.day(), 2, 0, 0)
                .map(|t| t - Duration::minutes((std_offset_min + 60) as i64));
            matches!((start, end), (Some(s), Some(e)) if utc >= s && utc < e)
        }
        DstRule::Eu => {
            // DST runs from 01:00 UTC on the last Sunday in March to 01:00 UTC
            // on the last Sunday in October.
            let start = last_weekday(year, 3, Weekday::Sun)
                .and_then(|d| utc_at(d.year(), d.month(), d.day(), 1, 0, 0));
            let end = last_weekday(year, 10, Weekday::Sun)
                .and_then(|d| utc_at(d.year(), d.month(), d.day(), 1, 0, 0));
            matches!((start, end), (Some(s), Some(e)) if utc >= s && utc < e)
        }
        DstRule::Cairo => {
            // DST starts at 00:00 standard time on the last Friday in April and
            // ends at 24:00 daylight time on the last Thursday in October.
            let start = last_weekday(year, 4, Weekday::Fri)
                .and_then(|d| utc_at(d.year(), d.month(), d.day(), 0, 0, 0))
                .map(|t| t - Duration::hours(2));
            let end = last_weekday(year, 10, Weekday::Thu)
                .and_then(|d| utc_at(d.year(), d.month(), d.day(), 0, 0, 0))
                .map(|t| t + Duration::hours(21));
            matches!((start, end), (Some(s), Some(e)) if utc >= s && utc < e)
        }
        DstRule::Sydney => {
            // Southern hemisphere: DST runs from 02:00 standard time on the
            // first Sunday in October to 03:00 daylight time on the first
            // Sunday in April.
            let end = nth_weekday(year, 4, Weekday::Sun, 1)
                .and_then(|d| utc_at(d.year(), d.month(), d.day(), 3, 0, 0))
                .map(|t| t - Duration::hours(11));
            let start = nth_weekday(year, 10, Weekday::Sun, 1)
                .and_then(|d| utc_at(d.year(), d.month(), d.day(), 2, 0, 0))
                .map(|t| t - Duration::hours(10));
            matches!((start, end), (Some(s), Some(e)) if utc >= s || utc < e)
        }
    }
}

fn zone_offset_and_abbr(zone: &ZoneSpec, utc: DateTime<Utc>) -> (i32, &'static str) {
    let dst = rule_is_dst(zone.rule, utc, zone.std_offset_min);
    let offset_min = zone.std_offset_min + if dst { 60 } else { 0 };
    let abbr = if dst { zone.dst_abbr } else { zone.std_abbr };
    (offset_min, abbr)
}

fn zone_id_from_path(path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    let (_, tail) = text.rsplit_once("/zoneinfo/")?;
    let id = tail.trim_start_matches('/');
    if id.is_empty() || id.starts_with("posix/") || id.starts_with("right/") {
        None
    } else {
        Some(id.to_string())
    }
}

fn local_zone_id() -> Option<String> {
    if let Ok(tz) = std::env::var("TZ") {
        let tz = tz.trim().trim_start_matches(':');
        if !tz.is_empty() {
            if let Some(id) = zone_id_from_path(Path::new(tz)) {
                return Some(id);
            }
            if Path::new(tz).is_absolute() {
                if let Ok(path) = std::fs::canonicalize(tz) {
                    if let Some(id) = zone_id_from_path(&path) {
                        return Some(id);
                    }
                }
            }
            return Some(tz.to_string());
        }
    }
    if let Ok(path) = std::fs::canonicalize("/etc/localtime") {
        if let Some(id) = zone_id_from_path(&path) {
            return Some(id);
        }
    }
    if let Ok(target) = std::fs::read_link("/etc/localtime") {
        if let Some(id) = zone_id_from_path(&target) {
            return Some(id);
        }
    }
    if let Ok(text) = std::fs::read_to_string("/etc/timezone") {
        let id = text.trim();
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }
    None
}

fn world_matrix_at(
    now_utc: DateTime<Utc>,
    local_id: Option<&str>,
    local_offset_min: i32,
) -> Vec<WorldZoneColumn> {
    WORLD_COLUMNS
        .iter()
        .map(|column| {
            let zones = column
                .zones
                .iter()
                .map(|zone| {
                    let (offset_min, abbr) = zone_offset_and_abbr(zone, now_utc);
                    let time = (now_utc + Duration::minutes(offset_min as i64))
                        .format("%I:%M %p")
                        .to_string();
                    let is_me = match local_id {
                        Some(id) => zone.ids.contains(&id),
                        None => offset_min == local_offset_min,
                    };
                    (zone.name, abbr, time, is_me)
                })
                .collect();
            WorldZoneColumn {
                title: column.title,
                zones,
            }
        })
        .collect()
}

pub struct ClockBackend;

impl ClockBackend {
    pub fn get_bar_time() -> String {
        Local::now().format("%I:%M %p").to_string()
    }

    pub fn get_world_matrix() -> Vec<WorldZoneColumn> {
        let now_utc = Utc::now();
        let local_id = local_zone_id();
        let local = Local::now();
        let local_offset_min = (local.naive_local() - local.naive_utc()).num_minutes() as i32;
        world_matrix_at(now_utc, local_id.as_deref(), local_offset_min)
    }

    pub fn load_events() -> Vec<CalendarEvent> {
        load_events_at(&calendar_events_path())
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
        Self::compute_calendar_with_events(year, month, now.date_naive(), &events)
    }

    pub fn compute_calendar_with_events(
        year: i32,
        month: u32,
        today: NaiveDate,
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
    use std::fs;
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

        let leap_markers = month_events_for(std::slice::from_ref(&leap_bday), 2024, 2);
        assert!(leap_markers.contains_key(&29));
        assert!(!leap_markers.contains_key(&28));

        let non_leap_markers = month_events_for(std::slice::from_ref(&leap_bday), 2026, 2);
        assert!(non_leap_markers.contains_key(&28));
        assert!(!non_leap_markers.contains_key(&29));

        let today_leap = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        let up_leap = upcoming_events_from(std::slice::from_ref(&leap_bday), today_leap, 5);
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

        let view = ClockBackend::compute_calendar_with_events(2026, 12, dec28, &events);
        assert_eq!(view.month_events.get(&31).map(|v| v.len()), Some(1));
        assert_eq!(view.upcoming_events.len(), 3);
    }

    fn utc(rfc3339: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(rfc3339)
            .unwrap()
            .with_timezone(&Utc)
    }

    fn find_zone<'a>(
        cols: &'a [WorldZoneColumn],
        name: &str,
    ) -> &'a (&'static str, &'static str, String, bool) {
        cols.iter()
            .flat_map(|c| c.zones.iter())
            .find(|z| z.0 == name)
            .unwrap()
    }

    fn find_spec(name: &str) -> &'static ZoneSpec {
        WORLD_COLUMNS
            .iter()
            .flat_map(|c| c.zones.iter())
            .find(|z| z.name == name)
            .unwrap()
    }

    #[test]
    fn world_clock_winter_offsets_and_local_highlight() {
        let cols = world_matrix_at(utc("2026-12-27T07:35:00Z"), Some("America/Chicago"), -360);
        let expected = [
            ("Pacific Time", "PST", "11:35 PM"),
            ("Mountain Time", "MST", "12:35 AM"),
            ("Central Time", "CST", "01:35 AM"),
            ("Eastern Time", "EST", "02:35 AM"),
            ("São Paulo", "BRT", "04:35 AM"),
            ("UTC / GMT", "UTC", "07:35 AM"),
            ("London", "GMT", "07:35 AM"),
            ("Berlin / Paris", "CET", "08:35 AM"),
            ("Cairo", "EET", "09:35 AM"),
            ("Moscow", "MSK", "10:35 AM"),
            ("Dubai", "GST", "11:35 AM"),
            ("India", "IST", "01:05 PM"),
            ("Singapore", "SGT", "03:35 PM"),
            ("Tokyo", "JST", "04:35 PM"),
            ("Sydney", "AEDT", "06:35 PM"),
        ];
        for (name, code, time) in expected {
            let zone = find_zone(&cols, name);
            assert_eq!((zone.1, zone.2.as_str()), (code, time), "zone {name}");
        }
        assert!(find_zone(&cols, "Central Time").3);
        let highlighted: Vec<_> = cols
            .iter()
            .flat_map(|c| c.zones.iter())
            .filter(|z| z.3)
            .map(|z| z.0)
            .collect();
        assert_eq!(highlighted, vec!["Central Time"]);

        // Without a zone id, fall back to matching the local UTC offset.
        let by_offset = world_matrix_at(utc("2026-12-27T07:35:00Z"), None, -360);
        assert!(find_zone(&by_offset, "Central Time").3);
    }

    #[test]
    fn world_clock_summer_offsets_and_paris_highlight() {
        let cols = world_matrix_at(utc("2026-07-01T12:00:00Z"), Some("Europe/Paris"), 120);
        let expected = [
            ("Pacific Time", "PDT", "05:00 AM"),
            ("Mountain Time", "MDT", "06:00 AM"),
            ("Central Time", "CDT", "07:00 AM"),
            ("Eastern Time", "EDT", "08:00 AM"),
            ("São Paulo", "BRT", "09:00 AM"),
            ("UTC / GMT", "UTC", "12:00 PM"),
            ("London", "BST", "01:00 PM"),
            ("Berlin / Paris", "CEST", "02:00 PM"),
            ("Cairo", "EEST", "03:00 PM"),
            ("Moscow", "MSK", "03:00 PM"),
            ("Dubai", "GST", "04:00 PM"),
            ("India", "IST", "05:30 PM"),
            ("Singapore", "SGT", "08:00 PM"),
            ("Tokyo", "JST", "09:00 PM"),
            ("Sydney", "AEST", "10:00 PM"),
        ];
        for (name, code, time) in expected {
            let zone = find_zone(&cols, name);
            assert_eq!((zone.1, zone.2.as_str()), (code, time), "zone {name}");
        }
        assert!(find_zone(&cols, "Berlin / Paris").3);
        assert!(!find_zone(&cols, "Central Time").3);
    }

    #[test]
    fn world_clock_dst_transitions_match_system_rules() {
        let eastern = find_spec("Eastern Time");
        assert_eq!(
            zone_offset_and_abbr(eastern, utc("2026-03-08T06:59:59Z")),
            (-300, "EST")
        );
        assert_eq!(
            zone_offset_and_abbr(eastern, utc("2026-03-08T07:00:00Z")),
            (-240, "EDT")
        );
        assert_eq!(
            zone_offset_and_abbr(eastern, utc("2026-11-01T05:59:59Z")),
            (-240, "EDT")
        );
        assert_eq!(
            zone_offset_and_abbr(eastern, utc("2026-11-01T06:00:00Z")),
            (-300, "EST")
        );

        let london = find_spec("London");
        assert_eq!(
            zone_offset_and_abbr(london, utc("2026-03-29T00:59:59Z")),
            (0, "GMT")
        );
        assert_eq!(
            zone_offset_and_abbr(london, utc("2026-03-29T01:00:00Z")),
            (60, "BST")
        );
        assert_eq!(
            zone_offset_and_abbr(london, utc("2026-10-25T00:59:59Z")),
            (60, "BST")
        );
        assert_eq!(
            zone_offset_and_abbr(london, utc("2026-10-25T01:00:00Z")),
            (0, "GMT")
        );

        let cairo = find_spec("Cairo");
        assert_eq!(
            zone_offset_and_abbr(cairo, utc("2026-04-23T21:59:59Z")),
            (120, "EET")
        );
        assert_eq!(
            zone_offset_and_abbr(cairo, utc("2026-04-23T22:00:00Z")),
            (180, "EEST")
        );
        assert_eq!(
            zone_offset_and_abbr(cairo, utc("2026-10-29T20:59:59Z")),
            (180, "EEST")
        );
        assert_eq!(
            zone_offset_and_abbr(cairo, utc("2026-10-29T21:00:00Z")),
            (120, "EET")
        );

        let sydney = find_spec("Sydney");
        assert_eq!(
            zone_offset_and_abbr(sydney, utc("2026-04-04T15:59:59Z")),
            (660, "AEDT")
        );
        assert_eq!(
            zone_offset_and_abbr(sydney, utc("2026-04-04T16:00:00Z")),
            (600, "AEST")
        );
        assert_eq!(
            zone_offset_and_abbr(sydney, utc("2026-10-03T15:59:59Z")),
            (600, "AEST")
        );
        assert_eq!(
            zone_offset_and_abbr(sydney, utc("2026-10-03T16:00:00Z")),
            (660, "AEDT")
        );
        assert_eq!(
            zone_offset_and_abbr(sydney, utc("2027-01-01T00:00:00Z")),
            (660, "AEDT")
        );
        assert_eq!(
            zone_offset_and_abbr(sydney, utc("2027-07-01T00:00:00Z")),
            (600, "AEST")
        );
    }
}
