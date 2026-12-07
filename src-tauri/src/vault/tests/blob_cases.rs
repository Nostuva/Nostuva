use std::collections::HashSet;

use super::fixture::*;
use crate::vault::{
    inspect_blob, is_bucket, open_memory, seal_memory, ObjectId, ObjectRole, VaultError,
    OUTER_HEADER_LEN,
};

fn sealed_bytes() -> Vec<u8> {
    seal_memory(&space(), &sentinel_memory()).unwrap().bytes
}

#[test]
fn a_memory_roundtrips_through_a_sealed_blob() {
    let memory = sentinel_memory();
    let sealed = seal_memory(&space(), &memory).unwrap();
    assert_eq!(open_memory(&space(), &sealed.bytes).unwrap(), memory);
}

#[test]
fn a_tombstone_roundtrips_without_an_aggregate() {
    let memory = tombstone_memory();
    let sealed = seal_memory(&space(), &memory).unwrap();
    let opened = open_memory(&space(), &sealed.bytes).unwrap();
    assert!(opened.aggregate.is_none() && opened.header.tombstone);
    assert_eq!(opened, memory);
}

#[test]
fn object_references_travel_inside_the_header_in_canonical_order() {
    let mut memory = sentinel_memory();
    let (low, high) = (ObjectId::from_bytes([1; 16]), ObjectId::from_bytes([9; 16]));
    memory.header.object_refs = vec![
        object_ref(high, ObjectRole::Thumbnail),
        object_ref(low, ObjectRole::Original),
    ];
    let sealed = seal_memory(&space(), &memory).unwrap();
    let opened = open_memory(&space(), &sealed.bytes).unwrap();
    let ids: Vec<_> = opened
        .header
        .object_refs
        .iter()
        .map(|r| r.object_id)
        .collect();
    assert_eq!(ids, vec![low, high]);
}

#[test]
fn the_outer_layer_names_only_the_space_the_blob_and_the_padded_length() {
    let sealed = seal_memory(&space(), &sentinel_memory()).unwrap();
    let outer = inspect_blob(&sealed.bytes).unwrap();
    assert_eq!(outer.space_id, space().space_id());
    assert_eq!(outer.blob_id, sealed.blob_id);
    assert_eq!(outer.padded_len as usize, sealed.bytes.len());
}

#[test]
fn sealed_blobs_are_padded_to_buckets_and_hide_the_exact_size() {
    let sizes: Vec<usize> = [0usize, 10, 500, 2000, 3000]
        .iter()
        .map(|extra| {
            let memory = live_memory("t", &"b".repeat(*extra));
            seal_memory(&space(), &memory).unwrap().bytes.len()
        })
        .collect();
    assert!(sizes.iter().all(|size| is_bucket(*size)));
    assert!(sizes.iter().all(|size| *size == 4096), "{sizes:?}");
}

#[test]
fn larger_bodies_land_in_the_next_bucket_and_huge_ones_in_whole_mebibytes() {
    let medium = seal_memory(&space(), &live_memory("t", &"b".repeat(30_000))).unwrap();
    assert_eq!(medium.bytes.len(), 32 * 1024);
    let huge = seal_memory(&space(), &live_memory("t", &"b".repeat(1_500_000))).unwrap();
    assert_eq!(huge.bytes.len(), 2 * 1024 * 1024);
    assert_eq!(
        open_memory(&space(), &huge.bytes)
            .unwrap()
            .aggregate
            .unwrap()
            .memory
            .body
            .unwrap()
            .len(),
        1_500_000
    );
}

#[test]
fn nothing_identifying_appears_in_the_outer_bytes() {
    let sealed = seal_memory(&space(), &sentinel_memory()).unwrap();
    let forbidden: Vec<Vec<u8>> = vec![
        SENTINEL.as_bytes().to_vec(),
        MEMORY_ID.as_bytes().to_vec(),
        VERSION_ID.as_bytes().to_vec(),
        PARENT_ID.as_bytes().to_vec(),
        DEVICE.as_bytes().to_vec(),
        b"memory_id".to_vec(),
        b"version".to_vec(),
        b"tombstone".to_vec(),
        b"\"note\"".to_vec(),
        VERSION_CREATED_AT.to_string().into_bytes(),
        MEMORY_UPDATED_AT.to_string().into_bytes(),
        VERSION_CREATED_AT.to_be_bytes().to_vec(),
        VERSION_CREATED_AT.to_le_bytes().to_vec(),
        MEMORY_UPDATED_AT.to_be_bytes().to_vec(),
        MEMORY_UPDATED_AT.to_le_bytes().to_vec(),
        hex::decode(VERSION_ID).unwrap(),
        hex::decode(PARENT_ID).unwrap(),
    ];
    for needle in forbidden {
        assert!(
            !contains(&sealed.bytes, &needle),
            "found {:?}",
            String::from_utf8_lossy(&needle)
        );
    }
}

#[test]
fn the_ciphertext_is_not_structured_like_the_plaintext() {
    let sealed = seal_memory(&space(), &sentinel_memory()).unwrap();
    let body = &sealed.bytes[OUTER_HEADER_LEN..];
    let zero_run = body
        .windows(16)
        .filter(|w| w.iter().all(|b| *b == 0))
        .count();
    assert_eq!(zero_run, 0);
}

#[test]
fn sealing_the_same_memory_again_uses_a_fresh_nonce_blob_id_and_ciphertext() {
    let memory = sentinel_memory();
    let mut nonces = HashSet::new();
    let mut ids = HashSet::new();
    let mut bodies = HashSet::new();
    for _ in 0..200 {
        let sealed = seal_memory(&space(), &memory).unwrap();
        nonces.insert(sealed.bytes[OUTER_HEADER_LEN - 12..OUTER_HEADER_LEN].to_vec());
        ids.insert(sealed.blob_id);
        bodies.insert(sealed.bytes[OUTER_HEADER_LEN..].to_vec());
    }
    assert_eq!((nonces.len(), ids.len(), bodies.len()), (200, 200, 200));
}

#[test]
fn the_wrong_key_for_the_right_space_fails_authentication() {
    let sealed = sealed_bytes();
    let impostor = space_with_key(0x99, 0x22);
    assert!(matches!(
        open_memory(&impostor, &sealed),
        Err(VaultError::AuthenticationFailed)
    ));
}

#[test]
fn another_space_is_refused_before_any_decryption() {
    let sealed = sealed_bytes();
    assert!(matches!(
        open_memory(&space_with_key(0x11, 0x23), &sealed),
        Err(VaultError::WrongSpace)
    ));
}

#[test]
fn a_key_from_another_epoch_cannot_open_the_blob() {
    let sealed = sealed_bytes();
    let next_epoch = crate::vault::UnlockedSpace::new(
        space().space_id(),
        2,
        crate::vault::SpaceKey::from_bytes(zeroize::Zeroizing::new([0x11; 32])),
    );
    assert!(matches!(
        open_memory(&next_epoch, &sealed),
        Err(VaultError::AuthenticationFailed)
    ));
}

#[test]
fn changing_any_byte_of_the_outer_header_is_detected() {
    let sealed = sealed_bytes();
    for index in 0..OUTER_HEADER_LEN {
        let mut altered = sealed.clone();
        altered[index] ^= 0x01;
        assert!(
            open_memory(&space(), &altered).is_err(),
            "header byte {index} was accepted"
        );
    }
}

#[test]
fn changing_ciphertext_bytes_anywhere_is_detected() {
    let sealed = sealed_bytes();
    let last = sealed.len() - 1;
    let positions = [
        OUTER_HEADER_LEN,
        OUTER_HEADER_LEN + 1,
        100,
        1000,
        2048,
        4000,
        last - 15,
        last,
    ];
    for index in positions {
        let mut altered = sealed.clone();
        altered[index] ^= 0x80;
        assert!(
            matches!(
                open_memory(&space(), &altered),
                Err(VaultError::AuthenticationFailed)
            ),
            "{index}"
        );
    }
}

#[test]
fn truncated_or_extended_blobs_are_refused() {
    let sealed = sealed_bytes();
    assert!(open_memory(&space(), &sealed[..sealed.len() - 1]).is_err());
    assert!(open_memory(&space(), &[sealed.clone(), vec![0]].concat()).is_err());
    assert!(open_memory(&space(), &sealed[..OUTER_HEADER_LEN]).is_err());
    assert!(open_memory(&space(), &[]).is_err());
}

#[test]
fn blobs_cannot_swap_their_ids() {
    let first = seal_memory(&space(), &sentinel_memory()).unwrap();
    let second = seal_memory(&space(), &sentinel_memory()).unwrap();
    let mut swapped = first.bytes.clone();
    swapped[5 + 16..5 + 32].copy_from_slice(second.blob_id.as_bytes());
    assert!(open_memory(&space(), &swapped).is_err());
}

#[test]
fn a_blob_declaring_an_off_bucket_length_is_refused_by_a_locked_device() {
    let sealed = sealed_bytes();
    let mut altered = sealed.clone();
    altered.extend_from_slice(&[0; 16]);
    let declared = (altered.len() as u32).to_be_bytes();
    altered[5 + 32..5 + 36].copy_from_slice(&declared);
    assert!(matches!(
        inspect_blob(&altered),
        Err(VaultError::InvalidBlob(_))
    ));
}

#[test]
fn a_blob_over_the_size_limit_is_refused_before_it_is_read() {
    let oversize = vec![0u8; crate::vault::MAX_BLOB_LEN + 1];
    assert!(matches!(
        inspect_blob(&oversize),
        Err(VaultError::TooLarge { .. })
    ));
}

#[test]
fn unknown_formats_and_magic_fail_closed() {
    let mut altered = sealed_bytes();
    altered[4] = 2;
    assert!(matches!(
        inspect_blob(&altered),
        Err(VaultError::UnsupportedFormat { found: 2, .. })
    ));
    let mut altered = sealed_bytes();
    altered[0] = b'X';
    assert!(matches!(
        inspect_blob(&altered),
        Err(VaultError::InvalidBlob(_))
    ));
}

#[test]
fn a_header_that_disagrees_with_its_aggregate_is_refused_at_seal_time() {
    let mut wrong_memory = sentinel_memory();
    wrong_memory.header.memory_id = "another-memory".to_string();
    assert!(seal_memory(&space(), &wrong_memory).is_err());

    let mut wrong_hash = sentinel_memory();
    wrong_hash.header.content_hash = Some("0".repeat(64));
    assert!(seal_memory(&space(), &wrong_hash).is_err());

    let mut tombstone_with_body = sentinel_memory();
    tombstone_with_body.header.tombstone = true;
    assert!(seal_memory(&space(), &tombstone_with_body).is_err());

    let mut bad_version = sentinel_memory();
    bad_version.header.version_id = "NOT-HEX".to_string();
    assert!(seal_memory(&space(), &bad_version).is_err());

    let mut stranger_origin = sentinel_memory();
    stranger_origin.header.origin_device = "device-not-in-vector".to_string();
    assert!(seal_memory(&space(), &stranger_origin).is_err());
}
