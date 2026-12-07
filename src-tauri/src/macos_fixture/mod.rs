#[cfg(not(all(target_os = "macos", debug_assertions)))]
compile_error!("macos-fixture is available only in debug macOS builds");
#[cfg(feature = "sync-probe")]
compile_error!("macos-fixture cannot be combined with sync-probe");

mod paths;
#[cfg(test)]
mod tests;

use paths::Fixture;
use serde_json::{json, Value};
use std::ffi::{CStr, CString};
use std::fs;
use std::sync::OnceLock;
use tauri::{Manager, Wry};

static FIXTURE: OnceLock<Fixture> = OnceLock::new();

unsafe extern "C" {
    fn sandbox_init(
        profile: *const libc::c_char,
        flags: u64,
        error: *mut *mut libc::c_char,
    ) -> libc::c_int;
    fn sandbox_free_error(error: *mut libc::c_char);
}

fn install_sandbox(fixture: &Fixture) -> Result<(), String> {
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    if executable
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|p| p.to_str())
        != Some("bin")
    {
        return Err(
            "fixture executable must be retained with its resources in a bin directory".into(),
        );
    }
    let profile = CString::new(fixture.sandbox_profile()?).map_err(|e| e.to_string())?;
    let mut error = std::ptr::null_mut();
    unsafe {
        if sandbox_init(profile.as_ptr(), 0, &mut error) != 0 {
            let reason = if error.is_null() {
                "kernel sandbox refused".into()
            } else {
                let reason = CStr::from_ptr(error).to_string_lossy().into_owned();
                sandbox_free_error(error);
                reason
            };
            return Err(reason);
        }
    }
    Ok(())
}

fn refuse(error: String) -> ! {
    eprintln!("FIXTURE_REFUSED before Tauri, logging, database or library open: {error}");
    std::process::exit(78)
}

pub fn enter() {
    let fixture = Fixture::validate(
        &std::env::vars_os().collect(),
        paths::owner_home().unwrap_or_else(|e| refuse(e)),
    )
    .unwrap_or_else(|e| refuse(e));
    unsafe {
        libc::umask(0o077);
    }
    install_sandbox(&fixture).unwrap_or_else(|e| refuse(e));
    FIXTURE
        .set(fixture)
        .unwrap_or_else(|_| refuse("fixture already initialized".into()));
}

pub fn configure(config: &mut tauri::utils::config::Config) {
    let fixture = FIXTURE.get().expect("fixture startup order");
    fixture.configure(config).unwrap_or_else(|e| refuse(e));
    if startup_smoke() {
        config.app.windows.clear();
    }
    if std::env::args().any(|a| a == "--fixture-preflight") {
        let outside = fixture
            .root
            .parent()
            .unwrap()
            .join("fixture-outside-write-sentinel");
        let read_failure = fs::read(fixture.root.parent().unwrap().join("synthetic-owner.db"))
            .expect_err("sandbox must reject a sibling library read");
        if read_failure.raw_os_error() != Some(libc::EPERM) {
            refuse(format!(
                "unexpected sandbox read probe result: {read_failure}"
            ));
        }
        let failure = fs::write(&outside, b"must never be written")
            .expect_err("sandbox must reject outside write");
        if failure.raw_os_error() != Some(libc::EPERM) {
            refuse(format!("unexpected sandbox probe result: {failure}"));
        }
        let inside = fixture.root.join("control/kernel-write-probe");
        fs::write(inside, b"synthetic kernel containment probe\n")
            .unwrap_or_else(|e| refuse(e.to_string()));
        let ancestors: Vec<_> = fixture.root.ancestors().skip(1).collect();
        for ancestor in &ancestors {
            fs::symlink_metadata(ancestor).unwrap_or_else(|e| refuse(e.to_string()));
        }
        let ancestor_content = fs::read_dir(fixture.root.parent().unwrap())
            .expect_err("sandbox must reject ancestor content reads");
        let sibling_metadata =
            fs::symlink_metadata(fixture.root.parent().unwrap().join("synthetic-owner.db"))
                .expect_err("sandbox must reject sibling metadata reads");
        if ancestor_content.raw_os_error() != Some(libc::EPERM)
            || sibling_metadata.raw_os_error() != Some(libc::EPERM)
        {
            refuse("sandbox ancestor exception is broader than literal metadata".into());
        }
        let sqlite = tauri::async_runtime::block_on(sqlite_preflight(fixture))
            .unwrap_or_else(|e| refuse(format!("fixture SQLite preflight failed: {e}")));
        println!(
            "{}",
            json!({"mode": "macos-fixture", "identifier": config.identifier, "root": fixture.root,
            "directories": fixture.directories(), "database": fixture.root.join("config/memories.db"),
            "attachments": fixture.root.join("local-data/attachments"), "webview": "nonpersistent",
            "keychain": "unavailable", "kernel_outside_write_errno": failure.raw_os_error(),
            "kernel_outside_read_errno": read_failure.raw_os_error(),
            "kernel_ancestor_content_errno": ancestor_content.raw_os_error(),
            "kernel_sibling_metadata_errno": sibling_metadata.raw_os_error(),
            "ancestor_metadata": ancestors, "sqlite": sqlite,
            "gui_started": false, "database_opened": true})
        );
        std::process::exit(0);
    }
}

async fn sqlite_preflight(fixture: &Fixture) -> Result<Value, sqlx::Error> {
    use sqlx::Connection;
    let path = fixture.root.join("config/fixture-preflight.sqlite3");
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);
    let mut connection = sqlx::SqliteConnection::connect_with(&options).await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS fixture_probe (id INTEGER PRIMARY KEY, value TEXT NOT NULL)",
    )
    .execute(&mut connection)
    .await?;
    sqlx::query(
        "INSERT OR REPLACE INTO fixture_probe VALUES (1, 'synthetic fixture SQLite round trip')",
    )
    .execute(&mut connection)
    .await?;
    let value: String = sqlx::query_scalar("SELECT value FROM fixture_probe WHERE id = 1")
        .fetch_one(&mut connection)
        .await?;
    let actual_path: String =
        sqlx::query_scalar("SELECT file FROM pragma_database_list WHERE name = 'main'")
            .fetch_one(&mut connection)
            .await?;
    let version: String = sqlx::query_scalar("SELECT sqlite_version()")
        .fetch_one(&mut connection)
        .await?;
    connection.close().await?;
    Ok(json!({"path": actual_path, "round_trip": value, "version": version}))
}

fn startup_smoke() -> bool {
    std::env::args().any(|argument| argument == "--fixture-startup-smoke")
}

pub fn follow_app_lifecycle(app: &tauri::AppHandle, event: tauri::RunEvent) {
    if !startup_smoke() {
        crate::sync::foreground::follow_app_lifecycle(app, event);
        return;
    }
    if matches!(event, tauri::RunEvent::Ready) {
        let result = finish_startup_smoke(app);
        if let Err(error) = &result {
            eprintln!("FIXTURE_STARTUP_SMOKE_FAILED: {error}");
        }
        app.exit(if result.is_ok() { 0 } else { 1 });
    }
}

fn finish_startup_smoke(app: &tauri::AppHandle) -> Result<(), String> {
    let fixture = FIXTURE.get().expect("fixture startup order");
    if !app.webview_windows().is_empty() || !app.config().app.windows.is_empty() {
        return Err("startup smoke must never create a native window".into());
    }
    let pool = crate::db::get_pool(app)?;
    let (memories, migrations) = tauri::async_runtime::block_on(async {
        let memories: i64 = sqlx::query_scalar("SELECT count(*) FROM memories")
            .fetch_one(&pool)
            .await?;
        let migrations: i64 =
            sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success = 1")
                .fetch_one(&pool)
                .await?;
        Ok::<_, sqlx::Error>((memories, migrations))
    })
    .map_err(|e| e.to_string())?;
    if migrations != crate::migrations::REGISTRY.len() as i64 {
        return Err("SQL plugin did not apply every registered migration".into());
    }
    let report = json!({"mode": "macos-fixture-startup-smoke", "pid": std::process::id(),
        "executable": std::env::current_exe().map_err(|e| e.to_string())?,
        "root": fixture.root, "database": crate::db::get_db_path(app)?,
        "plugins_setup": true, "main_setup": true, "db_pool_opened": true,
        "migrations": migrations, "memories": memories, "native_windows": 0,
        "app_environment_names": std::env::vars_os().map(|(key, _)| key.to_string_lossy().into_owned()).collect::<Vec<_>>()});
    fs::write(
        fixture.root.join("control/startup-smoke.json"),
        serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!("FIXTURE_STARTUP_SMOKE_OK {report}");
    Ok(())
}

pub fn plugin() -> tauri::plugin::TauriPlugin<Wry> {
    tauri::plugin::Builder::new("macos-fixture")
        .setup(|app, _| {
            let fixture = FIXTURE.get().expect("fixture startup order");
            let actual = [
                ("config", app.path().app_config_dir()?), ("data", app.path().app_data_dir()?),
                ("local-data", app.path().app_local_data_dir()?), ("cache", app.path().app_cache_dir()?),
                ("logs", app.path().app_log_dir()?), ("home", app.path().home_dir()?), ("tmp", app.path().temp_dir()?),
            ];
            for (name, path) in &actual {
                if *path != fixture.root.join(name) {
                    return Err(std::io::Error::other(format!("fixture resolver escaped: {name}")).into());
                }
            }
            fs::write(fixture.root.join("control/resolved-paths.json"), serde_json::to_vec_pretty(&json!({
                "pid": std::process::id(), "executable": std::env::current_exe()?, "paths": actual,
                "identifier": app.config().identifier, "sandbox": true, "keychain": false,
                "webview": "nonpersistent"
            }))?)?;
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                    let Some(window) = handle.get_webview_window("main") else { continue };
                    match fixture_next() {
                        Ok(Some(request)) => {
                            let id = request.get("id").cloned().unwrap_or(Value::Null);
                            let expression = request.get("script").and_then(Value::as_str).unwrap_or("null");
                            let script = format!("Promise.resolve().then(()=>({expression})).then(value=>window.__TAURI_INTERNALS__.invoke('fixture_reply',{{result:{{id:{id},ok:true,value}}}}),error=>window.__TAURI_INTERNALS__.invoke('fixture_reply',{{result:{{id:{id},ok:false,error:String(error)}}}}))");
                            if let Err(error) = window.eval(script) {
                                eprintln!("fixture control failed: {error}");
                            }
                        }
                        Ok(None) => {}
                        Err(error) => eprintln!("fixture request failed: {error}"),
                    }
                }
            });
            Ok(())
        })
        .on_page_load(|webview, _| {
            let script = r#"if(!window.__fixtureObserved){window.__fixtureObserved=true;window.__fixtureErrors=[];for(const type of ['error','unhandledrejection','securitypolicyviolation'])window.addEventListener(type,e=>window.__fixtureErrors.push({type,message:String(e.message||e.reason||e.blockedURI||e.target?.src||'unknown'),directive:e.effectiveDirective||null}),true)}"#;
            if let Err(error) = webview.eval(script) {
                eprintln!("fixture control injection failed: {error}");
            }
        })
        .build()
}

fn fixture_next() -> Result<Option<Value>, String> {
    let path = FIXTURE
        .get()
        .ok_or("fixture is not initialized")?
        .root
        .join("control/request.json");
    match fs::read(&path) {
        Ok(bytes) => {
            if bytes.len() > 1024 * 1024 {
                return Err("fixture request too large".into());
            }
            let request: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            fs::remove_file(path).map_err(|e| e.to_string())?;
            Ok(Some(request))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

#[tauri::command]
pub fn fixture_reply(result: Value) -> Result<(), String> {
    let root = &FIXTURE.get().ok_or("fixture is not initialized")?.root;
    fs::write(
        root.join("control/response.json"),
        serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
