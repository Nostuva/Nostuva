use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::links::browser::AutomaticCapturePolicy;
use crate::links::capture::{CaptureOutput, CaptureRequest, CapturedScreenshot};
use crate::links::model::{CreateLinkInput, ScreenshotRole};

struct WorkingCapture {
    directory: PathBuf,
    calls: AtomicUsize,
}

#[async_trait::async_trait]
impl JobRuntime for WorkingCapture {
    fn directory(&self) -> Result<PathBuf, String> {
        Ok(self.directory.clone())
    }
    fn download_dir(&self) -> Result<PathBuf, String> {
        Ok(self.directory.join("downloads"))
    }
    fn capture_supported(&self) -> Option<bool> {
        Some(true)
    }
    fn requires_https(&self) -> bool {
        true
    }
    fn changed(&self, _: &str) {}
    async fn analysis(&self, _: &SqlitePool, _: &PendingJob, _: bool) -> Result<(), String> {
        Ok(())
    }
    async fn promoted(&self, _: &SqlitePool, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    async fn capture(
        &self,
        _: CaptureRequest,
        policy: AutomaticCapturePolicy,
        _: CaptureCancellation,
    ) -> Result<CaptureOutput, String> {
        policy.require_public_disposable()?;
        self.calls.fetch_add(1, Ordering::SeqCst);
        let screenshots = ScreenshotRole::ALL
            .into_iter()
            .map(|role| {
                let (width, height) = role.css_size();
                let mut png = std::io::Cursor::new(Vec::new());
                image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
                    width,
                    height,
                    image::Rgb([20, 80, 140]),
                ))
                .write_to(&mut png, image::ImageFormat::Png)
                .unwrap();
                CapturedScreenshot {
                    role,
                    bytes: zeroize::Zeroizing::new(png.into_inner()),
                    mime_type: "image/png".into(),
                    width,
                    height,
                }
            })
            .collect();
        Ok(CaptureOutput {
            screenshots,
            rendered_page: None,
        })
    }
}

#[tokio::test]
async fn ordinary_page_fetch_failure_still_commits_the_native_pair_with_only_one_fetch_retry() {
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let directory = tempfile::tempdir().unwrap();
    let link = super::super::store::create_with_capture_support(
        &pool,
        CreateLinkInput {
            url: "http://example.com/page".into(),
            request_id: None,
            space_id: None,
        },
        true,
    )
    .await
    .unwrap();
    let job = match queue::next(&pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("ready link"),
    };
    let cancellation = CaptureCancellation::default();
    let fetch = crate::link_details::PageFetchSession::public_only(&job.request.url, &cancellation)
        .unwrap();
    fetch.close();
    let runtime = WorkingCapture {
        directory: directory.path().to_owned(),
        calls: AtomicUsize::new(0),
    };
    assert!(matches!(
        run_with_fetch(&runtime, &pool, job, cancellation, &fetch)
            .await
            .unwrap(),
        ProcessOutcome::Complete
    ));
    fetch.finish().await.unwrap();
    assert_eq!(runtime.calls.load(Ordering::SeqCst), 1);
    let current = super::super::store::get(&pool, &link.memory_id)
        .await
        .unwrap();
    assert_eq!(current.details.screenshots.len(), 2);
    let job = current.job.unwrap();
    assert_eq!(job.fetch_state, super::super::model::LinkJobState::Retry);
    assert_eq!(job.capture_state, super::super::model::LinkJobState::Ready);
    assert_eq!(job.attempts, 1);
    assert!(job.retry_at.is_some());
    assert!(job.disabled_reason.is_none());
}
