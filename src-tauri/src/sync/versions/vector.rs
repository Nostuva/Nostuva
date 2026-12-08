use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::error::VersionError;

pub const MAX_VECTOR_ENTRIES: usize = 64;
pub const MAX_DEVICE_ID_LEN: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId(String);

impl DeviceId {
    pub fn parse(text: &str) -> Result<Self, VersionError> {
        let valid = !text.is_empty()
            && text.len() <= MAX_DEVICE_ID_LEN
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'));
        if valid {
            Ok(Self(text.to_string()))
        } else {
            Err(VersionError::InvalidDeviceId(text.to_string()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Causality {
    Equal,
    Dominates,
    Dominated,
    Concurrent,
}

impl Causality {
    pub fn is_after(self) -> bool {
        self == Causality::Dominates
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VersionVector(BTreeMap<String, i64>);

impl VersionVector {
    pub fn from_entries(
        entries: impl IntoIterator<Item = (String, i64)>,
    ) -> Result<Self, VersionError> {
        let vector = Self(entries.into_iter().collect());
        vector.validate()?;
        Ok(vector)
    }

    pub fn from_json(text: &str) -> Result<Self, VersionError> {
        let vector: Self = serde_json::from_str(text)
            .map_err(|error| VersionError::invalid(format!("vector: {error}")))?;
        vector.validate()?;
        Ok(vector)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a map of strings to integers always serializes")
    }

    pub fn counter(&self, device: &str) -> i64 {
        self.0.get(device).copied().unwrap_or(0)
    }

    pub fn entries(&self) -> impl Iterator<Item = (&str, i64)> {
        self.0
            .iter()
            .map(|(device, counter)| (device.as_str(), *counter))
    }

    pub fn compare(&self, other: &Self) -> Causality {
        let mut ahead = false;
        let mut behind = false;
        for device in self.0.keys().chain(other.0.keys()) {
            let (mine, theirs) = (self.counter(device), other.counter(device));
            ahead |= mine > theirs;
            behind |= mine < theirs;
        }
        match (ahead, behind) {
            (false, false) => Causality::Equal,
            (true, false) => Causality::Dominates,
            (false, true) => Causality::Dominated,
            (true, true) => Causality::Concurrent,
        }
    }

    pub fn covers(&self, other: &Self) -> bool {
        matches!(self.compare(other), Causality::Equal | Causality::Dominates)
    }

    pub fn merged(&self, other: &Self) -> Self {
        let mut merged = self.0.clone();
        for (device, counter) in &other.0 {
            let entry = merged.entry(device.clone()).or_insert(0);
            *entry = (*entry).max(*counter);
        }
        Self(merged)
    }

    pub fn advanced(&self, device: &DeviceId) -> (Self, i64) {
        let dot = self.counter(device.as_str()).max(super::floor::floor_for(device.as_str())) + 1;
        super::floor::note_issued(device.as_str(), dot);
        let mut next = self.0.clone();
        next.insert(device.as_str().to_string(), dot);
        (Self(next), dot)
    }

    fn validate(&self) -> Result<(), VersionError> {
        if self.0.len() > MAX_VECTOR_ENTRIES {
            return Err(VersionError::invalid(format!(
                "vector has {} entries, limit is {MAX_VECTOR_ENTRIES}",
                self.0.len()
            )));
        }
        for (device, counter) in &self.0 {
            DeviceId::parse(device)?;
            if *counter < 1 {
                return Err(VersionError::invalid("vector counters start at 1"));
            }
        }
        Ok(())
    }
}
