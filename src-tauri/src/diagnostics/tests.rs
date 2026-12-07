use super::*;
use std::io::Read;

pub(super) fn header() -> LaunchHeader {
    LaunchHeader {
        version: "0.1.0".into(),
        git_commit: "a".repeat(40),
        channel: "dev".into(),
        os: "linux".into(),
        os_version: "6.8".into(),
        architecture: "x86_64".into(),
        webview: "WebKitGTK".into(),
        webview_version: "2.50.0".into(),
        launch_id: "12345678-1234-4123-8123-123456789012".into(),
    }
}

pub(super) fn state(home: &str) -> Diagnostics {
    Diagnostics {
        header: header(),
        home: home.into(),
        snapshot_lock: Arc::new(Mutex::new(())),
        recorder: Arc::new(Mutex::new(recorder::Recorder::new(std::path::PathBuf::new()))),
        started: std::time::Instant::now(),
    }
}

#[test]
fn every_record_is_one_timestamped_line_with_level_target_and_launch() {
    let time = timestamp();
    assert_eq!(time.len(), 24);
    assert!(time.ends_with('Z'));
    chrono::DateTime::parse_from_rfc3339(&time).unwrap();
    let line = logging::format_line(
        &time,
        log::Level::Error,
        "test",
        &header(),
        "first\nsecond\rthird /home/alice/file",
        "/home/alice",
    );
    assert!(line.starts_with(&format!(
        "{time} [ERROR][test] [launch=12345678] [v=0.1.0] "
    )));
    assert_eq!(line.lines().count(), 1);
    assert!(line.contains("first\\nsecond\\rthird ~/file"));
    assert!(!line.contains("/home/alice"));
}

#[test]
fn multiline_targets_and_large_unicode_messages_cannot_break_log_lines_or_file_limits() {
    let line = logging::format_line(
        &timestamp(),
        log::Level::Info,
        "test\nforged",
        &header(),
        &"界".repeat(100_000),
        "",
    );
    assert_eq!(line.lines().count(), 1);
    assert!(line.contains("[test_forged]"));
    assert!(line.ends_with(" [truncated]"));
    assert!(line.len() < MAX_FILE_BYTES as usize);
}

#[test]
fn launch_header_contains_all_build_and_runtime_fields_without_paths() {
    let value = serde_json::to_value(header()).unwrap();
    let fields = [
        "version",
        "git_commit",
        "channel",
        "os",
        "os_version",
        "architecture",
        "webview",
        "webview_version",
        "launch_id",
    ];
    assert_eq!(value.as_object().unwrap().len(), fields.len());
    for field in fields {
        assert!(!value[field].as_str().unwrap().is_empty());
    }
    uuid::Uuid::parse_str(value["launch_id"].as_str().unwrap()).unwrap();
    assert!(!value.to_string().contains('/'));
}

#[test]
fn retention_never_removes_the_active_log_and_keeps_five_total() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.log"), "current").unwrap();
    for index in 0..8 {
        std::fs::write(
            dir.path()
                .join(format!("app_2026-10-30_12-00-{index:02}.log")),
            index.to_string(),
        )
        .unwrap();
        logging::retain_logs(dir.path()).unwrap();
        assert!(archive::log_files(dir.path()).unwrap().len() <= MAX_FILES);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("app.log")).unwrap(),
            "current"
        );
    }
    assert_eq!(archive::log_files(dir.path()).unwrap().len(), MAX_FILES);
    assert!(!dir.path().join("app_2026-10-30_12-00-03.log").exists());
    assert!(dir.path().join("app_2026-10-30_12-00-04.log").exists());
}

#[test]
fn retention_counts_plugin_collision_backups() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.log"), "current").unwrap();
    for second in 0..3 {
        for suffix in ["log", "log.bak"] {
            std::fs::write(
                dir.path()
                    .join(format!("app_2026-10-30_12-00-{second:02}.{suffix}")),
                "old",
            )
            .unwrap();
        }
    }
    logging::retain_logs(dir.path()).unwrap();
    assert_eq!(archive::log_files(dir.path()).unwrap().len(), MAX_FILES);
}

#[test]
fn archive_contains_only_logs_and_manifest_with_redacted_content_and_exact_sizes() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "app.log",
        "app_2026-10-30_12-00-00.log",
        "app_2026-10-30_12-00-00.log.bak",
    ] {
        std::fs::write(dir.path().join(name), "failure at /home/alice/private\n").unwrap();
    }
    for name in [
        "memories.db",
        "photo.jpg",
        "note.txt",
        "app_notes.log",
        "app_2026-99-99_12-00-00.log",
    ] {
        std::fs::write(dir.path().join(name), "private note sentinel").unwrap();
    }
    std::fs::create_dir(dir.path().join("app_2026-10-30_12-00-01.log")).unwrap();
    let bytes = archive::snapshot(&state("/home/alice"), dir.path()).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), 4);
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
    assert_eq!(manifest["launch"]["launch_id"], header().launch_id);
    chrono::DateTime::parse_from_rfc3339(manifest["generated_at"].as_str().unwrap()).unwrap();
    for file in manifest["files"].as_array().unwrap() {
        let mut text = String::new();
        zip.by_name(file["name"].as_str().unwrap())
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(file["size"].as_u64().unwrap(), text.len() as u64);
        assert_eq!(text, "failure at ~/private\n");
    }
    assert!(zip.by_name("memories.db").is_err());
}

#[cfg(unix)]
#[test]
fn archive_never_follows_a_log_symlink() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("note.txt"), "secret").unwrap();
    std::os::unix::fs::symlink(dir.path().join("note.txt"), dir.path().join("app.log")).unwrap();
    assert!(archive::log_files(dir.path()).unwrap().is_empty());
}

#[test]
fn redaction_covers_windows_paths_and_json_escaped_paths() {
    let text = r#"C:\Users\Alice\private C:/Users/Alice/private C:\\Users\\Alice\\private"#;
    assert_eq!(
        redact_home(text, r"C:\Users\Alice"),
        r"~\private ~/private ~\\private"
    );
    assert_eq!(redact_home("/file", ""), "/file");
    assert_eq!(redact_home("/file", "/"), "/file");
}

#[test]
fn oversized_dumps_do_not_block_diagnostics_or_hide_valid_dumps() {
    let logs = tempfile::tempdir().unwrap();
    let dumps = tempfile::tempdir().unwrap();
    std::fs::write(logs.path().join("app.log"), "app log").unwrap();
    for index in 0..4 {
        std::fs::File::create(dumps.path().join(format!("a-{index}.dmp")))
            .unwrap()
            .set_len(64 * 1024 * 1024 + 1)
            .unwrap();
    }
    std::fs::write(dumps.path().join("z-valid.dmp"), b"local dump").unwrap();
    let bytes = archive::snapshot_with_dumps(&state(""), logs.path(), Some(dumps.path())).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), 3);
    let mut raw = Vec::new();
    zip.by_name("local-crashes/crash-1.dmp")
        .unwrap()
        .read_to_end(&mut raw)
        .unwrap();
    assert_eq!(raw, b"local dump");
    assert!(dumps.path().join("a-0.dmp").exists());
}

#[test]
fn manual_diagnostics_include_local_dumps_with_a_private_memory_warning() {
    let logs = tempfile::tempdir().unwrap();
    let dumps = tempfile::tempdir().unwrap();
    std::fs::write(logs.path().join("app.log"), "app log").unwrap();
    std::fs::write(dumps.path().join("example.dmp"), b"PRIVATE_MEMORY_CANARY").unwrap();
    std::fs::write(dumps.path().join("queue.json"), b"not a dump").unwrap();
    let bytes = archive::snapshot_with_dumps(&state(""), logs.path(), Some(dumps.path())).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), 3);
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
    assert!(manifest["privacy"]
        .as_str()
        .unwrap()
        .contains("private memory"));
    let mut raw = Vec::new();
    zip.by_name("local-crashes/crash-1.dmp")
        .unwrap()
        .read_to_end(&mut raw)
        .unwrap();
    assert_eq!(raw, b"PRIVATE_MEMORY_CANARY");
    assert!(zip.by_name("queue.json").is_err());
}
