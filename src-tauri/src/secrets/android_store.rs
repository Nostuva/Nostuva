use std::fs;
use std::path::PathBuf;

use jni::errors::Error as JniError;
use jni::objects::{JByteArray, JObject, JValue};
use jni::JNIEnv;
use tauri::{AppHandle, Manager};

use super::{SecretError, SecretStore};
use crate::android_jni::with_env;

const KEYSTORE_PROVIDER: &str = "AndroidKeyStore";
const KEY_ALIAS: &str = "nostuva_secrets_v1";
const TRANSFORMATION: &str = "AES/GCM/NoPadding";
const GCM_TAG_BITS: i32 = 128;
const IV_LEN: usize = 12;
const PURPOSE_ENCRYPT_DECRYPT: i32 = 3;
const CIPHER_ENCRYPT: i32 = 1;
const CIPHER_DECRYPT: i32 = 2;

pub struct AndroidKeystoreStore {
    dir: PathBuf,
}

impl AndroidKeystoreStore {
    pub fn for_app(app: &AppHandle) -> Result<Self, SecretError> {
        let dir = app
            .path()
            .app_local_data_dir()
            .map_err(|e| SecretError::Unavailable(format!("Failed to get app data dir: {e}")))?
            .join("secrets");
        Ok(Self { dir })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.enc"))
    }
}

impl SecretStore for AndroidKeystoreStore {
    fn get(&self, name: &str) -> Result<Option<String>, SecretError> {
        let sealed = match fs::read(self.path(name)) {
            Ok(sealed) => sealed,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(SecretError::Unavailable(format!(
                    "Failed to read secret: {e}"
                )))
            }
        };
        if sealed.len() <= IV_LEN {
            return Err(SecretError::Unreadable(
                "Stored secret is corrupt".to_string(),
            ));
        }
        let (iv, ciphertext) = sealed.split_at(IV_LEN);
        let plaintext = with_env(|env, _| decrypt(env, iv, ciphertext))
            .map_err(|e| SecretError::Unreadable(format!("Stored secret cannot be opened: {e}")))?;
        String::from_utf8(plaintext)
            .map(Some)
            .map_err(|_| SecretError::Unreadable("Stored secret is corrupt".to_string()))
    }

    fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        let unavailable = SecretError::Unavailable;
        let (iv, ciphertext) = with_env(|env, _| encrypt(env, value.as_bytes()))
            .map_err(|e| unavailable(format!("Keystore encryption failed: {e}")))?;
        let mut sealed = iv;
        sealed.extend_from_slice(&ciphertext);

        fs::create_dir_all(&self.dir)
            .map_err(|e| unavailable(format!("Failed to create secrets dir: {e}")))?;
        let target = self.path(name);
        let staging = target.with_extension("tmp");
        fs::write(&staging, sealed)
            .map_err(|e| unavailable(format!("Failed to write secret: {e}")))?;
        fs::rename(&staging, &target)
            .map_err(|e| unavailable(format!("Failed to store secret: {e}")))
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        match fs::remove_file(self.path(name)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(SecretError::Unavailable(format!(
                "Failed to delete secret: {e}"
            ))),
        }
    }
}

fn string_array<'local>(
    env: &mut JNIEnv<'local>,
    value: &str,
) -> Result<JObject<'local>, JniError> {
    let element = env.new_string(value)?;
    let array = env.new_object_array(1, "java/lang/String", &element)?;
    Ok(array.into())
}

fn keystore_key<'local>(env: &mut JNIEnv<'local>) -> Result<JObject<'local>, JniError> {
    let provider = env.new_string(KEYSTORE_PROVIDER)?;
    let alias = env.new_string(KEY_ALIAS)?;

    let keystore = env
        .call_static_method(
            "java/security/KeyStore",
            "getInstance",
            "(Ljava/lang/String;)Ljava/security/KeyStore;",
            &[(&provider).into()],
        )?
        .l()?;
    env.call_method(
        &keystore,
        "load",
        "(Ljava/security/KeyStore$LoadStoreParameter;)V",
        &[(&JObject::null()).into()],
    )?;
    let existing = env
        .call_method(
            &keystore,
            "getKey",
            "(Ljava/lang/String;[C)Ljava/security/Key;",
            &[(&alias).into(), (&JObject::null()).into()],
        )?
        .l()?;
    if !existing.is_null() {
        return Ok(existing);
    }

    let builder = env.new_object(
        "android/security/keystore/KeyGenParameterSpec$Builder",
        "(Ljava/lang/String;I)V",
        &[(&alias).into(), JValue::Int(PURPOSE_ENCRYPT_DECRYPT)],
    )?;
    let block_modes = string_array(env, "GCM")?;
    env.call_method(
        &builder,
        "setBlockModes",
        "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
        &[(&block_modes).into()],
    )?;
    let paddings = string_array(env, "NoPadding")?;
    env.call_method(
        &builder,
        "setEncryptionPaddings",
        "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
        &[(&paddings).into()],
    )?;
    env.call_method(
        &builder,
        "setKeySize",
        "(I)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
        &[JValue::Int(256)],
    )?;
    let spec = env
        .call_method(
            &builder,
            "build",
            "()Landroid/security/keystore/KeyGenParameterSpec;",
            &[],
        )?
        .l()?;

    let algorithm = env.new_string("AES")?;
    let generator = env
        .call_static_method(
            "javax/crypto/KeyGenerator",
            "getInstance",
            "(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;",
            &[(&algorithm).into(), (&provider).into()],
        )?
        .l()?;
    env.call_method(
        &generator,
        "init",
        "(Ljava/security/spec/AlgorithmParameterSpec;)V",
        &[(&spec).into()],
    )?;
    env.call_method(&generator, "generateKey", "()Ljavax/crypto/SecretKey;", &[])?
        .l()
}

fn new_cipher<'local>(env: &mut JNIEnv<'local>) -> Result<JObject<'local>, JniError> {
    let transformation = env.new_string(TRANSFORMATION)?;
    env.call_static_method(
        "javax/crypto/Cipher",
        "getInstance",
        "(Ljava/lang/String;)Ljavax/crypto/Cipher;",
        &[(&transformation).into()],
    )?
    .l()
}

fn bytes_of(env: &mut JNIEnv, array: JObject) -> Result<Vec<u8>, JniError> {
    env.convert_byte_array(JByteArray::from(array))
}

fn encrypt(env: &mut JNIEnv, plaintext: &[u8]) -> Result<(Vec<u8>, Vec<u8>), JniError> {
    let key = keystore_key(env)?;
    let cipher = new_cipher(env)?;
    env.call_method(
        &cipher,
        "init",
        "(ILjava/security/Key;)V",
        &[JValue::Int(CIPHER_ENCRYPT), (&key).into()],
    )?;
    let iv = env.call_method(&cipher, "getIV", "()[B", &[])?.l()?;
    let input = env.byte_array_from_slice(plaintext)?;
    let output = env
        .call_method(&cipher, "doFinal", "([B)[B", &[(&input).into()])?
        .l()?;
    Ok((bytes_of(env, iv)?, bytes_of(env, output)?))
}

fn decrypt(env: &mut JNIEnv, iv: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, JniError> {
    let key = keystore_key(env)?;
    let cipher = new_cipher(env)?;
    let iv = env.byte_array_from_slice(iv)?;
    let spec = env.new_object(
        "javax/crypto/spec/GCMParameterSpec",
        "(I[B)V",
        &[JValue::Int(GCM_TAG_BITS), (&iv).into()],
    )?;
    env.call_method(
        &cipher,
        "init",
        "(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V",
        &[JValue::Int(CIPHER_DECRYPT), (&key).into(), (&spec).into()],
    )?;
    let input = env.byte_array_from_slice(ciphertext)?;
    let output = env
        .call_method(&cipher, "doFinal", "([B)[B", &[(&input).into()])?
        .l()?;
    bytes_of(env, output)
}
