use tauri::AppHandle;

#[cfg(target_os = "android")]
mod android_store;
#[cfg(not(target_os = "android"))]
mod keyring_store;

pub const OPENROUTER_API_KEY: &str = "openrouter_api_key";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretError {
    Unavailable(String),
    Unreadable(String),
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SecretError::Unavailable(message) | SecretError::Unreadable(message) => {
                f.write_str(message)
            }
        }
    }
}

impl From<SecretError> for String {
    fn from(error: SecretError) -> Self {
        error.to_string()
    }
}

pub trait SecretStore: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<String>, SecretError>;
    fn set(&self, name: &str, value: &str) -> Result<(), SecretError>;
    fn delete(&self, name: &str) -> Result<(), SecretError>;
}

#[cfg(all(not(target_os = "android"), not(feature = "macos-fixture")))]
pub fn app_store(app: &AppHandle) -> Result<Box<dyn SecretStore>, SecretError> {
    #[cfg(all(desktop, debug_assertions))]
    if std::env::var_os("NOSTUVA_DEV_SANDBOX").is_some() {
        return crate::dev_isolation::secret_store(&app.config().identifier);
    }
    Ok(Box::new(keyring_store::KeyringStore::new(
        app.config().identifier.clone(),
    )))
}

#[cfg(feature = "macos-fixture")]
pub fn app_store(_app: &AppHandle) -> Result<Box<dyn SecretStore>, SecretError> {
    Err(SecretError::Unavailable("OS keychain is unavailable in the macOS fixture".into()))
}

#[cfg(target_os = "android")]
pub fn app_store(app: &AppHandle) -> Result<Box<dyn SecretStore>, SecretError> {
    android_store::AndroidKeystoreStore::for_app(app).map(|store| Box::new(store) as _)
}

pub fn openrouter_api_key(app: &AppHandle) -> Result<Option<String>, String> {
    let key = app_store(app)?.get(OPENROUTER_API_KEY)?;
    Ok(key.filter(|key| !key.trim().is_empty()))
}

pub fn set_openrouter_api_key(app: &AppHandle, key: &str) -> Result<(), String> {
    app_store(app)?
        .set(OPENROUTER_API_KEY, key.trim())
        .map_err(String::from)
}

pub fn clear_openrouter_api_key(app: &AppHandle) -> Result<(), String> {
    app_store(app)?
        .delete(OPENROUTER_API_KEY)
        .map_err(String::from)
}

#[cfg(test)]
pub mod testing {
    use super::{SecretError, SecretStore};
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    pub struct MemoryStore {
        pub secrets: Mutex<HashMap<String, String>>,
        pub fail_writes: bool,
        pub unavailable: bool,
    }

    impl MemoryStore {
        pub fn snapshot(&self) -> HashMap<String, String> {
            self.secrets.lock().unwrap().clone()
        }
    }

    impl SecretStore for MemoryStore {
        fn get(&self, name: &str) -> Result<Option<String>, SecretError> {
            if self.unavailable {
                return Err(SecretError::Unavailable("no secret service".to_string()));
            }
            Ok(self.secrets.lock().unwrap().get(name).cloned())
        }

        fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
            if self.fail_writes || self.unavailable {
                return Err(SecretError::Unavailable("keychain locked".to_string()));
            }
            self.secrets
                .lock()
                .unwrap()
                .insert(name.to_string(), value.to_string());
            Ok(())
        }

        fn delete(&self, name: &str) -> Result<(), SecretError> {
            self.secrets.lock().unwrap().remove(name);
            Ok(())
        }
    }
}
