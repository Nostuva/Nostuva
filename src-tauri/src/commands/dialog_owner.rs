use tauri::AppHandle;
use tauri_plugin_dialog::FileDialogBuilder;

#[cfg(windows)]
pub fn owned_by_main_window(
    app: &AppHandle,
    dialog: FileDialogBuilder<tauri::Wry>,
) -> FileDialogBuilder<tauri::Wry> {
    use tauri::Manager;
    match app.get_webview_window("main") {
        Some(window) => dialog.set_parent(&window),
        None => dialog,
    }
}

#[cfg(not(windows))]
pub fn owned_by_main_window(
    _app: &AppHandle,
    dialog: FileDialogBuilder<tauri::Wry>,
) -> FileDialogBuilder<tauri::Wry> {
    dialog
}
