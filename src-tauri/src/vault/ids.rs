use std::fmt;

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};

use super::error::VaultError;

pub const ID_LEN: usize = 16;

macro_rules! opaque_id {
    ($name:ident, $what:literal) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name([u8; ID_LEN]);

        impl $name {
            pub fn random() -> Self {
                let mut bytes = [0u8; ID_LEN];
                rand::fill(&mut bytes);
                Self(bytes)
            }

            pub fn from_bytes(bytes: [u8; ID_LEN]) -> Self {
                Self(bytes)
            }

            pub fn as_bytes(&self) -> &[u8; ID_LEN] {
                &self.0
            }

            pub fn to_hex(self) -> String {
                hex::encode(self.0)
            }

            pub fn parse(text: &str) -> Result<Self, VaultError> {
                let is_lower_hex = text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
                if text.len() != ID_LEN * 2 || !is_lower_hex {
                    return Err(VaultError::header(concat!($what, " is not 32 lowercase hex digits")));
                }
                let mut bytes = [0u8; ID_LEN];
                hex::decode_to_slice(text, &mut bytes)
                    .map_err(|_| VaultError::header(concat!($what, " is not hex")))?;
                Ok(Self(bytes))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.to_hex())
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.to_hex())
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                Self::parse(&text).map_err(de::Error::custom)
            }
        }
    };
}

opaque_id!(SpaceId, "space id");
opaque_id!(BlobId, "blob id");
opaque_id!(ObjectId, "object id");
