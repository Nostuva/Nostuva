use tauri::{plugin::TauriPlugin, Manager, Url};
#[cfg(desktop)]
use tauri_plugin_opener::OpenerExt;

fn external_scheme(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "mailto" | "tel")
}

#[cfg(desktop)]
pub fn create_main_window(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let Some(config) = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
    else {
        return Ok(());
    };
    let handle = app.handle().clone();
    let builder =
        tauri::WebviewWindowBuilder::from_config(app, config)?.on_new_window(move |url, _| {
            if external_scheme(&url) {
                let handle = handle.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if handle
                        .opener()
                        .open_url(url.as_str(), None::<&str>)
                        .is_err()
                    {
                        log::warn!("Could not open a new-window request in its system application");
                    }
                });
            }
            tauri::webview::NewWindowResponse::Deny
        });
    #[cfg(target_os = "linux")]
    let builder = {
        let disabled =
            disable_view_transitions(std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").as_deref());
        log::info!("Main WebView view transitions disabled: {disabled}");
        if disabled {
            // WebKitGTK 2.52.6 crashes capturing View Transition snapshots without DMA-BUF.
            builder.initialization_script("window.__NOSTUVA_DISABLE_VIEW_TRANSITIONS__ = true;")
        } else {
            builder
        }
    };
    let window = builder.build()?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    crate::commands::native_picker::install(&window)?;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = window;
    Ok(())
}

#[cfg(target_os = "linux")]
fn disable_view_transitions(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|value| value != "0")
}

fn same_origin(url: &Url, app_url: &Url) -> bool {
    url.scheme() == app_url.scheme()
        && url.host_str() == app_url.host_str()
        && url.port_or_known_default() == app_url.port_or_known_default()
        && url.username().is_empty()
        && url.password().is_none()
}

fn allowed_navigation(url: &Url, app_url: &Url, dev_url: Option<&Url>) -> bool {
    same_origin(url, app_url) || dev_url.is_some_and(|origin| same_origin(url, origin))
}

pub fn plugin() -> TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("app-navigation")
        .setup(|app, _| {
            crate::webview_history::remember(app);
            Ok(())
        })
        .on_webview_ready(|_| crate::webview_history::forget_soon())
        .on_navigation(|webview, url| {
            let config = webview.app_handle().config();
            let https = config
                .app
                .windows
                .iter()
                .find(|window| window.label == webview.label())
                .is_some_and(|window| window.use_https_scheme);
            let origin = if cfg!(any(windows, target_os = "android")) {
                if https {
                    "https://tauri.localhost/"
                } else {
                    "http://tauri.localhost/"
                }
            } else {
                "tauri://localhost/"
            };
            let app_url = Url::parse(origin).unwrap();
            let dev_url = if tauri::is_dev() {
                config.build.dev_url.as_ref()
            } else {
                None
            };
            let allowed = allowed_navigation(url, &app_url, dev_url);
            if !allowed {
                log::warn!("Blocked WebView navigation outside the application");
            }
            allowed
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn dmabuf_override_skips_view_transitions_except_when_explicitly_zero() {
        use std::ffi::OsStr;

        assert!(!disable_view_transitions(None));
        assert!(!disable_view_transitions(Some(OsStr::new("0"))));
        for value in ["", "1", "false"] {
            assert!(disable_view_transitions(Some(OsStr::new(value))));
        }
    }

    #[test]
    fn new_window_requests_only_open_system_url_schemes() {
        for target in [
            "http://example.com",
            "https://example.com",
            "mailto:test@example.com",
            "tel:123",
        ] {
            assert!(external_scheme(&Url::parse(target).unwrap()));
        }
        for target in [
            "about:blank",
            "file:///tmp/a",
            "javascript:alert(1)",
            "data:text/html,outside",
            "ftp://example.com",
        ] {
            assert!(!external_scheme(&Url::parse(target).unwrap()));
        }
    }

    #[test]
    fn application_routes_and_fragments_stay_available_on_every_platform() {
        for base in [
            "tauri://localhost/",
            "http://tauri.localhost/",
            "https://tauri.localhost/",
        ] {
            let app = Url::parse(base).unwrap();
            for path in ["/", "/settings", "/a-note?q=words#selection"] {
                assert!(allowed_navigation(&app.join(path).unwrap(), &app, None));
            }
        }
    }

    #[test]
    fn outside_documents_cannot_replace_the_application() {
        for base in [
            "tauri://localhost/",
            "http://tauri.localhost/",
            "https://tauri.localhost/",
        ] {
            let app = Url::parse(base).unwrap();
            for target in [
                "https://example.com/",
                "http://tauri.localhost.evil.test/",
                "http://tauri.localhost:8080/",
                "tauri://elsewhere/",
                "about:blank",
                "data:text/html,outside",
                "javascript:location.href='https://example.com'",
                "file:///tmp/outside.html",
                "mailto:test@example.com",
                "tel:12345",
                "http://user@tauri.localhost/",
            ] {
                assert!(
                    !allowed_navigation(&Url::parse(target).unwrap(), &app, None),
                    "{base} -> {target}"
                );
            }
        }
    }

    #[test]
    fn development_only_accepts_the_configured_origin() {
        let app = Url::parse("tauri://localhost/").unwrap();
        let dev = Url::parse("http://localhost:1420/").unwrap();
        assert!(allowed_navigation(
            &dev.join("/a-note").unwrap(),
            &app,
            Some(&dev)
        ));
        for target in [
            "http://localhost:1421/",
            "https://localhost:1420/",
            "http://127.0.0.1:1420/",
        ] {
            assert!(!allowed_navigation(
                &Url::parse(target).unwrap(),
                &app,
                Some(&dev)
            ));
        }
        assert!(!allowed_navigation(&dev, &app, None));
    }
}
