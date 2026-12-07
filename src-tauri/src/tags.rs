use unicode_normalization::UnicodeNormalization;

pub mod pool;

pub fn tag_key(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

pub fn normalize_tag_key(input: &str) -> String {
    let mut raw = String::new();
    for ch in input.nfkd() {
        if ('\u{0300}'..='\u{036f}').contains(&ch) {
            continue;
        }

        if ch.is_alphanumeric() {
            raw.extend(ch.to_lowercase());
            continue;
        }

        if ch.is_whitespace() || matches!(ch, '_' | '-' | '/' | '\\' | ':' | '|') {
            raw.push(' ');
            continue;
        }

        raw.push(' ');
    }

    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod pool_tests;
#[cfg(test)]
mod spelling_tests;

#[cfg(test)]
mod tests {
    use super::{normalize_tag_key, tag_key};
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct KeyCase {
        input: String,
        key: String,
    }

    #[test]
    fn tag_keys_match_the_shared_fixtures() {
        let cases: Vec<KeyCase> =
            serde_json::from_str(include_str!("../fixtures/tag-keys.json")).unwrap();
        assert!(cases.len() > 20);
        for case in cases {
            assert_eq!(tag_key(&case.input), case.key, "input {:?}", case.input);
        }
    }

    #[test]
    fn case_variants_share_one_key() {
        assert_eq!(tag_key("Future"), tag_key("FUTURE"));
        assert_eq!(tag_key("Música"), tag_key("mu\u{301}sica"));
        assert_ne!(tag_key("future"), tag_key("fut"));
    }

    #[test]
    fn normalizes_spacing_and_case() {
        assert_eq!(
            normalize_tag_key("  Warm---Glowing__Aesthetic  "),
            "warm glowing aesthetic"
        );
    }

    #[test]
    fn folds_diacritics() {
        assert_eq!(normalize_tag_key("Artemide Dalù"), "artemide dalu");
    }
}
