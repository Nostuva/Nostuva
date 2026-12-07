use super::blocks::{DateReading, Granularity};
use super::dates::{self, parse_date_value_local, DateParse};
use super::grammar::{DateOutcome, DateReader};

pub struct LocalDates;

impl DateReader for LocalDates {
    fn continues_date(&self, text: &str) -> bool {
        dates::is_calendar_expression(text)
    }

    fn read(&self, text: &str) -> DateOutcome {
        if text.contains('"') {
            return DateOutcome::Unread;
        }
        match parse_date_value_local(text) {
            DateParse::Complete { reading, .. } => DateOutcome::Read(DateReading {
                granularity: granularity(reading.granularity),
                from_ms: reading.from_ms,
                to_ms: reading.to_ms,
            }),
            DateParse::Partial { .. } => DateOutcome::Unread,
            DateParse::Invalid { error } => DateOutcome::Invalid(error.message().to_string()),
        }
    }
}

fn granularity(source: dates::Granularity) -> Granularity {
    match source {
        dates::Granularity::Year => Granularity::Year,
        dates::Granularity::Month => Granularity::Month,
        dates::Granularity::Day => Granularity::Day,
        dates::Granularity::Week => Granularity::Week,
        dates::Granularity::Range => Granularity::Range,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::blocks::Reading;
    use crate::search::grammar::parse_search_text_with;

    #[test]
    fn a_finished_date_reads_to_its_local_range() {
        let parsed = parse_search_text_with("@2022-03", &LocalDates);
        let block = &parsed.blocks[0];
        assert_eq!(block.error, None);
        let Some(Reading::Date(reading)) = block.reading else {
            panic!("expected a date reading, got {:?}", block.reading);
        };
        assert_eq!(reading.granularity, Granularity::Month);
        assert!(reading.from_ms < reading.to_ms);
    }

    #[test]
    fn a_date_word_of_several_words_reads_as_one_block() {
        let parsed = parse_search_text_with("@last week", &LocalDates);
        assert_eq!(parsed.blocks.len(), 1);
        assert_eq!(parsed.blocks[0].block.value(), "last week");
        assert!(matches!(
            parsed.blocks[0].reading,
            Some(Reading::Date(reading)) if reading.granularity == Granularity::Week
        ));
        assert_eq!(parsed.rest, "");
    }

    #[test]
    fn a_half_typed_date_has_no_reading_and_no_error() {
        let parsed = parse_search_text_with("@2022-0", &LocalDates);
        assert_eq!(parsed.blocks[0].reading, None);
        assert_eq!(parsed.blocks[0].error, None);
    }

    #[test]
    fn an_impossible_date_carries_the_date_error() {
        let parsed = parse_search_text_with("@2022-02-30", &LocalDates);
        assert!(parsed.blocks[0].error.is_some());
    }

    #[test]
    fn text_with_a_quote_never_reads_as_a_date() {
        assert!(matches!(LocalDates.read("2022-03\""), DateOutcome::Unread));
        assert!(matches!(LocalDates.read("\"today\""), DateOutcome::Unread));
        assert!(matches!(
            LocalDates.read("today \"harbor\""),
            DateOutcome::Unread
        ));
        let parsed = parse_search_text_with("@today \"harbor\"", &LocalDates);
        assert_eq!(parsed.blocks.len(), 2);
        assert_eq!(parsed.blocks[0].block.value(), "today");
        assert!(parsed.blocks[1].block.exact);
    }
}
