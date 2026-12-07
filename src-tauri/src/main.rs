// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Some(code) = nostuva_crash_reports::reporter_process() {
        std::process::exit(code);
    }
    #[cfg(feature = "sync-probe")]
    if std::env::var_os("NOSTUVA_SYNC_PROBE").is_some() {
        return app_lib::sync_probe_main();
    }
    #[cfg(target_os = "linux")]
    std::env::set_var("WEBKIT_GST_DISABLE_GL_SINK", "1");
    app_lib::run()
}
