use zeroize::Zeroizing;

use super::blob::{open_payload, seal_payload, PayloadKind, SealedBlob};
use super::descriptor::NONCE_LEN;
use super::error::VaultError;
use super::ids::BlobId;
use super::keys::UnlockedSpace;

pub fn seal_conflict_record(
    space: &UnlockedSpace,
    conflict_id: BlobId,
    record: &[u8],
) -> Result<SealedBlob, VaultError> {
    let mut nonce = [0u8; NONCE_LEN];
    rand::fill(&mut nonce);
    seal_payload(space, PayloadKind::Conflict, record, conflict_id, nonce)
}

pub fn open_conflict_record(
    space: &UnlockedSpace,
    bytes: &[u8],
) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    let padded = open_payload(space, PayloadKind::Conflict, bytes)?;
    let end = padded
        .iter()
        .rposition(|byte| *byte != 0)
        .map_or(0, |last| last + 1);
    Ok(Zeroizing::new(padded[..end].to_vec()))
}
