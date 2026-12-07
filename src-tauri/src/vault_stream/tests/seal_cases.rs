use std::fs;
use std::sync::Arc;

use sha2::{Digest, Sha256};

use super::{pattern, space};
use crate::vault::{open_object, ObjectId, ObjectRole, VaultError, CHUNK_PLAIN_LEN};
use crate::vault_stream::{seal_source_to_file, OriginalSource};

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn sealed_path(dir: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
    dir.path().join("vault").join("staging").join(name)
}

fn open_to_vec(
    path: &std::path::Path,
    space: &crate::vault::UnlockedSpace,
    object_id: ObjectId,
    role: ObjectRole,
) -> Vec<u8> {
    let mut out = Vec::new();
    open_object(
        space,
        object_id,
        role,
        &mut std::io::BufReader::new(fs::File::open(path).unwrap()),
        &mut out,
    )
    .unwrap();
    out
}

#[test]
fn a_file_on_disk_is_sealed_without_reading_it_into_one_buffer() {
    let dir = tempfile::tempdir().unwrap();
    let plaintext = pattern(5 * CHUNK_PLAIN_LEN + 123);
    let original = dir.path().join("original.bin");
    fs::write(&original, &plaintext).unwrap();
    let source = OriginalSource::library_file(original).unwrap();
    let space = space();
    let object_id = ObjectId::random();
    let target = sealed_path(&dir, &object_id.to_hex());

    let sealed = seal_source_to_file(
        &space,
        object_id,
        ObjectRole::Original,
        &source,
        &target,
        Some(&sha256_hex(&plaintext)),
    )
    .unwrap();

    assert_eq!(sealed.content_hash, sha256_hex(&plaintext));
    assert_eq!(
        sealed.digest.ciphertext_len,
        fs::metadata(&target).unwrap().len()
    );
    assert_eq!(
        &sealed.header[..],
        &fs::read(&target).unwrap()[..sealed.header.len()]
    );
    assert_eq!(
        open_to_vec(&target, &space, object_id, ObjectRole::Original),
        plaintext
    );
}

#[test]
fn a_wrong_expected_hash_removes_the_half_written_object() {
    let dir = tempfile::tempdir().unwrap();
    let source = OriginalSource::memory(pattern(300_000));
    let object_id = ObjectId::random();
    let target = sealed_path(&dir, &object_id.to_hex());

    let outcome = seal_source_to_file(
        &space(),
        object_id,
        ObjectRole::Original,
        &source,
        &target,
        Some(&sha256_hex(b"something else")),
    );

    assert!(matches!(outcome, Err(VaultError::ContentMismatch)));
    assert!(!target.exists());
}

#[test]
fn resealing_an_object_for_another_space_streams_through_a_pipe_and_shares_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let plaintext = pattern(4 * CHUNK_PLAIN_LEN + 77);
    let first_space = space();
    let second_space = space();
    let first_id = ObjectId::random();
    let first_path = sealed_path(&dir, &first_id.to_hex());
    seal_source_to_file(
        &first_space,
        first_id,
        ObjectRole::Original,
        &OriginalSource::memory(plaintext.clone()),
        &first_path,
        None,
    )
    .unwrap();

    let sealed_source = OriginalSource::Sealed {
        path: first_path.clone(),
        space: Arc::clone(&first_space),
        object_id: first_id,
        role: ObjectRole::Original,
        len: plaintext.len() as u64,
    };
    let second_id = ObjectId::random();
    let second_path = sealed_path(&dir, &second_id.to_hex());
    let resealed = seal_source_to_file(
        &second_space,
        second_id,
        ObjectRole::Original,
        &sealed_source,
        &second_path,
        Some(&sha256_hex(&plaintext)),
    )
    .unwrap();

    assert_eq!(resealed.content_hash, sha256_hex(&plaintext));
    assert_eq!(
        open_to_vec(&second_path, &second_space, second_id, ObjectRole::Original),
        plaintext
    );
    let first_bytes = fs::read(&first_path).unwrap();
    let second_bytes = fs::read(&second_path).unwrap();
    assert_ne!(first_id, second_id);
    assert_eq!(first_bytes.len(), second_bytes.len());
    let sealed_chunk = CHUNK_PLAIN_LEN + 16;
    let shared_chunks = first_bytes[crate::vault::OBJECT_HEADER_LEN..]
        .chunks(sealed_chunk)
        .zip(second_bytes[crate::vault::OBJECT_HEADER_LEN..].chunks(sealed_chunk))
        .filter(|(a, b)| a == b)
        .count();
    assert_eq!(shared_chunks, 0);
}

#[test]
fn the_same_file_sealed_twice_in_one_space_gives_different_ciphertext() {
    let dir = tempfile::tempdir().unwrap();
    let plaintext = pattern(2 * CHUNK_PLAIN_LEN);
    let space = space();
    let mut ciphertexts = Vec::new();
    for _ in 0..2 {
        let object_id = ObjectId::random();
        let target = sealed_path(&dir, &object_id.to_hex());
        seal_source_to_file(
            &space,
            object_id,
            ObjectRole::Original,
            &OriginalSource::memory(plaintext.clone()),
            &target,
            None,
        )
        .unwrap();
        ciphertexts.push(fs::read(&target).unwrap());
    }

    assert_ne!(
        ciphertexts[0][crate::vault::OBJECT_HEADER_LEN..],
        ciphertexts[1][crate::vault::OBJECT_HEADER_LEN..]
    );
}

#[test]
fn a_tampered_source_object_fails_the_reseal_and_leaves_no_target() {
    let dir = tempfile::tempdir().unwrap();
    let plaintext = pattern(3 * CHUNK_PLAIN_LEN);
    let first_space = space();
    let first_id = ObjectId::random();
    let first_path = sealed_path(&dir, &first_id.to_hex());
    seal_source_to_file(
        &first_space,
        first_id,
        ObjectRole::Original,
        &OriginalSource::memory(plaintext.clone()),
        &first_path,
        None,
    )
    .unwrap();
    let mut bytes = fs::read(&first_path).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x01;
    fs::write(&first_path, &bytes).unwrap();

    let second_id = ObjectId::random();
    let second_path = sealed_path(&dir, &second_id.to_hex());
    let outcome = seal_source_to_file(
        &space(),
        second_id,
        ObjectRole::Original,
        &OriginalSource::Sealed {
            path: first_path,
            space: first_space,
            object_id: first_id,
            role: ObjectRole::Original,
            len: plaintext.len() as u64,
        },
        &second_path,
        None,
    );

    assert!(matches!(outcome, Err(VaultError::AuthenticationFailed)));
    assert!(!second_path.exists());
}
