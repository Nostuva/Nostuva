use tokenizers::Tokenizer;

pub const MAX_TEXT_TOKENS: usize = 1024;
pub const DOCUMENT_PREFIX: &str = "title: none | text: ";
pub const MAX_MEMORY_CONTENT_TOKENS: usize = 4096;
pub const MAX_MEMORY_TEXT_BATCHES: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TextPriority {
    User,
    PageHeading,
    Recognition,
}

pub struct DocumentInput {
    pub text: String,
    pub priority: TextPriority,
    pub leading_bytes: usize,
}

impl DocumentInput {
    pub fn whole(text: String, priority: TextPriority) -> Self {
        let leading_bytes = text.len();
        Self {
            text,
            priority,
            leading_bytes,
        }
    }
}

struct EncodedDocument {
    ids: Vec<u32>,
    prefix: usize,
    suffix: usize,
    leading: usize,
    priority: TextPriority,
}

impl EncodedDocument {
    fn content_len(&self) -> usize {
        self.ids.len() - self.prefix - self.suffix
    }
}

pub fn plan_documents(
    tokenizer: &Tokenizer,
    documents: &[DocumentInput],
) -> Result<Vec<Vec<Vec<i64>>>, String> {
    let encoded = documents
        .iter()
        .map(|document| {
            if !document.text.is_char_boundary(document.leading_bytes) {
                return Err("Invalid document priority boundary".to_string());
            }
            let encoding = tokenizer
                .encode(format!("{DOCUMENT_PREFIX}{}", document.text), true)
                .map_err(|error| format!("Tokenize error: {error}"))?;
            let prefix = encoding
                .get_offsets()
                .iter()
                .take_while(|(_, end)| *end <= DOCUMENT_PREFIX.len())
                .count();
            let suffix = encoding
                .get_special_tokens_mask()
                .iter()
                .rev()
                .take_while(|mask| **mask != 0)
                .count();
            if prefix + suffix > encoding.get_ids().len() {
                return Err("Invalid document token prefix".to_string());
            }
            let leading = encoding.get_offsets()[prefix..encoding.get_ids().len() - suffix]
                .iter()
                .take_while(|(start, _)| *start < DOCUMENT_PREFIX.len() + document.leading_bytes)
                .count();
            Ok(EncodedDocument {
                ids: encoding.get_ids().to_vec(),
                prefix,
                suffix,
                leading,
                priority: document.priority,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    batch_documents(encoded)
}

fn batch_documents(encoded: Vec<EncodedDocument>) -> Result<Vec<Vec<Vec<i64>>>, String> {
    let total = encoded
        .iter()
        .map(EncodedDocument::content_len)
        .sum::<usize>();
    let mut retained = encoded
        .iter()
        .map(EncodedDocument::content_len)
        .collect::<Vec<_>>();
    if total > MAX_MEMORY_CONTENT_TOKENS {
        retained.fill(0);
        let mut remaining = MAX_MEMORY_CONTENT_TOKENS;
        for priority in [
            TextPriority::User,
            TextPriority::PageHeading,
            TextPriority::Recognition,
        ] {
            for (index, document) in encoded.iter().enumerate() {
                if document.priority != priority {
                    continue;
                }
                let count = document.leading.min(remaining);
                retained[index] = count;
                remaining -= count;
            }
        }
        for (index, document) in encoded.iter().enumerate() {
            let extra = (document.content_len() - retained[index]).min(remaining);
            retained[index] += extra;
            remaining -= extra;
        }
    }
    let mut planned = Vec::new();
    let mut calls = 0;
    for (mut document, keep) in encoded.into_iter().zip(retained) {
        if keep == 0 && document.content_len() != 0 {
            continue;
        }
        if keep != document.content_len() {
            document
                .ids
                .drain(document.prefix + keep..document.ids.len() - document.suffix);
        }
        let batches = bounded_token_batches(&document.ids, document.prefix, document.suffix)?;
        calls += batches.len();
        if calls > MAX_MEMORY_TEXT_BATCHES {
            return Err(
                "Text embedding has too many independent sources for this memory".to_string(),
            );
        }
        planned.push(batches);
    }
    Ok(planned)
}

pub(super) fn bounded_token_batches(
    ids: &[u32],
    prefix: usize,
    suffix: usize,
) -> Result<Vec<Vec<i64>>, String> {
    let overhead = prefix
        .checked_add(suffix)
        .ok_or("Invalid document token prefix")?;
    if overhead >= MAX_TEXT_TOKENS || overhead > ids.len() {
        return Err("Document token prefix cannot fit the model".to_string());
    }
    if ids.len() <= MAX_TEXT_TOKENS {
        return Ok(vec![ids.iter().map(|id| i64::from(*id)).collect()]);
    }
    let mut batches = Vec::new();
    for body in ids[prefix..ids.len() - suffix].chunks(MAX_TEXT_TOKENS - overhead) {
        batches.push(
            ids[..prefix]
                .iter()
                .chain(body)
                .chain(&ids[ids.len() - suffix..])
                .map(|id| i64::from(*id))
                .collect(),
        );
    }
    Ok(batches)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokenizers::{
        models::wordlevel::WordLevel, pre_tokenizers::whitespace::WhitespaceSplit,
        processors::template::TemplateProcessing,
    };

    pub fn tokenizer() -> Tokenizer {
        let vocabulary = [
            "[UNK]",
            "page",
            "user",
            "ocr",
            "heading",
            "description",
            "🌊",
            "終",
            "[BOS]",
            "[EOS]",
            "combined",
        ]
        .into_iter()
        .enumerate()
        .map(|(id, word)| (word.to_string(), id as u32))
        .collect();
        let model = WordLevel::builder()
            .vocab(vocabulary)
            .unk_token("[UNK]".to_string())
            .build()
            .unwrap();
        let mut tokenizer = Tokenizer::new(model);
        tokenizer.with_pre_tokenizer(Some(WhitespaceSplit));
        tokenizer.with_post_processor(Some(
            TemplateProcessing::builder()
                .try_single("[BOS] $A [EOS]")
                .unwrap()
                .special_tokens(vec![("[BOS]", 8), ("[EOS]", 9)])
                .build()
                .unwrap(),
        ));
        tokenizer
    }

    #[test]
    fn a_document_under_the_memory_budget_keeps_every_original_batch_and_special_token() {
        let tokenizer = tokenizer();
        let documents = [
            DocumentInput::whole("user ".repeat(1200), TextPriority::User),
            DocumentInput::whole("ocr 🌊 終".to_string(), TextPriority::Recognition),
        ];
        let planned = plan_documents(&tokenizer, &documents).unwrap();
        let original = documents
            .iter()
            .map(|document| {
                let encoding = tokenizer
                    .encode(format!("{DOCUMENT_PREFIX}{}", document.text), true)
                    .unwrap();
                let prefix = encoding
                    .get_offsets()
                    .iter()
                    .take_while(|(_, end)| *end <= DOCUMENT_PREFIX.len())
                    .count();
                bounded_token_batches(encoding.get_ids(), prefix, 1).unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(planned, original);
    }

    #[test]
    fn the_memory_budget_is_shared_and_keeps_user_heading_and_ocr_before_page_tail() {
        let tokenizer = tokenizer();
        let page = "heading description\n".to_string();
        let documents = [
            DocumentInput::whole("user ".repeat(1000), TextPriority::User),
            DocumentInput {
                leading_bytes: page.len(),
                text: format!("{page}{}", "page ".repeat(10000)),
                priority: TextPriority::PageHeading,
            },
            DocumentInput::whole("ocr ".repeat(1000), TextPriority::Recognition),
        ];
        let planned = plan_documents(&tokenizer, &documents).unwrap();
        let count = |id| {
            planned
                .iter()
                .flatten()
                .flatten()
                .filter(|token| **token == id)
                .count()
        };
        assert_eq!(count(2), 1000);
        assert_eq!(count(3), 1000);
        assert_eq!(count(4), 1);
        assert_eq!(count(5), 1);
        assert_eq!(count(1), MAX_MEMORY_CONTENT_TOKENS - 2002);
        assert!(planned.iter().map(Vec::len).sum::<usize>() <= MAX_MEMORY_TEXT_BATCHES);
    }

    #[test]
    fn a_token_straddling_the_page_heading_boundary_is_reserved_whole() {
        let documents = [
            DocumentInput::whole(
                "user ".repeat(MAX_MEMORY_CONTENT_TOKENS - 1),
                TextPriority::User,
            ),
            DocumentInput {
                text: "combined page".to_string(),
                leading_bytes: 3,
                priority: TextPriority::PageHeading,
            },
            DocumentInput::whole("ocr".to_string(), TextPriority::Recognition),
        ];
        let planned = plan_documents(&tokenizer(), &documents).unwrap();
        let ids = planned
            .iter()
            .flatten()
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(ids.iter().filter(|id| **id == 10).count(), 1);
        assert!(!ids.contains(&1));
        assert!(!ids.contains(&3));
    }

    #[test]
    fn a_priority_boundary_inside_a_unicode_scalar_is_refused() {
        let documents = [DocumentInput {
            text: "🌊".to_string(),
            leading_bytes: 1,
            priority: TextPriority::PageHeading,
        }];
        assert!(plan_documents(&tokenizer(), &documents)
            .unwrap_err()
            .contains("boundary"));
    }

    #[test]
    fn excessive_independent_readings_are_refused_before_any_model_call() {
        let documents = (0..MAX_MEMORY_TEXT_BATCHES + 1)
            .map(|_| DocumentInput::whole("ocr".to_string(), TextPriority::Recognition))
            .collect::<Vec<_>>();
        assert!(plan_documents(&tokenizer(), &documents)
            .unwrap_err()
            .contains("independent"));
    }
}
