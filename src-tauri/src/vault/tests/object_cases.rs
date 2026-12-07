use std::io::{self, Read};

use super::fixture::*;
use crate::vault::{
    ciphertext_len_for, inspect_object_header, is_bucket, open_object, open_object_bytes,
    seal_object, seal_object_bytes, ObjectId, ObjectRole, VaultError, CHUNK_PLAIN_LEN,
    OBJECT_HEADER_LEN,
};

const ORIGINAL: ObjectRole = ObjectRole::Original;

fn object_id() -> ObjectId {
    ObjectId::from_bytes([0x77; 16])
}

fn sealed(plaintext: &[u8]) -> Vec<u8> {
    seal_object_bytes(&space(), object_id(), ORIGINAL, plaintext)
        .unwrap()
        .0
}

fn open(bytes: &[u8]) -> Result<Vec<u8>, VaultError> {
    open_object_bytes(&space(), object_id(), ORIGINAL, bytes).map(|plain| plain.to_vec())
}

#[test]
fn objects_of_every_size_class_roundtrip() {
    let chunk = CHUNK_PLAIN_LEN;
    for len in [
        0,
        1,
        100,
        4087,
        4088,
        4089,
        chunk - 8,
        chunk - 7,
        chunk,
        chunk + 1,
        3 * chunk + 17,
        1_100_000,
    ] {
        let plaintext = pattern(len);
        let (bytes, digest) =
            seal_object_bytes(&space(), object_id(), ORIGINAL, &plaintext).unwrap();
        assert_eq!(bytes.len() as u64, digest.ciphertext_len, "{len}");
        assert_eq!(
            digest.ciphertext_len,
            ciphertext_len_for(len as u64).unwrap(),
            "{len}"
        );
        assert_eq!(open(&bytes).unwrap(), plaintext, "{len}");
    }
}

#[test]
fn opening_reports_the_same_digest_the_sealer_computed() {
    let plaintext = pattern(200_000);
    let (bytes, sealed_digest) =
        seal_object_bytes(&space(), object_id(), ORIGINAL, &plaintext).unwrap();
    let mut out = Vec::new();
    let opened = open_object(&space(), object_id(), ORIGINAL, &mut &bytes[..], &mut out).unwrap();
    assert_eq!(opened, sealed_digest);
    assert_eq!(opened.plaintext_len, 200_000);
    let expected = hex::encode(sha2::Sha256::digest(&bytes));
    assert_eq!(opened.ciphertext_sha256_hex(), expected);
}

use sha2::Digest;

#[test]
fn object_sizes_are_padded_to_buckets_so_exact_lengths_stay_hidden() {
    let lengths: Vec<usize> = [0usize, 50, 1000, 4000]
        .iter()
        .map(|len| sealed(&pattern(*len)).len())
        .collect();
    assert!(
        lengths.windows(2).all(|pair| pair[0] == pair[1]),
        "{lengths:?}"
    );
    let padded_plain = lengths[0] - OBJECT_HEADER_LEN - 16;
    assert!(is_bucket(padded_plain));
    assert_eq!(sealed(&pattern(5000)).len() - OBJECT_HEADER_LEN - 16, 8192);
    let above_cap = sealed(&pattern(1_048_570 + 10)).len();
    let chunks = (2 * 1024 * 1024) / CHUNK_PLAIN_LEN;
    assert_eq!(above_cap, OBJECT_HEADER_LEN + 2 * 1024 * 1024 + 16 * chunks);
}

#[test]
fn the_ciphertext_hides_content_hash_names_and_thumbnail_role() {
    let plaintext = [SENTINEL.as_bytes(), &pattern(5000)].concat();
    let bytes = sealed(&plaintext);
    assert!(!contains(&bytes, SENTINEL.as_bytes()));
    assert!(!contains(&bytes, &sha2::Sha256::digest(&plaintext)));
    let thumbnail = seal_object_bytes(&space(), object_id(), ObjectRole::Thumbnail, &plaintext)
        .unwrap()
        .0;
    assert_eq!(bytes.len(), thumbnail.len());
}

#[test]
fn every_encryption_gets_a_fresh_salt_so_nothing_repeats() {
    let plaintext = pattern(70_000);
    let first = sealed(&plaintext);
    let second = sealed(&plaintext);
    assert_ne!(first[37..53], second[37..53]);
    assert_ne!(first[OBJECT_HEADER_LEN..], second[OBJECT_HEADER_LEN..]);
    let first_chunks: Vec<&[u8]> = first[OBJECT_HEADER_LEN..]
        .chunks(CHUNK_PLAIN_LEN + 16)
        .collect();
    let distinct: std::collections::HashSet<&[u8]> = first_chunks.iter().copied().collect();
    assert_eq!(distinct.len(), first_chunks.len());
}

#[test]
fn the_wrong_object_role_space_or_id_cannot_open_it() {
    let bytes = sealed(&pattern(1000));
    assert!(matches!(
        open_object_bytes(&space(), object_id(), ObjectRole::Thumbnail, &bytes),
        Err(VaultError::AuthenticationFailed)
    ));
    assert!(matches!(
        open_object_bytes(&space_with_key(0x11, 0x23), object_id(), ORIGINAL, &bytes),
        Err(VaultError::WrongSpace)
    ));
    assert!(matches!(
        open_object_bytes(&space_with_key(0x12, 0x22), object_id(), ORIGINAL, &bytes),
        Err(VaultError::AuthenticationFailed)
    ));
    assert!(open_object_bytes(&space(), ObjectId::from_bytes([1; 16]), ORIGINAL, &bytes).is_err());
}

#[test]
fn changing_any_header_byte_is_detected() {
    let bytes = sealed(&pattern(150_000));
    for index in 0..OBJECT_HEADER_LEN {
        let mut altered = bytes.clone();
        altered[index] ^= 0x01;
        assert!(open(&altered).is_err(), "header byte {index} was accepted");
    }
}

#[test]
fn changing_bytes_in_any_chunk_is_detected() {
    let bytes = sealed(&pattern(150_000));
    let stride = CHUNK_PLAIN_LEN + 16;
    let chunks = (bytes.len() - OBJECT_HEADER_LEN) / stride;
    assert!(chunks >= 3);
    for chunk in 0..chunks {
        let start = OBJECT_HEADER_LEN + chunk * stride;
        for offset in [0, 5000, stride - 1] {
            let mut altered = bytes.clone();
            altered[(start + offset).min(bytes.len() - 1)] ^= 0x40;
            assert!(open(&altered).is_err(), "chunk {chunk} offset {offset}");
        }
    }
}

#[test]
fn reordering_dropping_duplicating_or_truncating_chunks_is_detected() {
    let bytes = sealed(&pattern(250_000));
    let stride = CHUNK_PLAIN_LEN + 16;
    let body = &bytes[OBJECT_HEADER_LEN..];
    let chunks: Vec<&[u8]> = body.chunks(stride).collect();
    assert!(chunks.len() >= 4);
    let header = &bytes[..OBJECT_HEADER_LEN];
    let rebuild = |order: &[usize]| -> Vec<u8> {
        let mut out = header.to_vec();
        order.iter().for_each(|i| out.extend_from_slice(chunks[*i]));
        out
    };
    let n = chunks.len();
    let mut swapped: Vec<usize> = (0..n).collect();
    swapped.swap(0, 1);
    assert!(open(&rebuild(&swapped)).is_err());
    assert!(open(&rebuild(&(0..n - 1).collect::<Vec<_>>())).is_err());
    let mut duplicated: Vec<usize> = (0..n).collect();
    duplicated[1] = 0;
    assert!(open(&rebuild(&duplicated)).is_err());
    let mut dropped_middle: Vec<usize> = (0..n).collect();
    dropped_middle.remove(1);
    assert!(open(&rebuild(&dropped_middle)).is_err());
    assert!(open(&bytes[..bytes.len() - 1]).is_err());
    assert!(open(&bytes[..OBJECT_HEADER_LEN]).is_err());
    assert!(open(&[bytes.clone(), vec![0]].concat()).is_err());
}

#[test]
fn a_chunk_cannot_be_moved_between_two_encryptions_of_the_same_object() {
    let first = sealed(&pattern(150_000));
    let second = sealed(&pattern(150_000));
    let stride = CHUNK_PLAIN_LEN + 16;
    let mut spliced = first.clone();
    spliced[OBJECT_HEADER_LEN + stride..OBJECT_HEADER_LEN + 2 * stride]
        .copy_from_slice(&second[OBJECT_HEADER_LEN + stride..OBJECT_HEADER_LEN + 2 * stride]);
    assert!(open(&spliced).is_err());
}

#[test]
fn a_header_claiming_a_different_chunk_count_or_size_is_refused_without_a_key() {
    let bytes = sealed(&pattern(150_000));
    let mut altered = bytes.clone();
    altered[OBJECT_HEADER_LEN - 1] += 1;
    assert!(matches!(
        inspect_object_header(&altered),
        Err(VaultError::InvalidObject(_))
    ));
    let mut altered = bytes.clone();
    altered[OBJECT_HEADER_LEN - 12..OBJECT_HEADER_LEN - 4].copy_from_slice(&5000u64.to_be_bytes());
    assert!(matches!(
        inspect_object_header(&altered),
        Err(VaultError::InvalidObject(_))
    ));
    let mut altered = bytes;
    altered[OBJECT_HEADER_LEN - 12..OBJECT_HEADER_LEN - 4].copy_from_slice(&u64::MAX.to_be_bytes());
    assert!(inspect_object_header(&altered).is_err());
}

#[test]
fn a_source_that_disagrees_with_the_declared_length_is_refused() {
    let mut out = Vec::new();
    let short = seal_object(
        &space(),
        object_id(),
        ORIGINAL,
        100,
        &mut &pattern(50)[..],
        &mut out,
    );
    assert!(short.is_err());
    let mut out = Vec::new();
    let long = seal_object(
        &space(),
        object_id(),
        ORIGINAL,
        100,
        &mut &pattern(150)[..],
        &mut out,
    );
    assert!(long.is_err());
    let mut out = Vec::new();
    let huge = seal_object(
        &space(),
        object_id(),
        ORIGINAL,
        u64::MAX,
        &mut io::empty(),
        &mut out,
    );
    assert!(matches!(huge, Err(VaultError::TooLarge { .. })));
}

struct OneByteAtATime<'a>(&'a [u8]);

impl Read for OneByteAtATime<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.0.split_first() {
            Some((first, rest)) if !buf.is_empty() => {
                buf[0] = *first;
                self.0 = rest;
                Ok(1)
            }
            _ => Ok(0),
        }
    }
}

#[test]
fn readers_that_return_short_reads_still_roundtrip() {
    let plaintext = pattern(70_000);
    let sealed_bytes = {
        let mut out = Vec::new();
        seal_object(
            &space(),
            object_id(),
            ORIGINAL,
            70_000,
            &mut OneByteAtATime(&plaintext),
            &mut out,
        )
        .unwrap();
        out
    };
    let mut out = Vec::new();
    open_object(
        &space(),
        object_id(),
        ORIGINAL,
        &mut OneByteAtATime(&sealed_bytes),
        &mut out,
    )
    .unwrap();
    assert_eq!(out, plaintext);
}

#[test]
fn nothing_is_written_for_a_chunk_that_fails_authentication() {
    let bytes = sealed(&pattern(200_000));
    let mut altered = bytes.clone();
    altered[OBJECT_HEADER_LEN + 10] ^= 1;
    let mut out = Vec::new();
    let result = open_object(&space(), object_id(), ORIGINAL, &mut &altered[..], &mut out);
    assert!(result.is_err());
    assert!(out.is_empty());
}

#[test]
fn objects_over_the_size_limit_are_refused() {
    assert!(matches!(
        ciphertext_len_for(crate::vault::MAX_OBJECT_PLAINTEXT + 1),
        Err(VaultError::TooLarge { .. })
    ));
    assert!(ciphertext_len_for(crate::vault::MAX_OBJECT_PLAINTEXT).is_ok());
}
