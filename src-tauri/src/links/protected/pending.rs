use std::collections::HashSet;
use std::sync::Mutex;

use once_cell::sync::Lazy;

type Key = (String, String, u64);

static PENDING: Lazy<Mutex<HashSet<Key>>> = Lazy::new(|| Mutex::new(HashSet::new()));

pub(super) struct Reservation(Key);

pub(super) fn reserve(space_id: &str, memory_id: &str, epoch: u64) -> Result<Reservation, String> {
    let key = (space_id.to_string(), memory_id.to_string(), epoch);
    if !PENDING
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(key.clone())
    {
        return Err("This protected link is already being captured".into());
    }
    Ok(Reservation(key))
}

impl Drop for Reservation {
    fn drop(&mut self) {
        PENDING
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_admission_is_unique_until_cleanup_and_scoped_to_the_session() {
        let active = reserve("fixture-space", "fixture-link", 10).unwrap();
        assert!(reserve("fixture-space", "fixture-link", 10).is_err());
        let successor = reserve("fixture-space", "fixture-link", 11).unwrap();
        drop(active);
        assert!(reserve("fixture-space", "fixture-link", 10).is_ok());
        drop(successor);
    }
}
