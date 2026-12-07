use super::recorder::{ByteRing, Recorder, BUFFER_BYTES, TRACE_DURATION};
use super::*;
use std::time::{Duration, Instant};
use tracing_subscriber::prelude::*;

#[test]
fn byte_ring_retains_whole_utf8_lines_with_exact_fixed_allocation() {
    let mut ring = ByteRing::new(128);
    for index in 0..100_000 {
        ring.push(&format!("界 operation={index}"));
        assert!(ring.len() <= 128);
    }
    let (first, second) = ring.slices();
    let text = String::from_utf8([first, second].concat()).unwrap();
    assert!(text.starts_with("界 operation="));
    assert!(text.ends_with("界 operation=99999\n"));
    assert_eq!(ring.capacity(), 128);
    ring.push(&"x".repeat(200));
    assert_eq!(ring.capacity(), 128);
}

#[test]
fn normal_events_write_nothing_and_failure_captures_preceding_and_ten_seconds_after() {
    let dir = tempfile::tempdir().unwrap();
    let mut recorder = Recorder::new(dir.path().into());
    recorder
        .record("before debug", false, Duration::ZERO)
        .unwrap();
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    recorder
        .record("error", true, Duration::from_secs(1))
        .unwrap();
    recorder
        .record("after trace", false, Duration::from_secs(10))
        .unwrap();
    recorder
        .record("outside", false, Duration::from_secs(11))
        .unwrap();
    let text = std::fs::read_to_string(dir.path().join("flight.log")).unwrap();
    assert!(text.contains("before debug\nerror\nafter trace\n"));
    assert!(!text.contains("outside"));
    assert_eq!(
        recorder.status(Duration::from_secs(11)).capacity_bytes,
        BUFFER_BYTES
    );
}

#[test]
fn repeated_failures_extend_the_window_without_duplicating_the_ring() {
    let dir = tempfile::tempdir().unwrap();
    let mut recorder = Recorder::new(dir.path().into());
    recorder.record("before", false, Duration::ZERO).unwrap();
    recorder
        .record("first", true, Duration::from_secs(1))
        .unwrap();
    recorder
        .record("second", true, Duration::from_secs(5))
        .unwrap();
    recorder
        .record("extended", false, Duration::from_secs(14))
        .unwrap();
    let text = std::fs::read_to_string(dir.path().join("flight.log")).unwrap();
    assert_eq!(text.matches("before").count(), 1);
    assert_eq!(text.matches("first").count(), 1);
    assert_eq!(text.matches("second").count(), 1);
    assert!(text.contains("extended"));
}

#[test]
fn trace_and_failure_files_are_bounded_and_rotated_independently() {
    let dir = tempfile::tempdir().unwrap();
    let mut recorder = Recorder::new(dir.path().into());
    recorder.set_trace(true, Duration::ZERO).unwrap();
    for index in 0..250 {
        recorder
            .record(
                &format!("{index} {}", "x".repeat(65_000)),
                index == 0,
                Duration::from_millis(index),
            )
            .unwrap();
    }
    assert!(recorder.status(Duration::from_secs(1)).buffered_bytes <= BUFFER_BYTES);
    for name in recorder::EXTRA_FILES {
        assert!(std::fs::metadata(dir.path().join(name)).unwrap().len() <= MAX_FILE_BYTES);
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 4);
}

#[test]
fn injected_clock_stops_trace_at_fifteen_minutes_and_restart_never_restores_it() {
    assert_eq!(TRACE_DURATION, Duration::from_secs(900));
    let dir = tempfile::tempdir().unwrap();
    let mut recorder = Recorder::new(dir.path().into());
    assert!(recorder.set_trace(true, Duration::ZERO).unwrap().active);
    recorder
        .record("verbose", false, TRACE_DURATION - Duration::from_millis(1))
        .unwrap();
    recorder.record("too late", false, TRACE_DURATION).unwrap();
    assert!(!recorder.status(TRACE_DURATION).active);
    assert_eq!(recorder.status(TRACE_DURATION).remaining_ms, 0);
    let text = std::fs::read_to_string(dir.path().join("trace.log")).unwrap();
    assert!(text.contains("verbose"));
    assert!(!text.contains("too late"));
    let mut restarted = Recorder::new(dir.path().into());
    assert!(!restarted.status(Duration::ZERO).active);
}

#[cfg(unix)]
#[test]
fn flight_output_and_archive_never_follow_extra_file_symlinks() {
    let logs = tempfile::tempdir().unwrap();
    let private = tempfile::tempdir().unwrap();
    let path = private.path().join("private-note");
    std::fs::write(&path, "private canary").unwrap();
    for name in ["flight.log", "trace.log"] {
        std::os::unix::fs::symlink(&path, logs.path().join(name)).unwrap();
    }
    let mut recorder = Recorder::new(logs.path().into());
    assert!(recorder.set_trace(true, Duration::ZERO).is_err());
    assert!(!recorder.status(Duration::ZERO).active);
    assert!(recorder.record("failure", true, Duration::ZERO).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "private canary");
    let bytes = archive::snapshot(&super::tests::state(""), logs.path()).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), 1);
    assert!(zip.by_name("flight.log").is_err());
    assert!(zip.by_name("trace.log").is_err());
}

pub(super) fn pipeline(
    directory: &std::path::Path,
) -> (impl tracing::Subscriber + Send + Sync, Arc<Mutex<Recorder>>) {
    let recorder = Arc::new(Mutex::new(Recorder::new(directory.into())));
    let layer = super::tracing_layer::FlightLayer {
        inner: Box::new(log::logger()),
        recorder: recorder.clone(),
        snapshot_lock: Arc::new(Mutex::new(())),
        header: super::tests::header(),
        home: "/home/alice".into(),
        started: Instant::now(),
    };
    (tracing_subscriber::registry().with(layer), recorder)
}

fn assert_delayed_budget_warns_once(operation: budgets::Operation) {
    let dir = tempfile::tempdir().unwrap();
    let (subscriber, recorder) = pipeline(dir.path());
    tracing::subscriber::with_default(subscriber, || {
        tracing::event!(name: "preceding work", target: "app_lib::diagnostics::test", tracing::Level::DEBUG, {});
        budgets::record(operation, operation.threshold());
        assert!(!dir.path().join("flight.log").exists());
        budgets::record(operation, operation.threshold() + Duration::from_millis(1));
    });
    let text = std::fs::read_to_string(dir.path().join("flight.log")).unwrap();
    assert!(text.contains("preceding work"));
    assert_eq!(text.matches("performance budget exceeded").count(), 1);
    assert!(text.contains("budget_breach=true"));
    assert!(recorder
        .lock()
        .unwrap()
        .buffered_text()
        .contains("elapsed_us="));
}

#[test]
fn delayed_dashboard_paint_warns_once() {
    assert_delayed_budget_warns_once(budgets::Operation::DashboardPaint);
}

#[test]
fn delayed_search_results_warns_once() {
    assert_delayed_budget_warns_once(budgets::Operation::SearchResults);
}

#[test]
fn delayed_memory_open_warns_once() {
    assert_delayed_budget_warns_once(budgets::Operation::MemoryOpen);
}

#[test]
fn delayed_attachment_range_warns_once() {
    assert_delayed_budget_warns_once(budgets::Operation::AttachmentRange);
}

#[test]
fn legacy_messages_keep_interpolated_diagnostics_without_a_line_suffix() {
    use log::Log;
    let dir = tempfile::tempdir().unwrap();
    let (subscriber, recorder) = pipeline(dir.path());
    recorder
        .lock()
        .unwrap()
        .set_trace(true, Duration::ZERO)
        .unwrap();
    tracing::subscriber::with_default(subscriber, || {
        for (target, message) in [
            (
                "app_lib::commands::settings",
                "Could not read the OpenRouter key: unavailable",
            ),
            (
                "webview",
                "Webview failure message=update check failed stack=at /home/alice/app.ts:12:3",
            ),
            (
                "app_lib::diagnostics::panic",
                "panic message=worker failed location=worker.rs:12:3 thread=worker backtrace=frame",
            ),
        ] {
            super::tracing_layer::LogBridge.log(
                &log::Record::builder()
                    .level(log::Level::Error)
                    .target(target)
                    .module_path(Some(target))
                    .line(Some(32))
                    .args(format_args!("{message}"))
                    .build(),
            );
        }
    });
    let text = recorder.lock().unwrap().buffered_text();
    assert!(text.contains("Could not read the OpenRouter key: unavailable"));
    assert!(text.contains("message=update check failed stack=at ~/app.ts:12:3"));
    assert!(text.contains(
        "panic message=worker failed location=worker.rs:12:3 thread=worker backtrace=frame"
    ));
    assert!(!text.contains("line=32"));
    assert!(!text.contains("/home/alice"));
    for name in ["trace.log", "flight.log"] {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(name)).unwrap(),
            text
        );
    }
}

#[test]
fn structured_title_query_and_filename_are_redacted_before_buffer_files_and_zip() {
    use log::Log;
    let dir = tempfile::tempdir().unwrap();
    let (subscriber, recorder) = pipeline(dir.path());
    recorder
        .lock()
        .unwrap()
        .set_trace(true, Duration::ZERO)
        .unwrap();
    let canary = "CANARY_TITLE_QUERY_FILENAME_a91f";
    tracing::subscriber::with_default(subscriber, || {
        tracing::event!(name: "memory detail", target: "app_lib::diagnostics::test", tracing::Level::DEBUG, title = canary, query = ?canary, filename = %canary);
        super::tracing_layer::LogBridge.log(
            &log::Record::builder()
                .level(log::Level::Debug)
                .target("app_lib::ingest")
                .module_path(Some("app_lib::ingest"))
                .args(format_args!("created attachment bytes={}", 1024))
                .build(),
        );
        tracing::event!(name: "forced error", target: "app_lib::diagnostics::test", tracing::Level::ERROR, error = canary);
    });
    assert!(!recorder.lock().unwrap().buffered_text().contains(canary));
    let state = super::tests::state("");
    let bytes = archive::snapshot(&state, dir.path()).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
    for name in ["flight.log", "trace.log"] {
        let raw = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert!(!raw.contains(canary));
        assert!(raw.contains("[redacted]"));
        let mut text = String::new();
        use std::io::Read;
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(!text.contains(canary));
        assert!(manifest["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file["name"] == name && file["size"].as_u64() == Some(text.len() as u64)));
    }
}
