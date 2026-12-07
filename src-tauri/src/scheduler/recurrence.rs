use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

use crate::structs::ScheduleDayInput;

pub const HORIZON_DAYS: i64 = 90;

pub struct ScheduleRule {
    pub id: String,
    pub mode: String,
    pub once_at: Option<i64>,
    pub freq: Option<String>,
    pub time_mode: Option<String>,
    pub hour: Option<i32>,
    pub minute: Option<i32>,
    pub day_section: Option<String>,
    pub timezone: Option<String>,
    pub repeat_unit: Option<String>,
    pub repeat_interval: i64,
    pub anchor_at: Option<i64>,
    pub monthly_mode: Option<String>,
    pub nth_week: Option<i32>,
    pub nth_weekday: Option<i32>,
    pub end_mode: String,
    pub end_at: Option<i64>,
}

pub fn day_section_range(section: &str) -> (u32, u32) {
    match section {
        "morning" => (6, 12),
        "afternoon" => (12, 18),
        "night" => (18, 24),
        _ => (9, 17),
    }
}

fn resolve_timezone(tz_name: Option<&str>) -> Tz {
    tz_name
        .and_then(|name| name.parse::<Tz>().ok())
        .unwrap_or(chrono_tz::UTC)
}

fn deterministic_random_minute(schedule_id: &str, date: NaiveDate, section: &str) -> (u32, u32) {
    let (start_hour, end_hour) = day_section_range(section);
    let span_minutes = ((end_hour - start_hour) * 60).max(1);
    let seed = format!("{schedule_id}:{date}:{section}");
    let hash = seed
        .bytes()
        .fold(0u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64));
    let offset = (hash % span_minutes as u64) as u32;
    let total_minutes = start_hour * 60 + offset;
    (total_minutes / 60, total_minutes % 60)
}

fn fire_time_for_date(schedule: &ScheduleRule, date: NaiveDate) -> Option<NaiveDateTime> {
    let tz = resolve_timezone(schedule.timezone.as_deref());
    let (hour, minute) = match schedule.time_mode.as_deref() {
        Some("random") => {
            let section = schedule.day_section.as_deref().unwrap_or("morning");
            deterministic_random_minute(&schedule.id, date, section)
        }
        _ => (
            schedule.hour.unwrap_or(9).max(0) as u32,
            schedule.minute.unwrap_or(0).max(0) as u32,
        ),
    };

    let time = NaiveTime::from_hms_opt(hour, minute, 0)?;
    let local_dt = tz
        .from_local_datetime(&NaiveDateTime::new(date, time))
        .single()?;
    Some(local_dt.with_timezone(&Utc).naive_utc())
}

fn ms_from_naive_utc(dt: NaiveDateTime) -> i64 {
    dt.and_utc().timestamp_millis()
}

fn date_in_tz(tz: Tz, ms: i64) -> Option<NaiveDate> {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| tz.from_utc_datetime(&dt.naive_utc()).date_naive())
}

fn monday_of(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

fn months_between(anchor: NaiveDate, cursor: NaiveDate) -> i64 {
    (cursor.year() as i64 - anchor.year() as i64) * 12
        + (cursor.month() as i64 - anchor.month() as i64)
}

fn is_nth_weekday_of_month(date: NaiveDate, nth_week: i32, nth_weekday: i32) -> bool {
    if date.weekday().number_from_monday() as i32 != nth_weekday {
        return false;
    }
    if nth_week == -1 {
        (date + Duration::days(7)).month() != date.month()
    } else {
        (date.day() as i32 - 1) / 7 + 1 == nth_week
    }
}

fn matches_interval_unit(
    schedule: &ScheduleRule,
    unit: &str,
    days: &[ScheduleDayInput],
    anchor: NaiveDate,
    cursor: NaiveDate,
) -> bool {
    if cursor < anchor {
        return false;
    }
    let interval = schedule.repeat_interval.max(1);

    match unit {
        "day" => (cursor - anchor).num_days() % interval == 0,
        "week" => {
            let weeks = (monday_of(cursor) - monday_of(anchor)).num_days() / 7;
            if weeks % interval != 0 {
                return false;
            }
            let cursor_weekday = cursor.weekday().number_from_monday() as i32;
            let selected: Vec<i32> = days.iter().filter_map(|d| d.weekday).collect();
            if selected.is_empty() {
                cursor.weekday() == anchor.weekday()
            } else {
                selected.contains(&cursor_weekday)
            }
        }
        "month" => {
            if months_between(anchor, cursor) % interval != 0 {
                return false;
            }
            if schedule.monthly_mode.as_deref() == Some("nth_weekday") {
                match (schedule.nth_week, schedule.nth_weekday) {
                    (Some(week), Some(weekday)) => is_nth_weekday_of_month(cursor, week, weekday),
                    _ => false,
                }
            } else {
                let selected: Vec<i32> = days.iter().filter_map(|d| d.monthday).collect();
                if selected.is_empty() {
                    cursor.day() == anchor.day()
                } else {
                    selected.contains(&(cursor.day() as i32))
                }
            }
        }
        "year" => {
            if (cursor.year() as i64 - anchor.year() as i64) % interval != 0 {
                return false;
            }
            if cursor.month() != anchor.month() {
                return false;
            }
            if cursor.day() == anchor.day() {
                return true;
            }
            // Feb 29 anchor fires on Feb 28 in non-leap years.
            anchor.month() == 2
                && anchor.day() == 29
                && cursor.day() == 28
                && NaiveDate::from_ymd_opt(cursor.year(), 2, 29).is_none()
        }
        _ => false,
    }
}

pub fn generate_occurrences(
    schedule: &ScheduleRule,
    days: &[ScheduleDayInput],
    from_ms: i64,
    until_ms: i64,
) -> Vec<i64> {
    let tz = resolve_timezone(schedule.timezone.as_deref());

    let mut until_ms = until_ms;
    if schedule.end_mode == "date" {
        if let Some(end_at) = schedule.end_at {
            // Include the whole end day in the schedule timezone.
            if let Some(end_of_day_ms) = date_in_tz(tz, end_at)
                .and_then(|d| d.succ_opt())
                .and_then(|next| next.and_hms_opt(0, 0, 0))
                .and_then(|dt| tz.from_local_datetime(&dt).earliest())
                .map(|dt| dt.with_timezone(&Utc).timestamp_millis() - 1)
            {
                until_ms = until_ms.min(end_of_day_ms);
            }
        }
    }

    if until_ms < from_ms {
        return Vec::new();
    }

    let from_dt = chrono::DateTime::from_timestamp_millis(from_ms)
        .map(|dt| dt.naive_utc())
        .unwrap_or_else(|| Utc::now().naive_utc());
    let until_dt = chrono::DateTime::from_timestamp_millis(until_ms)
        .map(|dt| dt.naive_utc())
        .unwrap_or(from_dt + Duration::days(HORIZON_DAYS));

    let from_date = tz.from_utc_datetime(&from_dt).date_naive();
    let until_date = tz.from_utc_datetime(&until_dt).date_naive();

    let mut fire_times = Vec::new();

    if schedule.mode == "once" {
        if let Some(once_at) = schedule.once_at {
            if once_at >= from_ms && once_at <= until_ms {
                fire_times.push(once_at);
            }
        }
        return fire_times;
    }

    // Anchor for interval math; must stay stable across top-ups, so it comes
    // from the schedule row, not the query window.
    let anchor_date = schedule
        .anchor_at
        .and_then(|ms| date_in_tz(tz, ms))
        .unwrap_or(from_date);

    let freq = schedule.freq.as_deref().unwrap_or("weekly");
    let mut cursor = from_date;
    while cursor <= until_date {
        let matches = if let Some(unit) = schedule.repeat_unit.as_deref() {
            matches_interval_unit(schedule, unit, days, anchor_date, cursor)
        } else {
            match freq {
                "weekly" => days.iter().any(|d| {
                    d.weekday
                        .map(|w| w == cursor.weekday().number_from_monday() as i32)
                        .unwrap_or(false)
                }),
                "monthly" => days.iter().any(|d| {
                    d.monthday
                        .map(|md| md == cursor.day() as i32)
                        .unwrap_or(false)
                }),
                "yearly" => days.iter().any(|d| {
                    d.month.map(|m| m == cursor.month() as i32).unwrap_or(false)
                        && d.monthday
                            .map(|md| md == cursor.day() as i32)
                            .unwrap_or(false)
                }),
                _ => false,
            }
        };

        if matches {
            if let Some(naive_fire) = fire_time_for_date(schedule, cursor) {
                let fire_ms = ms_from_naive_utc(naive_fire);
                if fire_ms >= from_ms && fire_ms <= until_ms {
                    fire_times.push(fire_ms);
                }
            }
        }
        cursor += Duration::days(1);
    }

    fire_times.sort_unstable();
    fire_times.dedup();
    fire_times
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_rule() -> ScheduleRule {
        ScheduleRule {
            id: "sched-1".to_string(),
            mode: "recurring".to_string(),
            once_at: None,
            freq: None,
            time_mode: Some("exact".to_string()),
            hour: Some(9),
            minute: Some(0),
            day_section: None,
            timezone: Some("UTC".to_string()),
            repeat_unit: None,
            repeat_interval: 1,
            anchor_at: None,
            monthly_mode: None,
            nth_week: None,
            nth_weekday: None,
            end_mode: "never".to_string(),
            end_at: None,
        }
    }

    fn weekday(day: i32) -> ScheduleDayInput {
        ScheduleDayInput {
            weekday: Some(day),
            month: None,
            monthday: None,
        }
    }

    fn ms(year: i32, month: u32, day: u32, hour: u32) -> i64 {
        chrono::Utc
            .with_ymd_and_hms(year, month, day, hour, 0, 0)
            .unwrap()
            .timestamp_millis()
    }

    fn dates_of(occurrences: &[i64]) -> Vec<NaiveDate> {
        occurrences
            .iter()
            .map(|&ms| {
                chrono::DateTime::from_timestamp_millis(ms)
                    .unwrap()
                    .date_naive()
            })
            .collect()
    }

    #[test]
    fn generates_weekly_occurrence() {
        let mut schedule = base_rule();
        schedule.freq = Some("weekly".to_string());
        schedule.minute = Some(30);
        let days = vec![weekday(1)];
        let occurrences =
            generate_occurrences(&schedule, &days, ms(2026, 6, 1, 0), ms(2026, 6, 15, 0));
        assert!(!occurrences.is_empty());
    }

    #[test]
    fn every_two_days_from_anchor() {
        let mut schedule = base_rule();
        schedule.repeat_unit = Some("day".to_string());
        schedule.repeat_interval = 2;
        schedule.anchor_at = Some(ms(2026, 6, 1, 12));
        let occurrences =
            generate_occurrences(&schedule, &[], ms(2026, 6, 1, 0), ms(2026, 6, 8, 0));
        let expected: Vec<NaiveDate> = [1, 3, 5, 7]
            .iter()
            .map(|d| NaiveDate::from_ymd_opt(2026, 6, *d).unwrap())
            .collect();
        assert_eq!(dates_of(&occurrences), expected);
    }

    #[test]
    fn every_two_weeks_on_mon_fri_keeps_anchor_week_parity() {
        let mut schedule = base_rule();
        schedule.repeat_unit = Some("week".to_string());
        schedule.repeat_interval = 2;
        // Monday 2026-06-01
        schedule.anchor_at = Some(ms(2026, 6, 1, 12));
        let days = vec![weekday(1), weekday(5)];
        let occurrences =
            generate_occurrences(&schedule, &days, ms(2026, 6, 1, 0), ms(2026, 6, 30, 0));
        let expected: Vec<NaiveDate> = [1, 5, 15, 19, 29]
            .iter()
            .map(|d| NaiveDate::from_ymd_opt(2026, 6, *d).unwrap())
            .collect();
        assert_eq!(dates_of(&occurrences), expected);
    }

    #[test]
    fn monthly_nth_weekday_including_last() {
        let mut schedule = base_rule();
        schedule.repeat_unit = Some("month".to_string());
        schedule.anchor_at = Some(ms(2026, 6, 1, 12));
        schedule.monthly_mode = Some("nth_weekday".to_string());
        schedule.nth_week = Some(-1);
        schedule.nth_weekday = Some(1); // last Monday
        let occurrences =
            generate_occurrences(&schedule, &[], ms(2026, 6, 1, 0), ms(2026, 7, 31, 0));
        let expected = vec![
            NaiveDate::from_ymd_opt(2026, 6, 29).unwrap(),
            NaiveDate::from_ymd_opt(2026, 7, 27).unwrap(),
        ];
        assert_eq!(dates_of(&occurrences), expected);
    }

    #[test]
    fn monthly_monthdays_every_second_month() {
        let mut schedule = base_rule();
        schedule.repeat_unit = Some("month".to_string());
        schedule.repeat_interval = 2;
        schedule.anchor_at = Some(ms(2026, 6, 1, 12));
        let days = vec![ScheduleDayInput {
            weekday: None,
            month: None,
            monthday: Some(15),
        }];
        let occurrences =
            generate_occurrences(&schedule, &days, ms(2026, 6, 1, 0), ms(2026, 9, 30, 0));
        let expected = vec![
            NaiveDate::from_ymd_opt(2026, 6, 15).unwrap(),
            NaiveDate::from_ymd_opt(2026, 8, 15).unwrap(),
        ];
        assert_eq!(dates_of(&occurrences), expected);
    }

    #[test]
    fn end_date_clamps_occurrences() {
        let mut schedule = base_rule();
        schedule.repeat_unit = Some("day".to_string());
        schedule.anchor_at = Some(ms(2026, 6, 1, 12));
        schedule.end_mode = "date".to_string();
        schedule.end_at = Some(ms(2026, 6, 3, 12));
        let occurrences =
            generate_occurrences(&schedule, &[], ms(2026, 6, 1, 0), ms(2026, 6, 30, 0));
        assert_eq!(dates_of(&occurrences).len(), 3);
    }

    #[test]
    fn yearly_anchor_date() {
        let mut schedule = base_rule();
        schedule.repeat_unit = Some("year".to_string());
        schedule.anchor_at = Some(ms(2026, 6, 15, 12));
        let occurrences =
            generate_occurrences(&schedule, &[], ms(2026, 6, 1, 0), ms(2028, 12, 31, 0));
        let expected = vec![
            NaiveDate::from_ymd_opt(2026, 6, 15).unwrap(),
            NaiveDate::from_ymd_opt(2027, 6, 15).unwrap(),
            NaiveDate::from_ymd_opt(2028, 6, 15).unwrap(),
        ];
        assert_eq!(dates_of(&occurrences), expected);
    }
}
