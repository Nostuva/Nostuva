use sqlx::SqlitePool;

use super::input::Snapshot;
use crate::enrichment::persist::{store_auto_tags_on, store_signal_on, AutoTagRecord};
use crate::media::{Signal, SignalType};

pub(super) async fn replace(
    pool: &SqlitePool,
    snapshot: &Snapshot,
    signal_type: SignalType,
    signals: &[Signal],
    auto_tags: Option<&[AutoTagRecord]>,
) -> Result<bool, String> {
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| error.to_string())?;
    let matches = if signal_type == SignalType::OCR {
        snapshot.matches_images(&mut transaction).await?
    } else {
        snapshot.matches(&mut transaction).await?
    };
    if !matches {
        return Ok(false);
    }
    sqlx::query("DELETE FROM memory_signals WHERE memory_id = $1 AND signal_type = $2")
        .bind(&snapshot.memory_id)
        .bind(signal_type.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    if auto_tags.is_some() {
        sqlx::query(
            "DELETE FROM memory_signals WHERE memory_id = $1 AND signal_type = 'tag_synthesis'",
        )
        .bind(&snapshot.memory_id)
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    }
    for signal in signals {
        store_signal_on(&mut transaction, signal).await?;
    }
    if let Some(auto_tags) = auto_tags {
        sqlx::query(
            "DELETE FROM memory_tags WHERE memory_id = $1 AND added_by = 'auto' AND source = $2",
        )
        .bind(&snapshot.memory_id)
        .bind(crate::media::tags::TAG_SOURCE)
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
        store_auto_tags_on(&mut transaction, &snapshot.memory_id, auto_tags).await?;
    }
    transaction
        .commit()
        .await
        .map_err(|error| error.to_string())?;
    Ok(true)
}
