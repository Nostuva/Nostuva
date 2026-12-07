use super::blocks::{
    normalize_date_text, strip_keyword, Block, BlockKind, DateReading, HasName, Reading, TypeName,
};
use serde::Serialize;

const MAX_DATE_WORDS: usize = 3;

pub enum DateOutcome {
    Unread,
    Invalid(String),
    Read(DateReading),
}

pub trait DateReader {
    fn read(&self, text: &str) -> DateOutcome;

    fn continues_date(&self, _text: &str) -> bool {
        false
    }
}

pub struct UnreadDates;

impl DateReader for UnreadDates {
    fn read(&self, _text: &str) -> DateOutcome {
        DateOutcome::Unread
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParsedBlock {
    pub block: Block,
    pub reading: Option<Reading>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ParsedBlock {
    fn plain(block: Block) -> Self {
        Self {
            block,
            reading: None,
            error: None,
        }
    }

    fn failed(block: Block, message: String) -> Self {
        Self {
            block,
            reading: None,
            error: Some(message),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParsedSearchText {
    pub blocks: Vec<ParsedBlock>,
    pub rest: String,
}

pub fn parse_search_text(text: &str) -> ParsedSearchText {
    parse_search_text_with(text, &UnreadDates)
}

pub fn parse_search_text_with(text: &str, dates: &dyn DateReader) -> ParsedSearchText {
    let mut blocks = Vec::new();
    let mut rest = Vec::new();
    for chunk in split_outside_quotes(text, |c| c == ',') {
        let mut parser = ChunkParser::new(dates);
        parser.parse(chunk);
        blocks.extend(parser.finish(&mut rest));
    }
    ParsedSearchText {
        blocks,
        rest: rest.join(" "),
    }
}

pub fn parse_block_text(text: &str, dates: &dyn DateReader) -> Result<ParsedBlock, String> {
    let mut parsed = parse_search_text_with(text, dates);
    if !parsed.rest.is_empty() {
        return Err(format!("Not a complete block: {}", parsed.rest));
    }
    match parsed.blocks.len() {
        1 => Ok(parsed.blocks.remove(0)),
        0 => Err("No block in the text".to_string()),
        count => Err(format!("Expected one block, found {count}")),
    }
}

fn split_outside_quotes(text: &str, is_separator: impl Fn(char) -> bool) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    for (index, ch) in text.char_indices() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if !in_quotes && is_separator(ch) {
            parts.push(&text[start..index]);
            start = index + ch.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect()
}

fn split_words(chunk: &str) -> Vec<&str> {
    split_outside_quotes(chunk, char::is_whitespace)
}

fn unquote(value: &str) -> String {
    value.replace('"', "").trim().to_string()
}

struct Negation<'a> {
    negated: bool,
    body: &'a str,
    ends_on_keyword: bool,
}

fn strip_negation(word: &str) -> Negation<'_> {
    let mut negation = Negation {
        negated: false,
        body: word,
        ends_on_keyword: false,
    };
    loop {
        if let Some(body) = strip_keyword(negation.body, "not:") {
            negation.body = body;
            negation.ends_on_keyword = true;
        } else if let Some(body) = negation.body.strip_prefix('-') {
            negation.body = body;
            negation.ends_on_keyword = false;
        } else {
            return negation;
        }
        negation.negated = true;
    }
}

struct ChunkParser<'a> {
    dates: &'a dyn DateReader,
    blocks: Vec<ParsedBlock>,
    dangling: Vec<String>,
    plain_words: Vec<String>,
    plain_slot: Option<usize>,
}

impl<'a> ChunkParser<'a> {
    fn new(dates: &'a dyn DateReader) -> Self {
        Self {
            dates,
            blocks: Vec::new(),
            dangling: Vec::new(),
            plain_words: Vec::new(),
            plain_slot: None,
        }
    }

    fn parse(&mut self, chunk: &str) {
        let words = split_words(chunk);
        let mut index = 0;
        let mut carried_negation = false;
        while index < words.len() {
            let word = words[index];
            index += 1;
            let negation = strip_negation(word);
            let negated = negation.negated || carried_negation;
            if negation.body.is_empty() {
                let carries = negation.ends_on_keyword && index < words.len();
                carried_negation = carries;
                if !carries {
                    self.dangling.push(word.to_string());
                }
                continue;
            }
            carried_negation = false;
            index += self.read_word(&words[index..], negation.body, negated, word);
        }
    }

    fn read_word(&mut self, following: &[&str], body: &str, negated: bool, word: &str) -> usize {
        if let Some(name) = body.strip_prefix('#') {
            self.push_tag(name, negated, word);
        } else if let Some(text) = body.strip_prefix('@') {
            return self.push_date(text, following, negated, word);
        } else if let Some(name) = strip_keyword(body, "type:") {
            self.push_type(name, negated, word);
        } else if let Some(name) = strip_keyword(body, "has:") {
            self.push_has(name, negated, word);
        } else {
            self.push_text(body, negated);
        }
        0
    }

    fn push_tag(&mut self, name: &str, negated: bool, word: &str) {
        let name = unquote(name);
        if name.is_empty() {
            self.dangling.push(word.to_string());
            return;
        }
        let block = marked(Block::tag(&name), negated);
        self.blocks.push(ParsedBlock::plain(block));
    }

    fn push_date(&mut self, text: &str, following: &[&str], negated: bool, word: &str) -> usize {
        let first = normalize_date_text(&unquote(text));
        if first.is_empty() {
            self.dangling.push(word.to_string());
            return 0;
        }
        let following = if text.contains('"') { &[] } else { following };
        let (value, outcome, consumed) = self.read_date_words(&first, following);
        let block = marked(Block::date(&value), negated);
        self.blocks.push(match outcome {
            DateOutcome::Read(reading) => ParsedBlock {
                block,
                reading: Some(Reading::Date(reading)),
                error: None,
            },
            DateOutcome::Invalid(message) => ParsedBlock::failed(block, message),
            DateOutcome::Unread => ParsedBlock::plain(block),
        });
        consumed
    }

    fn read_date_words(&self, first: &str, following: &[&str]) -> (String, DateOutcome, usize) {
        let longest = following.len().min(MAX_DATE_WORDS - 1);
        for extra in (1..=longest).rev() {
            let joined = normalize_date_text(&format!("{first} {}", following[..extra].join(" ")));
            let outcome = self.dates.read(&joined);
            if matches!(outcome, DateOutcome::Read(_)) || self.dates.continues_date(&joined) {
                return (joined, outcome, extra);
            }
        }
        (first.to_string(), self.dates.read(first), 0)
    }

    fn push_type(&mut self, name: &str, negated: bool, word: &str) {
        let name = unquote(name);
        if name.is_empty() {
            self.dangling.push(word.to_string());
            return;
        }
        let parsed = match TypeName::parse(&name) {
            Some(known) => ParsedBlock {
                block: marked(Block::type_filter(known), negated),
                reading: Some(Reading::Canonical(known.canonical().to_string())),
                error: None,
            },
            None => Self::unknown_filter("type", BlockKind::Type, &name, negated),
        };
        self.blocks.push(parsed);
    }

    fn push_has(&mut self, name: &str, negated: bool, word: &str) {
        let name = unquote(name);
        if name.is_empty() {
            self.dangling.push(word.to_string());
            return;
        }
        let parsed = match HasName::parse(&name) {
            Some(known) => ParsedBlock {
                block: marked(Block::has(known), negated),
                reading: Some(Reading::Canonical(known.canonical().to_string())),
                error: None,
            },
            None => Self::unknown_filter("has", BlockKind::Has, &name, negated),
        };
        self.blocks.push(parsed);
    }

    fn unknown_filter(keyword: &str, kind: BlockKind, name: &str, negated: bool) -> ParsedBlock {
        ParsedBlock::failed(
            marked(Block::single(kind, name, false), negated),
            format!("Unknown {keyword} filter: {name}"),
        )
    }

    fn push_text(&mut self, body: &str, negated: bool) {
        if body.contains('"') {
            self.push_phrase(body, negated);
        } else if negated {
            self.push_negated_words(body);
        } else {
            self.push_plain_words(body);
        }
    }

    fn push_phrase(&mut self, body: &str, negated: bool) {
        let phrase = unquote(body);
        if phrase.is_empty() {
            return;
        }
        let block = marked(Block::phrase(&phrase), negated);
        self.blocks.push(ParsedBlock::plain(block));
    }

    fn push_negated_words(&mut self, body: &str) {
        let word = unquote(body);
        if word.is_empty() {
            return;
        }
        self.blocks
            .push(ParsedBlock::plain(Block::word(&word).negate()));
    }

    fn push_plain_words(&mut self, body: &str) {
        let word = unquote(body);
        if word.is_empty() {
            return;
        }
        if self.plain_slot.is_none() {
            self.plain_slot = Some(self.blocks.len());
            self.blocks.push(ParsedBlock::plain(Block::word("")));
        }
        self.plain_words.push(word);
    }

    fn finish(mut self, rest: &mut Vec<String>) -> Vec<ParsedBlock> {
        if let Some(slot) = self.plain_slot {
            self.blocks[slot] = ParsedBlock::plain(Block::word(&self.plain_words.join(" ")));
        }
        rest.extend(self.dangling);
        self.blocks
    }
}

fn marked(block: Block, negated: bool) -> Block {
    if negated {
        block.negate()
    } else {
        block
    }
}

#[cfg(test)]
mod tests {
    use super::super::blocks::{block_text, blocks_text, Granularity};
    use super::*;

    fn text_of(block: &Block) -> String {
        block_text(block).unwrap()
    }

    fn texts_of(blocks: &[Block]) -> String {
        blocks_text(blocks).unwrap()
    }

    fn blocks_of(text: &str) -> Vec<Block> {
        parse_search_text(text)
            .blocks
            .into_iter()
            .map(|parsed| parsed.block)
            .collect()
    }

    fn only_block(text: &str) -> ParsedBlock {
        let mut parsed = parse_search_text(text);
        assert_eq!(parsed.blocks.len(), 1, "{text:?} -> {:?}", parsed.blocks);
        parsed.blocks.remove(0)
    }

    struct FixedDates;

    impl DateReader for FixedDates {
        fn read(&self, text: &str) -> DateOutcome {
            let month = DateReading {
                granularity: Granularity::Month,
                from_ms: 100,
                to_ms: 200,
            };
            match text {
                "2022-03" => DateOutcome::Read(month),
                "last week" => DateOutcome::Read(DateReading {
                    granularity: Granularity::Week,
                    ..month
                }),
                "2022-02-30" => DateOutcome::Invalid("No such day".into()),
                _ => DateOutcome::Unread,
            }
        }
    }

    #[test]
    fn empty_and_blank_text_has_no_blocks() {
        assert_eq!(parse_search_text("").blocks, vec![]);
        assert_eq!(parse_search_text("  ,  , ").blocks, vec![]);
        assert_eq!(parse_search_text("").rest, "");
    }

    #[test]
    fn single_word_is_a_text_block() {
        assert_eq!(blocks_of("sailboat"), vec![Block::word("sailboat")]);
    }

    #[test]
    fn words_in_one_chunk_form_one_text_block() {
        assert_eq!(
            blocks_of("sailboat   harbor"),
            vec![Block::word("sailboat harbor")]
        );
    }

    #[test]
    fn commas_split_chunks_into_blocks() {
        assert_eq!(
            blocks_of("sailboat, harbor"),
            vec![Block::word("sailboat"), Block::word("harbor")]
        );
    }

    #[test]
    fn plain_words_are_prefix_matching_not_exact() {
        assert!(!only_block("sail").block.exact);
    }

    #[test]
    fn tag_block() {
        assert_eq!(blocks_of("#coast"), vec![Block::tag("coast")]);
    }

    #[test]
    fn tag_keeps_the_spelling_it_was_typed_with() {
        assert_eq!(only_block("#Coast").block.value(), "Coast");
    }

    #[test]
    fn quoted_tag_may_contain_spaces() {
        assert_eq!(blocks_of("#\"two words\""), vec![Block::tag("two words")]);
    }

    #[test]
    fn tag_and_words_in_one_chunk_become_separate_blocks() {
        assert_eq!(
            blocks_of("#coast sailboat harbor"),
            vec![Block::tag("coast"), Block::word("sailboat harbor")]
        );
    }

    #[test]
    fn words_around_a_tag_still_join_into_one_text_block() {
        assert_eq!(
            blocks_of("sailboat #coast harbor"),
            vec![Block::word("sailboat harbor"), Block::tag("coast")]
        );
    }

    #[test]
    fn old_color_and_namespace_forms_are_ordinary_tags() {
        assert_eq!(
            blocks_of("#red, #ff00aa, #auto:sky, #sys:pinned"),
            vec![
                Block::tag("red"),
                Block::tag("ff00aa"),
                Block::tag("auto:sky"),
                Block::tag("sys:pinned"),
            ]
        );
    }

    #[test]
    fn rgb_call_is_plain_text() {
        assert_eq!(blocks_of("rgb(1 2 3)"), vec![Block::word("rgb(1 2 3)")]);
    }

    #[test]
    fn type_block_with_canonical_name() {
        let parsed = only_block("type:image");
        assert_eq!(parsed.block, Block::type_filter(TypeName::Image));
        assert_eq!(parsed.reading, Some(Reading::Canonical("image".into())));
        assert_eq!(parsed.error, None);
    }

    #[test]
    fn type_alias_is_stored_canonically() {
        let parsed = only_block("type:photo");
        assert_eq!(parsed.block.value(), "image");
        assert_eq!(text_of(&parsed.block), "type:image");
    }

    #[test]
    fn type_keyword_ignores_case() {
        assert_eq!(only_block("Type:PDF").block.value(), "pdf");
    }

    #[test]
    fn unknown_type_keeps_the_block_and_reports_the_error() {
        let parsed = only_block("type:banana");
        assert_eq!(parsed.block.kind, BlockKind::Type);
        assert_eq!(parsed.block.value(), "banana");
        assert_eq!(parsed.reading, None);
        assert_eq!(parsed.error.as_deref(), Some("Unknown type filter: banana"));
    }

    #[test]
    fn has_block_and_alias() {
        assert_eq!(
            blocks_of("has:open-tasks"),
            vec![Block::has(HasName::OpenTasks)]
        );
        assert_eq!(
            blocks_of("has:recurring"),
            vec![Block::has(HasName::Repeat)]
        );
    }

    #[test]
    fn unknown_has_reports_the_error() {
        let parsed = only_block("has:wings");
        assert_eq!(parsed.block.kind, BlockKind::Has);
        assert_eq!(parsed.error.as_deref(), Some("Unknown has filter: wings"));
    }

    #[test]
    fn dash_negates_each_kind() {
        assert_eq!(blocks_of("-#coast"), vec![Block::tag("coast").negate()]);
        assert_eq!(
            blocks_of("-type:video"),
            vec![Block::type_filter(TypeName::Video).negate()]
        );
        assert_eq!(
            blocks_of("-has:repeat"),
            vec![Block::has(HasName::Repeat).negate()]
        );
        assert_eq!(blocks_of("-@2022"), vec![Block::date("2022").negate()]);
        assert_eq!(blocks_of("-fog"), vec![Block::word("fog").negate()]);
    }

    #[test]
    fn not_prefix_is_the_same_as_a_dash() {
        assert_eq!(blocks_of("not:#coast"), blocks_of("-#coast"));
        assert_eq!(blocks_of("NOT:type:image"), blocks_of("-type:image"));
        assert_eq!(blocks_of("not:fog"), blocks_of("-fog"));
    }

    #[test]
    fn not_keyword_before_a_space_negates_the_next_word() {
        assert_eq!(blocks_of("not: #coast"), vec![Block::tag("coast").negate()]);
    }

    #[test]
    fn negated_words_are_separate_blocks() {
        assert_eq!(
            blocks_of("sailboat -fog -rain harbor"),
            vec![
                Block::word("sailboat harbor"),
                Block::word("fog").negate(),
                Block::word("rain").negate(),
            ]
        );
    }

    #[test]
    fn dash_inside_a_word_is_kept() {
        assert_eq!(blocks_of("well-known"), vec![Block::word("well-known")]);
    }

    #[test]
    fn quoted_text_is_one_exact_block() {
        let parsed = only_block("\"literal phrase\"");
        assert_eq!(parsed.block, Block::phrase("literal phrase"));
        assert!(parsed.block.exact);
    }

    #[test]
    fn quoted_single_word_is_exact_too() {
        assert_eq!(blocks_of("\"sail\""), vec![Block::phrase("sail")]);
    }

    #[test]
    fn quoted_comma_does_not_split() {
        assert_eq!(blocks_of("\"a, b\""), vec![Block::phrase("a, b")]);
    }

    #[test]
    fn negated_phrase_is_exact_and_negated() {
        assert_eq!(
            blocks_of("-\"grey sky\""),
            vec![Block::phrase("grey sky").negate()]
        );
    }

    #[test]
    fn exact_phrase_does_not_merge_with_plain_words() {
        assert_eq!(
            blocks_of("sailboat \"grey sky\" harbor"),
            vec![Block::word("sailboat harbor"), Block::phrase("grey sky")]
        );
    }

    #[test]
    fn unterminated_quote_closes_at_the_end() {
        assert_eq!(blocks_of("\"grey sky"), vec![Block::phrase("grey sky")]);
    }

    #[test]
    fn empty_quotes_produce_nothing() {
        assert_eq!(blocks_of("\"\""), vec![]);
    }

    #[test]
    fn date_block_without_a_reader_has_no_reading() {
        let parsed = only_block("@2022-03");
        assert_eq!(parsed.block, Block::date("2022-03"));
        assert_eq!(parsed.reading, None);
        assert_eq!(parsed.error, None);
    }

    #[test]
    fn date_text_is_lowercased() {
        assert_eq!(only_block("@Yesterday").block.value(), "yesterday");
    }

    #[test]
    fn date_block_takes_its_reading_from_the_reader() {
        let parsed = parse_search_text_with("@2022-03", &FixedDates);
        assert_eq!(
            parsed.blocks[0].reading,
            Some(Reading::Date(DateReading {
                granularity: Granularity::Month,
                from_ms: 100,
                to_ms: 200,
            }))
        );
    }

    #[test]
    fn invalid_date_keeps_the_block_with_the_reader_error() {
        let parsed = parse_search_text_with("@2022-02-30", &FixedDates);
        assert_eq!(parsed.blocks[0].block, Block::date("2022-02-30"));
        assert_eq!(parsed.blocks[0].error.as_deref(), Some("No such day"));
    }

    #[test]
    fn date_swallows_following_words_the_reader_understands() {
        let parsed = parse_search_text_with("@last week sailboat", &FixedDates);
        let blocks: Vec<_> = parsed.blocks.iter().map(|p| p.block.clone()).collect();
        assert_eq!(
            blocks,
            vec![Block::date("last week"), Block::word("sailboat")]
        );
    }

    #[test]
    fn date_leaves_following_words_alone_when_the_reader_does_not_know_them() {
        assert_eq!(
            blocks_of("@last week"),
            vec![Block::date("last"), Block::word("week")]
        );
    }

    #[test]
    fn negated_multi_word_date() {
        let parsed = parse_search_text_with("-@last week", &FixedDates);
        assert_eq!(parsed.blocks.len(), 1);
        assert_eq!(parsed.blocks[0].block, Block::date("last week").negate());
    }

    #[test]
    fn dangling_operators_go_to_rest() {
        for dangling in ["#", "@", "type:", "has:", "-", "-#", "not:", "#\"\""] {
            let parsed = parse_search_text(dangling);
            assert!(parsed.blocks.is_empty(), "{dangling:?}");
            assert_eq!(parsed.rest, dangling);
        }
    }

    #[test]
    fn rest_is_kept_next_to_complete_blocks() {
        let parsed = parse_search_text("#coast, sailboat type:");
        assert_eq!(parsed.blocks.len(), 2);
        assert_eq!(parsed.rest, "type:");
    }

    #[test]
    fn mixed_chunk_in_typed_order() {
        assert_eq!(
            blocks_of("#coast type:photo -has:repeat, @2022, \"sea\""),
            vec![
                Block::tag("coast"),
                Block::type_filter(TypeName::Image),
                Block::has(HasName::Repeat).negate(),
                Block::date("2022"),
                Block::phrase("sea"),
            ]
        );
    }

    #[test]
    fn non_ascii_text_survives() {
        assert_eq!(
            blocks_of("#čaj, Müll"),
            vec![Block::tag("čaj"), Block::word("Müll")]
        );
        assert_eq!(parse_search_text("tý").blocks.len(), 1);
    }

    #[test]
    fn canonical_text_round_trips() {
        let texts = [
            "#coast",
            "#\"two words\"",
            "@2022-03",
            "-@last",
            "@\"last week\"",
            "-@\"last week\"",
            "type:image",
            "-type:file",
            "has:open-tasks",
            "sailboat",
            "sailboat harbor",
            "\"literal phrase\"",
            "-fog",
            "-\"grey sky\"",
            "#coast, @2022, type:video, has:repeat, \"sea\", -fog, harbor",
        ];
        for text in texts {
            let blocks = blocks_of(text);
            assert_eq!(texts_of(&blocks), text, "{text}");
            assert_eq!(blocks_of(&texts_of(&blocks)), blocks, "{text}");
        }
    }

    #[test]
    fn loose_input_is_normalized_by_the_round_trip() {
        let blocks = blocks_of("type:Photo   not:#Coast  sailboat");
        assert_eq!(texts_of(&blocks), "type:image, -#Coast, sailboat");
        assert_eq!(blocks_of(&texts_of(&blocks)), blocks);
    }

    #[test]
    fn block_text_parses_back_to_one_block() {
        let block = Block::phrase("grey sky").negate();
        let parsed = parse_block_text(&text_of(&block), &UnreadDates).unwrap();
        assert_eq!(parsed.block, block);
    }

    #[test]
    fn block_text_rejects_zero_or_many_blocks() {
        assert!(parse_block_text("", &UnreadDates).is_err());
        assert!(parse_block_text("#a, #b", &UnreadDates).is_err());
        assert!(parse_block_text("#a #b", &UnreadDates).is_err());
        assert!(parse_block_text("type:", &UnreadDates).is_err());
    }

    #[test]
    fn parsed_text_serializes_to_the_contract_shape() {
        let json = serde_json::to_value(parse_search_text("type:photo, #coast, type:")).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "blocks": [
                    {
                        "block": { "kind": "type", "values": ["image"], "negated": false, "exact": false },
                        "reading": "image",
                    },
                    {
                        "block": { "kind": "tag", "values": ["coast"], "negated": false, "exact": false },
                        "reading": null,
                    },
                ],
                "rest": "type:",
            })
        );
    }

    #[test]
    fn inner_quote_makes_the_word_literal_instead_of_hiding_a_keyword() {
        for typed in ["t\"ype:x\"", "h\"as:x\"", "n\"ot:x\"", "type\":x"] {
            let parsed = only_block(typed);
            assert_eq!(parsed.block.kind, BlockKind::Text, "{typed}");
            assert!(parsed.block.exact, "{typed}");
            let round = parse_block_text(&text_of(&parsed.block), &UnreadDates).unwrap();
            assert_eq!(round.block, parsed.block, "{typed}");
        }
    }

    #[test]
    fn negated_word_with_an_inner_quote_is_a_negated_phrase() {
        assert_eq!(blocks_of("-a\"b c\""), vec![Block::phrase("ab c").negate()]);
    }

    #[test]
    fn quoted_date_is_unquoted_and_read_as_one_value() {
        let parsed = parse_search_text_with("@\"Last Week\" sailboat", &FixedDates);
        assert_eq!(parsed.blocks[0].block, Block::date("last week"));
        assert!(parsed.blocks[0].reading.is_some());
        assert_eq!(parsed.blocks[1].block, Block::word("sailboat"));
    }

    #[test]
    fn quoted_date_does_not_swallow_following_words() {
        let parsed = parse_search_text_with("@\"last\" week", &FixedDates);
        assert_eq!(parsed.blocks[0].block, Block::date("last"));
        assert_eq!(parsed.blocks[1].block, Block::word("week"));
    }

    #[test]
    fn multi_word_date_round_trips_without_a_date_reader() {
        let block = Block::date("last week");
        let parsed = parse_block_text(&text_of(&block), &UnreadDates).unwrap();
        assert_eq!(parsed.block, block);
    }

    #[test]
    fn constructed_blocks_round_trip_through_canonical_text() {
        let blocks = [
            Block::tag("coast"),
            Block::tag("two words").negate(),
            Block::tag("a,b"),
            Block::tag("#x"),
            Block::tag("-x"),
            Block::tag("not:x").negate(),
            Block::date("2022-03"),
            Block::date("last week").negate(),
            Block::type_filter(TypeName::Image).negate(),
            Block::has(HasName::OpenTasks),
            Block::single(BlockKind::Type, "banana", false),
            Block::single(BlockKind::Has, "two words", false),
            Block::word("sailboat"),
            Block::word("sail boat harbor"),
            Block::word("well-known"),
            Block::word("fog").negate(),
            Block::phrase("light house").negate(),
            Block::phrase("type:image"),
            Block::phrase("-fog"),
            Block::phrase("a, b"),
            Block::phrase("a  b"),
            Block::phrase("#tag"),
        ];
        for block in blocks {
            let text = text_of(&block);
            let parsed = parse_block_text(&text, &UnreadDates).unwrap();
            assert_eq!(parsed.block, block, "{text}");
        }
    }

    #[test]
    fn deserialized_blocks_round_trip_through_canonical_text() {
        let jsons = [
            r#"{"kind":"text","values":["light"],"negated":true,"exact":false}"#,
            r#"{"kind":"text","values":["light house"],"negated":true,"exact":true}"#,
            r#"{"kind":"text","values":["light house"],"negated":false,"exact":false}"#,
            r#"{"kind":"tag","values":["two words"],"negated":false,"exact":false}"#,
            r#"{"kind":"date","values":["last week"],"negated":true,"exact":false}"#,
        ];
        for json in jsons {
            let block: Block = serde_json::from_str(json).unwrap();
            let text = text_of(&block);
            let parsed = parse_block_text(&text, &UnreadDates).unwrap();
            assert_eq!(parsed.block, block, "{json} -> {text}");
        }
    }

    #[test]
    fn every_block_the_parser_makes_is_valid_and_round_trips() {
        let tokens = [
            "a", "fog", "-", "#", "@", "type:", "has:", "not:", "\"", ",", " ", "x\"y", "-@",
            "image", "last", "week", "NOT:", "#\"",
        ];
        let mut checked = 0;
        let mut stack = vec![(String::new(), 0)];
        while let Some((prefix, depth)) = stack.pop() {
            let parsed = parse_search_text_with(&prefix, &FixedDates);
            let blocks: Vec<Block> = parsed.blocks.iter().map(|p| p.block.clone()).collect();
            for block in &blocks {
                assert_eq!(block.validate(), Ok(()), "{prefix:?} -> {block:?}");
                let text = text_of(block);
                let again = parse_block_text(&text, &FixedDates)
                    .unwrap_or_else(|why| panic!("{prefix:?} -> {text:?}: {why}"));
                assert_eq!(&again.block, block, "{prefix:?} -> {text:?}");
            }
            let whole = texts_of(&blocks);
            assert_eq!(blocks_of_with(&whole), blocks, "{prefix:?} -> {whole:?}");
            checked += 1;
            if depth < 4 {
                stack.extend(
                    tokens
                        .iter()
                        .map(|token| (format!("{prefix}{token}"), depth + 1)),
                );
            }
        }
        assert!(checked > 10_000);
    }

    fn blocks_of_with(text: &str) -> Vec<Block> {
        parse_search_text_with(text, &FixedDates)
            .blocks
            .into_iter()
            .map(|parsed| parsed.block)
            .collect()
    }
}
