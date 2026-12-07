use ed25519_dalek::SigningKey;

use crate::identity::keys::{derive_device_keypair, derive_master_keypair, sign_device_cert};
use crate::vault::{BlobId, GcList, GcSigner, SpaceId, VaultError};

const CERT_CREATED_AT: i64 = 1_760_000_000;

struct Account {
    master_public: ed25519_dalek::VerifyingKey,
    device_key: SigningKey,
    device_cert: Vec<u8>,
}

fn account(seed: &[u8], device_index: u32) -> Account {
    let (master_private, master_public) = derive_master_keypair(seed);
    let (device_key, device_public) = derive_device_keypair(seed, device_index);
    let device_cert = sign_device_cert(
        &master_private,
        &device_public,
        device_index,
        CERT_CREATED_AT,
    );
    Account {
        master_public,
        device_key,
        device_cert,
    }
}

fn signer<'a>(account: &'a Account, device_index: u32) -> GcSigner<'a> {
    GcSigner {
        device_key: &account.device_key,
        device_index,
        cert_created_at: CERT_CREATED_AT,
        device_cert: &account.device_cert,
    }
}

fn list(count: u8) -> GcList {
    GcList {
        space_id: SpaceId::from_bytes([0x22; 16]),
        issued_at: 1_760_555_000,
        obsolete_blobs: (0..count)
            .map(|i| BlobId::from_bytes([i + 1; 16]))
            .collect(),
    }
}

#[test]
fn a_list_signed_by_a_device_of_the_account_verifies() {
    let account = account(b"synthetic seed one", 2);
    let signed = list(5).sign(&signer(&account, 2)).unwrap();
    assert_eq!(
        GcList::verify(&signed, &account.master_public).unwrap(),
        list(5)
    );
}

#[test]
fn an_empty_list_is_valid() {
    let account = account(b"synthetic seed one", 0);
    let signed = list(0).sign(&signer(&account, 0)).unwrap();
    assert!(GcList::verify(&signed, &account.master_public)
        .unwrap()
        .obsolete_blobs
        .is_empty());
}

#[test]
fn a_list_signed_under_another_account_is_refused() {
    let ours = account(b"synthetic seed one", 1);
    let theirs = account(b"synthetic seed two", 1);
    let signed = list(3).sign(&signer(&theirs, 1)).unwrap();
    assert!(matches!(
        GcList::verify(&signed, &ours.master_public),
        Err(VaultError::InvalidGcList(_))
    ));
}

#[test]
fn a_device_key_without_a_matching_certificate_is_refused() {
    let account = account(b"synthetic seed one", 1);
    let outsider = SigningKey::from_bytes(&[9u8; 32]);
    let forged = GcSigner {
        device_key: &outsider,
        device_index: 1,
        cert_created_at: CERT_CREATED_AT,
        device_cert: &account.device_cert,
    };
    let signed = list(3).sign(&forged).unwrap();
    assert!(GcList::verify(&signed, &account.master_public).is_err());
}

#[test]
fn changing_any_byte_of_a_signed_list_is_detected() {
    let account = account(b"synthetic seed one", 2);
    let signed = list(4).sign(&signer(&account, 2)).unwrap();
    for index in 0..signed.len() {
        let mut altered = signed.clone();
        altered[index] ^= 0x01;
        assert!(
            GcList::verify(&altered, &account.master_public).is_err(),
            "byte {index}"
        );
    }
}

#[test]
fn truncated_or_extended_lists_are_refused() {
    let account = account(b"synthetic seed one", 2);
    let signed = list(4).sign(&signer(&account, 2)).unwrap();
    assert!(GcList::verify(&signed[..signed.len() - 1], &account.master_public).is_err());
    assert!(GcList::verify(&[signed.clone(), vec![0]].concat(), &account.master_public).is_err());
    assert!(GcList::verify(&[], &account.master_public).is_err());
}

#[test]
fn unsorted_or_duplicate_ids_are_refused_when_signing() {
    let account = account(b"synthetic seed one", 2);
    let mut unsorted = list(3);
    unsorted.obsolete_blobs.reverse();
    assert!(unsorted.sign(&signer(&account, 2)).is_err());
    let mut duplicated = list(3);
    duplicated.obsolete_blobs[1] = duplicated.obsolete_blobs[0];
    assert!(duplicated.sign(&signer(&account, 2)).is_err());
}

#[test]
fn a_list_holds_only_opaque_ids() {
    let account = account(b"synthetic seed one", 2);
    let signed = list(2).sign(&signer(&account, 2)).unwrap();
    let body_len = 4 + 1 + 16 + 8 + 4 + 2 * 16;
    assert_eq!(signed.len(), body_len + 4 + 32 + 8 + 64 + 64);
}
