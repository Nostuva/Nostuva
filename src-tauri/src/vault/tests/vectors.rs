use ed25519_dalek::SigningKey;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::fixture::*;
use crate::identity::keys::{derive_device_keypair, derive_master_keypair, sign_device_cert};
use crate::vault::blob::seal_memory_with;
use crate::vault::descriptor::NONCE_LEN;
use crate::vault::object::seal_object_with;
use crate::vault::{
    open_memory, open_object_bytes, BlobId, GcList, GcSigner, KdfParams, ObjectId, ObjectRole,
    SpaceId, SpaceKey, SpaceKeyDescriptor, UnlockedSpace,
};

const VECTOR_PASSWORD: &str = "vector password (synthetic)";
const VECTOR_SEED: &[u8] = b"vector seed (synthetic)";

fn salt() -> [u8; 32] {
    std::array::from_fn(|i| i as u8)
}

fn vector_space() -> UnlockedSpace {
    UnlockedSpace::new(
        SpaceId::from_bytes([0x22; 16]),
        1,
        SpaceKey::from_bytes(Zeroizing::new([0x11; 32])),
    )
}

fn vector_descriptor() -> SpaceKeyDescriptor {
    SpaceKeyDescriptor::wrap_with(
        &vector_space(),
        VECTOR_PASSWORD,
        KdfParams::new(19_456, 2, 4).unwrap(),
        salt(),
        [0xa0; NONCE_LEN],
    )
    .unwrap()
}

fn vector_blob() -> Vec<u8> {
    let memory = live_memory("vector title", "vector body");
    seal_memory_with(
        &vector_space(),
        &memory,
        BlobId::from_bytes([0x33; 16]),
        [0x44; NONCE_LEN],
    )
    .unwrap()
    .bytes
}

fn vector_object() -> Vec<u8> {
    let plaintext = pattern(5000);
    let mut out = Vec::new();
    seal_object_with(
        &vector_space(),
        ObjectId::from_bytes([0x77; 16]),
        ObjectRole::Original,
        plaintext.len() as u64,
        [0x55; 16],
        &mut &plaintext[..],
        &mut out,
    )
    .unwrap();
    out
}

fn vector_gc_list() -> Vec<u8> {
    let (master_private, _) = derive_master_keypair(VECTOR_SEED);
    let (device_key, device_public) = derive_device_keypair(VECTOR_SEED, 2);
    let cert = sign_device_cert(&master_private, &device_public, 2, 1_760_000_000);
    let list = GcList {
        space_id: SpaceId::from_bytes([0x22; 16]),
        issued_at: 1_760_555_000,
        obsolete_blobs: (1..=3u8).map(|i| BlobId::from_bytes([i; 16])).collect(),
    };
    list.sign(&GcSigner {
        device_key: &SigningKey::from_bytes(&device_key.to_bytes()),
        device_index: 2,
        cert_created_at: 1_760_000_000,
        device_cert: &cert,
    })
    .unwrap()
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

const DESCRIPTOR_HEX: &str =
    "4e4b5a44010122222222222222222222222222222222000000010100004c000000000200000004000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1fa0a0a0a0a0a0a0a0a0a0a0a0f0c0dd89b33a9410cbe4206566bbaf153f893b0a2395fd6c0c02e0d46843443d9022fcd9e144461565974e9296d558e7";
const BLOB_SHA256: &str = "5c35e0be7eaf97233c60da71032f91db83ce6117e71059f1f9411926fed674c7";
const BLOB_OUTER_HEX: &str =
    "4e4b5a4201222222222222222222222222222222223333333333333333333333333333333300001000444444444444444444444444";
const OBJECT_SHA256: &str = "3c404ab65106c2caa924de1aaff769e7f81987df729ff97cdbb910c63a634e46";
const GC_LIST_SHA256: &str = "a1720f1043a08dad8889b3d8ce1a72327adc805cd09dd1df12032ea76d94b031";

#[test]
fn descriptor_vector_is_stable_and_unlocks() {
    let descriptor = vector_descriptor();
    assert_eq!(hex::encode(descriptor.encode()), DESCRIPTOR_HEX);
    let unlocked = SpaceKeyDescriptor::decode(&hex::decode(DESCRIPTOR_HEX).unwrap())
        .unwrap()
        .unlock(VECTOR_PASSWORD)
        .unwrap();
    assert_eq!(unlocked.space_id(), vector_space().space_id());
    let blob = vector_blob();
    assert!(open_memory(&unlocked, &blob).is_ok());
}

#[test]
fn blob_vector_is_stable_and_opens() {
    let blob = vector_blob();
    assert_eq!(blob.len(), 4096);
    assert_eq!(hex::encode(&blob[..53]), BLOB_OUTER_HEX);
    assert_eq!(sha(&blob), BLOB_SHA256);
    let opened = open_memory(&vector_space(), &blob).unwrap();
    assert_eq!(opened, live_memory("vector title", "vector body"));
}

#[test]
fn object_vector_is_stable_and_opens() {
    let object = vector_object();
    assert_eq!(object.len(), 65 + 8192 + 16);
    assert_eq!(sha(&object), OBJECT_SHA256);
    let opened = open_object_bytes(
        &vector_space(),
        ObjectId::from_bytes([0x77; 16]),
        ObjectRole::Original,
        &object,
    )
    .unwrap();
    assert_eq!(opened.to_vec(), pattern(5000));
}

#[test]
fn gc_list_vector_is_stable_and_verifies() {
    let signed = vector_gc_list();
    assert_eq!(sha(&signed), GC_LIST_SHA256);
    let (_, master_public) = derive_master_keypair(VECTOR_SEED);
    assert_eq!(
        GcList::verify(&signed, &master_public)
            .unwrap()
            .obsolete_blobs
            .len(),
        3
    );
}

#[test]
#[ignore]
fn print_vectors() {
    println!(
        "DESCRIPTOR_HEX={}",
        hex::encode(vector_descriptor().encode())
    );
    let blob = vector_blob();
    println!("BLOB_OUTER_HEX={}", hex::encode(&blob[..53]));
    println!("BLOB_SHA256={}", sha(&blob));
    let object = vector_object();
    println!("OBJECT_LEN={}", object.len());
    println!("OBJECT_SHA256={}", sha(&object));
    println!("GC_LIST_SHA256={}", sha(&vector_gc_list()));
    println!("FULL_BLOB={}", hex::encode(&blob));
    println!("FULL_OBJECT={}", hex::encode(&object));
    println!("FULL_GC={}", hex::encode(vector_gc_list()));
    let (_, master_public) = derive_master_keypair(VECTOR_SEED);
    println!("MASTER_PUB={}", hex::encode(master_public.as_bytes()));
}
