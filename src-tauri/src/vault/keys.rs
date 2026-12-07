use std::fmt;

use zeroize::Zeroizing;

use super::ids::SpaceId;

pub const KEY_LEN: usize = 32;

pub struct SpaceKey(Zeroizing<[u8; KEY_LEN]>);

impl SpaceKey {
    pub(super) fn random() -> Self {
        let mut bytes = Zeroizing::new([0u8; KEY_LEN]);
        rand::fill(&mut bytes[..]);
        Self(bytes)
    }

    pub(super) fn from_bytes(bytes: Zeroizing<[u8; KEY_LEN]>) -> Self {
        Self(bytes)
    }

    pub(super) fn expose(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl fmt::Debug for SpaceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SpaceKey(<redacted>)")
    }
}

pub struct UnlockedSpace {
    space_id: SpaceId,
    epoch: u32,
    key: SpaceKey,
}

impl UnlockedSpace {
    pub(super) fn new(space_id: SpaceId, epoch: u32, key: SpaceKey) -> Self {
        Self {
            space_id,
            epoch,
            key,
        }
    }

    pub fn space_id(&self) -> SpaceId {
        self.space_id
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    pub(super) fn key(&self) -> &SpaceKey {
        &self.key
    }
}

impl fmt::Debug for UnlockedSpace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UnlockedSpace")
            .field("space_id", &self.space_id)
            .field("epoch", &self.epoch)
            .finish_non_exhaustive()
    }
}

pub(super) fn derive(
    key: &SpaceKey,
    salt: Option<&[u8]>,
    info: &[&[u8]],
) -> Zeroizing<[u8; KEY_LEN]> {
    let hkdf = hkdf::Hkdf::<sha2::Sha256>::new(salt, key.expose());
    let info = info.concat();
    let mut out = Zeroizing::new([0u8; KEY_LEN]);
    hkdf.expand(&info, &mut out[..])
        .expect("32 bytes is a valid HKDF-SHA256 output length");
    out
}
