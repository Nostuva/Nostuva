use serde::Deserialize;
use std::path::{Path, PathBuf};
use tauri::utils::config::{AppDirectoriesOverride, Config};
use tauri::Manager;

#[derive(Deserialize)]
struct Plan {
    root: PathBuf,
    token: String,
}

fn validate_root(
    root: &Path,
    plan: &Plan,
    home: &Path,
    foundation_home: &Path,
) -> Result<(), String> {
    if !root.is_absolute()
        || root.canonicalize().map_err(|error| error.to_string())? != root
        || plan.root != root
        || plan.token.len() != 32
        || !plan.token.bytes().all(|byte| byte.is_ascii_hexdigit())
        || home != root.join("home")
        || foundation_home != home
    {
        return Err("Disposable launch requires a canonical fresh root and isolated home".into());
    }
    Ok(())
}

pub fn configure(config: &mut Config) -> Result<(), String> {
    let Some(root) = std::env::var_os("NOSTUVA_DEV_SANDBOX") else {
        return Ok(());
    };
    let root = PathBuf::from(root);
    let plan: Plan = serde_json::from_slice(
        &std::fs::read(root.join("plan.json")).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    validate_root(
        &root,
        &plan,
        &PathBuf::from(std::env::var_os("HOME").unwrap_or_default()),
        &PathBuf::from(std::env::var_os("CFFIXED_USER_HOME").unwrap_or_default()),
    )?;
    if crate::enrichment::analysis_enabled() {
        return Err("Disposable launch requires analysis off".into());
    }
    config.identifier = format!("com.nostuva.app.dev.fixture.{}", plan.token);
    config.app.app_directories_override = Some(AppDirectoriesOverride::Root(
        root.join("library/com.nostuva.app.dev"),
    ));
    for window in &mut config.app.windows {
        window.incognito = true;
    }
    Ok(())
}

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("disposable-launch")
        .setup(|app, _| {
            let Some(root) = std::env::var_os("NOSTUVA_DEV_SANDBOX") else {
                return Ok(());
            };
            let root = PathBuf::from(root);
            let paths = [
                app.path().app_config_dir()?,
                app.path().app_data_dir()?,
                app.path().app_local_data_dir()?,
                app.path().app_cache_dir()?,
                app.path().app_log_dir()?,
            ];
            if paths.iter().any(|path| !path.starts_with(&root)) {
                return Err(
                    "Disposable launch resolved an application path outside its root".into(),
                );
            }
            println!(
                "NOSTUVA_DISPOSABLE_PREFLIGHT={}",
                serde_json::json!({
                    "root": root,
                    "identifier": app.config().identifier,
                    "paths": paths,
                    "analysis": crate::enrichment::analysis_enabled(),
                    "webview_persistent": false,
                })
            );
            Ok(())
        })
        .build()
}

use crate::secrets::{SecretError, SecretStore};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use zeroize::Zeroizing;

struct IsolatedSecrets {
    entries: Arc<Mutex<HashMap<String, Zeroizing<String>>>>,
}

type Stores = HashMap<String, Arc<Mutex<HashMap<String, Zeroizing<String>>>>>;

pub fn secret_store(identifier: &str) -> Result<Box<dyn SecretStore>, SecretError> {
    if !identifier.starts_with("com.nostuva.app.dev.fixture.") {
        return Err(SecretError::Unavailable(
            "Disposable identifier required".into(),
        ));
    }
    static STORES: OnceLock<Mutex<Stores>> = OnceLock::new();
    let mut stores = STORES.get_or_init(Mutex::default).lock().unwrap();
    let entries = stores.entry(identifier.into()).or_default().clone();
    Ok(Box::new(IsolatedSecrets { entries }))
}

impl SecretStore for IsolatedSecrets {
    fn get(&self, name: &str) -> Result<Option<String>, SecretError> {
        Ok(self
            .entries
            .lock()
            .unwrap()
            .get(name)
            .map(|value| value.to_string()))
    }

    fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        self.entries
            .lock()
            .unwrap()
            .insert(name.into(), Zeroizing::new(value.into()));
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        self.entries.lock().unwrap().remove(name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_tauri_resolvers_stay_inside_the_disposable_root() {
        const CHILD: &str = "NOSTUVA_ISOLATION_RESOLVER_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let temporary = tempfile::tempdir().unwrap();
            let root = temporary.path().canonicalize().unwrap();
            let home = root.join("home");
            let temp = root.join("tmp");
            std::fs::create_dir(&home).unwrap();
            std::fs::create_dir(&temp).unwrap();
            std::fs::write(
                root.join("plan.json"),
                serde_json::to_vec(&serde_json::json!({
                    "root": root, "token": "0123456789abcdef0123456789abcdef"
                }))
                .unwrap(),
            )
            .unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "dev_isolation::tests::real_tauri_resolvers_stay_inside_the_disposable_root",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(CHILD, "1")
                .env("HOME", &home)
                .env("CFFIXED_USER_HOME", &home)
                .env("TMPDIR", &temp)
                .env("NOSTUVA_DEV_SANDBOX", &root)
                .env("NOSTUVA_DEV_ANALYSIS", "0")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success(),
                "{stdout}\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(stdout.contains("1 passed; 0 failed"));
            println!("{stdout}");
            return;
        }
        let root = PathBuf::from(std::env::var_os("NOSTUVA_DEV_SANDBOX").unwrap());
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        configure(context.config_mut()).unwrap();
        let app = tauri::test::mock_builder().build(context).unwrap();
        let paths = [
            app.path().app_config_dir().unwrap(),
            app.path().app_data_dir().unwrap(),
            app.path().app_local_data_dir().unwrap(),
            app.path().app_cache_dir().unwrap(),
            app.path().app_log_dir().unwrap(),
        ];
        assert!(paths.iter().all(|path| path.starts_with(&root)));
        assert_eq!(app.path().home_dir().unwrap(), root.join("home"));
        println!(
            "resolver containment: {}",
            serde_json::to_string(&paths).unwrap()
        );
        assert!(!root.join("library/com.nostuva.app.dev/memories.db").exists());
    }

    #[test]
    fn disposable_secrets_never_use_or_share_an_os_keychain() {
        let first = secret_store("com.nostuva.app.dev.fixture.first").unwrap();
        let second = secret_store("com.nostuva.app.dev.fixture.second").unwrap();
        first.set("key", "disposable").unwrap();
        assert_eq!(first.get("key").unwrap().as_deref(), Some("disposable"));
        assert_eq!(second.get("key").unwrap(), None);
        first.delete("key").unwrap();
        assert_eq!(first.get("key").unwrap(), None);
        assert!(secret_store("com.nostuva.app.dev").is_err());
    }

    #[test]
    fn a_root_requires_the_same_canonical_home_and_plan() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let mut plan = Plan {
            root: root.clone(),
            token: "0123456789abcdef0123456789abcdef".into(),
        };
        let home = root.join("home");
        assert!(validate_root(&root, &plan, &home, &home).is_ok());
        assert!(validate_root(&root, &plan, Path::new("/existing"), &home).is_err());
        assert!(validate_root(&root, &plan, &home, Path::new("/existing")).is_err());
        plan.root = PathBuf::from("/existing");
        assert!(validate_root(&root, &plan, &home, &home).is_err());
    }

    #[test]
    fn an_invalid_identifier_token_is_refused() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let home = root.join("home");
        for token in ["", "../existing", "0123456789abcdef0123456789abcdeg"] {
            let plan = Plan {
                root: root.clone(),
                token: token.into(),
            };
            assert!(validate_root(&root, &plan, &home, &home).is_err());
        }
    }
}
