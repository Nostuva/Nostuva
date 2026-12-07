use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use std::io::{Read, Write};

pub const WRONG_PASSWORD_MESSAGE: &str = "Incorrect password or damaged archive";
const MAGIC: &[u8; 8] = b"NOSTENC1";
const CHUNK: usize = 1024 * 1024;
const MAX_FRAME: usize = CHUNK + 16;

fn cipher(password: &str, salt: &[u8; 32]) -> Result<Aes256Gcm, String> {
    let params = Params::new(65_536, 3, 4, Some(32)).map_err(|e| e.to_string())?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; 32];
    argon
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|e| e.to_string())?;
    let result = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string());
    key.fill(0);
    result
}

fn nonce(prefix: &[u8; 4], counter: u64) -> [u8; 12] {
    let mut value = [0u8; 12];
    value[..4].copy_from_slice(prefix);
    value[4..].copy_from_slice(&counter.to_be_bytes());
    value
}

fn aad(counter: u64, final_frame: bool) -> [u8; 9] {
    let mut value = [0u8; 9];
    value[..8].copy_from_slice(&counter.to_be_bytes());
    value[8] = u8::from(final_frame);
    value
}

pub fn encrypt(
    mut source: impl Read,
    mut output: impl Write,
    password: &str,
) -> Result<(), String> {
    let mut salt = [0u8; 32];
    let mut prefix = [0u8; 4];
    rand::fill(&mut salt);
    rand::fill(&mut prefix);
    let started = std::time::Instant::now();
    let cipher = cipher(password, &salt)?;
    log::info!("backup key derivation took {} ms", started.elapsed().as_millis());
    output.write_all(MAGIC).map_err(|e| e.to_string())?;
    output.write_all(&salt).map_err(|e| e.to_string())?;
    output.write_all(&prefix).map_err(|e| e.to_string())?;
    let mut counter = 0u64;
    let mut buffer = vec![0u8; CHUNK];
    loop {
        let mut len = 0;
        while len < CHUNK {
            let read = source.read(&mut buffer[len..]).map_err(|e| e.to_string())?;
            if read == 0 {
                break;
            }
            len += read;
        }
        let final_frame = len == 0;
        let encrypted = cipher
            .encrypt(
                Nonce::from_slice(&nonce(&prefix, counter)),
                Payload {
                    msg: &buffer[..len],
                    aad: &aad(counter, final_frame),
                },
            )
            .map_err(|_| "Archive encryption failed".to_string())?;
        output
            .write_all(&(encrypted.len() as u32).to_be_bytes())
            .and_then(|_| output.write_all(&encrypted))
            .map_err(|e| e.to_string())?;
        if final_frame {
            break;
        }
        counter = counter.checked_add(1).ok_or("Archive is too large")?;
    }
    Ok(())
}

pub fn decrypt(
    mut source: impl Read,
    mut output: impl Write,
    password: &str,
) -> Result<(), String> {
    let mut header = [0u8; 44];
    source.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[..8] != MAGIC {
        return Err("Not an encrypted Nostuva archive".to_string());
    }
    let salt: [u8; 32] = header[8..40].try_into().map_err(|e| format!("{e}"))?;
    let prefix: [u8; 4] = header[40..44].try_into().map_err(|e| format!("{e}"))?;
    let cipher = cipher(password, &salt)?;
    let mut counter = 0u64;
    loop {
        let mut size = [0u8; 4];
        source
            .read_exact(&mut size)
            .map_err(|_| "Truncated encrypted archive".to_string())?;
        let len = u32::from_be_bytes(size) as usize;
        if !(16..=MAX_FRAME).contains(&len) {
            return Err("Invalid encrypted archive frame".to_string());
        }
        let mut frame = vec![0u8; len];
        source
            .read_exact(&mut frame)
            .map_err(|_| "Truncated encrypted archive".to_string())?;
        let final_frame = len == 16;
        let plaintext = cipher
            .decrypt(
                Nonce::from_slice(&nonce(&prefix, counter)),
                Payload {
                    msg: &frame,
                    aad: &aad(counter, final_frame),
                },
            )
            .map_err(|_| WRONG_PASSWORD_MESSAGE.to_string())?;
        if final_frame {
            let mut trailing = [0u8; 1];
            if source.read(&mut trailing).map_err(|e| e.to_string())? != 0 {
                return Err("Trailing archive data".to_string());
            }
            return Ok(());
        }
        output.write_all(&plaintext).map_err(|e| e.to_string())?;
        counter = counter.checked_add(1).ok_or("Archive is too large")?;
    }
}

pub fn is_encrypted(header: &[u8]) -> bool {
    header.starts_with(MAGIC)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_stream_round_trip_and_wrong_password() {
        let input = vec![71u8; CHUNK + 17];
        let mut encrypted = Vec::new();
        encrypt(input.as_slice(), &mut encrypted, "test password").unwrap();
        let mut restored = Vec::new();
        decrypt(encrypted.as_slice(), &mut restored, "test password").unwrap();
        assert_eq!(restored, input);
        assert!(decrypt(encrypted.as_slice(), Vec::new(), "wrong").is_err());
        assert!(decrypt(
            &encrypted[..encrypted.len() - 1],
            Vec::new(),
            "test password"
        )
        .is_err());
    }
}
