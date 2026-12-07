use tauri::{Manager, Webview, Wry};

pub fn watch(webview: Webview<Wry>) {
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::WebViewExt;
        let app = webview.app_handle().clone();
        if webview
            .with_webview(move |platform| {
                platform
                    .inner()
                    .connect_web_process_terminated(move |_, _| report(&app));
            })
            .is_err()
        {
            log::warn!("Webview termination observer unavailable");
        }
    }
    #[cfg(windows)]
    {
        use webview2_com::{
            Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
            ProcessFailedEventHandler,
        };
        let app = webview.app_handle().clone();
        if webview
            .with_webview(move |platform| unsafe {
                let attach = || -> windows::core::Result<()> {
                    let core = platform.controller().CoreWebView2()?;
                    let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let mut kind =
                                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE;
                            args.ProcessFailedKind(&mut kind)?;
                            if kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
                            {
                                report(&app);
                            }
                        }
                        Ok(())
                    }));
                    core.add_ProcessFailed(&handler, &mut 0)?;
                    Ok(())
                };
                if attach().is_err() {
                    log::warn!("Webview termination observer unavailable");
                }
            })
            .is_err()
        {
            log::warn!("Webview termination observer unavailable");
        }
    }
    #[cfg(target_os = "macos")]
    apple::watch(webview);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    let _ = webview;
}

fn report(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || super::crash_reports::webview_terminated(&app));
}

#[cfg(target_os = "macos")]
mod apple {
    use super::*;
    use objc2::{
        msg_send,
        runtime::{AnyObject, Imp, Sel},
        sel,
    };
    use std::sync::OnceLock;

    static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
    static ORIGINAL: OnceLock<usize> = OnceLock::new();

    unsafe extern "C-unwind" fn terminated(
        delegate: *mut AnyObject,
        selector: Sel,
        view: *mut AnyObject,
    ) {
        if let Some(original) = ORIGINAL.get() {
            let original: unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) =
                std::mem::transmute(*original);
            original(delegate, selector, view);
        }
        if let Some(app) = APP.get() {
            report(app);
        }
    }

    pub fn watch(webview: Webview<Wry>) {
        APP.get_or_init(|| webview.app_handle().clone());
        if webview
            .with_webview(move |platform| unsafe {
                let view = platform.inner().cast::<AnyObject>();
                let delegate: *mut AnyObject = msg_send![view, navigationDelegate];
                let Some(delegate) = delegate.as_ref() else {
                    return;
                };
                let Some(method) = delegate
                    .class()
                    .instance_method(sel!(webViewWebContentProcessDidTerminate:))
                else {
                    log::warn!("Webview termination observer unavailable");
                    return;
                };
                ORIGINAL.get_or_init(|| {
                    let original = method.implementation() as usize;
                    let replacement: Imp = std::mem::transmute(
                        terminated
                            as unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject),
                    );
                    method.set_implementation(replacement);
                    original
                });
            })
            .is_err()
        {
            log::warn!("Webview termination observer unavailable");
        }
    }
}
