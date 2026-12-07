use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use iroh::EndpointId;
use serde::{Deserialize, Serialize};

use crate::identity::keys;

const BINDING_DOMAIN: &[u8] = b"nostuva/sync/endpoint-binding/v1";
const SIGNATURE_LEN: usize = 64;

mod hex_bytes {
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer, T: AsRef<[u8]>>(
        value: &T,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&hex::encode(value.as_ref()))
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: TryFrom<Vec<u8>>>(
        deserializer: D,
    ) -> Result<T, D::Error> {
        let text = String::deserialize(deserializer)?;
        let bytes = hex::decode(text).map_err(D::Error::custom)?;
        T::try_from(bytes).map_err(|_| D::Error::custom("unexpected length"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndpointCertificate {
    #[serde(with = "hex_bytes")]
    pub device_pub: [u8; 32],
    pub device_index: u32,
    pub device_created_at: i64,
    #[serde(with = "hex_bytes")]
    pub account_signature: Vec<u8>,
    #[serde(with = "hex_bytes")]
    pub endpoint_id: [u8; 32],
    #[serde(with = "hex_bytes")]
    pub binding_signature: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CertificateError {
    EndpointMismatch,
    MalformedKey,
    NotSignedByAccount,
    BindingInvalid,
}

impl std::fmt::Display for CertificateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            CertificateError::EndpointMismatch => {
                "certificate belongs to a different transport key"
            }
            CertificateError::MalformedKey => "certificate carries an invalid device key",
            CertificateError::NotSignedByAccount => {
                "device certificate is not signed by this account"
            }
            CertificateError::BindingInvalid => "transport key binding signature is invalid",
        })
    }
}

impl std::error::Error for CertificateError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifiedPeer {
    pub endpoint_id: EndpointId,
    pub device_pub: [u8; 32],
    pub device_index: u32,
}

fn binding_message(
    endpoint_id: &[u8; 32],
    device_pub: &[u8; 32],
    device_index: u32,
    device_created_at: i64,
) -> Vec<u8> {
    let mut message = Vec::with_capacity(BINDING_DOMAIN.len() + 32 + 32 + 4 + 8);
    message.extend_from_slice(BINDING_DOMAIN);
    message.extend_from_slice(endpoint_id);
    message.extend_from_slice(device_pub);
    message.extend_from_slice(&device_index.to_le_bytes());
    message.extend_from_slice(&device_created_at.to_le_bytes());
    message
}

impl EndpointCertificate {
    pub fn issue(
        device_key: &SigningKey,
        device_index: u32,
        device_created_at: i64,
        account_signature: Vec<u8>,
        endpoint_id: EndpointId,
    ) -> Self {
        let device_pub = device_key.verifying_key().to_bytes();
        let endpoint_bytes = *endpoint_id.as_bytes();
        let message = binding_message(
            &endpoint_bytes,
            &device_pub,
            device_index,
            device_created_at,
        );
        Self {
            device_pub,
            device_index,
            device_created_at,
            account_signature,
            endpoint_id: endpoint_bytes,
            binding_signature: device_key.sign(&message).to_bytes().to_vec(),
        }
    }

    pub fn verify(
        &self,
        account_key: &VerifyingKey,
        remote_id: EndpointId,
    ) -> Result<VerifiedPeer, CertificateError> {
        if self.endpoint_id != *remote_id.as_bytes() {
            return Err(CertificateError::EndpointMismatch);
        }
        let device_key = VerifyingKey::from_bytes(&self.device_pub)
            .map_err(|_| CertificateError::MalformedKey)?;
        let account_signed = keys::verify_device_cert(
            account_key,
            &self.account_signature,
            &device_key,
            self.device_index,
            self.device_created_at,
        );
        if !account_signed {
            return Err(CertificateError::NotSignedByAccount);
        }
        let signature = <[u8; SIGNATURE_LEN]>::try_from(self.binding_signature.as_slice())
            .map(|bytes| Signature::from_bytes(&bytes))
            .map_err(|_| CertificateError::BindingInvalid)?;
        let message = binding_message(
            &self.endpoint_id,
            &self.device_pub,
            self.device_index,
            self.device_created_at,
        );
        device_key
            .verify(&message, &signature)
            .map_err(|_| CertificateError::BindingInvalid)?;
        Ok(VerifiedPeer {
            endpoint_id: remote_id,
            device_pub: self.device_pub,
            device_index: self.device_index,
        })
    }
}

#[derive(Debug, Clone)]
pub struct SyncCredentials {
    account_key: VerifyingKey,
    certificate: EndpointCertificate,
}

impl SyncCredentials {
    pub fn new(account_key: VerifyingKey, certificate: EndpointCertificate) -> Self {
        Self {
            account_key,
            certificate,
        }
    }

    pub fn certificate(&self) -> &EndpointCertificate {
        &self.certificate
    }

    pub fn endpoint_id(&self) -> Result<EndpointId, CertificateError> {
        EndpointId::from_bytes(&self.certificate.endpoint_id)
            .map_err(|_| CertificateError::MalformedKey)
    }

    pub fn verify_peer(
        &self,
        presented: &EndpointCertificate,
        remote_id: EndpointId,
    ) -> Result<VerifiedPeer, CertificateError> {
        presented.verify(&self.account_key, remote_id)
    }
}

#[cfg(test)]
pub mod testing {
    use super::*;
    use iroh::SecretKey;

    pub struct TestDevice {
        pub endpoint_key: SecretKey,
        pub credentials: SyncCredentials,
    }

    pub fn account_from_seed(seed: u8) -> (SigningKey, VerifyingKey) {
        keys::derive_master_keypair(&[seed; 64])
    }

    pub fn device(seed: u8, device_index: u32) -> TestDevice {
        device_with_key(seed, device_index, SecretKey::generate())
    }

    pub fn device_with_key(seed: u8, device_index: u32, endpoint_key: SecretKey) -> TestDevice {
        let (master, account_key) = account_from_seed(seed);
        let (device_key, device_pub) = keys::derive_device_keypair(&[seed; 64], device_index);
        let created_at = 1_700_000_000_000;
        let account_signature =
            keys::sign_device_cert(&master, &device_pub, device_index, created_at);
        let certificate = EndpointCertificate::issue(
            &device_key,
            device_index,
            created_at,
            account_signature,
            endpoint_key.public(),
        );
        TestDevice {
            endpoint_key,
            credentials: SyncCredentials::new(account_key, certificate),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    #[test]
    fn same_account_certificate_verifies_against_its_endpoint() {
        let alice = device(7, 0);
        let bob = device(7, 1);
        let verified = alice
            .credentials
            .verify_peer(bob.credentials.certificate(), bob.endpoint_key.public())
            .unwrap();
        assert_eq!(verified.endpoint_id, bob.endpoint_key.public());
        assert_eq!(verified.device_index, 1);
    }

    #[test]
    fn two_devices_with_the_same_derived_key_still_bind_to_their_own_endpoint() {
        let first = device(7, 0);
        let second = device(7, 0);
        assert_ne!(first.endpoint_key.public(), second.endpoint_key.public());
        assert!(first
            .credentials
            .verify_peer(
                second.credentials.certificate(),
                second.endpoint_key.public()
            )
            .is_ok());
        assert_eq!(
            first.credentials.verify_peer(
                second.credentials.certificate(),
                first.endpoint_key.public()
            ),
            Err(CertificateError::EndpointMismatch)
        );
    }

    #[test]
    fn certificate_from_another_seed_is_not_signed_by_the_account() {
        let ours = device(7, 0);
        let stranger = device(8, 0);
        assert_eq!(
            ours.credentials.verify_peer(
                stranger.credentials.certificate(),
                stranger.endpoint_key.public()
            ),
            Err(CertificateError::NotSignedByAccount)
        );
        assert_eq!(
            stranger
                .credentials
                .verify_peer(ours.credentials.certificate(), ours.endpoint_key.public()),
            Err(CertificateError::NotSignedByAccount)
        );
    }

    #[test]
    fn replayed_certificate_on_another_transport_key_is_refused() {
        let ours = device(7, 0);
        let peer = device(7, 1);
        let attacker = device(9, 0);
        assert_eq!(
            ours.credentials.verify_peer(
                peer.credentials.certificate(),
                attacker.endpoint_key.public()
            ),
            Err(CertificateError::EndpointMismatch)
        );
    }

    #[test]
    fn account_signed_device_key_cannot_bind_a_foreign_endpoint_without_the_device_key() {
        let ours = device(7, 0);
        let peer = device(7, 1);
        let attacker_endpoint = iroh::SecretKey::generate().public();
        let mut forged = peer.credentials.certificate().clone();
        forged.endpoint_id = *attacker_endpoint.as_bytes();
        assert_eq!(
            ours.credentials.verify_peer(&forged, attacker_endpoint),
            Err(CertificateError::BindingInvalid)
        );
    }

    #[test]
    fn tampered_device_index_breaks_the_account_signature() {
        let ours = device(7, 0);
        let peer = device(7, 1);
        let mut forged = peer.credentials.certificate().clone();
        forged.device_index = 5;
        assert_eq!(
            ours.credentials
                .verify_peer(&forged, peer.endpoint_key.public()),
            Err(CertificateError::NotSignedByAccount)
        );
    }

    #[test]
    fn truncated_signatures_are_rejected_without_panicking() {
        let ours = device(7, 0);
        let peer = device(7, 1);
        let mut short_binding = peer.credentials.certificate().clone();
        short_binding.binding_signature.truncate(10);
        assert_eq!(
            ours.credentials
                .verify_peer(&short_binding, peer.endpoint_key.public()),
            Err(CertificateError::BindingInvalid)
        );
        let mut short_account = peer.credentials.certificate().clone();
        short_account.account_signature.clear();
        assert_eq!(
            ours.credentials
                .verify_peer(&short_account, peer.endpoint_key.public()),
            Err(CertificateError::NotSignedByAccount)
        );
    }

    #[test]
    fn certificate_survives_a_json_round_trip() {
        let peer = device(7, 1);
        let json = serde_json::to_string(peer.credentials.certificate()).unwrap();
        let decoded: EndpointCertificate = serde_json::from_str(&json).unwrap();
        assert_eq!(&decoded, peer.credentials.certificate());
    }

    #[test]
    fn wrong_length_hex_fields_fail_to_deserialize() {
        let peer = device(7, 1);
        let mut value = serde_json::to_value(peer.credentials.certificate()).unwrap();
        value["device_pub"] = serde_json::Value::String("abcd".to_string());
        assert!(serde_json::from_value::<EndpointCertificate>(value).is_err());
    }
}
