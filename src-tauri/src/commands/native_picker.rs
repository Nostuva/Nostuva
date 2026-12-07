use tauri::AppHandle;

#[tauri::command]
pub async fn native_picker_active(_app: AppHandle) -> bool {
    #[cfg(target_os = "linux")]
    {
        return linux::active(&_app).await;
    }
    #[cfg(not(target_os = "linux"))]
    false
}

#[cfg(target_os = "linux")]
pub(crate) use linux::{install, pick_save};

#[cfg(target_os = "macos")]
pub(crate) use macos::install;

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

    static APP: OnceLock<AppHandle> = OnceLock::new();

    extern "C" {
        fn nostuva_install_file_panel_observer(window: *mut c_void, background: extern "C" fn());
    }

    extern "C" fn app_backgrounded() {
        if let Some(app) = APP.get() {
            let _ = app.emit("native-app:background", ());
        }
    }

    pub(crate) fn install(window: &WebviewWindow) -> tauri::Result<()> {
        let native_window = window.ns_window()?;
        let _ = APP.set(window.app_handle().clone());
        unsafe { nostuva_install_file_panel_observer(native_window, app_backgrounded) };
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use gtk::prelude::*;
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::time::Duration;
    use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
    use webkit2gtk::{FileChooserRequestExt, WebViewExt};

    const FOCUS_SETTLE: Duration = Duration::from_millis(120);

    thread_local! {
        static PICKER: RefCell<Option<gtk::FileChooserDialog>> = const { RefCell::new(None) };
    }

    fn active_window(owner: &gtk::ApplicationWindow, dialog: &gtk::FileChooserDialog) -> bool {
        if owner.is_active() {
            return true;
        }
        let dialog = dialog.upcast_ref::<gtk::Window>();
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
            .filter(|window| window.is_active())
            .any(|window| {
                let mut parent = Some(window);
                while let Some(window) = parent {
                    if &window == dialog {
                        return true;
                    }
                    parent = window.transient_for();
                }
                false
            })
    }

    fn finish_selection(
        owner_active: bool,
        another_picker_active: impl FnOnce() -> bool,
        background: impl FnOnce(),
        selected: impl FnOnce(Vec<PathBuf>),
        paths: Vec<PathBuf>,
    ) {
        if owner_active {
            selected(paths);
        } else {
            if !another_picker_active() {
                background();
            }
            selected(vec![]);
        }
    }

    pub(super) async fn active(app: &AppHandle) -> bool {
        let (send, receive) = tokio::sync::oneshot::channel();
        let app = app.clone();
        let main_thread = app.clone();
        if main_thread
            .run_on_main_thread(move || {
                let Some(dialog) = PICKER.with_borrow(Clone::clone) else {
                    let _ = send.send(false);
                    return;
                };
                let owner = app
                    .get_webview_window("main")
                    .and_then(|w| w.gtk_window().ok());
                gtk::glib::timeout_add_local_once(FOCUS_SETTLE, move || {
                    let still_owned = PICKER.with_borrow(|picker| picker.as_ref() == Some(&dialog));
                    let _ = send.send(
                        still_owned && owner.is_some_and(|owner| active_window(&owner, &dialog)),
                    );
                });
            })
            .is_err()
        {
            return false;
        }
        receive.await.unwrap_or(false)
    }

    fn show(
        app: &AppHandle,
        owner: &gtk::ApplicationWindow,
        dialog: gtk::FileChooserDialog,
        selected: impl FnOnce(Vec<PathBuf>) + 'static,
    ) {
        if PICKER.with_borrow(Option::is_some) {
            selected(vec![]);
            return;
        }
        PICKER.with_borrow_mut(|picker| *picker = Some(dialog.clone()));
        dialog.set_modal(true);
        let done = RefCell::new(Some(selected));
        let interrupted = Rc::new(Cell::new(false));
        let response_interrupted = interrupted.clone();
        let response_owner = owner.clone();
        let response_app = app.clone();
        dialog.connect_response(move |dialog, response| {
            let paths = if response == gtk::ResponseType::Accept {
                dialog.filenames()
            } else {
                vec![]
            };
            drop(PICKER.with_borrow_mut(|picker| picker.take()));
            dialog.hide();
            unsafe { dialog.destroy() };
            if let Some(done) = done.borrow_mut().take() {
                if response_interrupted.get() {
                    let _ = response_app.emit("native-picker:background", ());
                    done(vec![]);
                    return;
                }
                let owner = response_owner.clone();
                let app = response_app.clone();
                gtk::glib::timeout_add_local_once(FOCUS_SETTLE, move || {
                    finish_selection(
                        owner.is_active(),
                        || {
                            PICKER.with_borrow(|picker| {
                                picker
                                    .as_ref()
                                    .is_some_and(|current| active_window(&owner, current))
                            })
                        },
                        || {
                            let _ = app.emit("native-picker:background", ());
                        },
                        done,
                        paths,
                    );
                });
            }
        });
        let owner = owner.clone();
        let current = dialog.clone();
        gtk::glib::timeout_add_local(FOCUS_SETTLE, move || {
            if !PICKER.with_borrow(|picker| picker.as_ref() == Some(&current)) {
                return gtk::glib::ControlFlow::Break;
            }
            if !active_window(&owner, &current) {
                interrupted.set(true);
                current.response(gtk::ResponseType::Cancel);
                return gtk::glib::ControlFlow::Break;
            }
            gtk::glib::ControlFlow::Continue
        });
        dialog.show_all();
    }

    pub(crate) fn install(window: &WebviewWindow) -> tauri::Result<()> {
        let app = window.app_handle().clone();
        window.with_webview(move |platform| {
            let app = app.clone();
            platform
                .inner()
                .connect_run_file_chooser(move |_, request| {
                    if crate::vault_session::SESSIONS.all().is_empty() {
                        return false;
                    }
                    let Some(owner) = app
                        .get_webview_window("main")
                        .and_then(|w| w.gtk_window().ok())
                    else {
                        request.cancel();
                        return true;
                    };
                    let dialog = gtk::FileChooserDialog::with_buttons(
                        Some("Choose files"),
                        Some(&owner),
                        gtk::FileChooserAction::Open,
                        &[
                            ("Cancel", gtk::ResponseType::Cancel),
                            ("Open", gtk::ResponseType::Accept),
                        ],
                    );
                    dialog.set_select_multiple(request.selects_multiple());
                    if let Some(filter) = request.mime_types_filter() {
                        dialog.add_filter(filter);
                    }
                    let request = request.clone();
                    show(&app, &owner, dialog, move |paths| {
                        let names = paths
                            .iter()
                            .map(|path| path.to_str())
                            .collect::<Option<Vec<_>>>();
                        match names {
                            Some(names) if !names.is_empty() => request.select_files(&names),
                            _ => request.cancel(),
                        }
                    });
                    true
                });
        })
    }

    pub(crate) async fn pick_save(
        app: &AppHandle,
        name: &str,
        directory: Option<PathBuf>,
    ) -> Result<Option<PathBuf>, String> {
        let (send, receive) = tokio::sync::oneshot::channel();
        let app = app.clone();
        let main_thread = app.clone();
        let name = name.to_owned();
        main_thread
            .run_on_main_thread(move || {
                let Some(owner) = app
                    .get_webview_window("main")
                    .and_then(|w| w.gtk_window().ok())
                else {
                    let _ = send.send(None);
                    return;
                };
                let dialog = gtk::FileChooserDialog::with_buttons(
                    Some("Export"),
                    Some(&owner),
                    gtk::FileChooserAction::Save,
                    &[
                        ("Cancel", gtk::ResponseType::Cancel),
                        ("Save", gtk::ResponseType::Accept),
                    ],
                );
                dialog.set_do_overwrite_confirmation(false);
                if let Some(directory) = directory {
                    dialog.set_current_folder(directory);
                }
                dialog.set_current_name(&name);
                show(&app, &owner, dialog, move |paths| {
                    let _ = send.send(paths.into_iter().next());
                });
            })
            .map_err(|e| e.to_string())?;
        receive.await.map_err(|e| e.to_string())
    }

    #[cfg(test)]
    mod tests {
        use super::{finish_selection, Cell, PathBuf};

        #[test]
        fn a_picker_closing_to_another_app_relocks_before_delivering_the_result() {
            let backgrounded = Cell::new(false);
            finish_selection(
                false,
                || false,
                || backgrounded.set(true),
                |paths| {
                    assert!(backgrounded.get());
                    assert!(paths.is_empty());
                },
                vec![PathBuf::from("export.pdf")],
            );
        }
    }
}
