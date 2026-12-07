use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Listener, RunEvent, WindowEvent};

const CONTEXT_SCRIPT: &str = r#"
(() => {
  let previous;
  function reportCloseContext() {
    const path = location.pathname;
    const route = path === '/' ? 'library'
      : /^\/[0-9a-f]{32}$/.test(path) ? 'memory'
      : path.startsWith('/spaces/') ? 'space'
      : path.startsWith('/vault/') ? 'vault'
      : path.startsWith('/settings') ? 'settings' : 'other';
    const listeners = window.__internal_unstable_listeners_object_id__?.['tauri://close-requested'];
    const count = Object.getOwnPropertyNames(listeners ?? {}).map(key => listeners[key]).filter(listener =>
      ['Window', 'WebviewWindow'].includes(listener.target?.kind)
      && listener.target.label === 'main').length;
    const payload = JSON.stringify({ route, count });
    if (payload === previous) return;
    window.__TAURI_INTERNALS__.invoke('plugin:event|emit', {
      event: 'shutdown-log-context', payload: { route, count }
    }).then(() => { previous = payload; }).catch(() => {});
  }
  setInterval(reportCloseContext, 100);
})();
"#;

#[derive(Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum RouteKind {
    Library,
    Memory,
    Space,
    Vault,
    Settings,
    Other,
    #[default]
    Unknown,
}

impl RouteKind {
    fn label(&self) -> &'static str {
        match self {
            Self::Library => "library",
            Self::Memory => "memory",
            Self::Space => "space",
            Self::Vault => "vault",
            Self::Settings => "settings",
            Self::Other => "other",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CloseContext {
    route: RouteKind,
    count: u32,
}

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let context = Arc::new(Mutex::new(CloseContext::default()));
    let received = context.clone();
    tauri::plugin::Builder::new("shutdown-log")
        .js_init_script(CONTEXT_SCRIPT)
        .setup(move |app, _| {
            app.listen("shutdown-log-context", move |event| {
                if let Ok(value) = serde_json::from_str::<CloseContext>(event.payload()) {
                    if let Ok(mut current) = received.lock() {
                        *current = value;
                    }
                }
            });
            Ok(())
        })
        .on_event(move |_, event| {
            let utc_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            match event {
                RunEvent::WindowEvent {
                    label,
                    event: WindowEvent::CloseRequested { .. },
                    ..
                } if label == "main" => {
                    if let Ok(current) = context.lock() {
                        log::info!(
                            "Close requested window=main route={} close_listeners={} utc_ms={}",
                            current.route.label(),
                            current.count,
                            utc_ms
                        );
                    }
                }
                RunEvent::WindowEvent {
                    label,
                    event: WindowEvent::Destroyed,
                    ..
                } if label == "main" => {
                    log::info!("Window destroyed window=main utc_ms={}", utc_ms);
                }
                RunEvent::Exit => {
                    log::info!("Process exiting utc_ms={}", utc_ms);
                    log::logger().flush();
                }
                _ => {}
            }
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_only_accepts_route_kinds_and_counts() {
        let value: CloseContext = serde_json::from_str(r#"{"route":"memory","count":0}"#).unwrap();
        assert_eq!(value.route.label(), "memory");
        assert_eq!(value.count, 0);
        for value in [
            r#"{"route":"/private-note","count":0}"#,
            r#"{"route":"memory","count":-1}"#,
            r#"{"route":"memory","count":0,"path":"private-note"}"#,
        ] {
            assert!(serde_json::from_str::<CloseContext>(value).is_err());
        }
    }

    #[test]
    fn missing_webview_context_is_explicit() {
        let context = CloseContext::default();
        assert_eq!(context.route.label(), "unknown");
        assert_eq!(context.count, 0);
    }
}
