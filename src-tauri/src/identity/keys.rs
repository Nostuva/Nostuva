use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use hkdf::Hkdf;
use sha2::Sha512;
use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret as X25519StaticSecret};

const IDENTITY_SALT: &[u8] = b"memories_identity_v1";

pub fn derive_master_keypair(seed: &[u8]) -> (SigningKey, VerifyingKey) {
    let hk = Hkdf::<Sha512>::new(Some(IDENTITY_SALT), seed);
    let mut okm = [0u8; 32];
    hk.expand(b"ed25519_master", &mut okm)
        .expect("HKDF expand failed");
    let signing = SigningKey::from_bytes(&okm);
    let verifying = signing.verifying_key();
    (signing, verifying)
}

pub fn derive_x25519_keypair(seed: &[u8]) -> (X25519StaticSecret, X25519PublicKey) {
    let hk = Hkdf::<Sha512>::new(Some(IDENTITY_SALT), seed);
    let mut okm = [0u8; 32];
    hk.expand(b"x25519_master", &mut okm)
        .expect("HKDF expand failed");
    let secret = X25519StaticSecret::from(okm);
    let public = X25519PublicKey::from(&secret);
    (secret, public)
}

pub fn derive_device_keypair(seed: &[u8], device_index: u32) -> (SigningKey, VerifyingKey) {
    let hk = Hkdf::<Sha512>::new(Some(IDENTITY_SALT), seed);
    let mut okm = [0u8; 32];
    let info = format!("device/{device_index}/ed25519");
    hk.expand(info.as_bytes(), &mut okm)
        .expect("HKDF expand failed");
    let signing = SigningKey::from_bytes(&okm);
    let verifying = signing.verifying_key();
    (signing, verifying)
}

/// The key of a device added by pairing: derived from the account signing key, so the
/// recovery phrase reproduces it like a seed-derived device key.
pub fn derive_paired_device_keypair(
    master: &SigningKey,
    device_index: u32,
) -> (SigningKey, VerifyingKey) {
    let hk = Hkdf::<Sha512>::new(Some(IDENTITY_SALT), &master.to_bytes());
    let mut okm = [0u8; 32];
    let info = format!("paired-device/{device_index}/ed25519");
    hk.expand(info.as_bytes(), &mut okm)
        .expect("HKDF expand failed");
    let signing = SigningKey::from_bytes(&okm);
    let verifying = signing.verifying_key();
    (signing, verifying)
}

pub fn derive_sync_enc_key(seed: &[u8]) -> [u8; 32] {
    let hk = Hkdf::<Sha512>::new(Some(IDENTITY_SALT), seed);
    let mut okm = [0u8; 32];
    hk.expand(b"sync/aes256gcm/v1", &mut okm)
        .expect("HKDF expand failed");
    okm
}

pub fn sign_device_cert(
    master_priv: &SigningKey,
    device_pub: &VerifyingKey,
    device_index: u32,
    created_at: i64,
) -> Vec<u8> {
    let mut message = Vec::new();
    message.extend_from_slice(device_pub.as_bytes());
    message.extend_from_slice(&device_index.to_le_bytes());
    message.extend_from_slice(&created_at.to_le_bytes());
    let signature = master_priv.sign(&message);
    signature.to_bytes().to_vec()
}

pub fn verify_device_cert(
    master_pub: &VerifyingKey,
    cert_bytes: &[u8],
    device_pub: &VerifyingKey,
    device_index: u32,
    created_at: i64,
) -> bool {
    use ed25519_dalek::{Signature, Verifier};
    if cert_bytes.len() != 64 {
        return false;
    }
    let mut sig_bytes = [0u8; 64];
    sig_bytes.copy_from_slice(cert_bytes);
    let signature = Signature::from_bytes(&sig_bytes);
    let mut message = Vec::new();
    message.extend_from_slice(device_pub.as_bytes());
    message.extend_from_slice(&device_index.to_le_bytes());
    message.extend_from_slice(&created_at.to_le_bytes());
    master_pub.verify(&message, &signature).is_ok()
}
