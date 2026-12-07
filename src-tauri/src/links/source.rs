use sqlx::{SqliteConnection, SqlitePool};

use super::capture::{CaptureRequest, CaptureTarget};
use super::model::LinkDetails;

#[derive(Clone)]
pub(super) struct OrdinarySource {
    request: CaptureRequest,
    expected: LinkDetails,
    job_absent: bool,
}

impl OrdinarySource {
    pub async fn load(pool: &SqlitePool, memory_id: &str) -> Result<Self, String> {
        let mut transaction = pool.begin().await.map_err(|error| error.to_string())?;
        let current = super::store::read(&mut transaction, memory_id).await?;
        super::validation::page_url(&current.source_url)?;
        let job_absent = current.job.is_none();
        // The sole manual producer and refreshed screenshot baseline fence older outputs without changing generations.
        let (job_id, fetch_generation, capture_generation) = match current.job {
            Some(job) => (job.job_id, job.fetch_generation, job.capture_generation),
            None => (
                uuid::Uuid::new_v4().to_string(),
                uuid::Uuid::new_v4().to_string(),
                uuid::Uuid::new_v4().to_string(),
            ),
        };
        transaction
            .commit()
            .await
            .map_err(|error| error.to_string())?;
        Ok(Self {
            request: CaptureRequest {
                job_id,
                target: CaptureTarget::Ordinary {
                    memory_id: memory_id.to_owned(),
                },
                url: current.source_url,
                fetch_generation,
                capture_generation,
            },
            expected: current.details,
            job_absent,
        })
    }

    pub fn request(&self) -> &CaptureRequest {
        &self.request
    }

    pub fn expected(&self) -> &LinkDetails {
        &self.expected
    }

    pub fn job_was_absent(&self) -> bool {
        self.job_absent
    }

    pub async fn queued_baseline(
        &self,
        conn: &mut SqliteConnection,
    ) -> Result<Option<LinkDetails>, String> {
        let raw: Option<String> = sqlx::query_scalar(
            "SELECT expected_details_json FROM link_capture_jobs WHERE job_id=$1",
        )
        .bind(&self.request.job_id)
        .fetch_one(conn)
        .await
        .map_err(|error| error.to_string())?;
        Ok(raw
            .as_deref()
            .and_then(|raw| serde_json::from_str::<Option<LinkDetails>>(raw).ok())
            .map(Option::unwrap_or_default))
    }

    pub async fn matches_job(&self, conn: &mut SqliteConnection) -> Result<bool, String> {
        if !self.job_absent {
            return super::store::completion_matches(conn, &self.request).await;
        }
        let CaptureTarget::Ordinary { memory_id } = &self.request.target else {
            return Err("Prepared ordinary source has an invalid target".into());
        };
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM memories m WHERE m.id = $1 AND m.type = 'link' AND m.deleted_at IS NULL AND m.source_url = $2 AND NOT EXISTS(SELECT 1 FROM link_capture_jobs j WHERE j.memory_id = m.id))")
            .bind(memory_id).bind(&self.request.url).fetch_one(conn).await.map_err(|error| error.to_string())
    }

    pub async fn insert_job(
        &self,
        conn: &mut SqliteConnection,
        details: &LinkDetails,
    ) -> Result<bool, String> {
        if !self.job_absent {
            return Err("Prepared capture already has a bound job".into());
        }
        let CaptureTarget::Ordinary { memory_id } = &self.request.target else {
            return Err("Prepared ordinary source has an invalid target".into());
        };
        let fetch_state = if details.fetched_at.is_some() {
            "ready"
        } else {
            "pending"
        };
        let expected = serde_json::to_string(details).map_err(|error| error.to_string())?;
        let changed = sqlx::query("INSERT INTO link_capture_jobs (memory_id,job_id,fetch_generation,capture_generation,fetch_state,capture_state,source_url,expected_details_json,attempts,retry_at,last_error,disabled_reason) SELECT m.id,$3,$4,$5,$6,'ready',m.source_url,$7,0,NULL,NULL,NULL FROM memories m WHERE m.id=$1 AND m.type='link' AND m.deleted_at IS NULL AND m.source_url=$2 AND NOT EXISTS(SELECT 1 FROM link_capture_jobs j WHERE j.memory_id=m.id)")
            .bind(memory_id).bind(&self.request.url).bind(&self.request.job_id)
            .bind(&self.request.fetch_generation).bind(&self.request.capture_generation)
            .bind(fetch_state).bind(expected).execute(conn).await.map_err(|error| error.to_string())?
            .rows_affected();
        Ok(changed == 1)
    }
}
