use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use zeroize::Zeroizing;

use super::descriptor::{NONCE_LEN, TAG_LEN};
use super::error::VaultError;

pub(super) struct ChunkCipher(LessSafeKey);

impl ChunkCipher {
    pub fn new(key: &[u8]) -> Self {
        let unbound = UnboundKey::new(&AES_256_GCM, key).expect("the object key is 32 bytes");
        Self(LessSafeKey::new(unbound))
    }

    pub fn seal(
        &self,
        nonce: &[u8; NONCE_LEN],
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<Vec<u8>, VaultError> {
        let mut sealed = Vec::with_capacity(plaintext.len() + TAG_LEN);
        sealed.extend_from_slice(plaintext);
        self.0
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(*nonce),
                Aad::from(aad),
                &mut sealed,
            )
            .map_err(|_| VaultError::AuthenticationFailed)?;
        Ok(sealed)
    }

    pub fn open(
        &self,
        nonce: &[u8; NONCE_LEN],
        aad: &[u8],
        sealed: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, VaultError> {
        let mut buffer = Zeroizing::new(sealed.to_vec());
        let plaintext_len = self
            .0
            .open_in_place(
                Nonce::assume_unique_for_key(*nonce),
                Aad::from(aad),
                &mut buffer,
            )
            .map_err(|_| VaultError::AuthenticationFailed)?
            .len();
        buffer.truncate(plaintext_len);
        Ok(buffer)
    }
}
