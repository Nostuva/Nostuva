mod pipe_cases;
mod seal_cases;
mod upload_cases;

use std::sync::Arc;

use crate::vault::{KdfParams, SpaceKeyDescriptor, UnlockedSpace};

pub fn space() -> Arc<UnlockedSpace> {
    let mut tag = [0u8; 4];
    rand::fill(&mut tag);
    let password = format!("synthetic-test-password-{}", hex::encode(tag));
    let (_, unlocked) =
        SpaceKeyDescriptor::create(&password, KdfParams::new(19_456, 1, 4).unwrap()).unwrap();
    Arc::new(unlocked)
}

pub fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 251) as u8).collect()
}
