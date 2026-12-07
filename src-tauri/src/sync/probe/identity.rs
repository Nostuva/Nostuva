use std::path::Path;

use iroh::SecretKey;

use super::args::Args;
use crate::identity::{keys, seed};
use crate::sync::transport::certificate::{EndpointCertificate, SyncCredentials};
use crate::sync::versions::DeviceId;

const CREATED_AT: i64 = 1_700_000_000_000;

pub struct ProbeIdentity {
    pub endpoint_key: SecretKey,
    pub credentials: SyncCredentials,
    pub device: DeviceId,
}

fn load_or_create_endpoint_key(dir: &Path) -> Result<SecretKey, String> {
    let path = dir.join("endpoint.key");
    if let Ok(stored) = std::fs::read_to_string(&path) {
        let bytes: [u8; 32] = hex::decode(stored.trim())
            .map_err(|e| e.to_string())?
            .try_into()
            .map_err(|_| "endpoint key has the wrong length".to_string())?;
        return Ok(SecretKey::from_bytes(&bytes));
    }
    let key = SecretKey::generate();
    std::fs::write(&path, hex::encode(key.to_bytes())).map_err(|e| e.to_string())?;
    Ok(key)
}

pub fn load(args: &Args, dir: &Path) -> Result<ProbeIdentity, String> {
    let seed = args.number("seed", 1)? as u8;
    let index = args.number("index", 0)? as u32;
    let seed_bytes = match args.optional("mnemonic") {
        Some(phrase) => seed::mnemonic_to_seed(phrase)?,
        None => [seed; 64],
    };
    let (master, account_key) = keys::derive_master_keypair(&seed_bytes);
    let (device_key, device_pub) = keys::derive_device_keypair(&seed_bytes, index);
    let account_signature = keys::sign_device_cert(&master, &device_pub, index, CREATED_AT);
    let endpoint_key = load_or_create_endpoint_key(dir)?;
    let certificate = EndpointCertificate::issue(
        &device_key,
        index,
        CREATED_AT,
        account_signature,
        endpoint_key.public(),
    );
    let device = DeviceId::parse(&hex::encode(device_pub.to_bytes())).map_err(|e| e.to_string())?;
    Ok(ProbeIdentity {
        endpoint_key,
        credentials: SyncCredentials::new(account_key, certificate),
        device,
    })
}
