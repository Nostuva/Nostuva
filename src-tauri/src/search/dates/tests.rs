use chrono::{DateTime, Datelike, Days, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;

use super::{
    parse_date_value, parse_date_value_local, DateError, DateParse, DateReading, Expected,
    Granularity,
};

const HOUR_MS: i64 = 3_600_000;

fn at(zone: Tz, year: i32, month: u32, day: u32, hour: u32) -> DateTime<Tz> {
    zone.with_ymd_and_hms(year, month, day, hour, 30, 0)
        .unwrap()
}

fn wednesday() -> DateTime<Tz> {
    at(Tz::UTC, 2022, 3, 2, 15)
}

fn utc_ms(year: i32, month: u32, day: u32, hour: u32) -> i64 {
    Utc.with_ymd_and_hms(year, month, day, hour, 0, 0)
        .unwrap()
        .timestamp_millis()
}

fn parse(value: &str) -> DateParse {
    parse_date_value(value, &wednesday())
}

fn complete(value: &str) -> (String, DateReading) {
    complete_at(value, &wednesday())
}

fn complete_at(value: &str, now: &DateTime<Tz>) -> (String, DateReading) {
    match parse_date_value(value, now) {
        DateParse::Complete { canonical, reading } => (canonical, reading),
        other => panic!("{value}: expected a complete date, got {other:?}"),
    }
}

fn partial(value: &str) -> (Expected, Vec<String>) {
    match parse(value) {
        DateParse::Partial {
            expected,
            candidates,
        } => (expected, candidates),
        other => panic!("{value}: expected a partial date, got {other:?}"),
    }
}

fn invalid(value: &str) -> DateError {
    match parse(value) {
        DateParse::Invalid { error } => error,
        other => panic!("{value}: expected an invalid date, got {other:?}"),
    }
}

fn numbered(prefix: &str, range: std::ops::RangeInclusive<u32>) -> Vec<String> {
    range.map(|n| format!("{prefix}{n:02}")).collect()
}

#[test]
fn a_year_is_one_calendar_year() {
    let (canonical, reading) = complete("2022");
    assert_eq!(canonical, "2022");
    assert_eq!(reading.granularity, Granularity::Year);
    assert_eq!(reading.from_ms, utc_ms(2022, 1, 1, 0));
    assert_eq!(reading.to_ms, utc_ms(2023, 1, 1, 0));
}

#[test]
fn a_month_ends_where_the_next_begins() {
    let (canonical, reading) = complete("2022-03");
    assert_eq!(canonical, "2022-03");
    assert_eq!(reading.granularity, Granularity::Month);
    assert_eq!(reading.from_ms, utc_ms(2022, 3, 1, 0));
    assert_eq!(reading.to_ms, utc_ms(2022, 4, 1, 0));
}

#[test]
fn december_rolls_into_the_next_year() {
    let (_, reading) = complete("2022-12");
    assert_eq!(reading.to_ms, utc_ms(2023, 1, 1, 0));
}

#[test]
fn a_day_is_half_open() {
    let (canonical, reading) = complete("2022-03-02");
    assert_eq!(canonical, "2022-03-02");
    assert_eq!(reading.granularity, Granularity::Day);
    assert_eq!(reading.from_ms, utc_ms(2022, 3, 2, 0));
    assert_eq!(reading.to_ms, utc_ms(2022, 3, 3, 0));
}

#[test]
fn the_at_sign_and_case_are_ignored() {
    assert_eq!(complete("@2022-03"), complete("2022-03"));
    assert_eq!(complete("  @This Week "), complete("this-week"));
}

#[test]
fn a_single_digit_month_that_cannot_grow_is_complete() {
    assert_eq!(complete("2022-3").0, "2022-03");
    assert_eq!(complete("2022-9-4").0, "2022-09-04");
}

#[test]
fn leap_day_exists_in_a_leap_year_and_ends_on_march_first() {
    let (canonical, reading) = complete("2024-02-29");
    assert_eq!(canonical, "2024-02-29");
    assert_eq!(reading.to_ms, utc_ms(2024, 3, 1, 0));
    assert_eq!(reading.to_ms - reading.from_ms, 24 * HOUR_MS);
}

#[test]
fn leap_day_is_invalid_in_a_common_year() {
    assert_eq!(invalid("2023-02-29"), DateError::InvalidDay);
    assert_eq!(invalid("2100-02-29"), DateError::InvalidDay);
}

#[test]
fn february_lengths_follow_the_calendar() {
    assert_eq!(partial("2022-02-").1.len(), 28);
    assert_eq!(partial("2024-02-").1.len(), 29);
    assert_eq!(partial("2022-04-").1.len(), 30);
    assert_eq!(partial("2022-03-").1.len(), 31);
}

#[test]
fn days_that_do_not_exist_are_invalid() {
    assert_eq!(invalid("2022-02-30"), DateError::InvalidDay);
    assert_eq!(invalid("2022-04-31"), DateError::InvalidDay);
    assert_eq!(invalid("2022-03-32"), DateError::InvalidDay);
    assert_eq!(invalid("2022-03-00"), DateError::InvalidDay);
}

#[test]
fn months_that_do_not_exist_are_invalid() {
    assert_eq!(invalid("2022-13"), DateError::InvalidMonth);
    assert_eq!(invalid("2022-00"), DateError::InvalidMonth);
    assert_eq!(invalid("2022-13-01"), DateError::InvalidMonth);
    assert_eq!(invalid("2022--03"), DateError::InvalidMonth);
}

#[test]
fn years_outside_four_digits_from_1000_are_invalid() {
    assert_eq!(invalid("0999"), DateError::YearOutOfRange);
    assert_eq!(invalid("000"), DateError::YearOutOfRange);
    assert_eq!(complete("1000").1.from_ms, utc_ms(1000, 1, 1, 0));
    assert_eq!(complete("9999").1.to_ms, utc_ms(10000, 1, 1, 0));
}

#[test]
fn malformed_text_is_unrecognized() {
    assert_eq!(invalid("2022x"), DateError::Unrecognized);
    assert_eq!(invalid("2022-03-02-01"), DateError::Unrecognized);
    assert_eq!(invalid("12345"), DateError::Unrecognized);
    assert_eq!(invalid("2022/03/02"), DateError::Unrecognized);
}

#[test]
fn a_leading_day_is_converted_to_iso() {
    let (canonical, reading) = complete("02-03-2022");
    assert_eq!(canonical, "2022-03-02");
    assert_eq!(reading, complete("2022-03-02").1);
}

#[test]
fn leading_day_accepts_dots_and_short_numbers() {
    assert_eq!(complete("2.3.2022").0, "2022-03-02");
    assert_eq!(complete("2-3-2022").0, "2022-03-02");
    assert_eq!(complete("29.02.2024").0, "2024-02-29");
}

#[test]
fn a_leading_day_checks_the_calendar() {
    assert_eq!(invalid("29-02-2023"), DateError::InvalidDay);
    assert_eq!(invalid("31-04-2022"), DateError::InvalidDay);
    assert_eq!(invalid("32-01-2022"), DateError::InvalidDay);
    assert_eq!(invalid("15-13-2022"), DateError::InvalidMonth);
}

#[test]
fn a_leading_month_with_a_year_is_a_month() {
    let (canonical, reading) = complete("03-2022");
    assert_eq!(canonical, "2022-03");
    assert_eq!(reading, complete("2022-03").1);
    assert_eq!(invalid("13-2022"), DateError::InvalidMonth);
}

#[test]
fn typing_a_year_offers_its_decade() {
    let (expected, candidates) = partial("202");
    assert_eq!(expected, Expected::Year);
    let decade: Vec<String> = (2020..=2029).map(|y| y.to_string()).collect();
    assert_eq!(candidates, decade);
}

#[test]
fn one_or_two_digits_use_the_current_month_and_year() {
    assert_eq!(complete("2"), complete("2022-03-02"));
    assert_eq!(complete("20"), complete("2022-03-20"));
    assert_eq!(partial("0"), (Expected::Any, Vec::new()));
}

#[test]
fn a_year_then_a_dash_offers_every_month() {
    let (expected, candidates) = partial("2022-");
    assert_eq!(expected, Expected::Month);
    assert_eq!(candidates, numbered("2022-", 1..=12));
}

#[test]
fn a_month_starting_with_zero_offers_one_to_nine() {
    assert_eq!(
        partial("2022-0"),
        (Expected::Month, numbered("2022-", 1..=9))
    );
}

#[test]
fn a_month_starting_with_one_offers_january_and_the_teens() {
    let expected = vec!["2022-01", "2022-10", "2022-11", "2022-12"];
    assert_eq!(
        partial("2022-1"),
        (
            Expected::Month,
            expected.iter().map(|s| s.to_string()).collect()
        )
    );
}

#[test]
fn a_day_starting_with_zero_offers_one_to_nine() {
    assert_eq!(
        partial("2022-03-0"),
        (Expected::Day, numbered("2022-03-", 1..=9))
    );
}

#[test]
fn a_day_starting_with_one_offers_the_first_and_the_teens() {
    let (expected, candidates) = partial("2022-03-1");
    assert_eq!(expected, Expected::Day);
    let mut all = vec!["2022-03-01".to_string()];
    all.extend(numbered("2022-03-", 10..=19));
    assert_eq!(candidates, all);
}

#[test]
fn a_day_starting_with_three_stops_at_the_month_end() {
    assert_eq!(
        partial("2022-03-3").1,
        vec!["2022-03-03", "2022-03-30", "2022-03-31"]
    );
    assert_eq!(partial("2022-04-3").1, vec!["2022-04-03", "2022-04-30"]);
    assert_eq!(complete("2022-02-3").0, "2022-02-03");
}

#[test]
fn a_day_starting_with_four_or_more_is_complete() {
    assert_eq!(complete("2022-03-4").0, "2022-03-04");
}

#[test]
fn a_leading_day_waits_for_month_and_year() {
    assert_eq!(partial("02-"), (Expected::Month, Vec::new()));
    assert_eq!(partial("02-03"), (Expected::Year, Vec::new()));
    assert_eq!(partial("02-03-"), (Expected::Year, Vec::new()));
    assert_eq!(partial("02-03-20"), (Expected::Year, Vec::new()));
}

#[test]
fn a_leading_day_offers_the_decade_with_the_day_filled_in() {
    let (expected, candidates) = partial("02-03-202");
    assert_eq!(expected, Expected::Year);
    assert_eq!(candidates.first().unwrap(), "2020-03-02");
    assert_eq!(candidates.last().unwrap(), "2029-03-02");
    assert_eq!(candidates.len(), 10);
}

#[test]
fn a_leading_leap_day_offers_only_leap_years() {
    assert_eq!(
        partial("29-02-202").1,
        vec!["2020-02-29", "2024-02-29", "2028-02-29"]
    );
}

#[test]
fn a_leading_month_offers_the_decade_as_months() {
    let (_, candidates) = partial("03-202");
    assert_eq!(candidates.first().unwrap(), "2020-03");
    assert_eq!(candidates.len(), 10);
}

#[test]
fn today_and_yesterday_are_days() {
    let (canonical, today) = complete("today");
    assert_eq!(canonical, "today");
    assert_eq!(today.granularity, Granularity::Day);
    assert_eq!(today.from_ms, utc_ms(2022, 3, 2, 0));
    assert_eq!(today.to_ms, utc_ms(2022, 3, 3, 0));
    let (_, yesterday) = complete("yesterday");
    assert_eq!(yesterday.from_ms, utc_ms(2022, 3, 1, 0));
    assert_eq!(yesterday.to_ms, today.from_ms);
}

#[test]
fn weeks_start_on_monday() {
    let (_, reading) = complete("this-week");
    assert_eq!(reading.granularity, Granularity::Week);
    assert_eq!(reading.from_ms, utc_ms(2022, 2, 28, 0));
    assert_eq!(reading.to_ms, utc_ms(2022, 3, 7, 0));
}

#[test]
fn sunday_belongs_to_the_week_that_began_on_monday() {
    let sunday = at(Tz::UTC, 2022, 3, 6, 23);
    let (_, reading) = complete_at("this-week", &sunday);
    assert_eq!(reading.from_ms, utc_ms(2022, 2, 28, 0));
    let monday = at(Tz::UTC, 2022, 3, 7, 0);
    let (_, next) = complete_at("this-week", &monday);
    assert_eq!(next.from_ms, utc_ms(2022, 3, 7, 0));
}

#[test]
fn last_week_is_the_previous_monday_week() {
    let (_, reading) = complete("last-week");
    assert_eq!(reading.from_ms, utc_ms(2022, 2, 21, 0));
    assert_eq!(reading.to_ms, utc_ms(2022, 2, 28, 0));
}

#[test]
fn a_week_can_cross_the_new_year() {
    let new_years_day = at(Tz::UTC, 2023, 1, 1, 12);
    let (_, this_week) = complete_at("this-week", &new_years_day);
    assert_eq!(this_week.from_ms, utc_ms(2022, 12, 26, 0));
    assert_eq!(this_week.to_ms, utc_ms(2023, 1, 2, 0));
    let third = at(Tz::UTC, 2023, 1, 3, 12);
    let (_, last_week) = complete_at("last-week", &third);
    assert_eq!(last_week.from_ms, utc_ms(2022, 12, 26, 0));
    assert_eq!(last_week.to_ms, utc_ms(2023, 1, 2, 0));
}

#[test]
fn this_and_last_month() {
    let (_, this_month) = complete("this-month");
    assert_eq!(this_month.granularity, Granularity::Month);
    assert_eq!(this_month.from_ms, utc_ms(2022, 3, 1, 0));
    assert_eq!(this_month.to_ms, utc_ms(2022, 4, 1, 0));
    let (_, last_month) = complete("last-month");
    assert_eq!(last_month.from_ms, utc_ms(2022, 2, 1, 0));
    assert_eq!(last_month.to_ms, utc_ms(2022, 3, 1, 0));
}

#[test]
fn last_month_in_january_is_december_of_the_year_before() {
    let january = at(Tz::UTC, 2023, 1, 15, 9);
    let (_, reading) = complete_at("last-month", &january);
    assert_eq!(reading.from_ms, utc_ms(2022, 12, 1, 0));
    assert_eq!(reading.to_ms, utc_ms(2023, 1, 1, 0));
}

#[test]
fn this_and_last_year() {
    let (_, this_year) = complete("this-year");
    assert_eq!(this_year.granularity, Granularity::Year);
    assert_eq!(this_year.from_ms, utc_ms(2022, 1, 1, 0));
    let (_, last_year) = complete("last-year");
    assert_eq!(last_year.from_ms, utc_ms(2021, 1, 1, 0));
    assert_eq!(last_year.to_ms, this_year.from_ms);
}

#[test]
fn words_accept_spaces_and_underscores() {
    assert_eq!(complete("last week"), complete("last-week"));
    assert_eq!(complete("this_month").0, "this-month");
    assert_eq!(complete("last   year").0, "last-year");
}

#[test]
fn typing_a_word_offers_the_words_it_could_become() {
    assert_eq!(partial("to"), (Expected::Word, vec!["today".to_string()]));
    assert_eq!(
        partial("th").1,
        vec!["this-week", "this-month", "this-year"]
    );
    assert_eq!(
        partial("last-").1,
        vec!["last-week", "last-month", "last-year"]
    );
    assert_eq!(partial("y").1, vec!["yesterday"]);
}

#[test]
fn an_empty_value_offers_every_word() {
    assert_eq!(partial("").1.len(), 8);
    assert_eq!(partial("@").0, Expected::Word);
}

#[test]
fn unknown_words_are_invalid() {
    assert_eq!(invalid("tomorrow"), DateError::UnknownWord);
    assert_eq!(invalid("this-decade"), DateError::UnknownWord);
}

#[test]
fn new_york_spring_forward_day_is_23_hours() {
    let now = at(Tz::America__New_York, 2022, 3, 20, 12);
    let (_, day) = complete_at("2022-03-13", &now);
    assert_eq!(day.from_ms, utc_ms(2022, 3, 13, 5));
    assert_eq!(day.to_ms, utc_ms(2022, 3, 14, 4));
    assert_eq!(day.to_ms - day.from_ms, 23 * HOUR_MS);
}

#[test]
fn new_york_fall_back_day_is_25_hours() {
    let now = at(Tz::America__New_York, 2022, 11, 10, 12);
    let (_, day) = complete_at("2022-11-06", &now);
    assert_eq!(day.from_ms, utc_ms(2022, 11, 6, 4));
    assert_eq!(day.to_ms, utc_ms(2022, 11, 7, 5));
    assert_eq!(day.to_ms - day.from_ms, 25 * HOUR_MS);
}

#[test]
fn a_month_spanning_a_clock_change_uses_both_offsets() {
    let now = at(Tz::America__New_York, 2022, 3, 20, 12);
    let (_, month) = complete_at("2022-03", &now);
    assert_eq!(month.from_ms, utc_ms(2022, 3, 1, 5));
    assert_eq!(month.to_ms, utc_ms(2022, 4, 1, 4));
}

#[test]
fn berlin_spring_forward_day_is_23_hours() {
    let now = at(Tz::Europe__Berlin, 2022, 4, 1, 12);
    let (_, day) = complete_at("2022-03-27", &now);
    assert_eq!(day.from_ms, utc_ms(2022, 3, 26, 23));
    assert_eq!(day.to_ms - day.from_ms, 23 * HOUR_MS);
}

#[test]
fn the_week_of_a_clock_change_is_a_week_of_calendar_days() {
    let now = at(Tz::America__New_York, 2022, 3, 15, 12);
    let (_, week) = complete_at("this-week", &now);
    assert_eq!(week.from_ms, utc_ms(2022, 3, 14, 4));
    assert_eq!(week.to_ms, utc_ms(2022, 3, 21, 4));
    let last = at(Tz::America__New_York, 2022, 3, 21, 12);
    let (_, previous) = complete_at("last-week", &last);
    assert_eq!(previous.to_ms - previous.from_ms, 7 * 24 * HOUR_MS);
}

#[test]
fn a_midnight_that_does_not_exist_starts_at_the_clock_change() {
    let now = at(Tz::America__Havana, 2022, 3, 20, 12);
    let (_, day) = complete_at("2022-03-13", &now);
    assert_eq!(day.from_ms, utc_ms(2022, 3, 13, 5));
    assert_eq!(day.to_ms - day.from_ms, 23 * HOUR_MS);
}

#[test]
fn a_midnight_that_happens_twice_starts_at_the_first_one() {
    let now = at(Tz::America__Havana, 2022, 11, 10, 12);
    let (_, day) = complete_at("2022-11-06", &now);
    assert_eq!(day.from_ms, utc_ms(2022, 11, 6, 4));
    assert_eq!(day.to_ms - day.from_ms, 25 * HOUR_MS);
}

#[test]
fn ahead_of_utc_the_year_starts_on_the_previous_utc_day() {
    let now = at(Tz::Asia__Tokyo, 2022, 6, 1, 12);
    let (_, year) = complete_at("2022", &now);
    assert_eq!(year.from_ms, utc_ms(2021, 12, 31, 15));
    assert_eq!(year.to_ms, utc_ms(2022, 12, 31, 15));
}

#[test]
fn today_follows_the_local_date_not_the_utc_date() {
    let late_in_los_angeles = at(Tz::America__Los_Angeles, 2022, 3, 2, 22);
    assert_eq!(late_in_los_angeles.with_timezone(&Utc).day(), 3);
    let (_, today) = complete_at("today", &late_in_los_angeles);
    assert_eq!(today.from_ms, utc_ms(2022, 3, 2, 8));
    assert_eq!(today.to_ms, utc_ms(2022, 3, 3, 8));
}

#[test]
fn consecutive_days_of_a_zone_year_tile_without_gaps() {
    let zone = Tz::America__New_York;
    let now = at(zone, 2022, 6, 1, 12);
    let first = NaiveDate::from_ymd_opt(2022, 1, 1).unwrap();
    let mut previous_end = complete_at("2022-01-01", &now).1.from_ms;
    for offset in 0..365 {
        let day = first + Days::new(offset);
        let (_, reading) = complete_at(&day.format("%Y-%m-%d").to_string(), &now);
        assert_eq!(reading.from_ms, previous_end, "{day}");
        assert!(reading.to_ms > reading.from_ms, "{day}");
        previous_end = reading.to_ms;
    }
    assert_eq!(previous_end, complete_at("2022", &now).1.to_ms);
}

#[test]
fn a_complete_value_serializes_with_snake_case_fields() {
    let json = serde_json::to_value(parse("2022-03")).unwrap();
    assert_eq!(json["state"], "complete");
    assert_eq!(json["canonical"], "2022-03");
    assert_eq!(json["reading"]["granularity"], "month");
    assert_eq!(json["reading"]["from_ms"], utc_ms(2022, 3, 1, 0));
    assert_eq!(json["reading"]["to_ms"], utc_ms(2022, 4, 1, 0));
}

#[test]
fn partial_and_invalid_values_serialize_with_their_state() {
    let partial_json = serde_json::to_value(parse("2022-0")).unwrap();
    assert_eq!(partial_json["state"], "partial");
    assert_eq!(partial_json["expected"], "month");
    assert_eq!(partial_json["candidates"][0], "2022-01");
    let invalid_json = serde_json::to_value(parse("2022-02-30")).unwrap();
    assert_eq!(invalid_json["state"], "invalid");
    assert_eq!(invalid_json["error"], "invalid_day");
}

#[test]
fn every_error_has_a_message() {
    assert_eq!(DateError::InvalidDay.message(), "No such day");
    assert_eq!(DateError::UnknownWord.message(), "Not a date word");
}

#[test]
fn the_device_zone_entry_point_returns_a_range() {
    match parse_date_value_local("this-year") {
        DateParse::Complete { reading, .. } => {
            assert_eq!(reading.granularity, Granularity::Year);
            assert!(reading.to_ms - reading.from_ms >= 365 * 24 * HOUR_MS);
        }
        other => panic!("expected a complete date, got {other:?}"),
    }
}

fn assert_no_prefix_is_invalid(input: &str) {
    for end in 1..=input.len() {
        let prefix = &input[..end];
        assert!(
            !matches!(parse(prefix), DateParse::Invalid { .. }),
            "prefix {prefix:?} of {input:?} must not be invalid"
        );
    }
}

#[test]
fn every_prefix_of_a_valid_input_is_partial_or_complete() {
    for input in [
        "15-03-2022",
        "05-09-2022",
        "2.3.2022",
        "03-2022",
        "3-1999",
        "29-02-2024",
        "31-12-2022",
        "31-1-2022",
        "2022-03-15",
        "2022-11-30",
        "this week",
        "last month",
        "yesterday",
    ] {
        assert_no_prefix_is_invalid(input);
    }
}

#[test]
fn a_half_typed_month_after_a_day_waits_for_the_month() {
    assert_eq!(partial("15-0").0, Expected::Month);
    assert_eq!(partial("05-0").0, Expected::Month);
    assert_eq!(partial("31-1").0, Expected::Month);
}

#[test]
fn a_half_typed_year_after_a_month_waits_for_the_year() {
    assert_eq!(partial("03-20").0, Expected::Year);
    assert_eq!(partial("3-19").0, Expected::Year);
    assert_eq!(partial("3-1").0, Expected::Month);
}

#[test]
fn impossible_prefixes_stay_invalid() {
    assert_eq!(invalid("0-"), DateError::InvalidDay);
    assert_eq!(invalid("15-13"), DateError::InvalidMonth);
    assert_eq!(invalid("15-00"), DateError::InvalidMonth);
    assert_eq!(invalid("31-02"), DateError::InvalidDay);
    assert_eq!(invalid("32-0"), DateError::InvalidDay);
    assert_eq!(invalid("15-0-"), DateError::InvalidMonth);
}

#[test]
fn named_months_and_omitted_parts_share_numeric_bounds() {
    for (typed, numeric) in [
        ("13", "2022-03-13"),
        ("January", "2022-01"),
        ("jan", "2022-01"),
        ("13 January", "2022-01-13"),
        ("January 2024", "2024-01"),
        ("13 2024", "2024-03-13"),
        ("2024 JAN 13", "2024-01-13"),
        ("January 13 2024", "2024-01-13"),
        ("29 feb 2024", "2024-02-29"),
    ] {
        assert_eq!(complete(typed), complete(numeric), "{typed}");
    }
}

#[test]
fn every_month_accepts_its_name_and_abbreviation() {
    for (index, name) in [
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
    ]
    .iter()
    .enumerate()
    {
        let numeric = format!("2022-{:02}", index + 1);
        assert_eq!(complete(name), complete(&numeric));
        assert_eq!(complete(&name[..3]), complete(&numeric));
    }
    assert_eq!(complete("sept"), complete("2022-09"));
}

#[test]
fn named_dates_validate_the_calendar_without_rolling() {
    for typed in ["31 February 2022", "29 feb 2023", "January 32 2022"] {
        assert_eq!(invalid(typed), DateError::InvalidDay, "{typed}");
    }
    assert_eq!(invalid("13 january 0000"), DateError::YearOutOfRange);
    assert_eq!(partial("13 jan 202").0, Expected::Year);
    assert_eq!(partial("13 ja").0, Expected::Month);
}

#[test]
fn named_dates_use_the_same_dst_and_local_defaults_as_numeric_dates() {
    for (zone, typed, numeric) in [
        (Tz::America__New_York, "13 march 2022", "2022-03-13"),
        (Tz::America__New_York, "6 November 2022", "2022-11-06"),
        (Tz::America__Havana, "13 march 2022", "2022-03-13"),
        (Tz::Asia__Tokyo, "January 2022", "2022-01"),
    ] {
        let now = at(zone, 2022, 3, 2, 22);
        assert_eq!(complete_at(typed, &now), complete_at(numeric, &now));
        assert_eq!(complete_at("13", &now), complete_at("2022-03-13", &now));
    }
}
