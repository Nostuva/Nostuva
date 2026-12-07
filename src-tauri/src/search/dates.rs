mod named;
mod numeric;
#[cfg(test)]
mod tests;

use chrono::{
    DateTime, Datelike, Days, Local, LocalResult, Months, NaiveDate, NaiveTime, TimeZone,
};
use serde::Serialize;

const WORDS: [&str; 8] = [
    "today",
    "yesterday",
    "this-week",
    "this-month",
    "this-year",
    "last-week",
    "last-month",
    "last-year",
];

const MINUTES_PER_DAY: i64 = 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Granularity {
    Year,
    Month,
    Day,
    Week,
    // Part of the reading contract (cross-slice section 3); no date form produces it yet.
    #[allow(dead_code)]
    Range,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DateReading {
    pub granularity: Granularity,
    pub from_ms: i64,
    pub to_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Expected {
    Any,
    Year,
    Month,
    Day,
    Word,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DateError {
    Unrecognized,
    UnknownWord,
    YearOutOfRange,
    InvalidMonth,
    InvalidDay,
}

impl DateError {
    pub fn message(self) -> &'static str {
        match self {
            DateError::Unrecognized => "Not a date",
            DateError::UnknownWord => "Not a date word",
            DateError::YearOutOfRange => "Year must be between 1000 and 9999",
            DateError::InvalidMonth => "No such month",
            DateError::InvalidDay => "No such day",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum DateParse {
    Complete {
        canonical: String,
        reading: DateReading,
    },
    Partial {
        expected: Expected,
        candidates: Vec<String>,
    },
    Invalid {
        error: DateError,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Span {
    granularity: Granularity,
    from: NaiveDate,
    to: NaiveDate,
}

pub(crate) enum Outcome {
    Complete(Span),
    Partial(Expected, Vec<Span>),
    Invalid(DateError),
}

impl Span {
    pub(crate) fn year(year: i32) -> Span {
        let from = date(year, 1, 1);
        Span {
            granularity: Granularity::Year,
            from,
            to: from + Months::new(12),
        }
    }

    pub(crate) fn month(year: i32, month: u32) -> Span {
        let from = date(year, month, 1);
        Span {
            granularity: Granularity::Month,
            from,
            to: from + Months::new(1),
        }
    }

    pub(crate) fn day(day: NaiveDate) -> Span {
        Span {
            granularity: Granularity::Day,
            from: day,
            to: day + Days::new(1),
        }
    }

    fn week_containing(day: NaiveDate) -> Span {
        let from = day - Days::new(u64::from(day.weekday().num_days_from_monday()));
        Span {
            granularity: Granularity::Week,
            from,
            to: from + Days::new(7),
        }
    }

    fn numeric_text(self) -> String {
        match self.granularity {
            Granularity::Year => self.from.format("%Y").to_string(),
            Granularity::Month => self.from.format("%Y-%m").to_string(),
            _ => self.from.format("%Y-%m-%d").to_string(),
        }
    }

    fn reading<Tz: TimeZone>(self, zone: &Tz) -> DateReading {
        DateReading {
            granularity: self.granularity,
            from_ms: start_of_day_ms(zone, self.from),
            to_ms: start_of_day_ms(zone, self.to),
        }
    }
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("callers pass a valid calendar date")
}

pub(crate) fn days_in_month(year: i32, month: u32) -> u32 {
    let first = date(year, month, 1);
    (first + Months::new(1))
        .signed_duration_since(first)
        .num_days() as u32
}

fn start_of_day_ms<Tz: TimeZone>(zone: &Tz, day: NaiveDate) -> i64 {
    let midnight = day.and_time(NaiveTime::MIN);
    match zone.from_local_datetime(&midnight) {
        LocalResult::Single(instant) | LocalResult::Ambiguous(instant, _) => {
            instant.timestamp_millis()
        }
        LocalResult::None => first_instant_after_gap(zone, midnight),
    }
}

fn first_instant_after_gap<Tz: TimeZone>(zone: &Tz, midnight: chrono::NaiveDateTime) -> i64 {
    (1..=MINUTES_PER_DAY)
        .find_map(|minutes| {
            let later = midnight + chrono::Duration::minutes(minutes);
            zone.from_local_datetime(&later).earliest()
        })
        .map_or_else(
            || midnight.and_utc().timestamp_millis(),
            |instant| instant.timestamp_millis(),
        )
}

pub fn parse_date_value_local(value: &str) -> DateParse {
    parse_date_value(value, &Local::now())
}

pub(super) fn is_calendar_expression(value: &str) -> bool {
    named::recognizes(value)
}

pub fn parse_date_value<Tz: TimeZone>(value: &str, now: &DateTime<Tz>) -> DateParse {
    let text = value.trim().trim_start_matches('@').to_lowercase();
    if text.is_empty() {
        return word_candidates(String::new());
    }
    let zone = now.timezone();
    if let Some(outcome) = named::parse(&text, now.date_naive()) {
        return from_outcome(outcome, &zone);
    }
    if text.len() <= 2 && text.bytes().all(|byte| byte.is_ascii_digit()) {
        if let Ok(day @ 1..) = text.parse::<u32>() {
            let outcome = now
                .date_naive()
                .with_day(day)
                .map(Span::day)
                .map(Outcome::Complete)
                .unwrap_or(Outcome::Invalid(DateError::InvalidDay));
            return from_outcome(outcome, &zone);
        }
    }
    if text.starts_with(|c: char| c.is_ascii_digit()) {
        return from_outcome(numeric::parse(&text), &zone);
    }
    parse_word(&text, now.date_naive(), &zone)
}

fn from_outcome<Tz: TimeZone>(outcome: Outcome, zone: &Tz) -> DateParse {
    match outcome {
        Outcome::Complete(span) => DateParse::Complete {
            canonical: span.numeric_text(),
            reading: span.reading(zone),
        },
        Outcome::Partial(expected, spans) => DateParse::Partial {
            expected,
            candidates: spans.into_iter().map(Span::numeric_text).collect(),
        },
        Outcome::Invalid(error) => DateParse::Invalid { error },
    }
}

fn parse_word<Tz: TimeZone>(text: &str, today: NaiveDate, zone: &Tz) -> DateParse {
    let word = text
        .replace('_', "-")
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    match word_span(&word, today) {
        Some(span) => DateParse::Complete {
            canonical: word,
            reading: span.reading(zone),
        },
        None => word_candidates(word),
    }
}

fn word_candidates(prefix: String) -> DateParse {
    let candidates: Vec<String> = WORDS
        .iter()
        .filter(|word| word.starts_with(&prefix))
        .map(|word| word.to_string())
        .collect();
    if candidates.is_empty() {
        return DateParse::Invalid {
            error: DateError::UnknownWord,
        };
    }
    DateParse::Partial {
        expected: Expected::Word,
        candidates,
    }
}

fn word_span(word: &str, today: NaiveDate) -> Option<Span> {
    let span = match word {
        "today" => Span::day(today),
        "yesterday" => Span::day(today - Days::new(1)),
        "this-week" => Span::week_containing(today),
        "last-week" => Span::week_containing(today - Days::new(7)),
        "this-month" => Span::month(today.year(), today.month()),
        "last-month" => {
            let previous = date(today.year(), today.month(), 1) - Months::new(1);
            Span::month(previous.year(), previous.month())
        }
        "this-year" => Span::year(today.year()),
        "last-year" => Span::year(today.year() - 1),
        _ => return None,
    };
    Some(span)
}
