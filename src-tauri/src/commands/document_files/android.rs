use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::FromRawFd;

use jni::objects::JString;
use serde::Deserialize;
use tauri::Manager;

use crate::android_jni::{load_app_class, with_env};

const DOCUMENT_CLASS: &str = "com.nostuva.app.DocumentFiles";
const EXPORT_PICKER_CLASS: &str = "com.nostuva.app.ProtectedExportPicker";

#[derive(Deserialize)]
pub(crate) struct ExportLocation {
    tree: String,
    pub(crate) name: String,
}

struct ExportPicker(tauri::plugin::PluginHandle<tauri::Wry>);

pub(crate) fn export_picker_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("protected-export-picker")
        .setup(|app, api| {
            let (package, name) = EXPORT_PICKER_CLASS.rsplit_once('.').unwrap();
            let handle = api.register_android_plugin(package, name)?;
            app.manage(ExportPicker(handle));
            Ok(())
        })
        .build()
}

pub(crate) async fn pick_export_folder(
    app: &tauri::AppHandle,
    name: &str,
) -> Result<Option<ExportLocation>, String> {
    #[derive(Deserialize)]
    struct Choice {
        location: Option<ExportLocation>,
    }
    let response: Choice = app
        .state::<ExportPicker>()
        .0
        .run_mobile_plugin_async("pick", serde_json::json!({ "suggestedName": name }))
        .await
        .map_err(|_| "Couldn't open the export picker")?;
    Ok(response.location)
}

pub(crate) fn create_export_document(
    location: &ExportLocation,
    mime: &str,
) -> Result<tauri::Url, String> {
    let json: String = with_env(|env, context| {
        let class = load_app_class(env, context, DOCUMENT_CLASS)?;
        let tree = env.new_string(&location.tree)?;
        let name = env.new_string(&location.name)?;
        let mime = env.new_string(mime)?;
        let value = env.call_static_method(
            class,
            "createExport",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[context.into(), (&tree).into(), (&name).into(), (&mime).into()],
        )?.l()?;
        Ok(env.get_string(&JString::from(value))?.into())
    }).map_err(|_| "Couldn't create the document")?;
    let response: serde_json::Value =
        serde_json::from_str(&json).map_err(|_| "Couldn't create the document")?;
    if response.get("exists").and_then(|value| value.as_bool()) == Some(true) {
        return Err(super::super::save_copy::KEEPS_EXISTING.into());
    }
    let uri = response
        .get("uri")
        .and_then(|value| value.as_str())
        .ok_or("Couldn't create the document")?;
    match tauri::Url::parse(uri) {
        Ok(url) if url.scheme() == "content" => Ok(url),
        _ => {
            let _ = delete_created_document(uri);
            Err("Couldn't create the document".into())
        }
    }
}

#[derive(Deserialize)]
struct Opened {
    fd: i32,
    token: i64,
    offset: u64,
    length: i64,
}

struct Document {
    file: Option<File>,
    token: i64,
}

impl Document {
    fn open(uri: &str, writing: bool) -> Result<(Self, u64, Option<u64>), String> {
        let json: String = with_env(|env, context| {
            let class = load_app_class(env, context, DOCUMENT_CLASS)?;
            let uri = env.new_string(uri)?;
            let value = env
                .call_static_method(
                    class,
                    "open",
                    "(Landroid/content/Context;Ljava/lang/String;Z)Ljava/lang/String;",
                    &[context.into(), (&uri).into(), writing.into()],
                )?
                .l()?;
            Ok(env.get_string(&JString::from(value))?.into())
        })?;
        let value: serde_json::Value =
            serde_json::from_str(&json).map_err(|error| error.to_string())?;
        if let Some(error) = value.get("error").and_then(|v| v.as_str()) {
            return Err(error.into());
        }
        let opened: Opened = serde_json::from_value(value).map_err(|error| error.to_string())?;
        if opened.fd < 0 {
            return Err("The document provider returned an invalid descriptor".into());
        }
        let file = unsafe { File::from_raw_fd(opened.fd) };
        Ok((
            Self {
                file: Some(file),
                token: opened.token,
            },
            opened.offset,
            (opened.length > 0).then_some(opened.length as u64),
        ))
    }

    fn finish(&mut self, successful: bool) -> Result<(), String> {
        drop(self.file.take());
        if self.token == 0 {
            return Ok(());
        }
        let token = std::mem::take(&mut self.token);
        let error: Option<String> = with_env(|env, context| {
            let class = load_app_class(env, context, DOCUMENT_CLASS)?;
            let result = env
                .call_static_method(
                    class,
                    "finish",
                    "(JZ)Ljava/lang/String;",
                    &[token.into(), successful.into()],
                )?
                .l()?;
            if result.is_null() {
                return Ok(None);
            }
            Ok(Some(env.get_string(&JString::from(result))?.into()))
        })?;
        error.map_or(Ok(()), Err)
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        if let Err(error) = self.finish(false) {
            log::warn!("Document handle close failed: {error}");
        }
    }
}

pub(crate) struct DocumentReader {
    document: Document,
    remaining: Option<u64>,
}

impl Read for DocumentReader {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let limit = self
            .remaining
            .map_or(buffer.len(), |n| n.min(buffer.len() as u64) as usize);
        let count = self
            .document
            .file
            .as_mut()
            .unwrap()
            .read(&mut buffer[..limit])?;
        if let Some(remaining) = self.remaining.as_mut() {
            *remaining -= count as u64;
        }
        Ok(count)
    }
}

pub(crate) fn open_reader(uri: &str) -> Result<DocumentReader, String> {
    let (mut document, offset, remaining) = Document::open(uri, false)?;
    let file = document.file.as_mut().unwrap();
    if file.seek(SeekFrom::Start(offset)).is_err() && offset > 0 {
        let skipped = std::io::copy(&mut file.take(offset), &mut std::io::sink())
            .map_err(|error| error.to_string())?;
        if skipped != offset {
            return Err("The selected document is shorter than its declared offset".into());
        }
    }
    Ok(DocumentReader {
        document,
        remaining,
    })
}

pub(crate) fn write_document(
    uri: &str,
    bytes: &[u8],
    guard: &crate::commands::save_copy::ExportGuard,
) -> Result<(), String> {
    let open = || Document::open(uri, true).map(|(document, _, _)| document);
    crate::commands::save_copy::write_while_open(open, bytes, guard)
        .map_err(|stop| stop.message)?
        .finish(true)
}

pub(crate) fn delete_created_document(uri: &str) -> Result<(), String> {
    let deleted = with_env(|env, context| {
        let class = load_app_class(env, context, DOCUMENT_CLASS)?;
        let uri = env.new_string(uri)?;
        env.call_static_method(
            class,
            "deleteCreated",
            "(Landroid/content/Context;Ljava/lang/String;)Z",
            &[context.into(), (&uri).into()],
        )?
        .z()
    })?;
    if deleted {
        Ok(())
    } else {
        Err("Couldn't remove the unfinished document".into())
    }
}

impl Write for Document {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.file.as_mut().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.as_mut().unwrap().flush()
    }
}
