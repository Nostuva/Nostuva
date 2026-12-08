use super::fixture::*;
use crate::aggregate::{SpaceDescriptorV1, TagDescriptorV1};
use crate::vault::{
    inspect_blob, open_memory, open_profile, seal_memory, seal_profile, ObjectId, ObjectRole,
    SealedProfile, VaultError,
};

fn profile() -> SealedProfile {
    SealedProfile::new(
        SpaceDescriptorV1 {
            id: "0123456789abcdef0123456789abcdef".to_string(),
            name: Some(format!("name {SENTINEL}")),
            slug: format!("slug-{SENTINEL}"),
            query_string: format!("query {SENTINEL}"),
            hide_from_dashboard: false,
            backdrop: None,
            icon: Some("lock".to_string()),
            image: None,
            created_at: 1_760_000_000_000,
            updated_at: 1_760_000_000_001,
            locked_tags: vec![crate::tags::tag_key(&format!("tag-{SENTINEL}"))],
        },
        vec![
            TagDescriptorV1 {
                tag_key: "zeta".to_string(),
                tag_name: "zeta".to_string(),
                color: None,
                icon: None,
                system_behavior: None,
            },
            TagDescriptorV1 {
                tag_key: crate::tags::tag_key(&format!("tag-{SENTINEL}")),
                tag_name: format!("tag-{SENTINEL}"),
                color: Some("#112233".to_string()),
                icon: None,
                system_behavior: None,
            },
        ],
        vec![
            object_ref(ObjectId::from_bytes([9; 16]), ObjectRole::Original),
            object_ref(ObjectId::from_bytes([1; 16]), ObjectRole::Original),
        ],
    )
}

#[test]
fn concurrent_profile_edits_keep_both_fields_independent_of_wall_clocks() {
    use crate::sync::versions::DeviceId;

    let mut base = profile();
    base.record_revision(&DeviceId::parse("origin").unwrap(), None)
        .unwrap();
    let mut renamed = base.clone();
    renamed.space.name = Some("Renamed".into());
    renamed.space.updated_at = 1;
    renamed
        .record_revision(&DeviceId::parse("alpha").unwrap(), Some(&base))
        .unwrap();
    let mut scene = base.clone();
    scene.space.backdrop = Some("station".into());
    scene.space.updated_at = i64::MAX;
    scene
        .record_revision(&DeviceId::parse("beta").unwrap(), Some(&base))
        .unwrap();

    let merge = |first, second| crate::vault::profile::merge_profiles(vec![first, second]).unwrap();
    let merged = merge(renamed.clone(), scene.clone());
    assert_eq!(merged, merge(scene, renamed));
    assert_eq!(merged.space.name.as_deref(), Some("Renamed"));
    assert_eq!(merged.space.backdrop.as_deref(), Some("station"));

    let mut cards = merged.clone();
    cards.space.backdrop = None;
    cards.space.updated_at = 0;
    cards
        .record_revision(&DeviceId::parse("alpha").unwrap(), Some(&merged))
        .unwrap();
    let merged = merge(cards, merged);
    assert_eq!(merged.space.backdrop, None);
    assert_eq!(merged.space.name.as_deref(), Some("Renamed"));
}

#[test]
fn a_profile_roundtrips_in_canonical_order() {
    let sealed = seal_profile(&space(), &profile()).unwrap();
    let opened = open_profile(&space(), &sealed.bytes).unwrap();
    let names: Vec<_> = opened.tags.iter().map(|t| t.tag_name.as_str()).collect();
    assert_eq!(names, vec![format!("tag-{SENTINEL}").as_str(), "zeta"]);
    assert!(opened.object_refs[0].object_id < opened.object_refs[1].object_id);
}

#[test]
fn a_profile_blob_looks_like_any_other_padded_blob_from_outside() {
    let sealed = seal_profile(&space(), &profile()).unwrap();
    let outer = inspect_blob(&sealed.bytes).unwrap();
    assert_eq!(outer.space_id, space().space_id());
    assert!(!contains(&sealed.bytes, SENTINEL.as_bytes()));
}

#[test]
fn a_profile_and_a_memory_blob_cannot_be_opened_as_each_other() {
    let profile_blob = seal_profile(&space(), &profile()).unwrap();
    let memory_blob = seal_memory(&space(), &sentinel_memory()).unwrap();
    assert!(matches!(
        open_memory(&space(), &profile_blob.bytes),
        Err(VaultError::AuthenticationFailed)
    ));
    assert!(matches!(
        open_profile(&space(), &memory_blob.bytes),
        Err(VaultError::AuthenticationFailed)
    ));
}

#[test]
fn another_spaces_key_cannot_open_a_profile() {
    let sealed = seal_profile(&space(), &profile()).unwrap();
    assert!(open_profile(&space_with_key(0x33, 0x22), &sealed.bytes).is_err());
    assert!(open_profile(&space_with_key(0x11, 0x44), &sealed.bytes).is_err());
}

#[test]
fn flipping_any_ciphertext_byte_is_detected() {
    let sealed = seal_profile(&space(), &profile()).unwrap();
    for index in (crate::vault::OUTER_HEADER_LEN..sealed.bytes.len()).step_by(97) {
        let mut tampered = sealed.bytes.clone();
        tampered[index] ^= 1;
        assert!(open_profile(&space(), &tampered).is_err());
    }
}

#[test]
fn duplicate_tags_are_refused() {
    let mut duplicated = profile();
    duplicated.tags.push(duplicated.tags[0].clone());
    assert!(seal_profile(&space(), &duplicated).is_err());
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn a_profile_version_vector_roundtrips_inside_the_ciphertext() {
    let mut current = profile();
    let device = crate::sync::versions::DeviceId::parse("private-origin").unwrap();
    current.record_revision(&device, None).unwrap();
    let sealed = seal_profile(&space(), &current).unwrap();
    let opened = open_profile(&space(), &sealed.bytes).unwrap();
    assert_eq!(opened.vector.counter(device.as_str()), 1);
    assert!(opened.private_membership.is_none());
    assert!(!contains(&sealed.bytes, device.as_str().as_bytes()));
}

#[test]
fn a_retired_profile_stays_retired_whatever_it_merges_with() {
    use crate::sync::versions::DeviceId;

    let mut base = profile();
    base.record_revision(&DeviceId::parse("origin").unwrap(), None)
        .unwrap();
    let mut retired = base.clone();
    retired.retired = true;
    retired
        .record_revision(&DeviceId::parse("alpha").unwrap(), Some(&base))
        .unwrap();
    let mut renamed = base.clone();
    renamed.space.name = Some("Renamed later".into());
    renamed.space.updated_at = i64::MAX;
    renamed
        .record_revision(&DeviceId::parse("beta").unwrap(), Some(&base))
        .unwrap();

    let merge = |first, second| crate::vault::profile::merge_profiles(vec![first, second]).unwrap();
    assert!(merge(retired.clone(), renamed.clone()).retired);
    assert!(merge(renamed, retired.clone()).retired);
    assert!(!merge(base.clone(), base).retired);
    let bytes = seal_profile(&space(), &retired).unwrap().bytes;
    assert!(open_profile(&space(), &bytes).unwrap().retired);
}

#[test]
fn a_profile_revision_after_a_restore_counts_above_the_floor() {
    use crate::sync::versions::{floor, DeviceId};

    let device = DeviceId::parse("profile-restored").unwrap();
    floor::raise(device.as_str(), 40);
    let mut base = profile();
    base.record_revision(&device, None).unwrap();
    assert_eq!(base.vector.counter(device.as_str()), 41);
}
