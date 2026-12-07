use base64::Engine;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::ipc::{InvokeBody, Request};
use tauri::AppHandle;
#[cfg(target_os = "linux")]
use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_fs::{FsExt, OpenOptions};

#[derive(Serialize)]
pub struct SavedCopy {
    pub name: Option<String>,
    pub bytes: u64,
}

fn percent_decode(text: &str) -> String {
    let raw = text.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let pair = raw.get(i + 1..i + 3).and_then(|hex| {
            std::str::from_utf8(hex)
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        });
        match (raw[i], pair) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn suggested_name(request: &Request<'_>) -> String {
    let encoded = request
        .headers()
        .get("x-file-name")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("export");
    let name = percent_decode(encoded);
    let name = name.rsplit(['/', '\\']).next().unwrap_or("export").trim();
    if name.is_empty() {
        "export".into()
    } else {
        name.into()
    }
}

pub(crate) enum ExportGuard {
    Plain,
    Sealed(Box<dyn Fn() -> bool + Send + Sync>),
}

impl ExportGuard {
    fn still_open(&self) -> bool {
        match self {
            Self::Plain => true,
            Self::Sealed(still_open) => still_open(),
        }
    }
}

const WRITE_CHUNK: usize = 1024 * 1024;
const STOPPED_BY_RELOCK: &str = "The space locked before the copy was saved";
pub(crate) const KEEPS_EXISTING: &str =
    "Choose a new file name. A protected copy never replaces an existing file.";

pub(crate) struct WriteStop {
    pub(crate) opened: bool,
    pub(crate) message: String,
}

impl WriteStop {
    fn before_open(message: impl Into<String>) -> Self {
        Self {
            opened: false,
            message: message.into(),
        }
    }

    fn after_open(message: impl Into<String>) -> Self {
        Self {
            opened: true,
            message: message.into(),
        }
    }
}

pub(crate) fn write_while_open<W: std::io::Write>(
    open: impl FnOnce() -> Result<W, String>,
    bytes: &[u8],
    guard: &ExportGuard,
) -> Result<W, WriteStop> {
    if !guard.still_open() {
        return Err(WriteStop::before_open(STOPPED_BY_RELOCK));
    }
    let mut output = open().map_err(WriteStop::before_open)?;
    for chunk in bytes.chunks(WRITE_CHUNK) {
        if !guard.still_open() {
            return Err(WriteStop::after_open(STOPPED_BY_RELOCK));
        }
        output
            .write_all(chunk)
            .map_err(|error| WriteStop::after_open(error.to_string()))?;
    }
    output
        .flush()
        .map_err(|error| WriteStop::after_open(error.to_string()))?;
    if !guard.still_open() {
        return Err(WriteStop::after_open(STOPPED_BY_RELOCK));
    }
    Ok(output)
}

pub(crate) fn write_new_file(
    path: &std::path::Path,
    bytes: &[u8],
    guard: &ExportGuard,
) -> Result<(), String> {
    let create = || {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::AlreadyExists => KEEPS_EXISTING.to_string(),
                _ => error.to_string(),
            })
    };
    match write_while_open(create, bytes, guard) {
        Ok(_) => Ok(()),
        Err(stop) => {
            if stop.opened {
                let _ = std::fs::remove_file(path);
            }
            Err(stop.message)
        }
    }
}

fn write_and_verify(
    app: &AppHandle,
    target: FilePath,
    bytes: &[u8],
    guard: &ExportGuard,
) -> Result<(), String> {
    let result = write_and_verify_inner(app, target.clone(), bytes, guard);
    match &result {
        Err(error) if matches!(guard, ExportGuard::Sealed(_)) => {
            log::warn!("Protected export failed");
            if error == KEEPS_EXISTING {
                return Err(KEEPS_EXISTING.into());
            }
            return Err("The copy could not be saved".into());
        }
        Err(error) => log::warn!("Export failed target={target:?}: {error}"),
        Ok(()) => {}
    }
    result
}

fn write_target(
    app: &AppHandle,
    target: &FilePath,
    bytes: &[u8],
    guard: &ExportGuard,
) -> Result<(), String> {
    #[cfg(target_os = "android")]
    if let FilePath::Url(uri) = target {
        if uri.scheme() == "content" {
            return super::document_files::write_document(uri.as_str(), bytes, guard);
        }
    }
    if matches!(guard, ExportGuard::Sealed(_)) {
        let path = target
            .clone()
            .into_path()
            .map_err(|error| error.to_string())?;
        return write_new_file(&path, bytes, guard);
    }
    let open = || {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        app.fs()
            .open(target.clone(), options)
            .map_err(|error| error.to_string())
    };
    write_while_open(open, bytes, guard)
        .map(drop)
        .map_err(|stop| stop.message)
}

fn write_and_verify_inner(
    app: &AppHandle,
    target: FilePath,
    bytes: &[u8],
    guard: &ExportGuard,
) -> Result<(), String> {
    write_target(app, &target, bytes, guard)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "android")]
    let mut saved: Box<dyn std::io::Read> = match target {
        FilePath::Url(uri) if uri.scheme() == "content" => {
            Box::new(super::document_files::open_reader(uri.as_str())?)
        }
        target => Box::new(
            app.fs()
                .open(target, options)
                .map_err(|error| error.to_string())?,
        ),
    };
    #[cfg(not(target_os = "android"))]
    let mut saved = app.fs().open(target, options).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = std::io::Read::read(&mut saved, &mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    if hasher.finalize() != Sha256::digest(bytes) {
        return Err("The saved file did not match what was exported".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn save_file_copy(
    app: AppHandle,
    request: Request<'_>,
) -> Result<Option<SavedCopy>, String> {
    let bytes = decode_copy_bytes(request.body(), usize::MAX)?;
    let name = suggested_name(&request);
    let clean = super::media_details::clean_copies(&app)?;
    let mime = super::media_details::file_mime(std::path::Path::new(&name), "");
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        super::media_details::clean_copy(bytes, &mime, clean)
    })
    .await
    .map_err(|error| error.to_string())??;
    save_through_dialog(app, name, bytes).await
}

pub(crate) fn decode_copy_bytes(body: &InvokeBody, limit: usize) -> Result<Vec<u8>, String> {
    const TOO_LARGE: &str = "The file is too large to save a copy";
    match body {
        InvokeBody::Raw(bytes) if bytes.len() <= limit => Ok(bytes.clone()),
        InvokeBody::Raw(_) => Err(TOO_LARGE.into()),
        InvokeBody::Json(serde_json::Value::Array(values)) if values.len() <= limit => values
            .iter()
            .map(|value| {
                value
                    .as_u64()
                    .and_then(|value| u8::try_from(value).ok())
                    .ok_or_else(|| "The file contents were not valid".to_owned())
            })
            .collect(),
        InvokeBody::Json(serde_json::Value::Array(_)) => Err(TOO_LARGE.into()),
        InvokeBody::Json(value) => {
            let encoded = value
                .get("bytesBase64")
                .and_then(|encoded| encoded.as_str())
                .ok_or("The file contents were not sent")?;
            if encoded.len() > limit.div_ceil(3).saturating_mul(4) {
                return Err(TOO_LARGE.into());
            }
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|_| "The file contents were not valid")?;
            if bytes.len() > limit {
                return Err(TOO_LARGE.into());
            }
            Ok(bytes)
        }
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn first_existing_directory(
    candidates: impl IntoIterator<Item = Option<std::path::PathBuf>>,
) -> Option<std::path::PathBuf> {
    candidates.into_iter().flatten().find(|path| path.is_dir())
}

// Without a start folder the GTK dialog opens in the AppImage's read-only mount.
#[cfg(target_os = "linux")]
fn save_dialog_directory(app: &AppHandle) -> Option<std::path::PathBuf> {
    first_existing_directory([app.path().download_dir().ok(), app.path().home_dir().ok()])
}

pub(crate) const MAX_STORED_COPY_BYTES: u64 = 512 * 1024 * 1024;

pub(crate) enum PickedTarget {
    File(FilePath),
    #[cfg(target_os = "android")]
    Folder(super::document_files::ExportLocation),
}

#[cfg(any(test, target_os = "android"))]
struct CreatedDocument {
    path: FilePath,
    discard: Option<fn(&FilePath)>,
}

#[cfg(any(test, target_os = "android"))]
impl Drop for CreatedDocument {
    fn drop(&mut self) {
        if let Some(discard) = self.discard.take() {
            discard(&self.path);
        }
    }
}

#[cfg(any(test, target_os = "android"))]
fn write_created_document<T>(
    guard: &ExportGuard,
    create: impl FnOnce() -> Result<FilePath, String>,
    discard: fn(&FilePath),
    write: impl FnOnce(&FilePath) -> Result<T, String>,
) -> Result<T, String> {
    if !guard.still_open() {
        return Err(STOPPED_BY_RELOCK.into());
    }
    let mut created = CreatedDocument {
        path: create()?,
        discard: Some(discard),
    };
    let result = write(&created.path)?;
    if !guard.still_open() {
        return Err(STOPPED_BY_RELOCK.into());
    }
    created.discard = None;
    Ok(result)
}

#[cfg(target_os = "android")]
fn discard_created_document(path: &FilePath) {
    if let FilePath::Url(uri) = path {
        if super::document_files::delete_created_document(uri.as_str()).is_err() {
            log::warn!("Could not remove an unfinished export document");
        }
    }
}

fn copy_name(original_name: Option<&str>, stored: &std::path::Path) -> String {
    original_name
        .and_then(|name| std::path::Path::new(name).file_name())
        .or_else(|| stored.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "export".into())
}

#[tauri::command]
pub async fn attachments_save_copy(
    app: AppHandle,
    attachment_id: String,
    suggested_name: Option<String>,
) -> Result<Option<SavedCopy>, String> {
    let (name, _, bytes) =
        prepare_attachment_copy(&app, &attachment_id, suggested_name.as_deref()).await?;
    save_through_dialog(app, name, bytes).await
}

pub(super) async fn prepare_attachment_copy(
    app: &AppHandle,
    attachment_id: &str,
    suggested_name: Option<&str>,
) -> Result<(String, String, Vec<u8>), String> {
    if attachment_id.is_empty() || !attachment_id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid attachment ID".to_string());
    }
    let (stored, mime) = crate::commands::ingest::get_attachment_info(app, attachment_id).await?;
    let original = crate::commands::attachments::original_name(app, attachment_id).await?;
    let mut name =
        std::path::PathBuf::from(copy_name(suggested_name.or(original.as_deref()), &stored));
    if name.extension().is_none() {
        if let Some(extension) = stored.extension() {
            name.set_extension(extension);
        }
    }
    let mime = super::media_details::file_mime(&name, &mime);
    let name = super::attachments::openable_name(name.as_os_str())
        .to_string_lossy()
        .into_owned();
    let clean = super::media_details::clean_copies(app)?;
    let mime_for_copy = mime.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let bytes = super::media_details::read_original(&stored)?;
        super::media_details::clean_copy(bytes, &mime_for_copy, clean)
    })
    .await
    .map_err(|error| error.to_string())??;
    Ok((name, mime, bytes))
}

pub(crate) async fn save_through_dialog(
    app: AppHandle,
    name: String,
    bytes: impl AsRef<[u8]> + Send + 'static,
) -> Result<Option<SavedCopy>, String> {
    let Some(target) = pick_target(&app, &name).await? else {
        return Ok(None);
    };
    write_picked(app, target, bytes, ExportGuard::Plain)
        .await
        .map(Some)
}

pub(crate) async fn pick_protected_target(
    app: &AppHandle,
    name: &str,
) -> Result<Option<PickedTarget>, String> {
    #[cfg(target_os = "linux")]
    {
        return super::native_picker::pick_save(app, name, save_dialog_directory(app))
            .await
            .map(|path| path.map(|path| PickedTarget::File(FilePath::Path(path))));
    }
    #[cfg(target_os = "android")]
    {
        return super::document_files::pick_export_folder(app, name)
            .await
            .map(|location| location.map(PickedTarget::Folder));
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    pick_target(app, name).await
}

async fn pick_target(app: &AppHandle, name: &str) -> Result<Option<PickedTarget>, String> {
    let extension = std::path::Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_owned);
    let (send, receive) = tokio::sync::oneshot::channel();
    let mut dialog = crate::commands::dialog_owner::owned_by_main_window(
        app,
        app.dialog().file().set_title("Export").set_file_name(name),
    );
    if let Some(extension) = &extension {
        dialog = dialog.add_filter(extension.to_uppercase(), &[extension.as_str()]);
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(directory) = save_dialog_directory(app) {
            dialog = dialog.set_directory(directory);
        }
    }
    dialog.save_file(move |selected| {
        let _ = send.send(selected.map(PickedTarget::File));
    });
    receive.await.map_err(|e| e.to_string())
}

pub(crate) async fn write_picked(
    app: AppHandle,
    target: PickedTarget,
    bytes: impl AsRef<[u8]> + Send + 'static,
    guard: ExportGuard,
) -> Result<SavedCopy, String> {
    let length = bytes.as_ref().len() as u64;
    let name = tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        match target {
            PickedTarget::File(path) => {
                #[cfg(target_os = "android")]
                if matches!(guard, ExportGuard::Sealed(_)) && matches!(&path, FilePath::Url(_)) {
                    return Err(KEEPS_EXISTING.into());
                }
                let name = match &path {
                    FilePath::Path(path) => path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned()),
                    _ => None,
                };
                write_and_verify(&app, path, bytes.as_ref(), &guard)?;
                Ok(name)
            }
            #[cfg(target_os = "android")]
            PickedTarget::Folder(location) => {
                let mime =
                    super::ingest::mime_type_from_extension(std::path::Path::new(&location.name));
                write_created_document(
                    &guard,
                    || {
                        super::document_files::create_export_document(&location, mime)
                            .map(FilePath::Url)
                    },
                    discard_created_document,
                    |path| write_and_verify(&app, path.clone(), bytes.as_ref(), &guard),
                )?;
                Ok(Some(location.name))
            }
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    log::info!("Saved an exported copy of {length} bytes");
    Ok(SavedCopy {
        name,
        bytes: length,
    })
}

#[cfg(test)]
mod tests {
    use super::percent_decode;

    #[test]
    fn pdf_copy_bytes_decode_for_both_webview_transports() {
        use super::{decode_copy_bytes, InvokeBody};
        let raw = InvokeBody::Raw(vec![1, 2, 255]);
        let json = InvokeBody::Json(serde_json::json!({ "bytesBase64": "AQL/" }));
        let fallback = InvokeBody::Json(serde_json::json!([1, 2, 255]));
        assert_eq!(decode_copy_bytes(&raw, 3).unwrap(), vec![1, 2, 255]);
        assert_eq!(decode_copy_bytes(&json, 3).unwrap(), vec![1, 2, 255]);
        assert_eq!(decode_copy_bytes(&fallback, 3).unwrap(), vec![1, 2, 255]);
        assert!(decode_copy_bytes(&fallback, 2).is_err());
        assert!(decode_copy_bytes(&json, 2).is_err());
        assert!(decode_copy_bytes(&raw, 2).is_err());
        assert!(decode_copy_bytes(&InvokeBody::Json(serde_json::json!({})), 3).is_err());
        assert!(decode_copy_bytes(&InvokeBody::Json(serde_json::json!([256])), 3).is_err());
    }

    fn discard_fixture(path: &super::FilePath) {
        std::fs::remove_file(path.clone().into_path().unwrap()).unwrap();
    }

    #[test]
    fn the_protected_document_writer_keeps_existing_files_on_rejection_and_interruption() {
        use super::{write_created_document, FilePath, KEEPS_EXISTING, STOPPED_BY_RELOCK};
        let dir = tempfile::tempdir().unwrap();
        for original_bytes in [b"".as_slice(), b"existing bytes".as_slice()] {
            let original = dir.path().join("existing.csv");
            std::fs::write(&original, original_bytes).unwrap();
            let rejected = write_created_document(
                &guard_open_for(usize::MAX),
                || {
                    std::fs::File::create_new(&original)
                        .map(|_| FilePath::Path(original.clone()))
                        .map_err(|error| {
                            assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
                            KEEPS_EXISTING.into()
                        })
                },
                discard_fixture,
                |_| -> Result<(), String> { panic!("An existing document reached the writer") },
            );
            assert_eq!(rejected.unwrap_err(), KEEPS_EXISTING);
            let interrupted = write_created_document(
                &guard_open_for(0),
                || panic!("An interrupted picker created a document"),
                discard_fixture,
                |_| -> Result<(), String> { panic!("An interrupted picker opened the writer") },
            );
            assert_eq!(interrupted.unwrap_err(), STOPPED_BY_RELOCK);
            assert_eq!(std::fs::read(&original).unwrap(), original_bytes);
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn a_refusal_or_write_failure_only_discards_the_new_document() {
        use super::{write_created_document, write_while_open, FilePath, STOPPED_BY_RELOCK};
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("existing.csv");
        let created = dir.path().join("new.csv");
        std::fs::write(&original, b"keep this").unwrap();

        let guard = guard_open_for(1);
        let refused = write_created_document(
            &guard,
            || {
                std::fs::write(&created, b"").unwrap();
                Ok(FilePath::Path(created.clone()))
            },
            discard_fixture,
            |_| {
                write_while_open(
                    || -> Result<std::io::Sink, String> {
                        panic!("A relocked copy opened the writer")
                    },
                    b"csv",
                    &guard,
                )
                .map(drop)
                .map_err(|stop| stop.message)
            },
        );
        assert_eq!(refused.unwrap_err(), STOPPED_BY_RELOCK);
        assert!(!created.exists());

        let failed = write_created_document(
            &guard_open_for(usize::MAX),
            || {
                std::fs::write(&created, b"").unwrap();
                Ok(FilePath::Path(created.clone()))
            },
            discard_fixture,
            |_| -> Result<(), String> { Err("The provider refused the write".into()) },
        );
        assert!(failed.is_err());
        assert!(!created.exists());
        assert_eq!(std::fs::read(original).unwrap(), b"keep this");
    }

    #[test]
    fn names_with_spaces_and_unicode_decode() {
        assert_eq!(
            percent_decode("My%20file%20%28annotated%29.pdf"),
            "My file (annotated).pdf"
        );
        assert_eq!(percent_decode("caf%C3%A9.pdf"), "café.pdf");
    }

    #[test]
    fn the_saved_name_is_the_original_name_without_any_folder() {
        use std::path::Path;
        assert_eq!(
            super::copy_name(Some("clip.mkv"), Path::new("/a/b/hash.bin")),
            "clip.mkv"
        );
        assert_eq!(
            super::copy_name(Some("../../evil.mkv"), Path::new("/a/b/hash.bin")),
            "evil.mkv"
        );
        assert_eq!(
            super::copy_name(None, Path::new("/a/b/hash.mkv")),
            "hash.mkv"
        );
        assert_eq!(
            super::copy_name(Some(".."), Path::new("/a/b/hash.mkv")),
            "hash.mkv"
        );
    }

    fn guard_open_for(checks: usize) -> super::ExportGuard {
        let count = std::sync::atomic::AtomicUsize::new(0);
        super::ExportGuard::Sealed(Box::new(move || {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < checks
        }))
    }

    #[test]
    fn a_protected_export_never_touches_a_file_that_was_already_there() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("kept.png");
        std::fs::write(&existing, b"SENTINEL-existing").unwrap();
        let bytes = vec![1u8; 3 << 20];

        for guard in [guard_open_for(0), guard_open_for(usize::MAX)] {
            assert!(super::write_new_file(&existing, &bytes, &guard).is_err());
            assert_eq!(std::fs::read(&existing).unwrap(), b"SENTINEL-existing");
        }
        assert_eq!(
            super::write_new_file(&existing, &bytes, &guard_open_for(usize::MAX)).unwrap_err(),
            super::KEEPS_EXISTING
        );
    }

    #[test]
    fn a_relock_during_or_right_after_the_last_write_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let mid = dir.path().join("mid.png");
        assert!(super::write_new_file(&mid, &vec![2u8; 3 << 20], &guard_open_for(2)).is_err());
        assert!(!mid.exists());

        let last = dir.path().join("last.png");
        assert!(super::write_new_file(&last, b"one chunk", &guard_open_for(2)).is_err());
        assert!(!last.exists());

        let whole = dir.path().join("whole.png");
        super::write_new_file(&whole, b"one chunk", &guard_open_for(usize::MAX)).unwrap();
        assert_eq!(std::fs::read(&whole).unwrap(), b"one chunk");
    }

    #[test]
    fn the_save_dialog_starts_in_downloads_then_home_and_never_in_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let downloads = dir.path().join("Downloads");
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let missing = Some(dir.path().join("nowhere"));

        assert_eq!(
            super::first_existing_directory([Some(downloads.clone()), Some(home.clone())]),
            Some(home.clone())
        );
        std::fs::create_dir_all(&downloads).unwrap();
        assert_eq!(
            super::first_existing_directory([Some(downloads.clone()), Some(home.clone())]),
            Some(downloads)
        );
        assert_eq!(
            super::first_existing_directory([None, missing, Some(home.clone())]),
            Some(home)
        );
        assert_eq!(super::first_existing_directory([None, None]), None);
    }

    #[test]
    fn a_stray_percent_is_kept() {
        assert_eq!(percent_decode("100%.pdf"), "100%.pdf");
        assert_eq!(percent_decode("%zz.pdf"), "%zz.pdf");
    }
}
