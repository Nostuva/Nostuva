use iroh::SecretKey;

use crate::secrets::{SecretError, SecretStore};

const ENDPOINT_KEY_NAME: &str = "sync_endpoint_key";

fn decode_key(stored: &str) -> Option<SecretKey> {
    let bytes: [u8; 32] = hex::decode(stored.trim()).ok()?.try_into().ok()?;
    Some(SecretKey::from_bytes(&bytes))
}

pub fn load_or_create_endpoint_key(store: &dyn SecretStore) -> Result<SecretKey, SecretError> {
    match store.get(ENDPOINT_KEY_NAME)? {
        Some(stored) => {
            if let Some(key) = decode_key(&stored) {
                return Ok(key);
            }
            log::warn!("Stored sync transport key is unreadable; generating a new one");
        }
        None => log::info!("Generating the sync transport key for this device"),
    }
    let key = SecretKey::generate();
    store.set(ENDPOINT_KEY_NAME, &hex::encode(key.to_bytes()))?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::testing::MemoryStore;

    #[test]
    fn first_call_creates_and_second_call_returns_the_same_key() {
        let store = MemoryStore::default();
        let first = load_or_create_endpoint_key(&store).unwrap();
        let second = load_or_create_endpoint_key(&store).unwrap();
        assert_eq!(first.public(), second.public());
        assert_eq!(store.snapshot().len(), 1);
    }

    #[test]
    fn keys_are_random_per_device() {
        let one = load_or_create_endpoint_key(&MemoryStore::default()).unwrap();
        let two = load_or_create_endpoint_key(&MemoryStore::default()).unwrap();
        assert_ne!(one.public(), two.public());
    }

    #[test]
    fn unreadable_stored_value_is_replaced_with_a_fresh_key() {
        let store = MemoryStore::default();
        store.set(ENDPOINT_KEY_NAME, "not hex").unwrap();
        let key = load_or_create_endpoint_key(&store).unwrap();
        let reloaded = load_or_create_endpoint_key(&store).unwrap();
        assert_eq!(key.public(), reloaded.public());
    }

    #[test]
    fn unavailable_store_is_an_error_not_a_silent_ephemeral_key() {
        let store = MemoryStore {
            unavailable: true,
            ..Default::default()
        };
        assert!(matches!(
            load_or_create_endpoint_key(&store),
            Err(SecretError::Unavailable(_))
        ));
    }

    #[test]
    fn failed_write_surfaces_instead_of_using_an_unpersisted_key() {
        let store = MemoryStore {
            fail_writes: true,
            ..Default::default()
        };
        assert!(load_or_create_endpoint_key(&store).is_err());
    }

    #[test]
    fn persisted_form_is_hex_of_the_secret_bytes_only() {
        let store = MemoryStore::default();
        let key = load_or_create_endpoint_key(&store).unwrap();
        let stored = store.snapshot().remove(ENDPOINT_KEY_NAME).unwrap();
        assert_eq!(stored, hex::encode(key.to_bytes()));
    }
}
