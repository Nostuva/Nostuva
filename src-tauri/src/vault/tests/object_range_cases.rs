use std::io::Cursor;

use super::fixture::*;
use crate::vault::{
    open_object_range, seal_object_bytes, ObjectId, ObjectRole, VaultError, CHUNK_PLAIN_LEN,
};

const ORIGINAL: ObjectRole = ObjectRole::Original;

fn object_id() -> ObjectId {
    ObjectId::from_bytes([0x78; 16])
}

fn sealed(plaintext: &[u8]) -> Vec<u8> {
    seal_object_bytes(&space(), object_id(), ORIGINAL, plaintext)
        .unwrap()
        .0
}

fn range(sealed: &[u8], start: u64, max_len: u64) -> (Vec<u8>, u64, u64) {
    let mut out = Vec::new();
    let result = open_object_range(
        &space(),
        object_id(),
        ORIGINAL,
        &mut Cursor::new(sealed),
        start,
        max_len,
        &mut out,
    )
    .unwrap();
    (out, result.plaintext_len, result.written)
}

#[test]
fn every_range_matches_the_plaintext_across_chunk_edges() {
    let chunk = CHUNK_PLAIN_LEN as u64;
    let plaintext = pattern(3 * CHUNK_PLAIN_LEN + 123);
    let bytes = sealed(&plaintext);
    let total = plaintext.len() as u64;
    for (start, len) in [
        (0, 1),
        (0, total),
        (5, 10),
        (chunk - 9, 2),
        (chunk - 8, 1),
        (chunk - 8, chunk),
        (chunk - 7, 3 * chunk),
        (2 * chunk, 50),
        (total - 1, 10),
        (total - 5, 5),
    ] {
        let (got, declared, written) = range(&bytes, start, len);
        let end = (start + len).min(total);
        assert_eq!(declared, total);
        assert_eq!(written, end - start, "start {start} len {len}");
        assert_eq!(
            got,
            plaintext[start as usize..end as usize],
            "start {start}"
        );
    }
}

#[test]
fn ranges_of_small_and_empty_objects_work() {
    for len in [0usize, 1, 4087, 4088, 4089] {
        let plaintext = pattern(len);
        let bytes = sealed(&plaintext);
        let (got, declared, _) = range(&bytes, 0, u64::MAX);
        assert_eq!(declared, len as u64);
        assert_eq!(got, plaintext, "{len}");
    }
}

#[test]
fn a_start_past_the_end_writes_nothing() {
    let bytes = sealed(&pattern(100));
    let (got, declared, written) = range(&bytes, 100, 10);
    assert!(got.is_empty());
    assert_eq!((declared, written), (100, 0));
    assert_eq!(range(&bytes, 500, 10).2, 0);
}

#[test]
fn a_flipped_chunk_fails_only_when_the_range_touches_it() {
    let plaintext = pattern(3 * CHUNK_PLAIN_LEN);
    let mut bytes = sealed(&plaintext);
    let third_chunk_byte = crate::vault::OBJECT_HEADER_LEN + 2 * (CHUNK_PLAIN_LEN + 16) + 10;
    bytes[third_chunk_byte] ^= 1;
    assert_eq!(range(&bytes, 0, 100).2, 100);
    let mut out = Vec::new();
    let error = open_object_range(
        &space(),
        object_id(),
        ORIGINAL,
        &mut Cursor::new(&bytes),
        2 * CHUNK_PLAIN_LEN as u64,
        10,
        &mut out,
    )
    .unwrap_err();
    assert!(matches!(error, VaultError::AuthenticationFailed));
    assert!(out.is_empty());
}

#[test]
fn truncated_extended_and_foreign_objects_are_refused() {
    let plaintext = pattern(2 * CHUNK_PLAIN_LEN);
    let bytes = sealed(&plaintext);
    let mut out = Vec::new();
    let mut truncated = bytes.clone();
    truncated.truncate(bytes.len() - 1);
    let mut extended = bytes.clone();
    extended.push(0);
    for broken in [truncated, extended] {
        assert!(open_object_range(
            &space(),
            object_id(),
            ORIGINAL,
            &mut Cursor::new(&broken),
            0,
            10,
            &mut out
        )
        .is_err());
    }
    assert!(open_object_range(
        &space(),
        ObjectId::from_bytes([0x79; 16]),
        ORIGINAL,
        &mut Cursor::new(&bytes),
        0,
        10,
        &mut out
    )
    .is_err());
    assert!(open_object_range(
        &space(),
        object_id(),
        ObjectRole::Thumbnail,
        &mut Cursor::new(&bytes),
        0,
        10,
        &mut out
    )
    .is_err());
    assert!(out.is_empty());
}

fn window_millis(path: &std::path::Path, start: u64, len: u64) -> u128 {
    let mut file = std::fs::File::open(path).unwrap();
    let mut out = Vec::new();
    let began = std::time::Instant::now();
    open_object_range(
        &space(),
        object_id(),
        ORIGINAL,
        &mut file,
        start,
        len,
        &mut out,
    )
    .unwrap();
    assert_eq!(out.len() as u64, len);
    began.elapsed().as_millis()
}

#[test]
#[ignore = "pre-release: seals a 32 MiB object and asserts a 2 MiB tail window under 300 ms and within 3x of the head"]
fn a_tail_window_reads_as_fast_as_a_head_window_and_decrypts_quickly() {
    use std::io::Write;
    let window = 2 * 1024 * 1024u64;
    let plaintext = pattern(32 * 1024 * 1024);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("object");
    std::fs::File::create(&path)
        .unwrap()
        .write_all(&sealed(&plaintext))
        .unwrap();
    let total = plaintext.len() as u64;

    let head = window_millis(&path, 0, window);
    let middle = window_millis(&path, total / 2, window);
    let tail = window_millis(&path, total - window, window);

    assert!(
        tail <= head.max(middle) * 3 + 40,
        "head {head} ms, middle {middle} ms, tail {tail} ms"
    );
    assert!(tail < 300, "a 2 MiB window took {tail} ms");
}
