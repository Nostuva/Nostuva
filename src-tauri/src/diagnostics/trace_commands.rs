use super::{
    recorder::{TraceStatus, TRACE_DURATION},
    Diagnostics,
};
use tauri::{AppHandle, Emitter, Manager};

#[tauri::command]
pub fn get_trace_status(app: AppHandle) -> TraceStatus {
    let state = app.state::<Diagnostics>();
    let status = state
        .recorder
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .status(state.started.elapsed());
    status
}

#[tauri::command]
pub fn set_trace_mode(app: AppHandle, active: bool) -> Result<TraceStatus, String> {
    let state = app.state::<Diagnostics>();
    let status = {
        let _guard = state
            .snapshot_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state
            .recorder
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .set_trace(active, state.started.elapsed())
            .map_err(|_| "Cannot write trace diagnostics")?
    };
    tracing::event!(name: "trace mode changed", target: "app_lib::diagnostics", tracing::Level::DEBUG, active, duration_seconds = 900_u64);
    let _ = app.emit("diagnostics:trace", &status);
    if active {
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(TRACE_DURATION).await;
            let status = get_trace_status(app.clone());
            let _ = app.emit("diagnostics:trace", status);
        });
    }
    Ok(status)
}

#[tauri::command]
pub fn diagnostics_test_recorder(app: AppHandle, action: String) -> Result<String, String> {
    #[cfg(any(debug_assertions, feature = "diagnostics-test"))]
    {
        match action.as_str() {
            "error" => {
                tracing::event!(name: "forced recorder error", target: "app_lib::diagnostics::test", tracing::Level::ERROR, {})
            }
            "detail" => {
                tracing::event!(name: "forced recorder detail", target: "app_lib::diagnostics::test", tracing::Level::DEBUG, count = 42_u64)
            }
            "fill" => {
                for count in 0..100_000_u64 {
                    tracing::event!(name: "recorder bounded-memory probe", target: "app_lib::diagnostics::test", tracing::Level::TRACE, count);
                }
            }
            "buffer" => {
                let state = app.state::<Diagnostics>();
                return Ok(state
                    .recorder
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .buffered_text());
            }
            _ => return Err("Unknown recorder test action".into()),
        }
        Ok(serde_json::to_string(&get_trace_status(app)).map_err(|error| error.to_string())?)
    }
    #[cfg(not(any(debug_assertions, feature = "diagnostics-test")))]
    {
        let _ = (app, action);
        Err("Diagnostic test triggers are unavailable in release builds".into())
    }
}
