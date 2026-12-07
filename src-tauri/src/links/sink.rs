use std::collections::HashSet;
use std::path::Path;

use sqlx::{Row, SqliteConnection, SqlitePool};

use super::capture::{CaptureCancellation, CaptureRequest, CaptureTarget};
use super::files::{insert, StagedFiles, StoredImage};
use super::images::{PreparedImage, PreparedScreenshot};
use super::model::{LinkDetails, LinkImage, ScreenshotReference};
use super::source::OrdinarySource;

pub(super) struct FetchedPage {
    pub page: crate::link_details::PageDetails,
    pub main_image: Option<PreparedImage>,
    pub icon: Option<PreparedImage>,
}

pub(super) enum Update {
    Fetch(FetchedPage),
    Screenshots(Vec<PreparedScreenshot>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CommitOutcome {
    Committed,
    SourceChanged,
    NotAdmitted,
}

pub(super) async fn commit(
    pool: &SqlitePool,
    directory: &Path,
    request: &CaptureRequest,
    cancellation: &CaptureCancellation,
    expected: &LinkDetails,
    update: Update,
) -> Result<bool, String> {
    Ok(commit_guarded(
        pool,
        directory,
        request,
        cancellation,
        expected,
        update,
        || true,
    )
    .await?
        == CommitOutcome::Committed)
}

pub(super) async fn commit_guarded(
    pool: &SqlitePool,
    directory: &Path,
    request: &CaptureRequest,
    cancellation: &CaptureCancellation,
    expected: &LinkDetails,
    update: Update,
    admitted: impl Fn() -> bool + Send + Sync,
) -> Result<CommitOutcome, String> {
    commit_inner(
        pool,
        directory,
        request,
        cancellation,
        expected,
        update,
        None,
        admitted,
    )
    .await
}

pub(super) async fn commit_prepared(
    pool: &SqlitePool,
    directory: &Path,
    source: &OrdinarySource,
    cancellation: &CaptureCancellation,
    screenshots: Vec<PreparedScreenshot>,
    admitted: impl Fn() -> bool + Send + Sync,
) -> Result<CommitOutcome, String> {
    commit_inner(
        pool,
        directory,
        source.request(),
        cancellation,
        source.expected(),
        Update::Screenshots(screenshots),
        Some(source),
        admitted,
    )
    .await
}

async fn commit_inner(
    pool: &SqlitePool,
    directory: &Path,
    request: &CaptureRequest,
    cancellation: &CaptureCancellation,
    expected: &LinkDetails,
    update: Update,
    prepared: Option<&OrdinarySource>,
    admitted: impl Fn() -> bool + Send + Sync,
) -> Result<CommitOutcome, String> {
    let CaptureTarget::Ordinary { memory_id } = &request.target else {
        return Err("Protected capture cannot enter ordinary storage".to_string());
    };
    if !admitted() {
        return Ok(CommitOutcome::NotAdmitted);
    }
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| error.to_string())?;
    let mut files = StagedFiles::default();
    cancellation.check()?;
    if !admitted() {
        return Ok(CommitOutcome::NotAdmitted);
    }
    let matches_job = match prepared {
        Some(source) => source.matches_job(&mut transaction).await?,
        None => super::store::completion_matches(&mut transaction, request).await?,
    };
    if !matches_job {
        return Ok(CommitOutcome::SourceChanged);
    }
    crate::vault_locks::ensure_memory_open(&mut *transaction, memory_id).await?;
    let enabled: Option<String> = sqlx::query_scalar("SELECT value FROM app_meta WHERE key = $1")
        .bind(super::store::FETCH_ENABLED_KEY)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    if enabled.as_deref() == Some("false") {
        return Ok(CommitOutcome::NotAdmitted);
    }
    let row = sqlx::query("SELECT payload_json, body FROM memories WHERE id = $1")
        .bind(memory_id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    let raw: Option<String> = row.get("payload_json");
    let mut details: LinkDetails = raw
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| "Invalid link details")?
        .unwrap_or_default();
    let previous = details.clone();
    let screenshots = matches!(&update, Update::Screenshots(_));
    let unchanged = baseline_matches(&details, expected, screenshots);
    if !unchanged {
        return Ok(CommitOutcome::SourceChanged);
    }
    if !admitted() {
        return Ok(CommitOutcome::NotAdmitted);
    }
    let queued_baseline = match prepared.filter(|source| !source.job_was_absent()) {
        Some(source) => match source.queued_baseline(&mut transaction).await? {
            Some(baseline) => Some(baseline),
            None => return Ok(CommitOutcome::SourceChanged),
        },
        None => None,
    };
    let first_job = match prepared.filter(|source| source.job_was_absent()) {
        Some(source) => {
            if !source.insert_job(&mut transaction, &details).await? {
                return Ok(CommitOutcome::SourceChanged);
            }
            true
        }
        None => false,
    };
    match update {
        Update::Fetch(fetched) => {
            details.resolved_url = Some(fetched.page.url);
            details.title = fetched.page.title;
            if let Some(title) = fetched.page.original_title {
                details.extra.insert("originalTitle".into(), title.into());
            } else {
                details.extra.remove("originalTitle");
            }
            details.description = fetched.page.description;
            details.readable_text = fetched.page.readable_text;
            details.site = fetched
                .page
                .site
                .map(|kind| serde_json::json!({"kind":kind,"fields":fetched.page.fields}));
            details.main_image = match fetched.main_image {
                Some(image) => {
                    let stored = insert(
                        &mut transaction,
                        directory,
                        &mut files,
                        &image,
                        "Page image",
                    )
                    .await?;
                    attach(&mut transaction, memory_id, &stored, 0).await?;
                    Some(LinkImage {
                        content_hash: stored.content_hash,
                        source_url: fetched.page.main_image_url,
                    })
                }
                None => previous.main_image.clone().filter(|image| {
                    image.source_url.is_some() && image.source_url == fetched.page.main_image_url
                }),
            };
            details.icon = match fetched.icon {
                Some(image) => {
                    let stored =
                        insert(&mut transaction, directory, &mut files, &image, "Site icon")
                            .await?;
                    attach(&mut transaction, memory_id, &stored, 3).await?;
                    Some(LinkImage {
                        content_hash: stored.content_hash,
                        source_url: fetched.page.icon_url,
                    })
                }
                None => previous.icon.clone().filter(|image| {
                    image.source_url.is_some() && image.source_url == fetched.page.icon_url
                }),
            };
            details.fetched_at = Some(chrono::Utc::now().timestamp_millis());
        }
        Update::Screenshots(images) => {
            if images.len() != 2
                || super::model::ScreenshotRole::ALL
                    .iter()
                    .any(|role| images.iter().filter(|image| image.role == *role).count() != 1)
            {
                return Err("Capture requires a complete screenshot pair".to_string());
            }
            details.screenshots.clear();
            for image in images {
                let position = match image.role {
                    super::model::ScreenshotRole::Phone => 1,
                    super::model::ScreenshotRole::Desktop => 2,
                };
                let stored = insert(
                    &mut transaction,
                    directory,
                    &mut files,
                    &image.image,
                    "Page screenshot",
                )
                .await?;
                attach(&mut transaction, memory_id, &stored, position).await?;
                details.screenshots.push(ScreenshotReference {
                    role: image.role,
                    content_hash: stored.content_hash,
                    width: stored.width,
                    height: stored.height,
                });
            }
            details.captured_at = Some(chrono::Utc::now().timestamp_millis());
        }
    }
    detach_removed(
        &mut transaction,
        memory_id,
        &previous,
        &details,
        row.get::<Option<String>, _>("body").as_deref(),
    )
    .await?;
    sqlx::query("UPDATE memories SET payload_json = $2, updated_at = $3 WHERE id = $1")
        .bind(memory_id)
        .bind(serde_json::to_string(&details).map_err(|error| error.to_string())?)
        .bind(chrono::Utc::now().timestamp_millis())
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    clear_derived(&mut transaction, memory_id, screenshots).await?;
    let mut baseline = if screenshots && !first_job {
        queued_baseline.unwrap_or_else(|| expected.clone())
    } else {
        details.clone()
    };
    if screenshots {
        baseline.screenshots = details.screenshots.clone();
        baseline.captured_at = details.captured_at;
    } else {
        baseline.screenshots = expected.screenshots.clone();
        baseline.captured_at = expected.captured_at;
    }
    let query = if screenshots {
        "UPDATE link_capture_jobs SET capture_state = 'ready', expected_details_json = $2, disabled_reason = CASE WHEN fetch_state = 'disabled' THEN disabled_reason ELSE NULL END, last_error = CASE WHEN $3 AND fetch_state = 'disabled' THEN last_error WHEN fetch_state = 'retry' AND (NOT $3 OR capture_state != 'disabled') THEN last_error ELSE NULL END, attempts = CASE WHEN fetch_state = 'retry' OR ($3 AND fetch_state = 'disabled') THEN attempts ELSE 0 END, retry_at = CASE WHEN fetch_state = 'retry' OR ($3 AND fetch_state = 'disabled') THEN retry_at ELSE NULL END WHERE job_id = $1"
    } else {
        "UPDATE link_capture_jobs SET fetch_state = 'ready', expected_details_json = $2, disabled_reason = CASE WHEN capture_state = 'disabled' THEN disabled_reason ELSE NULL END, last_error = CASE WHEN capture_state IN ('retry','disabled') THEN last_error ELSE NULL END, attempts = CASE WHEN capture_state = 'retry' THEN attempts ELSE 0 END, retry_at = CASE WHEN capture_state = 'retry' THEN retry_at ELSE NULL END WHERE job_id = $1"
    };
    let mut completion = sqlx::query(query)
        .bind(&request.job_id)
        .bind(serde_json::to_string(&baseline).map_err(|error| error.to_string())?);
    if screenshots {
        completion = completion.bind(prepared.is_some());
    }
    completion
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    cancellation.check()?;
    if !admitted() {
        return Ok(CommitOutcome::NotAdmitted);
    }
    // Keep blobs when COMMIT's outcome is uncertain; reference-aware garbage collection removes uncommitted files.
    files.committed();
    transaction
        .commit()
        .await
        .map_err(|error| error.to_string())?;
    Ok(CommitOutcome::Committed)
}

async fn attach(
    conn: &mut SqliteConnection,
    memory_id: &str,
    image: &StoredImage,
    position: i32,
) -> Result<(), String> {
    sqlx::query("INSERT INTO memory_attachments(memory_id,attachment_id,position) VALUES($1,$2,$3) ON CONFLICT(memory_id,attachment_id) DO NOTHING")
        .bind(memory_id).bind(&image.attachment_id).bind(position).execute(conn).await.map_err(|error| error.to_string())?;
    Ok(())
}

fn image_hashes(details: &LinkDetails) -> HashSet<&str> {
    details
        .main_image
        .iter()
        .chain(details.icon.iter())
        .map(|image| image.content_hash.as_str())
        .chain(
            details
                .screenshots
                .iter()
                .map(|image| image.content_hash.as_str()),
        )
        .collect()
}

pub(super) async fn detach_removed(
    conn: &mut SqliteConnection,
    memory_id: &str,
    old: &LinkDetails,
    new: &LinkDetails,
    body: Option<&str>,
) -> Result<(), String> {
    let remaining = image_hashes(new);
    for hash in image_hashes(old).difference(&remaining) {
        let id: Option<String> =
            sqlx::query_scalar("SELECT id FROM attachments WHERE content_hash = $1")
                .bind(hash)
                .fetch_optional(&mut *conn)
                .await
                .map_err(|error| error.to_string())?;
        let Some(id) = id else {
            continue;
        };
        if body.is_some_and(|body| body.contains(&id)) {
            continue;
        }
        sqlx::query("DELETE FROM memory_attachments WHERE memory_id = $1 AND attachment_id = $2")
            .bind(memory_id)
            .bind(id)
            .execute(&mut *conn)
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(super) async fn clear_derived(
    conn: &mut SqliteConnection,
    memory_id: &str,
    screenshots: bool,
) -> Result<(), String> {
    sqlx::query("DELETE FROM memory_signals WHERE memory_id = $1 AND (signal_type IN ('embedding','tag_synthesis') OR ($2 AND signal_type = 'ocr'))")
        .bind(memory_id).bind(screenshots).execute(&mut *conn).await.map_err(|error| error.to_string())?;
    sqlx::query(
        "DELETE FROM memory_tags WHERE memory_id = $1 AND added_by = 'auto' AND source = $2",
    )
    .bind(memory_id)
    .bind(crate::media::tags::TAG_SOURCE)
    .execute(conn)
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) fn baseline_matches(
    details: &LinkDetails,
    expected: &LinkDetails,
    screenshots: bool,
) -> bool {
    if screenshots {
        details.screenshots == expected.screenshots && details.captured_at == expected.captured_at
    } else {
        details.resolved_url == expected.resolved_url
            && details.title == expected.title
            && details.description == expected.description
            && details.readable_text == expected.readable_text
            && details.main_image == expected.main_image
            && details.icon == expected.icon
            && details.fetched_at == expected.fetched_at
            && details.site == expected.site
            && details.extra.get("originalTitle") == expected.extra.get("originalTitle")
    }
}
