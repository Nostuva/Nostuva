use super::{SecretError, SecretStore};

#[cfg(not(target_os = "ios"))]
use keyring::{Entry, Error};
#[cfg(target_os = "ios")]
use keyring_core::{Entry, Error};

#[cfg(target_os = "ios")]
fn ensure_default_store() -> Result<(), String> {
    use std::sync::OnceLock;
    static STORE: OnceLock<Result<(), String>> = OnceLock::new();
    STORE
        .get_or_init(|| {
            apple_native_keyring_store::protected::Store::new()
                .map(|store| keyring_core::set_default_store(store))
                .map_err(|e| format!("Keychain store failed: {e}"))
        })
        .clone()
}

#[cfg(not(target_os = "ios"))]
fn ensure_default_store() -> Result<(), String> {
    Ok(())
}

pub struct KeyringStore {
    service: String,
}

impl KeyringStore {
    pub fn new(service: String) -> Self {
        Self { service }
    }

    fn entry(&self, name: &str) -> Result<Entry, SecretError> {
        ensure_default_store().map_err(SecretError::Unavailable)?;
        Entry::new(&self.service, name)
            .map_err(|e| SecretError::Unavailable(format!("Keychain entry failed: {e}")))
    }
}

fn classify(action: &str, error: Error) -> SecretError {
    let message = format!("Keychain {action} failed: {error}");
    match error {
        Error::BadEncoding(_) | Error::BadDataFormat(..) | Error::BadStoreFormat(_) => {
            SecretError::Unreadable(message)
        }
        _ => SecretError::Unavailable(message),
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, name: &str) -> Result<Option<String>, SecretError> {
        match self.entry(name)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(classify("read", e)),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        self.entry(name)?
            .set_password(value)
            .map_err(|e| classify("write", e))
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        match self.entry(name)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(e) => Err(classify("delete", e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "touches the real OS keychain"]
    fn round_trips_through_the_os_keychain() {
        let store = KeyringStore::new("com.nostuva.app.test".to_string());
        store.delete("probe").unwrap();
        assert_eq!(store.get("probe").unwrap(), None);
        store.set("probe", "secret").unwrap();
        assert_eq!(store.get("probe").unwrap().as_deref(), Some("secret"));
        store.delete("probe").unwrap();
        assert_eq!(store.get("probe").unwrap(), None);
    }
}
