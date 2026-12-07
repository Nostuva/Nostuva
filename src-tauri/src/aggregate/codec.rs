use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::error::AggregateError;

pub const PACKAGE_FORMAT: u32 = 1;
pub const MAX_ENCODED_BYTES: usize = 16 * 1024 * 1024;

#[derive(Serialize)]
struct EnvelopeOut<'a, T> {
    format: u32,
    kind: &'a str,
    body: &'a T,
}

#[derive(Deserialize)]
struct EnvelopeIn<T> {
    body: T,
}

#[derive(Deserialize)]
struct Header {
    format: u32,
    kind: String,
}

pub trait Package: Serialize + DeserializeOwned + PartialEq + Clone {
    const KIND: &'static str;

    fn canonicalize(&mut self);

    fn validate(&self) -> Result<(), AggregateError>;

    fn encode(&self) -> Result<Vec<u8>, AggregateError> {
        let mut canonical = self.clone();
        canonical.canonicalize();
        canonical.validate()?;
        let bytes = serde_json::to_vec(&EnvelopeOut {
            format: PACKAGE_FORMAT,
            kind: Self::KIND,
            body: &canonical,
        })
        .map_err(|error| AggregateError::Malformed(error.to_string()))?;
        if bytes.len() > MAX_ENCODED_BYTES {
            return Err(AggregateError::TooLarge {
                bytes: bytes.len(),
                limit: MAX_ENCODED_BYTES,
            });
        }
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, AggregateError> {
        if bytes.len() > MAX_ENCODED_BYTES {
            return Err(AggregateError::TooLarge {
                bytes: bytes.len(),
                limit: MAX_ENCODED_BYTES,
            });
        }
        let header: Header = serde_json::from_slice(bytes)
            .map_err(|error| AggregateError::Malformed(error.to_string()))?;
        if header.format != PACKAGE_FORMAT {
            return Err(AggregateError::UnsupportedFormat {
                found: header.format,
                supported: PACKAGE_FORMAT,
            });
        }
        if header.kind != Self::KIND {
            return Err(AggregateError::WrongKind {
                found: header.kind,
                expected: Self::KIND,
            });
        }
        let envelope: EnvelopeIn<Self> = serde_json::from_slice(bytes)
            .map_err(|error| AggregateError::Malformed(error.to_string()))?;
        envelope.body.validate()?;
        if envelope.body.encode()? != bytes {
            return Err(AggregateError::NotCanonical);
        }
        Ok(envelope.body)
    }
}
