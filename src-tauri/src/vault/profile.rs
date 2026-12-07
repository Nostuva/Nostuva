use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::blob::{open_payload, seal_payload, PayloadKind, SealedBlob};
use super::descriptor::NONCE_LEN;
use super::error::VaultError;
use super::header::{ObjectRef, MAX_OBJECT_REFS};
use super::ids::BlobId;
use super::keys::UnlockedSpace;
use crate::aggregate::{Package, SpaceDescriptorV1, TagDescriptorV1, MAX_ENCODED_BYTES};
use crate::sync::versions::{DeviceId, VersionVector};

pub const PROFILE_FORMAT: u32 = 3;
const MAX_PROFILE_TAGS: usize = 100_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldVersions {
    name: VersionVector,
    icon: VersionVector,
    cover: VersionVector,
    backdrop: VersionVector,
    query: VersionVector,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedProfile {
    pub format: u32,
    pub space: SpaceDescriptorV1,
    pub tags: Vec<TagDescriptorV1>,
    pub object_refs: Vec<ObjectRef>,
    pub vector: VersionVector,
    fields: FieldVersions,
    #[serde(skip)]
    pub automatic: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_membership: Option<super::private_membership::PrivateMembership>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retired: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_into: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub retired_renamed: BTreeMap<String, String>,
}

impl SealedProfile {
    pub fn new(
        space: SpaceDescriptorV1,
        tags: Vec<TagDescriptorV1>,
        object_refs: Vec<ObjectRef>,
    ) -> Self {
        let automatic =
            crate::automatic_spaces::query::SavedQuery::is_automatic(&space.query_string);
        Self {
            format: PROFILE_FORMAT,
            automatic,
            space,
            tags,
            object_refs,
            vector: VersionVector::default(),
            fields: FieldVersions::default(),
            private_membership: None,
            retired: false,
            retired_into: None,
            retired_renamed: BTreeMap::new(),
        }
    }

    pub fn record_revision(
        &mut self,
        device: &DeviceId,
        previous: Option<&Self>,
    ) -> Result<(), VaultError> {
        let base = previous.map_or_else(VersionVector::default, |profile| profile.vector.clone());
        if base.counter(device.as_str()) == i64::MAX {
            return Err(VaultError::header("profile version counter exhausted"));
        }
        self.vector = base.advanced(device).0;
        if let Some(previous) = previous {
            self.fields = previous.fields.clone();
        }
        if previous.is_none_or(|old| {
            (old.space.name.as_ref(), &old.space.slug)
                != (self.space.name.as_ref(), &self.space.slug)
        }) {
            self.fields.name = self.vector.clone();
        }
        if previous.is_none_or(|old| old.space.icon != self.space.icon) {
            self.fields.icon = self.vector.clone();
        }
        if previous.is_none_or(|old| {
            old.space.image != self.space.image || old.object_refs != self.object_refs
        }) {
            self.fields.cover = self.vector.clone();
        }
        if previous.is_none_or(|old| old.space.backdrop != self.space.backdrop) {
            self.fields.backdrop = self.vector.clone();
        }
        if previous.is_none_or(|old| old.space.query_string != self.space.query_string) {
            self.fields.query = self.vector.clone();
        }
        Ok(())
    }

    pub fn supersedes(&self, other: &Self) -> bool {
        self.vector.compare(&other.vector).is_after()
            && other.private_membership.as_ref().is_none_or(|state| {
                self.private_membership
                    .as_ref()
                    .is_some_and(|mine| mine.covers(state))
            })
            && !field_order(
                &self.fields.name,
                &other.fields.name,
                &(&self.space.name, &self.space.slug),
                &(&other.space.name, &other.space.slug),
            )
            .is_lt()
            && !field_order(
                &self.fields.icon,
                &other.fields.icon,
                &self.space.icon,
                &other.space.icon,
            )
            .is_lt()
            && !field_order(
                &self.fields.backdrop,
                &other.fields.backdrop,
                &self.space.backdrop,
                &other.space.backdrop,
            )
            .is_lt()
            && !field_order(
                &self.fields.query,
                &other.fields.query,
                &self.space.query_string,
                &other.space.query_string,
            )
            .is_lt()
            && !field_order(
                &self.fields.cover,
                &other.fields.cover,
                &(&self.space.image, &self.object_refs),
                &(&other.space.image, &other.object_refs),
            )
            .is_lt()
            && other.tags.iter().all(|tag| {
                self.tags
                    .binary_search_by(|mine| mine.tag_key.cmp(&tag.tag_key))
                    .is_ok_and(|at| !stable_value_order(&self.tags[at], tag).is_lt())
            })
    }

    fn canonical(&self) -> Self {
        let mut canonical = self.clone();
        canonical.tags.sort_by(|a, b| a.tag_key.cmp(&b.tag_key));
        canonical.object_refs.sort_by_key(|r| r.object_id);
        canonical
    }

    fn validate(&self) -> Result<(), VaultError> {
        if self.format != PROFILE_FORMAT {
            return Err(VaultError::UnsupportedFormat {
                found: self.format,
                supported: PROFILE_FORMAT,
            });
        }
        self.space
            .validate()
            .map_err(|e| VaultError::header(e.to_string()))?;
        for vector in [
            &self.vector,
            &self.fields.name,
            &self.fields.icon,
            &self.fields.cover,
            &self.fields.backdrop,
            &self.fields.query,
        ] {
            VersionVector::from_entries(
                vector
                    .entries()
                    .map(|(device, counter)| (device.to_string(), counter)),
            )
            .map_err(|error| VaultError::header(error.to_string()))?;
            if !self.vector.covers(vector) {
                return Err(VaultError::header(
                    "profile version does not cover its fields",
                ));
            }
        }
        for tag in &self.tags {
            tag.validate()
                .map_err(|e| VaultError::header(e.to_string()))?;
        }
        let keys: BTreeSet<&str> = self.tags.iter().map(|t| t.tag_key.as_str()).collect();
        let ids: BTreeSet<_> = self.object_refs.iter().map(|r| r.object_id).collect();
        if keys.len() != self.tags.len()
            || self.tags.len() > MAX_PROFILE_TAGS
            || ids.len() != self.object_refs.len()
            || self.object_refs.len() > MAX_OBJECT_REFS
        {
            return Err(VaultError::header("duplicate or too many profile entries"));
        }
        Ok(())
    }

    fn encode(&self) -> Result<Vec<u8>, VaultError> {
        let canonical = self.canonical();
        canonical.validate()?;
        let bytes =
            serde_json::to_vec(&canonical).map_err(|e| VaultError::header(e.to_string()))?;
        if bytes.len() > MAX_ENCODED_BYTES {
            return Err(VaultError::TooLarge {
                bytes: bytes.len() as u64,
                limit: MAX_ENCODED_BYTES as u64,
            });
        }
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, VaultError> {
        if bytes.len() > MAX_ENCODED_BYTES {
            return Err(VaultError::TooLarge {
                bytes: bytes.len() as u64,
                limit: MAX_ENCODED_BYTES as u64,
            });
        }
        let mut profile: Self =
            serde_json::from_slice(bytes).map_err(|e| VaultError::header(e.to_string()))?;
        profile.automatic =
            crate::automatic_spaces::query::SavedQuery::is_automatic(&profile.space.query_string);
        profile.validate()?;
        if profile.encode()? != bytes {
            return Err(VaultError::header("not in canonical form"));
        }
        Ok(profile)
    }
}

pub fn seal_profile(
    space: &UnlockedSpace,
    profile: &SealedProfile,
) -> Result<SealedBlob, VaultError> {
    let mut nonce = [0u8; NONCE_LEN];
    rand::fill(&mut nonce);
    seal_payload(
        space,
        PayloadKind::Profile,
        &profile.encode()?,
        BlobId::random(),
        nonce,
    )
}

pub fn open_profile(space: &UnlockedSpace, bytes: &[u8]) -> Result<SealedProfile, VaultError> {
    let plaintext = open_payload(space, PayloadKind::Profile, bytes)?;
    let end = plaintext
        .iter()
        .rposition(|byte| *byte != 0)
        .map_or(0, |last| last + 1);
    SealedProfile::decode(&plaintext[..end])
}

pub fn merge_profiles(profiles: Vec<SealedProfile>) -> Option<SealedProfile> {
    let mut profiles = profiles.into_iter();
    let mut merged = profiles.next()?;
    let mut name = (
        merged.space.name.take(),
        std::mem::take(&mut merged.space.slug),
    );
    let mut cover = (
        merged.space.image.take(),
        std::mem::take(&mut merged.object_refs),
    );
    let mut tags: BTreeMap<_, _> = merged
        .tags
        .into_iter()
        .map(|tag| (tag.tag_key.clone(), tag))
        .collect();
    for profile in profiles {
        let space = profile.space;
        let versions = profile.fields;
        merge_field(
            &mut name,
            &mut merged.fields.name,
            (space.name, space.slug),
            versions.name,
        );
        merge_field(
            &mut merged.space.icon,
            &mut merged.fields.icon,
            space.icon,
            versions.icon,
        );
        merge_field(
            &mut cover,
            &mut merged.fields.cover,
            (space.image, profile.object_refs),
            versions.cover,
        );
        merge_field(
            &mut merged.space.backdrop,
            &mut merged.fields.backdrop,
            space.backdrop,
            versions.backdrop,
        );
        merge_field(
            &mut merged.space.query_string,
            &mut merged.fields.query,
            space.query_string,
            versions.query,
        );
        merged.vector = merged.vector.merged(&profile.vector);
        merged.retired |= profile.retired;
        merged.retired_into = merged.retired_into.max(profile.retired_into);
        for (old_id, new_id) in profile.retired_renamed {
            merged.retired_renamed.entry(old_id).or_insert(new_id);
        }
        merged.space.updated_at = merged.space.updated_at.max(space.updated_at);
        for tag in profile.tags {
            let existing = tags
                .entry(tag.tag_key.clone())
                .or_insert_with(|| tag.clone());
            if stable_value_order(&tag, existing).is_gt() {
                *existing = tag;
            }
        }
        if let Some(other) = profile.private_membership {
            merged
                .private_membership
                .get_or_insert_default()
                .merge(&other);
        }
    }
    (merged.space.name, merged.space.slug) = name;
    (merged.space.image, merged.object_refs) = cover;
    merged.tags = tags.into_values().collect();
    merged.automatic =
        crate::automatic_spaces::query::SavedQuery::is_automatic(&merged.space.query_string);
    Some(merged)
}

fn merge_field<T: PartialEq + Serialize>(
    value: &mut T,
    version: &mut VersionVector,
    next: T,
    next_version: VersionVector,
) {
    if field_order(&next_version, version, &next, value).is_gt() {
        *value = next;
        *version = next_version;
    }
}

fn field_order<T: PartialEq + Serialize>(
    left: &VersionVector,
    right: &VersionVector,
    left_value: &T,
    right_value: &T,
) -> Ordering {
    // The total order extends causal ordering and gives concurrent writes the same winner on every device.
    let weight = |vector: &VersionVector| {
        vector
            .entries()
            .map(|(_, counter)| i128::from(counter))
            .sum::<i128>()
    };
    weight(left)
        .cmp(&weight(right))
        .then_with(|| left.entries().cmp(right.entries()))
        .then_with(|| stable_value_order(left_value, right_value))
}

fn stable_value_order<T: PartialEq + Serialize>(left: &T, right: &T) -> Ordering {
    if left == right {
        return Ordering::Equal;
    }
    serde_json::to_vec(left)
        .expect("validated profile field")
        .cmp(&serde_json::to_vec(right).expect("validated profile field"))
}
