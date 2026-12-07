use crate::vault::{is_bucket, padded_len, BUCKET_CAP, CHUNK_BUCKET, MIN_BUCKET};

#[test]
fn small_lengths_round_up_to_four_kib() {
    for len in [0, 1, 100, MIN_BUCKET - 1, MIN_BUCKET] {
        assert_eq!(padded_len(len), Some(MIN_BUCKET));
    }
}

#[test]
fn lengths_up_to_the_cap_round_up_to_powers_of_two() {
    assert_eq!(padded_len(MIN_BUCKET + 1), Some(8 * 1024));
    assert_eq!(padded_len(8 * 1024), Some(8 * 1024));
    assert_eq!(padded_len(100_000), Some(128 * 1024));
    assert_eq!(padded_len(BUCKET_CAP), Some(BUCKET_CAP));
}

#[test]
fn lengths_above_the_cap_round_up_to_whole_chunks() {
    assert_eq!(padded_len(BUCKET_CAP + 1), Some(2 * CHUNK_BUCKET));
    assert_eq!(padded_len(2 * CHUNK_BUCKET + 1), Some(3 * CHUNK_BUCKET));
    assert_eq!(padded_len(5 * CHUNK_BUCKET), Some(5 * CHUNK_BUCKET));
}

#[test]
fn padded_lengths_never_shrink_and_are_buckets() {
    let mut previous = 0;
    for len in (0..4 * CHUNK_BUCKET).step_by(997) {
        let padded = padded_len(len).unwrap();
        assert!(padded >= len && padded >= previous);
        assert!(is_bucket(padded));
        previous = padded;
    }
}

#[test]
fn lengths_between_buckets_are_not_buckets() {
    assert!(!is_bucket(5000));
    assert!(!is_bucket(BUCKET_CAP + 1));
    assert!(!is_bucket(0));
}
