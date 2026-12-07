use sqlx::{Connection, Row, Sqlite, SqliteConnection, SqlitePool, Transaction};

#[cfg(test)]
mod table_cases;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResourceKind {
    Memory,
    Space,
    Tag,
}

impl ResourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ResourceKind::Memory => "memory",
            ResourceKind::Space => "space",
            ResourceKind::Tag => "tag",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "memory" => Some(ResourceKind::Memory),
            "space" => Some(ResourceKind::Space),
            "tag" => Some(ResourceKind::Tag),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ResourceRef {
    pub kind: ResourceKind,
    pub id: String,
}

impl ResourceRef {
    pub fn new(kind: ResourceKind, id: impl Into<String>) -> Self {
        Self {
            kind,
            id: id.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirtyResource {
    pub resource: ResourceRef,
    pub local_revision: i64,
    pub committed_revision: i64,
    pub deleted: bool,
}

pub async fn dirty_resources(pool: &SqlitePool) -> Result<Vec<DirtyResource>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT v.resource_kind, v.resource_id, v.local_revision, v.committed_revision,
                t.resource_id IS NOT NULL AS deleted
         FROM sync_resource_versions v
         LEFT JOIN sync_tombstones t
           ON t.resource_kind = v.resource_kind AND t.resource_id = v.resource_id
         WHERE v.is_dirty = 1
         ORDER BY v.last_changed_at, v.resource_kind, v.resource_id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            let kind = ResourceKind::parse(row.get::<&str, _>("resource_kind"))?;
            Some(DirtyResource {
                resource: ResourceRef::new(kind, row.get::<String, _>("resource_id")),
                local_revision: row.get("local_revision"),
                committed_revision: row.get("committed_revision"),
                deleted: row.get("deleted"),
            })
        })
        .collect())
}

pub async fn mark_committed(
    conn: &mut SqliteConnection,
    resource: &ResourceRef,
    revision: i64,
) -> Result<bool, sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE sync_resource_versions SET committed_revision = $3
         WHERE resource_kind = $1 AND resource_id = $2
           AND $3 > committed_revision AND $3 <= local_revision",
    )
    .bind(resource.kind.as_str())
    .bind(&resource.id)
    .bind(revision)
    .execute(conn)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub struct ReceiveTransaction<'c> {
    tx: Transaction<'c, Sqlite>,
}

async fn guard_resources(
    tx: &mut SqliteConnection,
    applying: &[ResourceRef],
) -> Result<(), sqlx::Error> {
    for resource in applying {
        sqlx::query(
            "INSERT OR IGNORE INTO sync_receive_guard (resource_kind, resource_id) VALUES ($1, $2)",
        )
        .bind(resource.kind.as_str())
        .bind(&resource.id)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

impl ReceiveTransaction<'static> {
    pub async fn begin(pool: &SqlitePool, applying: &[ResourceRef]) -> Result<Self, sqlx::Error> {
        let mut tx = pool.begin().await?;
        guard_resources(&mut tx, applying).await?;
        Ok(Self { tx })
    }
}

impl<'c> ReceiveTransaction<'c> {
    pub async fn begin_immediate_on(
        conn: &'c mut SqliteConnection,
        applying: &[ResourceRef],
    ) -> Result<Self, sqlx::Error> {
        let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
        guard_resources(&mut tx, applying).await?;
        Ok(Self { tx })
    }

    pub fn connection(&mut self) -> &mut SqliteConnection {
        &mut self.tx
    }

    pub async fn commit(mut self) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM sync_receive_guard")
            .execute(&mut *self.tx)
            .await?;
        self.tx.commit().await
    }
}
