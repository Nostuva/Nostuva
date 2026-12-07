use std::sync::Arc;
use std::time::Duration;

use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use super::capture::{CaptureAdapter, CaptureCancellation};
use super::media::{self, Promotion};
use super::model::{LinkDetails, LinkDisabledReason};
use super::queue::{PendingJob, Stage};
use super::{images, queue, sink};

mod runtime;
use crate::link_details::PageError;
use runtime::AppRuntime;
pub(super) use runtime::JobRuntime;

pub(super) enum ProcessOutcome {
    Complete,
    Deferred(Option<queue::Deferral>),
}

pub(super) async fn run(
    app: &AppHandle,
    pool: &SqlitePool,
    job: PendingJob,
    adapter: Option<Arc<dyn CaptureAdapter>>,
    cancellation: CaptureCancellation,
) -> Result<ProcessOutcome, String> {
    let fetch = crate::link_details::PageFetchSession::public_only(&job.request.url, &cancellation)
        .map_err(|error| error.to_string())?;
    let runtime = AppRuntime { app, adapter };
    let result = run_with_fetch(&runtime, pool, job, cancellation.clone(), &fetch).await;
    if fetch.finish().await.is_err() {
        if result.is_err() {
            log::warn!("Link producer returned an error before unconfirmed fetch cleanup; capture requires restart");
        }
        cancellation.cleanup_failed();
        return Ok(ProcessOutcome::Deferred(None));
    }
    result
}

pub(super) async fn run_with_fetch(
    runtime: &impl JobRuntime,
    pool: &SqlitePool,
    job: PendingJob,
    cancellation: CaptureCancellation,
    fetch: &crate::link_details::PageFetchSession,
) -> Result<ProcessOutcome, String> {
    if cancellation.is_cancelled() {
        return Ok(ProcessOutcome::Deferred(None));
    }
    let directory = runtime.directory()?;
    if job.fetch {
        let fetched = tokio::select! {
            result = fetch.fetch() => result,
            _ = cancellation.cancelled() => return Ok(ProcessOutcome::Deferred(None)),
        };
        match fetched {
            Ok(crate::link_details::FetchOutcome::PlainLink(
                nostuva_page_details::PlainLinkReason::Media,
            )) => {
                return direct_media(runtime, pool, &job, &directory, &cancellation, fetch).await;
            }
            Ok(crate::link_details::FetchOutcome::PlainLink(reason)) => {
                let reason = match reason {
                    nostuva_page_details::PlainLinkReason::PrivateAddress => {
                        LinkDisabledReason::PrivateAddress
                    }
                    _ => LinkDisabledReason::NonHtml,
                };
                queue::disable(pool, &job.request, None, Some(reason), None).await?;
                return Ok(ProcessOutcome::Complete);
            }
            Ok(crate::link_details::FetchOutcome::Html(page)) => {
                let fetched = match prepare_page(page, &cancellation, fetch).await {
                    Ok(fetched) => fetched,
                    Err(error) => return fetch_failure(pool, &job, &cancellation, &error).await,
                };
                if !sink::commit(
                    pool,
                    &directory,
                    &job.request,
                    &cancellation,
                    &job.expected,
                    sink::Update::Fetch(fetched),
                )
                .await?
                {
                    stale(pool, &job, Some(Stage::Fetch), &cancellation).await?;
                } else {
                    runtime.analysis(pool, &job, false).await?;
                }
                runtime.changed(memory_id(&job));
            }
            Err(error) => match fetch_failure(pool, &job, &cancellation, &error).await? {
                ProcessOutcome::Complete => runtime.changed(memory_id(&job)),
                deferred => return Ok(deferred),
            },
        }
    }
    if cancellation.is_cancelled() {
        return Ok(ProcessOutcome::Deferred(None));
    }
    let Some(supported) = runtime.capture_supported() else {
        return Ok(ProcessOutcome::Complete);
    };
    let Some(job) = queue::reload(pool, &job.request.job_id).await? else {
        return Ok(ProcessOutcome::Complete);
    };
    if !job.capture {
        return Ok(ProcessOutcome::Complete);
    }
    if !supported {
        queue::disable(
            pool,
            &job.request,
            Some(Stage::Capture),
            Some(LinkDisabledReason::UnsupportedPlatform),
            None,
        )
        .await?;
        return Ok(ProcessOutcome::Complete);
    }
    let (url, upgraded_http) =
        super::capture::screenshot_url(&job.request.url, runtime.requires_https())?;
    let request = super::capture::CaptureRequest {
        url,
        ..job.request.clone()
    };
    let policy = super::browser::AutomaticCapturePolicy::new(
        &job.request,
        super::browser::BrowserNetworkScope::PublicOnly,
        None,
    )?;
    let captured = runtime.capture(request, policy, cancellation.clone());
    tokio::pin!(captured);
    let output = tokio::select! {
        result = &mut captured => result,
        _ = tokio::time::sleep(Duration::from_secs(90)) => {
            let interrupted = cancellation.is_cancelled();
            cancellation.cancel();
            let _ = captured.await;
            if !interrupted {
                queue::fail_capture(pool, &job, upgraded_http, "Link capture timed out after native cleanup").await?;
            }
            return Ok(ProcessOutcome::Complete);
        },
    };
    let Some(mut output) = capture_output(pool, &job, &cancellation, upgraded_http, output).await?
    else {
        return deferred_capture(pool, &job, &cancellation).await;
    };
    let needs_rendered =
        job.fetch || job.expected.title.is_none() || job.expected.readable_text.is_empty();
    if needs_rendered {
        if let Some(page) = output.take_rendered_page(upgraded_http) {
            let mut page = tokio::task::spawn_blocking(move || {
                crate::link_details::extract_rendered(&page.url, &page.html)
            })
            .await
            .map_err(|_| "Rendered page parser failed")??;
            merge_missing(&mut page, &job.expected);
            let fetched = match prepare_page(page, &cancellation, fetch).await {
                Ok(fetched) => fetched,
                Err(PageError::Busy) => {
                    return Ok(ProcessOutcome::Deferred(
                        queue::defer(pool, &job, Stage::Capture).await?,
                    ))
                }
                Err(PageError::Cancelled) => return Ok(ProcessOutcome::Deferred(None)),
                Err(error) => return Err(error.to_string()),
            };
            if sink::commit(
                pool,
                &directory,
                &job.request,
                &cancellation,
                &job.expected,
                sink::Update::Fetch(fetched),
            )
            .await?
            {
                runtime.analysis(pool, &job, false).await?;
                runtime.changed(memory_id(&job));
            }
        }
    }
    let screenshots = tokio::task::spawn_blocking(move || {
        output
            .screenshots
            .into_iter()
            .map(images::screenshot)
            .collect::<Result<Vec<_>, _>>()
    })
    .await
    .map_err(|_| "Screenshot preparation failed")??;
    if sink::commit(
        pool,
        &directory,
        &job.request,
        &cancellation,
        &job.expected,
        sink::Update::Screenshots(screenshots),
    )
    .await?
    {
        runtime.analysis(pool, &job, true).await?;
    } else {
        stale(pool, &job, Some(Stage::Capture), &cancellation).await?;
    }
    Ok(ProcessOutcome::Complete)
}

/// A temporary file is deleted when `temp` drops, on every path out of this function.
async fn direct_media(
    runtime: &impl JobRuntime,
    pool: &SqlitePool,
    job: &PendingJob,
    attachments: &std::path::Path,
    cancellation: &CaptureCancellation,
    fetch: &crate::link_details::PageFetchSession,
) -> Result<ProcessOutcome, String> {
    use crate::link_details::DownloadOutcome;
    let temp = media::temp_file(&runtime.download_dir()?)?;
    let mut file = tokio::fs::File::from_std(
        temp.reopen()
            .map_err(|error| format!("Could not open the download file: {error}"))?,
    );
    let downloaded = fetch.download(&mut file, media::MAX_DOWNLOAD_BYTES).await;
    drop(file);
    let reason = match downloaded {
        Err(error) => {
            let outcome = fetch_failure(pool, job, cancellation, &error).await?;
            if matches!(outcome, ProcessOutcome::Complete) {
                runtime.changed(memory_id(job));
            }
            return Ok(outcome);
        }
        Ok(DownloadOutcome::PrivateAddress) => LinkDisabledReason::PrivateAddress,
        Ok(DownloadOutcome::TooLarge) => LinkDisabledReason::TooLarge,
        Ok(DownloadOutcome::Saved(saved)) => {
            let promoted = media::promote(
                pool,
                attachments,
                &job.request,
                cancellation,
                &job.expected,
                temp.path().to_owned(),
                &saved.final_url,
            )
            .await;
            match promoted {
                Ok(Promotion::Promoted { mime_type }) => {
                    runtime.promoted(pool, memory_id(job), mime_type).await?;
                    runtime.changed(memory_id(job));
                    return Ok(ProcessOutcome::Complete);
                }
                Ok(Promotion::NotMedia) => LinkDisabledReason::NonHtml,
                // Both stages: a WebView capture of a file URL is never wanted.
                Ok(Promotion::SourceChanged) => {
                    stale(pool, job, None, cancellation).await?;
                    runtime.changed(memory_id(job));
                    return Ok(ProcessOutcome::Complete);
                }
                Ok(Promotion::NotAdmitted) => return Ok(ProcessOutcome::Deferred(None)),
                Err(_) if cancellation.is_cancelled() => return Ok(ProcessOutcome::Deferred(None)),
                Err(error) => {
                    queue::retry(pool, &job.request, Stage::Fetch, &error).await?;
                    runtime.changed(memory_id(job));
                    return Ok(ProcessOutcome::Complete);
                }
            }
        }
    };
    queue::disable(pool, &job.request, None, Some(reason), None).await?;
    runtime.changed(memory_id(job));
    Ok(ProcessOutcome::Complete)
}

pub(super) async fn fetch_failure(
    pool: &SqlitePool,
    job: &PendingJob,
    cancellation: &CaptureCancellation,
    error: &PageError,
) -> Result<ProcessOutcome, String> {
    if cancellation.is_cancelled() || matches!(error, PageError::Cancelled) {
        return Ok(ProcessOutcome::Deferred(None));
    }
    if matches!(error, PageError::Busy) {
        return Ok(ProcessOutcome::Deferred(
            queue::defer(pool, job, Stage::Fetch).await?,
        ));
    }
    if matches!(error, PageError::CleanupUnconfirmed) {
        cancellation.cleanup_failed();
        return Ok(ProcessOutcome::Deferred(None));
    }
    queue::retry(pool, &job.request, Stage::Fetch, &error.to_string()).await?;
    Ok(ProcessOutcome::Complete)
}

async fn deferred_capture(
    pool: &SqlitePool,
    job: &PendingJob,
    cancellation: &CaptureCancellation,
) -> Result<ProcessOutcome, String> {
    if cancellation.is_deferred() {
        Ok(ProcessOutcome::Deferred(
            queue::defer(pool, job, Stage::Capture).await?,
        ))
    } else if cancellation.is_cancelled() {
        Ok(ProcessOutcome::Deferred(None))
    } else {
        Ok(ProcessOutcome::Complete)
    }
}

pub(super) async fn capture_output(
    pool: &SqlitePool,
    job: &PendingJob,
    cancellation: &CaptureCancellation,
    upgraded_http: bool,
    result: Result<super::capture::CaptureOutput, String>,
) -> Result<Option<super::capture::CaptureOutput>, String> {
    if cancellation.is_cancelled() {
        return Ok(None);
    }
    let output = match result {
        Ok(output) => output,
        Err(error) => {
            queue::fail_capture(pool, job, upgraded_http, &error).await?;
            return Ok(None);
        }
    };
    if let Err(error) = output.validate() {
        queue::fail_capture(pool, job, upgraded_http, &error).await?;
        return Ok(None);
    }
    Ok(Some(output))
}

async fn prepare_page(
    page: crate::link_details::PageDetails,
    cancellation: &CaptureCancellation,
    fetch: &crate::link_details::PageFetchSession,
) -> Result<sink::FetchedPage, PageError> {
    let main_image = page_image(
        &page.url,
        page.main_image_url.as_deref(),
        false,
        cancellation,
        fetch,
    )
    .await?;
    let icon = page_image(
        &page.url,
        page.icon_url.as_deref(),
        true,
        cancellation,
        fetch,
    )
    .await?;
    Ok(sink::FetchedPage {
        page,
        main_image,
        icon,
    })
}

async fn page_image(
    page_url: &str,
    url: Option<&str>,
    icon: bool,
    cancellation: &CaptureCancellation,
    fetch: &crate::link_details::PageFetchSession,
) -> Result<Option<images::PreparedImage>, PageError> {
    cancellation.check().map_err(|_| PageError::Cancelled)?;
    let Some(url) = url else {
        return Ok(None);
    };
    let resource = tokio::select! {
        result = fetch.fetch_image(page_url, url, icon) => result,
        _ = cancellation.cancelled() => return Err(PageError::Cancelled),
    };
    let resource = match resource {
        Ok(resource) => resource,
        Err(error @ (PageError::Busy | PageError::Cancelled | PageError::CleanupUnconfirmed)) => {
            return Err(error)
        }
        Err(_) => return Ok(None),
    };
    let prepared = tokio::task::spawn_blocking(move || images::resource(resource))
        .await
        .map_err(|_| "Page image preparation failed")?;
    Ok(prepared.ok())
}

async fn stale(
    pool: &SqlitePool,
    job: &PendingJob,
    stage: Option<Stage>,
    cancellation: &CaptureCancellation,
) -> Result<(), String> {
    if !cancellation.is_cancelled() && queue::enabled(pool).await? {
        queue::disable(
            pool,
            &job.request,
            stage,
            None,
            Some("Link changed. Capture again to refresh it."),
        )
        .await?;
    }
    Ok(())
}

async fn analysis(
    app: &AppHandle,
    pool: &SqlitePool,
    job: &PendingJob,
    screenshots: bool,
) -> Result<(), String> {
    app.state::<crate::vectors::VectorIndex>()
        .remove_memory(memory_id(job))?;
    if !crate::enrichment::analysis_enabled() {
        return Ok(());
    }
    let settings = crate::enrichment::load_settings(pool).await?;
    if !settings.auto_enrich_on_import {
        return Ok(());
    }
    let mut jobs = vec![crate::structs::JobType::Embedding];
    if screenshots {
        jobs.push(crate::structs::JobType::Ocr);
    }
    jobs.retain(|job| crate::enrichment::producer_enabled(&settings, *job));
    crate::enrichment::create_jobs(pool, memory_id(job), &jobs).await?;
    app.state::<crate::enrichment::background::EnrichmentRunner>()
        .wake();
    Ok(())
}

async fn promoted_analysis(
    app: &AppHandle,
    pool: &SqlitePool,
    memory_id: &str,
    mime_type: &str,
) -> Result<(), String> {
    app.state::<crate::vectors::VectorIndex>()
        .remove_memory(memory_id)?;
    if !crate::enrichment::analysis_enabled() {
        return Ok(());
    }
    let settings = crate::enrichment::load_settings(pool).await?;
    let jobs = crate::enrichment::job_types_for_import(&settings, mime_type, || {
        crate::secrets::openrouter_api_key(app)
            .ok()
            .flatten()
            .is_some()
    });
    if !settings.auto_enrich_on_import || jobs.is_empty() {
        return Ok(());
    }
    crate::enrichment::create_jobs(pool, memory_id, &jobs).await?;
    app.state::<crate::enrichment::background::EnrichmentRunner>()
        .wake();
    Ok(())
}

fn memory_id(job: &PendingJob) -> &str {
    match &job.request.target {
        super::capture::CaptureTarget::Ordinary { memory_id } => memory_id,
        _ => "",
    }
}

fn merge_missing(page: &mut crate::link_details::PageDetails, expected: &LinkDetails) {
    if page.title.is_none() {
        page.title = expected.title.clone();
        page.original_title = expected
            .extra
            .get("originalTitle")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string);
    }
    page.description = page
        .description
        .take()
        .or_else(|| expected.description.clone());
    if page.readable_text.is_empty() {
        page.readable_text = expected.readable_text.clone();
    }
    page.main_image_url = page.main_image_url.take().or_else(|| {
        expected
            .main_image
            .as_ref()
            .and_then(|image| image.source_url.clone())
    });
    page.icon_url = page.icon_url.take().or_else(|| {
        expected
            .icon
            .as_ref()
            .and_then(|image| image.source_url.clone())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendered_fallback_keeps_original_when_it_reuses_trimmed_title() {
        let mut expected = LinkDetails {
            title: Some("Rust".into()),
            ..Default::default()
        };
        expected
            .extra
            .insert("originalTitle".into(), "Rust - Wikipedia".into());
        let mut page = crate::link_details::PageDetails::default();
        merge_missing(&mut page, &expected);
        assert_eq!(page.title.as_deref(), Some("Rust"));
        assert_eq!(page.original_title.as_deref(), Some("Rust - Wikipedia"));
        page.title = Some("Different title".into());
        page.original_title = None;
        merge_missing(&mut page, &expected);
        assert!(page.original_title.is_none());
    }
}

#[cfg(test)]
#[path = "process/fallback_tests.rs"]
mod fallback_tests;
