use jni::objects::{GlobalRef, JObject, JValue};
use jni::{JNIEnv, JavaVM};

use super::radio::{DiscoveryRadio, RadioHold};
use crate::android_jni::with_env;

const LOCK_TAG: &str = "nostuva-sync-discovery";
const WIFI_SERVICE: &str = "wifi";

pub struct AndroidMulticast;

impl DiscoveryRadio for AndroidMulticast {
    fn hold(&self) -> Result<RadioHold, String> {
        let (vm, lock) = with_env(|env, context| {
            let lock = create_lock(env, context)?;
            env.call_method(&lock, "setReferenceCounted", "(Z)V", &[JValue::Bool(0)])?;
            env.call_method(&lock, "acquire", "()V", &[])?;
            Ok((env.get_java_vm()?, env.new_global_ref(lock)?))
        })?;
        let held = with_env(|env, _| is_held(env, lock.as_obj()))?;
        if !held {
            release_lock(&vm, &lock);
            return Err("Android did not grant the multicast lock".to_string());
        }
        log::info!("Sync multicast lock held");
        Ok(RadioHold::releasing(move || release_lock(&vm, &lock)))
    }
}

fn create_lock<'local>(
    env: &mut JNIEnv<'local>,
    context: &JObject,
) -> jni::errors::Result<JObject<'local>> {
    let service = env.new_string(WIFI_SERVICE)?;
    let wifi = env
        .call_method(
            context,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(service.as_ref())],
        )?
        .l()?;
    let tag = env.new_string(LOCK_TAG)?;
    env.call_method(
        wifi,
        "createMulticastLock",
        "(Ljava/lang/String;)Landroid/net/wifi/WifiManager$MulticastLock;",
        &[JValue::Object(tag.as_ref())],
    )?
    .l()
}

fn is_held(env: &mut JNIEnv, lock: &JObject) -> jni::errors::Result<bool> {
    env.call_method(lock, "isHeld", "()Z", &[])?.z()
}

fn release_lock(vm: &JavaVM, lock: &GlobalRef) {
    let Ok(mut env) = vm.attach_current_thread() else {
        log::warn!("Sync multicast lock could not be released: JNI thread unavailable");
        return;
    };
    let released = env
        .call_method(lock.as_obj(), "release", "()V", &[])
        .and_then(|_| is_held(&mut env, lock.as_obj()));
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    match released {
        Ok(false) => log::info!("Sync multicast lock released"),
        Ok(true) => log::warn!("Sync multicast lock is still held after release"),
        Err(error) => log::warn!("Sync multicast lock release failed: {error}"),
    }
}
