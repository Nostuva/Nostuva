use chrono::{Datelike, NaiveDate};

use super::{DateError, Expected, Outcome, Span};

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

fn month_number(word: &str) -> Option<u32> {
    MONTHS
        .iter()
        .position(|name| {
            *name == word || &name[..3] == word || (word == "sept" && *name == "september")
        })
        .map(|index| index as u32 + 1)
}

fn month_prefix(word: &str) -> bool {
    !word.is_empty() && MONTHS.iter().any(|name| name.starts_with(word))
}

pub(super) fn recognizes(text: &str) -> bool {
    let parts: Vec<_> = text.split_whitespace().collect();
    (1..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|part| part.chars().all(|c| c.is_ascii_digit()) || month_prefix(part))
        && (parts.len() > 1 || month_prefix(parts[0]))
}

pub(super) fn parse(text: &str, today: NaiveDate) -> Option<Outcome> {
    if !recognizes(text) {
        return None;
    }
    Some(calendar(text, today).unwrap_or_else(Outcome::Invalid))
}

fn calendar(text: &str, today: NaiveDate) -> Result<Outcome, DateError> {
    let mut year = None;
    let mut month = None;
    let mut day = None;
    let mut partial = None;
    for part in text.split_whitespace() {
        if part.chars().all(|c| c.is_ascii_digit()) {
            let number: u32 = part.parse().map_err(|_| DateError::Unrecognized)?;
            match part.len() {
                4 if year.is_none() && number >= 1000 => year = Some(number as i32),
                4 => return Err(DateError::YearOutOfRange),
                1 | 2 if day.is_none() && (1..=31).contains(&number) => day = Some(number),
                1..=3 if day.is_some() || part.len() == 3 => partial = Some(Expected::Year),
                _ => return Err(DateError::InvalidDay),
            }
        } else if month.is_some() {
            return Err(DateError::InvalidMonth);
        } else if let Some(number) = month_number(part) {
            month = Some(number);
        } else {
            partial = Some(Expected::Month);
        }
    }
    if let Some(expected) = partial {
        return Ok(Outcome::Partial(expected, Vec::new()));
    }
    let year = year.unwrap_or(today.year());
    let month = month.unwrap_or(today.month());
    match day {
        Some(day) => NaiveDate::from_ymd_opt(year, month, day)
            .map(Span::day)
            .map(Outcome::Complete)
            .ok_or(DateError::InvalidDay),
        None => Ok(Outcome::Complete(Span::month(year, month))),
    }
}
