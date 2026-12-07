use crate::search::blocks::{Block, BlockKind};
use crate::search::dates::{parse_date_value, DateParse};
use crate::search::memory_search::PinnedDate;
use chrono::{DateTime, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceQuery {
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub pinned_dates: Vec<PinnedDate>,
}

impl SpaceQuery {
    pub fn pin<Tz: TimeZone>(mut self, now: &DateTime<Tz>) -> Result<Self, String> {
        let mut pinned = BTreeSet::new();
        for date in &self.pinned_dates {
            if self
                .blocks
                .get(date.block_index)
                .is_none_or(|b| b.kind != BlockKind::Date)
                || date.from_ms >= date.to_ms
                || !pinned.insert(date.block_index)
            {
                return Err("Invalid pinned date range".into());
            }
        }
        for (index, block) in self.blocks.iter().enumerate() {
            block.validate()?;
            if block.kind == BlockKind::Date && !pinned.contains(&index) {
                let DateParse::Complete { reading, .. } = parse_date_value(block.value(), now)
                else {
                    return Err(format!("Not a complete date: {}", block.value()));
                };
                self.pinned_dates.push(PinnedDate {
                    block_index: index,
                    from_ms: reading.from_ms,
                    to_ms: reading.to_ms,
                });
            }
        }
        self.pinned_dates.sort_by_key(|date| date.block_index);
        crate::search::memory_search::validate_membership_query(&self.blocks, &self.pinned_dates)?;
        if let Some(color) = &self.color {
            use crate::media::color::{hex_to_rgb, named_color_to_rgb};
            if hex_to_rgb(color)
                .or_else(|| named_color_to_rgb(color))
                .is_none()
            {
                return Err(format!("Invalid color: {color}"));
            }
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedQuery {
    pub automatic: bool,
    pub query: SpaceQuery,
}

impl SavedQuery {
    pub fn new(query: SpaceQuery) -> Self {
        Self {
            automatic: true,
            query,
        }
    }

    pub fn is_automatic(text: &str) -> bool {
        serde_json::from_str::<serde_json::Value>(text)
            .ok()
            .and_then(|value| value.get("automatic").and_then(serde_json::Value::as_bool))
            .unwrap_or(false)
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let saved: Self = serde_json::from_str(text)
            .map_err(|e| format!("Could not read automatic space query: {e}"))?;
        if !saved.automatic {
            return Err("That space is not automatic".into());
        }
        saved.query.clone().pin(&chrono::Local::now())?;
        Ok(saved)
    }

    pub fn encode(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|e| e.to_string())
    }
}
