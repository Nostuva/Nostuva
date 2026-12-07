use tauri::AppHandle;

#[tauri::command]
pub async fn attachments_share(app: AppHandle, attachment_id: String) -> Result<(), String> {
    #[cfg(any(target_os = "android", target_os = "ios", target_os = "macos"))]
    {
        use super::save_copy::prepare_attachment_copy;
        use tauri::Manager;

        let (name, mime, bytes) = prepare_attachment_copy(&app, &attachment_id, None).await?;
        let root = app
            .path()
            .app_cache_dir()
            .map_err(|error| error.to_string())?
            .join("shared-attachments");
        let folder = root.join(uuid::Uuid::new_v4().simple().to_string());
        let path = folder.join(name);
        let destination = path.clone();
        let folder_for_write = folder.clone();
        let prepared = tauri::async_runtime::spawn_blocking(move || {
            prune(&root);
            std::fs::create_dir_all(&folder_for_write)
                .and_then(|()| std::fs::write(destination, bytes))
        })
        .await
        .map_err(|error| error.to_string())?;
        if let Err(error) = prepared {
            let _ = std::fs::remove_dir_all(folder);
            return Err(format!("Couldn't prepare the file for sharing: {error}"));
        }
        #[cfg(target_os = "android")]
        let result = android_share(&path, &mime);
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        let result = {
            let _ = mime;
            apple_share(&app, &path).await
        };
        if result.is_err() {
            let _ = std::fs::remove_dir_all(folder);
        }
        result
    }
    #[cfg(not(any(target_os = "android", target_os = "ios", target_os = "macos")))]
    {
        let _ = (app, attachment_id);
        Err("This system has no share sheet.".into())
    }
}

#[cfg(any(target_os = "android", target_os = "ios", target_os = "macos"))]
fn prune(root: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let expired = entry
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age >= std::time::Duration::from_secs(24 * 60 * 60));
        if expired {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(target_os = "android")]
fn android_share(path: &std::path::Path, mime: &str) -> Result<(), String> {
    let path = path.to_str().ok_or("Couldn't read the share file path")?;
    crate::android_jni::with_env(|env, context| {
        let class =
            crate::android_jni::load_app_class(env, context, "com.nostuva.app.AttachmentShare")?;
        let path = env.new_string(path)?;
        let mime = env.new_string(mime)?;
        env.call_static_method(
            class,
            "show",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V",
            &[context.into(), (&path).into(), (&mime).into()],
        )?
        .v()?;
        Ok(())
    })
    .map_err(|_| "Couldn't open the Android share sheet".into())
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(super) async fn apple_share(app: &AppHandle, path: &std::path::Path) -> Result<(), String> {
    use std::ffi::{c_char, c_void, CString};
    use tauri::Manager;

    unsafe extern "C" {
        fn nostuva_share_attachment(owner: *mut c_void, path: *const c_char) -> bool;
    }

    let path = CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|_| "Couldn't read the share file path")?;
    let window = app
        .get_webview_window("main")
        .ok_or("The app window is closed")?;
    let (send, receive) = tokio::sync::oneshot::channel();
    window
        .with_webview(move |webview| {
            #[cfg(target_os = "macos")]
            let owner = webview.inner();
            #[cfg(target_os = "ios")]
            let owner = webview.view_controller();
            let opened =
                !owner.is_null() && unsafe { nostuva_share_attachment(owner, path.as_ptr()) };
            let _ = send.send(opened);
        })
        .map_err(|error| error.to_string())?;
    if receive.await.unwrap_or(false) {
        Ok(())
    } else {
        Err("Couldn't open the system share sheet".into())
    }
}
