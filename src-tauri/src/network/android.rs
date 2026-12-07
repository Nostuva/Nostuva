use std::sync::OnceLock;

use jni::objects::JClass;
use jni::sys::jint;
use jni::JNIEnv;
use tokio::sync::watch;

use super::kind::NetworkKind;
use crate::android_jni::{load_app_class, with_env};

const MONITOR_CLASS: &str = "com.nostuva.app.NetworkMonitor";

static CHANGES: OnceLock<watch::Sender<NetworkKind>> = OnceLock::new();

#[no_mangle]
pub extern "system" fn Java_com_nostuva_app_NetworkMonitor_nativeNetworkChanged(
    _env: JNIEnv,
    _class: JClass,
    code: jint,
) {
    if let Some(changes) = CHANGES.get() {
        changes.send_replace(NetworkKind::from_code(code));
    }
}

pub fn start() -> Result<watch::Receiver<NetworkKind>, String> {
    let changes = CHANGES.get_or_init(|| watch::Sender::new(NetworkKind::Unknown));
    // The monitor publishes its first reading through nativeNetworkChanged, in order with later callbacks.
    with_env(|env, context| {
        let class = load_app_class(env, context, MONITOR_CLASS)?;
        env.call_static_method(
            class,
            "start",
            "(Landroid/content/Context;)V",
            &[context.into()],
        )?
        .v()
    })?;
    Ok(changes.subscribe())
}
