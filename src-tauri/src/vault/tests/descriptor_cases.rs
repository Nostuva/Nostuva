use super::fixture::*;
use zeroize::Zeroizing;

use crate::vault::{
    open_memory, seal_memory, KdfParams, SpaceKey, SpaceKeyDescriptor, UnlockedSpace, VaultError,
    DESCRIPTOR_LEN,
};

fn created() -> (SpaceKeyDescriptor, crate::vault::UnlockedSpace) {
    SpaceKeyDescriptor::create(PASSWORD, cheap_kdf()).unwrap()
}

#[test]
fn the_right_password_unlocks_the_space_key_that_was_wrapped() {
    let (descriptor, original) = created();
    let unlocked = descriptor.unlock(PASSWORD).unwrap();
    assert_eq!(unlocked.space_id(), original.space_id());
    assert_eq!(unlocked.epoch(), original.epoch());
    let sealed = seal_memory(&original, &sentinel_memory()).unwrap();
    assert_eq!(
        open_memory(&unlocked, &sealed.bytes).unwrap(),
        sentinel_memory()
    );
}

#[test]
fn wrong_passwords_fail_without_revealing_which_part_was_wrong() {
    let (descriptor, _) = created();
    for wrong in [
        "wrong",
        "synthetic password for tests only ",
        "SYNTHETIC PASSWORD FOR TESTS ONLY",
    ] {
        assert!(matches!(
            descriptor.unlock(wrong),
            Err(VaultError::WrongPassword)
        ));
    }
}

#[test]
fn passwords_outside_the_length_bounds_are_refused_before_derivation() {
    let (descriptor, _) = created();
    assert!(matches!(
        descriptor.unlock(""),
        Err(VaultError::PasswordLength)
    ));
    let too_long = "x".repeat(1025);
    assert!(matches!(
        descriptor.unlock(&too_long),
        Err(VaultError::PasswordLength)
    ));
    assert!(matches!(
        SpaceKeyDescriptor::create("", cheap_kdf()),
        Err(VaultError::PasswordLength)
    ));
}

#[test]
fn a_descriptor_copied_verbatim_unlocks_on_another_device() {
    let (descriptor, original) = created();
    let copied = SpaceKeyDescriptor::decode(&descriptor.encode()).unwrap();
    assert_eq!(copied, descriptor);
    assert_eq!(copied.encode().len(), DESCRIPTOR_LEN);
    let unlocked = copied.unlock(PASSWORD).unwrap();
    let sealed = seal_memory(&original, &sentinel_memory()).unwrap();
    assert!(open_memory(&unlocked, &sealed.bytes).is_ok());
}

#[test]
fn every_single_byte_change_in_a_descriptor_is_refused() {
    let (descriptor, _) = created();
    let bytes = descriptor.encode();
    for index in 0..bytes.len() {
        let mut altered = bytes.clone();
        altered[index] ^= 0x01;
        let outcome = SpaceKeyDescriptor::decode(&altered).and_then(|d| d.unlock(PASSWORD));
        assert!(outcome.is_err(), "byte {index} was accepted");
    }
}

#[test]
fn truncated_and_extended_descriptors_are_refused() {
    let (descriptor, _) = created();
    let bytes = descriptor.encode();
    assert!(SpaceKeyDescriptor::decode(&bytes[..bytes.len() - 1]).is_err());
    assert!(SpaceKeyDescriptor::decode(&[bytes.clone(), vec![0]].concat()).is_err());
    assert!(SpaceKeyDescriptor::decode(&[]).is_err());
}

fn with_u32_at(bytes: &[u8], offset: usize, value: u32) -> Vec<u8> {
    let mut altered = bytes.to_vec();
    altered[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
    altered
}

const MEMORY_OFFSET: usize = 4 + 1 + 1 + 16 + 4 + 1;
const ITERATIONS_OFFSET: usize = MEMORY_OFFSET + 4;
const PARALLELISM_OFFSET: usize = ITERATIONS_OFFSET + 4;

#[test]
fn kdf_parameters_outside_the_bounds_are_refused_at_decode() {
    let (descriptor, _) = created();
    let bytes = descriptor.encode();
    let cases = [
        (MEMORY_OFFSET, 19_455),
        (MEMORY_OFFSET, 262_145),
        (MEMORY_OFFSET, u32::MAX),
        (ITERATIONS_OFFSET, 0),
        (ITERATIONS_OFFSET, 11),
        (ITERATIONS_OFFSET, u32::MAX),
        (PARALLELISM_OFFSET, 0),
        (PARALLELISM_OFFSET, 9),
        (PARALLELISM_OFFSET, u32::MAX),
    ];
    for (offset, value) in cases {
        let result = SpaceKeyDescriptor::decode(&with_u32_at(&bytes, offset, value));
        assert!(
            matches!(result, Err(VaultError::KdfOutOfBounds(_))),
            "{offset} {value}"
        );
    }
}

#[test]
fn kdf_parameters_at_the_bounds_are_accepted_by_the_constructor() {
    assert!(KdfParams::new(19_456, 1, 1).is_ok());
    assert!(KdfParams::new(262_144, 10, 8).is_ok());
    assert!(KdfParams::new(19_455, 1, 1).is_err());
    assert!(KdfParams::new(262_145, 10, 8).is_err());
}

#[test]
fn unknown_kdf_format_flags_and_epochs_fail_closed() {
    let (descriptor, _) = created();
    let bytes = descriptor.encode();
    let mut altered = bytes.clone();
    altered[4] = 2;
    assert!(matches!(
        SpaceKeyDescriptor::decode(&altered),
        Err(VaultError::UnsupportedFormat { found: 2, .. })
    ));
    let mut altered = bytes.clone();
    altered[5] = 0;
    assert!(SpaceKeyDescriptor::decode(&altered).is_err());
    let mut altered = bytes.clone();
    altered[MEMORY_OFFSET - 1] = 2;
    assert!(SpaceKeyDescriptor::decode(&altered).is_err());
    assert!(SpaceKeyDescriptor::decode(&with_u32_at(&bytes, 6 + 16, 0)).is_err());
}

#[test]
fn the_default_parameters_use_four_lanes() {
    let default = KdfParams::DEFAULT;
    assert_eq!(default.parallelism(), 4);
    assert_eq!(default.memory_kib(), 65_536);
    assert_eq!(default.iterations(), 3);
}

#[test]
fn every_descriptor_gets_its_own_space_id_salt_nonce_and_key() {
    let (first, first_space) = created();
    let (second, second_space) = created();
    assert_ne!(first.space_id(), second.space_id());
    assert_ne!(first.encode()[40..], second.encode()[40..]);
    let sealed = seal_memory(&first_space, &sentinel_memory()).unwrap();
    let other_key_same_id = second.unlock(PASSWORD).unwrap();
    assert!(matches!(
        open_memory(&other_key_same_id, &sealed.bytes),
        Err(VaultError::WrongSpace)
    ));
    drop(second_space);
}

#[test]
fn changing_the_password_rewraps_the_same_key_under_a_fresh_salt() {
    let (descriptor, original) = created();
    let sealed = seal_memory(&original, &sentinel_memory()).unwrap();
    let rewrapped = descriptor
        .rewrap(&original, "a different password", cheap_kdf())
        .unwrap();
    assert_eq!(rewrapped.space_id(), descriptor.space_id());
    assert_ne!(rewrapped.encode(), descriptor.encode());
    assert!(matches!(
        rewrapped.unlock(PASSWORD),
        Err(VaultError::WrongPassword)
    ));
    let unlocked = rewrapped.unlock("a different password").unwrap();
    assert!(open_memory(&unlocked, &sealed.bytes).is_ok());
}

#[test]
fn rewrapping_with_the_key_of_another_space_is_refused() {
    let (descriptor, _) = created();
    let stranger = space();
    assert!(matches!(
        descriptor.rewrap(&stranger, "x", cheap_kdf()),
        Err(VaultError::WrongSpace)
    ));
}

#[test]
fn descriptors_are_marked_protected_and_debug_output_hides_keys() {
    let (descriptor, unlocked) = created();
    assert!(descriptor.is_protected());
    assert_eq!(
        format!("{:?}", SpaceKey::from_bytes(Zeroizing::new([7; 32]))),
        "SpaceKey(<redacted>)"
    );
    assert!(!format!("{unlocked:?}").contains("SpaceKey"));
}

#[test]
fn the_space_key_is_never_stored_in_the_clear() {
    let (descriptor, _) = created();
    let known = UnlockedSpace::new(
        descriptor.space_id(),
        1,
        SpaceKey::from_bytes(Zeroizing::new([0x5a; 32])),
    );
    let wrapped = descriptor.rewrap(&known, PASSWORD, cheap_kdf()).unwrap();
    assert!(!contains(&wrapped.encode(), &[0x5a; 8]));
}
