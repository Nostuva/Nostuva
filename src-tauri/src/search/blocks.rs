use serde::{Deserialize, Serialize};

pub const PDF_MIME: &str = "application/pdf";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    Tag,
    Date,
    Type,
    Has,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "BlockFields")]
pub struct Block {
    pub kind: BlockKind,
    pub values: Vec<String>,
    pub negated: bool,
    pub exact: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlockFields {
    kind: BlockKind,
    values: Vec<String>,
    negated: bool,
    exact: bool,
}

impl TryFrom<BlockFields> for Block {
    type Error = String;

    fn try_from(fields: BlockFields) -> Result<Self, String> {
        let block = Self {
            kind: fields.kind,
            values: fields.values,
            negated: fields.negated,
            exact: fields.exact,
        };
        block.validate()?;
        Ok(block)
    }
}

impl Block {
    pub fn single(kind: BlockKind, value: &str, exact: bool) -> Self {
        Self {
            kind,
            values: vec![value.to_string()],
            negated: false,
            exact,
        }
    }

    pub fn tag(name: &str) -> Self {
        Self::single(BlockKind::Tag, name, false)
    }

    pub fn date(text: &str) -> Self {
        Self::single(BlockKind::Date, text, false)
    }

    pub fn type_filter(name: TypeName) -> Self {
        Self::single(BlockKind::Type, name.canonical(), false)
    }

    pub fn has(name: HasName) -> Self {
        Self::single(BlockKind::Has, name.canonical(), false)
    }

    pub fn word(text: &str) -> Self {
        Self::single(BlockKind::Text, text, false)
    }

    pub fn phrase(text: &str) -> Self {
        Self::single(BlockKind::Text, text, true)
    }

    pub fn negate(mut self) -> Self {
        self.negated = true;
        self
    }

    pub fn value(&self) -> &str {
        self.values.first().map(String::as_str).unwrap_or("")
    }

    pub fn validate(&self) -> Result<(), String> {
        let [value] = self.values.as_slice() else {
            return Err(format!(
                "A block holds exactly one value, found {}",
                self.values.len()
            ));
        };
        if self.exact && self.kind != BlockKind::Text {
            return Err("Only a text block can be exact".to_string());
        }
        match self.kind {
            BlockKind::Tag => validate_operand(value),
            BlockKind::Date => validate_date(value),
            BlockKind::Type => validate_operand(value).and_then(|()| validate_type(value)),
            BlockKind::Has => validate_operand(value).and_then(|()| validate_has(value)),
            BlockKind::Text if self.exact => validate_phrase(value),
            BlockKind::Text => validate_words(value, self.negated),
        }
    }
}

fn validate_operand(value: &str) -> Result<(), String> {
    if value.is_empty() || value.trim() != value || value.contains('"') {
        return Err(format!(
            "A value must be non-empty, trimmed and free of quotes: {value:?}"
        ));
    }
    Ok(())
}

fn validate_date(value: &str) -> Result<(), String> {
    validate_operand(value)?;
    if normalize_date_text(value) != value {
        return Err(format!(
            "A date value must be lowercase with single spaces: {value:?}"
        ));
    }
    Ok(())
}

fn validate_type(value: &str) -> Result<(), String> {
    match TypeName::parse(value) {
        Some(known) if known.canonical() != value => Err(format!(
            "Type {value:?} must be written as {:?}",
            known.canonical()
        )),
        _ => Ok(()),
    }
}

fn validate_has(value: &str) -> Result<(), String> {
    match HasName::parse(value) {
        Some(known) if known.canonical() != value => Err(format!(
            "Has {value:?} must be written as {:?}",
            known.canonical()
        )),
        _ => Ok(()),
    }
}

fn validate_phrase(value: &str) -> Result<(), String> {
    validate_operand(value)
}

fn validate_words(value: &str, negated: bool) -> Result<(), String> {
    let mut words = value.split(' ');
    if let Some(bad) = words.clone().find(|word| !is_plain_word(word)) {
        return Err(format!(
            "Text would read as something else when written: {bad:?}; quote it to keep it literal"
        ));
    }
    if negated && words.nth(1).is_some() {
        return Err(
            "A negated text block holds one word; negate a quoted phrase for several words"
                .to_string(),
        );
    }
    Ok(())
}

pub(super) fn is_plain_word(word: &str) -> bool {
    !word.is_empty()
        && !word
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c == ',')
        && !word.starts_with(['-', '#', '@'])
        && strip_keyword(word, "not:").is_none()
        && strip_keyword(word, "type:").is_none()
        && strip_keyword(word, "has:").is_none()
}

pub(super) fn strip_keyword<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let head = text.get(..keyword.len())?;
    head.eq_ignore_ascii_case(keyword)
        .then(|| &text[keyword.len()..])
}

pub(super) fn normalize_date_text(text: &str) -> String {
    text.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Granularity {
    Year,
    Month,
    Day,
    Week,
    Range,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateReading {
    pub granularity: Granularity,
    pub from_ms: i64,
    pub to_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Reading {
    Date(DateReading),
    Canonical(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeName {
    Note,
    Link,
    Image,
    Video,
    File,
    Voice,
    Audio,
    Counter,
    Pdf,
}

impl TypeName {
    pub fn parse(word: &str) -> Option<Self> {
        match word.trim().to_lowercase().as_str() {
            "note" | "notes" => Some(Self::Note),
            "link" | "links" | "url" | "website" => Some(Self::Link),
            "image" | "images" | "photo" | "photos" | "picture" | "pictures" => Some(Self::Image),
            "video" | "videos" => Some(Self::Video),
            "file" | "files" | "document" | "documents" | "doc" | "docs" => Some(Self::File),
            "voice" => Some(Self::Voice),
            "audio" => Some(Self::Audio),
            "counter" | "counters" => Some(Self::Counter),
            "pdf" | "pdfs" => Some(Self::Pdf),
            _ => None,
        }
    }

    pub fn canonical(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Link => "link",
            Self::Image => "image",
            Self::Video => "video",
            Self::File => "file",
            Self::Voice => "voice",
            Self::Audio => "audio",
            Self::Counter => "counter",
            Self::Pdf => "pdf",
        }
    }

    pub fn memory_types(self) -> &'static [&'static str] {
        match self {
            Self::Note => &["note"],
            Self::Link => &["link"],
            Self::Image => &["image"],
            Self::Video => &["video"],
            Self::File => &["file", "document"],
            Self::Voice | Self::Audio => &["voice", "audio"],
            Self::Counter => &["counter"],
            Self::Pdf => &[],
        }
    }

    pub fn attachment_mime(self) -> Option<&'static str> {
        (self == Self::Pdf).then_some(PDF_MIME)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HasName {
    Tasks,
    OpenTasks,
    Repeat,
}

impl HasName {
    pub fn parse(word: &str) -> Option<Self> {
        match word.trim().to_lowercase().as_str() {
            "tasks" | "task" | "todos" | "todo" => Some(Self::Tasks),
            "open-tasks" | "open-task" | "open-todos" => Some(Self::OpenTasks),
            "repeat" | "repeats" | "repeating" | "recurring" => Some(Self::Repeat),
            _ => None,
        }
    }

    pub fn canonical(self) -> &'static str {
        match self {
            Self::Tasks => "tasks",
            Self::OpenTasks => "open-tasks",
            Self::Repeat => "repeat",
        }
    }
}

pub fn block_text(block: &Block) -> Result<String, String> {
    block.validate()?;
    let value = block.value();
    let body = match block.kind {
        BlockKind::Tag => format!("#{}", operand_form(value)),
        BlockKind::Date => format!("@{}", operand_form(value)),
        BlockKind::Type => format!("type:{}", operand_form(value)),
        BlockKind::Has => format!("has:{}", operand_form(value)),
        BlockKind::Text if block.exact => format!("\"{value}\""),
        BlockKind::Text => value.to_string(),
    };
    Ok(if block.negated {
        format!("-{body}")
    } else {
        body
    })
}

pub fn blocks_text(blocks: &[Block]) -> Result<String, String> {
    let texts = blocks
        .iter()
        .map(block_text)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(texts.join(", "))
}

fn operand_form(value: &str) -> String {
    let needs_quotes = value.chars().any(|c| c.is_whitespace() || c == ',');
    if needs_quotes {
        format!("\"{value}\"")
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_text(block: &Block) -> String {
        super::block_text(block).unwrap()
    }

    fn blocks_text(blocks: &[Block]) -> String {
        super::blocks_text(blocks).unwrap()
    }

    fn block_from_json(json: &str) -> Result<Block, serde_json::Error> {
        serde_json::from_str(json)
    }

    #[test]
    fn canonical_text_of_each_kind() {
        assert_eq!(block_text(&Block::tag("coast")), "#coast");
        assert_eq!(block_text(&Block::date("2022-03")), "@2022-03");
        assert_eq!(
            block_text(&Block::type_filter(TypeName::Image)),
            "type:image"
        );
        assert_eq!(
            block_text(&Block::has(HasName::OpenTasks)),
            "has:open-tasks"
        );
        assert_eq!(block_text(&Block::word("sailboat")), "sailboat");
        assert_eq!(
            block_text(&Block::phrase("literal phrase")),
            "\"literal phrase\""
        );
    }

    #[test]
    fn negation_is_a_leading_dash() {
        assert_eq!(block_text(&Block::tag("coast").negate()), "-#coast");
        assert_eq!(block_text(&Block::word("fog").negate()), "-fog");
        assert_eq!(block_text(&Block::phrase("a b").negate()), "-\"a b\"");
    }

    #[test]
    fn tag_with_spaces_is_quoted() {
        assert_eq!(block_text(&Block::tag("two words")), "#\"two words\"");
        assert_eq!(block_text(&Block::tag("a,b")), "#\"a,b\"");
    }

    #[test]
    fn blocks_are_joined_by_comma_and_space() {
        let blocks = [Block::tag("coast"), Block::word("sailboat")];
        assert_eq!(blocks_text(&blocks), "#coast, sailboat");
        assert_eq!(blocks_text(&[]), "");
    }

    #[test]
    fn type_aliases_resolve_to_canonical_names() {
        assert_eq!(TypeName::parse("photo"), Some(TypeName::Image));
        assert_eq!(TypeName::parse("Photos"), Some(TypeName::Image));
        assert_eq!(TypeName::parse("document"), Some(TypeName::File));
        assert_eq!(TypeName::parse("PDF"), Some(TypeName::Pdf));
        assert_eq!(TypeName::parse("banana"), None);
    }

    #[test]
    fn file_covers_documents_and_voice_covers_audio() {
        assert_eq!(TypeName::File.memory_types(), ["file", "document"]);
        assert_eq!(TypeName::Voice.memory_types(), ["voice", "audio"]);
        assert_eq!(TypeName::Audio.memory_types(), ["voice", "audio"]);
        assert_eq!(TypeName::Image.memory_types(), ["image"]);
    }

    #[test]
    fn pdf_is_an_attachment_mime_not_a_memory_type() {
        assert!(TypeName::Pdf.memory_types().is_empty());
        assert_eq!(TypeName::Pdf.attachment_mime(), Some("application/pdf"));
        assert_eq!(TypeName::Image.attachment_mime(), None);
    }

    #[test]
    fn has_aliases_resolve_to_canonical_names() {
        assert_eq!(HasName::parse("open-tasks"), Some(HasName::OpenTasks));
        assert_eq!(HasName::parse("Recurring"), Some(HasName::Repeat));
        assert_eq!(HasName::parse("todo"), Some(HasName::Tasks));
        assert_eq!(HasName::parse("nothing"), None);
    }

    #[test]
    fn block_serializes_to_the_contract_shape() {
        let json = serde_json::to_value(Block::tag("coast").negate()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "tag",
                "values": ["coast"],
                "negated": true,
                "exact": false,
            })
        );
    }

    #[test]
    fn block_rejects_unknown_fields_and_kinds() {
        let extra = r#"{"kind":"tag","values":["a"],"negated":false,"exact":false,"x":1}"#;
        assert!(serde_json::from_str::<Block>(extra).is_err());
        let kind = r#"{"kind":"color","values":["a"],"negated":false,"exact":false}"#;
        assert!(serde_json::from_str::<Block>(kind).is_err());
    }

    #[test]
    fn readings_serialize_untagged() {
        let date = Reading::Date(DateReading {
            granularity: Granularity::Month,
            from_ms: 1,
            to_ms: 2,
        });
        assert_eq!(
            serde_json::to_value(date).unwrap(),
            serde_json::json!({ "granularity": "month", "from_ms": 1, "to_ms": 2 })
        );
        assert_eq!(
            serde_json::to_value(Reading::Canonical("image".into())).unwrap(),
            serde_json::json!("image")
        );
    }

    #[test]
    fn block_text_refuses_blocks_that_would_read_back_differently() {
        let negated_phrase_as_words = Block::word("light house").negate();
        assert!(super::block_text(&negated_phrase_as_words).is_err());
        assert!(super::block_text(&Block::word("type:x")).is_err());
        assert!(super::block_text(&Block::word("-fog")).is_err());
        assert!(super::block_text(&Block::word("a,b")).is_err());
        assert!(super::block_text(&Block::word("a  b")).is_err());
        assert!(super::block_text(&Block::word("")).is_err());
        assert!(super::block_text(&Block::phrase("a\"b")).is_err());
        assert!(super::block_text(&Block::tag(" coast")).is_err());
        assert!(super::block_text(&Block::date("Last Week")).is_err());
        assert!(super::block_text(&Block::single(BlockKind::Type, "photo", false)).is_err());
        assert!(super::block_text(&Block::single(BlockKind::Tag, "coast", true)).is_err());
    }

    #[test]
    fn multi_word_dates_and_operands_are_quoted() {
        assert_eq!(block_text(&Block::date("last week")), "@\"last week\"");
        assert_eq!(
            block_text(&Block::date("last week").negate()),
            "-@\"last week\""
        );
        assert_eq!(
            block_text(&Block::single(BlockKind::Type, "a b", false)),
            "type:\"a b\""
        );
    }

    #[test]
    fn negated_phrase_is_written_with_quotes_and_a_negated_word_without() {
        assert_eq!(
            block_text(&Block::phrase("light house").negate()),
            "-\"light house\""
        );
        assert_eq!(block_text(&Block::word("light").negate()), "-light");
    }

    #[test]
    fn deserializing_validates_the_block() {
        let negated_words =
            r#"{"kind":"text","values":["light house"],"negated":true,"exact":false}"#;
        assert!(block_from_json(negated_words).is_err());
        let two_values = r#"{"kind":"tag","values":["a","b"],"negated":false,"exact":false}"#;
        assert!(block_from_json(two_values).is_err());
        let no_values = r#"{"kind":"tag","values":[],"negated":false,"exact":false}"#;
        assert!(block_from_json(no_values).is_err());
        let exact_tag = r#"{"kind":"tag","values":["a"],"negated":false,"exact":true}"#;
        assert!(block_from_json(exact_tag).is_err());
        let alias = r#"{"kind":"type","values":["photo"],"negated":false,"exact":false}"#;
        assert!(block_from_json(alias).is_err());
    }

    #[test]
    fn deserializing_accepts_what_the_serializer_writes() {
        let blocks = [
            Block::tag("two words").negate(),
            Block::date("last week"),
            Block::type_filter(TypeName::Pdf),
            Block::has(HasName::Repeat).negate(),
            Block::word("sail boat"),
            Block::phrase("light house").negate(),
        ];
        for block in blocks {
            let json = serde_json::to_string(&block).unwrap();
            assert_eq!(block_from_json(&json).unwrap(), block, "{json}");
        }
    }
}
