use crate::media::color::quantize_lab;
use crate::structs::ColorSearchResult;
use sqlx::{Row, SqlitePool};

pub async fn search_by_color(
    pool: &SqlitePool,
    target_lab: &[f32; 3],
    tolerance: i32,
    limit: usize,
) -> Result<Vec<ColorSearchResult>, String> {
    let (l_bin, a_bin, b_bin) = quantize_lab(target_lab);

    let rows = sqlx::query(
        r#"SELECT memory_id, SUM(weight) as total_weight, GROUP_CONCAT(DISTINCT hex_color) as hex_colors
        FROM memory_colors
        WHERE lab_l BETWEEN $1 AND $2
          AND lab_a BETWEEN $3 AND $4
          AND lab_b BETWEEN $5 AND $6
        GROUP BY memory_id
        ORDER BY total_weight DESC
        LIMIT $7"#,
    )
    .bind(l_bin - tolerance)
    .bind(l_bin + tolerance)
    .bind(a_bin - tolerance)
    .bind(a_bin + tolerance)
    .bind(b_bin - tolerance)
    .bind(b_bin + tolerance)
    .bind(limit as i64)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Color search failed: {}", e))?;

    Ok(rows
        .iter()
        .map(|row| {
            let memory_id: String = row.get("memory_id");
            let total_weight: f64 = row.get("total_weight");
            let hex_str: String = row.get("hex_colors");
            let hex_colors: Vec<String> = hex_str.split(',').map(|s| s.to_string()).collect();

            ColorSearchResult {
                memory_id,
                total_weight: total_weight as f32,
                hex_colors,
            }
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextTerm {
    pub text: String,
    pub exact: bool,
}

impl TextTerm {
    pub fn word(text: &str) -> Self {
        Self {
            text: text.to_string(),
            exact: false,
        }
    }

    pub fn phrase(text: &str) -> Self {
        Self {
            text: text.to_string(),
            exact: true,
        }
    }
}

pub struct ExactWordSql {
    pub column: &'static str,
    pub order: &'static str,
}

pub fn exact_word_sql(exact_word_match: &Option<String>) -> ExactWordSql {
    if exact_word_match.is_some() {
        ExactWordSql {
            column: "(rowid IN (SELECT rowid FROM memories_fts WHERE memories_fts MATCH ?))",
            order: "ORDER BY exact_word DESC, rank",
        }
    } else {
        ExactWordSql {
            column: "0",
            order: "ORDER BY rank",
        }
    }
}

fn quoted_phrase(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

fn joined_phrases(terms: &[TextTerm], prefix_bare_words: bool) -> Option<String> {
    let phrases: Vec<String> = terms
        .iter()
        .filter(|term| !term.text.trim().is_empty())
        .map(|term| {
            let phrase = quoted_phrase(&term.text);
            if prefix_bare_words && !term.exact {
                format!("{phrase}*")
            } else {
                phrase
            }
        })
        .collect();

    if phrases.is_empty() {
        None
    } else {
        Some(phrases.join(" AND "))
    }
}

pub fn fts_match_expression(terms: &[TextTerm]) -> Option<String> {
    joined_phrases(terms, true)
}

pub fn fts_exact_word_expression(terms: &[TextTerm]) -> Option<String> {
    if terms.iter().all(|term| term.exact) {
        return None;
    }
    joined_phrases(terms, false)
}

#[cfg(test)]
mod tests {
    use super::{fts_exact_word_expression, fts_match_expression, TextTerm};

    #[test]
    fn a_bare_word_matches_as_a_prefix() {
        let terms = [TextTerm::word("alar")];
        assert_eq!(fts_match_expression(&terms).as_deref(), Some("\"alar\"*"));
    }

    #[test]
    fn a_quoted_phrase_stays_exact() {
        let terms = [TextTerm::phrase("fire drill")];
        assert_eq!(
            fts_match_expression(&terms).as_deref(),
            Some("\"fire drill\"")
        );
    }

    #[test]
    fn bare_words_and_phrases_mix_in_one_expression() {
        let terms = [TextTerm::word("invoice"), TextTerm::phrase("march 2026")];
        assert_eq!(
            fts_match_expression(&terms).as_deref(),
            Some("\"invoice\"* AND \"march 2026\"")
        );
    }

    #[test]
    fn quotes_inside_a_term_are_escaped() {
        let terms = [TextTerm::word("say\"hi")];
        assert_eq!(
            fts_match_expression(&terms).as_deref(),
            Some("\"say\"\"hi\"*")
        );
    }

    #[test]
    fn blank_terms_make_no_expression() {
        assert_eq!(fts_match_expression(&[]), None);
        assert_eq!(fts_match_expression(&[TextTerm::word("  ")]), None);
    }

    #[test]
    fn the_exact_word_expression_drops_every_prefix_star() {
        let terms = [TextTerm::word("alar"), TextTerm::phrase("fire")];
        assert_eq!(
            fts_exact_word_expression(&terms).as_deref(),
            Some("\"alar\" AND \"fire\"")
        );
    }

    #[test]
    fn a_query_of_only_phrases_has_no_separate_exact_expression() {
        assert_eq!(
            fts_exact_word_expression(&[TextTerm::phrase("alarm")]),
            None
        );
    }
}
