use chrono::NaiveDate;

use super::{days_in_month, DateError, Expected, Outcome, Span};

const LEAP_YEAR: i32 = 2000;

enum Unit {
    Open(Vec<u32>),
    Done(u32),
}

pub(super) fn parse(text: &str) -> Outcome {
    let normalized = text.replace('.', "-");
    if !normalized.chars().all(|c| c.is_ascii_digit() || c == '-') {
        return Outcome::Invalid(DateError::Unrecognized);
    }
    let parts: Vec<&str> = normalized.split('-').collect();
    let result = match (parts.len(), parts[0].len()) {
        (1..=3, 4) => year_first(&parts),
        (1, 1 | 2) => Ok(Outcome::Partial(Expected::Any, Vec::new())),
        (1, 3) => year_prefix(parts[0], |year| Some(Span::year(year))),
        (2 | 3, 1 | 2) => day_first(&parts),
        _ => Err(DateError::Unrecognized),
    };
    result.unwrap_or_else(Outcome::Invalid)
}

fn year_first(parts: &[&str]) -> Result<Outcome, DateError> {
    let year = full_year(parts[0])?;
    match parts {
        [_] => Ok(Outcome::Complete(Span::year(year))),
        [_, month] => match unit(month, 12, DateError::InvalidMonth)? {
            Unit::Open(months) => Ok(Outcome::Partial(
                Expected::Month,
                months.into_iter().map(|m| Span::month(year, m)).collect(),
            )),
            Unit::Done(month) => Ok(Outcome::Complete(Span::month(year, month))),
        },
        [_, month, day] => {
            let month = whole_unit(month, 12, DateError::InvalidMonth)?;
            let longest = days_in_month(year, month);
            let day_span = |day| Span::day(NaiveDate::from_ymd_opt(year, month, day).unwrap());
            match unit(day, longest, DateError::InvalidDay)? {
                Unit::Open(days) => Ok(Outcome::Partial(
                    Expected::Day,
                    days.into_iter().map(day_span).collect(),
                )),
                Unit::Done(day) => Ok(Outcome::Complete(day_span(day))),
            }
        }
        _ => Err(DateError::Unrecognized),
    }
}

fn day_first(parts: &[&str]) -> Result<Outcome, DateError> {
    match parts {
        [first, second] => day_month_or_month_year(first, second),
        [day, month, year] => day_month_year(day, month, year),
        _ => Err(DateError::Unrecognized),
    }
}

fn day_month_or_month_year(first: &str, second: &str) -> Result<Outcome, DateError> {
    match second.len() {
        0 => {
            whole_unit(first, 31, DateError::InvalidDay)?;
            Ok(Outcome::Partial(Expected::Month, Vec::new()))
        }
        1 | 2 => day_month_or_year_prefix(first, second),
        3 => {
            let month = whole_unit(first, 12, DateError::InvalidMonth)?;
            year_prefix(second, |year| Some(Span::month(year, month)))
        }
        4 => {
            let month = whole_unit(first, 12, DateError::InvalidMonth)?;
            Ok(Outcome::Complete(Span::month(full_year(second)?, month)))
        }
        _ => Err(DateError::Unrecognized),
    }
}

fn day_month_or_year_prefix(first: &str, second: &str) -> Result<Outcome, DateError> {
    let day = whole_unit(first, 31, DateError::InvalidDay)?;
    let months = month_candidates(second);
    let day_month_fits = months.iter().any(|month| day_exists(day, *month));
    let month_year_fits = first.parse::<u32>().is_ok_and(|n| n <= 12) && !second.starts_with('0');
    if !day_month_fits && !month_year_fits {
        return Err(if months.is_empty() {
            DateError::InvalidMonth
        } else {
            DateError::InvalidDay
        });
    }
    let month_still_open = second.len() == 1 && day_month_fits && months.len() != 1;
    let expected = if month_still_open {
        Expected::Month
    } else {
        Expected::Year
    };
    Ok(Outcome::Partial(expected, Vec::new()))
}

fn month_candidates(typed: &str) -> Vec<u32> {
    let Ok(value) = typed.parse::<u32>() else {
        return Vec::new();
    };
    match (typed.len(), value) {
        (1, 0) => (1..=9).collect(),
        (1, digit) => [digit, 10 + digit]
            .into_iter()
            .filter(|m| *m <= 12)
            .collect(),
        (_, month) if (1..=12).contains(&month) => vec![month],
        _ => Vec::new(),
    }
}

fn day_month_year(day: &str, month: &str, year: &str) -> Result<Outcome, DateError> {
    let day = whole_unit(day, 31, DateError::InvalidDay)?;
    let month = whole_unit(month, 12, DateError::InvalidMonth)?;
    ensure_day_exists(day, month)?;
    match year.len() {
        0..=2 => Ok(Outcome::Partial(Expected::Year, Vec::new())),
        3 => year_prefix(year, |year| {
            NaiveDate::from_ymd_opt(year, month, day).map(Span::day)
        }),
        4 => {
            let year = full_year(year)?;
            let date = NaiveDate::from_ymd_opt(year, month, day).ok_or(DateError::InvalidDay)?;
            Ok(Outcome::Complete(Span::day(date)))
        }
        _ => Err(DateError::Unrecognized),
    }
}

fn year_prefix(prefix: &str, span_for: impl Fn(i32) -> Option<Span>) -> Result<Outcome, DateError> {
    let prefix_number: i32 = prefix.parse().map_err(|_| DateError::Unrecognized)?;
    let base = prefix_number * 10;
    let years: Vec<i32> = (base..base + 10)
        .filter(|year| (1000..=9999).contains(year))
        .collect();
    if years.is_empty() {
        return Err(DateError::YearOutOfRange);
    }
    let spans = years.into_iter().filter_map(span_for).collect();
    Ok(Outcome::Partial(Expected::Year, spans))
}

fn full_year(text: &str) -> Result<i32, DateError> {
    let year: i32 = text.parse().map_err(|_| DateError::Unrecognized)?;
    if (1000..=9999).contains(&year) {
        Ok(year)
    } else {
        Err(DateError::YearOutOfRange)
    }
}

fn whole_unit(text: &str, max: u32, error: DateError) -> Result<u32, DateError> {
    if text.is_empty() || text.len() > 2 {
        return Err(error);
    }
    let value: u32 = text.parse().map_err(|_| error)?;
    if (1..=max).contains(&value) {
        Ok(value)
    } else {
        Err(error)
    }
}

fn unit(text: &str, max: u32, error: DateError) -> Result<Unit, DateError> {
    match text.len() {
        0 => Ok(Unit::Open((1..=max).collect())),
        1 => single_digit(text.parse().map_err(|_| error)?, max),
        _ => whole_unit(text, max, error).map(Unit::Done),
    }
}

fn single_digit(digit: u32, max: u32) -> Result<Unit, DateError> {
    if digit == 0 {
        return Ok(Unit::Open((1..=9).collect()));
    }
    let mut candidates = vec![digit];
    candidates.extend((0..=9).map(|next| digit * 10 + next).filter(|n| *n <= max));
    if candidates.len() == 1 {
        Ok(Unit::Done(digit))
    } else {
        Ok(Unit::Open(candidates))
    }
}

fn day_exists(day: u32, month: u32) -> bool {
    day <= days_in_month(LEAP_YEAR, month)
}

fn ensure_day_exists(day: u32, month: u32) -> Result<(), DateError> {
    if day_exists(day, month) {
        Ok(())
    } else {
        Err(DateError::InvalidDay)
    }
}
