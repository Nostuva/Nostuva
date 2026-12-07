use tauri::ipc::InvokeBody;
use zeroize::Zeroizing;

const MAX_CHUNK_BYTES: usize = 2 * 1024 * 1024;

pub(super) fn decode(body: &InvokeBody) -> Result<Zeroizing<Vec<u8>>, String> {
    match body {
        InvokeBody::Raw(bytes) if bytes.len() <= MAX_CHUNK_BYTES => {
            Ok(Zeroizing::new(bytes.clone()))
        }
        InvokeBody::Json(serde_json::Value::Array(values)) if values.len() <= MAX_CHUNK_BYTES => {
            let mut bytes = Zeroizing::new(Vec::with_capacity(values.len()));
            for value in values {
                let byte = value
                    .as_u64()
                    .and_then(|number| u8::try_from(number).ok())
                    .ok_or("Upload chunks must contain bytes from 0 to 255")?;
                bytes.push(byte);
            }
            Ok(bytes)
        }
        InvokeBody::Raw(_) | InvokeBody::Json(serde_json::Value::Array(_)) => {
            Err("The upload chunk exceeds the size limit".into())
        }
        _ => Err("The upload chunk must contain bytes".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_and_android_postmessage_chunks_decode_to_identical_bytes() {
        let bytes = vec![0, 1, 127, 128, 254, 255];
        let raw = decode(&InvokeBody::Raw(bytes.clone())).unwrap();
        let android = decode(&InvokeBody::Json(serde_json::json!(bytes))).unwrap();
        assert_eq!(*raw, bytes);
        assert_eq!(*android, bytes);
    }

    #[test]
    fn malformed_postmessage_chunks_are_rejected() {
        for invalid in [
            serde_json::json!([-1]),
            serde_json::json!([256]),
            serde_json::json!([0, 1.5]),
            serde_json::json!(["12"]),
            serde_json::json!({ "0": 12 }),
            serde_json::Value::Null,
        ] {
            assert!(decode(&InvokeBody::Json(invalid)).is_err());
        }
    }

    #[test]
    fn both_transports_enforce_the_same_chunk_bound() {
        assert!(decode(&InvokeBody::Raw(vec![0; MAX_CHUNK_BYTES + 1])).is_err());
        assert!(decode(&InvokeBody::Json(serde_json::Value::Array(vec![
            serde_json::json!(
                0
            );
            MAX_CHUNK_BYTES
                + 1
        ])))
        .is_err());
    }
}
