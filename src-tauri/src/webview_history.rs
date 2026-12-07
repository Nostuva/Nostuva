//! WebView2 keeps a Chromium browsing history (`EBWebView\Default\History`, `Favicons`) of every
//! app URL and page title (in older builds also search words in `?b=` and space names), Edge form
//! autofill (`Web Data`) that kept typed field values such as a space's name, and possibly saved
//! passwords. The app reads none of them. New autofill entries are off in `tauri.conf.json`
//! (`generalAutofillEnabled`); these kinds are cleared at startup (rows left by earlier versions or
//! a crash), whenever a protected session ends and after moving memories into a locked space.
//! Closing does not clear: URLs and titles carry only opaque ids by now. Deleting history also
//! drops the page's back/forward entries, so never clear per navigation;
//! `webview-history-cleared` tells the frontend its back stack is gone.

// The clear only runs on Windows; the single-flight is compiled everywhere to be tested.
#![cfg_attr(not(windows), allow(dead_code))]

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use tauri::AppHandle;

static APP: OnceLock<AppHandle> = OnceLock::new();
static FLIGHT: Flight = Flight::new();

pub fn remember(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// For paths that cannot wait, such as a protected session released anywhere.
pub fn forget_soon() {
    if !cfg!(windows) {
        return;
    }
    if let Some(app) = APP.get().cloned() {
        let ticket = FLIGHT.request();
        tauri::async_runtime::spawn(async move { clear_main(&app, ticket).await });
    }
}

pub async fn forget_main(app: &AppHandle) {
    clear_main(app, FLIGHT.request()).await;
}

async fn clear_main(app: &AppHandle, ticket: u64) {
    #[cfg(windows)]
    FLIGHT
        .serve(ticket, || async {
            use tauri::{Emitter, Manager};
            let Some(window) = app.get_webview_window("main") else {
                return;
            };
            let timeout = std::time::Duration::from_secs(2);
            if tokio::time::timeout(timeout, webview2::forget(window.as_ref()))
                .await
                .is_err()
            {
                log::warn!("WebView history clearing timed out");
            }
            let _ = app.emit("webview-history-cleared", ());
        })
        .await;
    #[cfg(not(windows))]
    let _ = (app, ticket);
}

/// Single flight: one clear at a time, and a clear covers every request made before it started,
/// so a release's background clear can never land after the awaited one.
struct Flight {
    requested: AtomicU64,
    covered: tokio::sync::Mutex<u64>,
}

impl Flight {
    const fn new() -> Self {
        Self {
            requested: AtomicU64::new(0),
            covered: tokio::sync::Mutex::const_new(0),
        }
    }

    fn request(&self) -> u64 {
        self.requested.fetch_add(1, Ordering::SeqCst) + 1
    }

    async fn serve<F: Future<Output = ()>>(&self, ticket: u64, clear: impl FnOnce() -> F) -> bool {
        let mut covered = self.covered.lock().await;
        if *covered >= ticket {
            return false;
        }
        let covers = self.requested.load(Ordering::SeqCst);
        clear().await;
        *covered = covers;
        true
    }
}

#[cfg(windows)]
mod webview2 {
    use tauri::{Webview, Wry};
    use webview2_com::{
        ClearBrowsingDataCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Profile2, ICoreWebView2_13,
            COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY,
            COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL,
            COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE,
        },
    };
    use windows::core::Interface;

    /// Resolves when WebView2 reports the clear done, or at once when it never started: the
    /// sender is dropped with the closure or the COM handler.
    pub async fn forget(webview: &Webview<Wry>) {
        let (done, finished) = tokio::sync::oneshot::channel::<()>();
        let dispatched = webview.with_webview(move |platform| unsafe {
            let started = (move || -> windows::core::Result<()> {
                let profile = platform
                    .controller()
                    .CoreWebView2()?
                    .cast::<ICoreWebView2_13>()?
                    .Profile()?
                    .cast::<ICoreWebView2Profile2>()?;
                let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
                    if let Err(error) = result {
                        log::warn!("WebView history could not be cleared: {error}");
                    }
                    let _ = done.send(());
                    Ok(())
                }));
                profile.ClearBrowsingData(
                    COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY
                        | COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL
                        | COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE,
                    &handler,
                )
            })();
            if let Err(error) = started {
                log::warn!("WebView history could not be cleared: {error}");
            }
        });
        if let Err(error) = dispatched {
            log::warn!("WebView history could not be cleared: {error}");
            return;
        }
        let _ = finished.await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[tokio::test]
    async fn a_clear_covers_every_request_made_before_it_started() {
        let flight = Flight::new();
        let runs = AtomicUsize::new(0);
        let background = flight.request();
        let awaited = flight.request();
        let clear = || async {
            runs.fetch_add(1, Ordering::SeqCst);
        };
        assert!(flight.serve(awaited, clear).await);
        assert!(!flight.serve(background, clear).await);
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        let later = flight.request();
        assert!(flight.serve(later, clear).await);
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }
}
