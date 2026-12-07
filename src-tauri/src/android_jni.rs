use jni::errors::Error as JniError;
use jni::objects::{JClass, JObject, JString};
use jni::{JNIEnv, JavaVM};

pub fn with_env<T>(
    f: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T, JniError>,
) -> Result<T, String> {
    let context = tauri::tao::platform::android::prelude::main_android_context()
        .ok_or("Android activity is not available")?;
    let vm = unsafe { JavaVM::from_raw(context.java_vm.cast()) }
        .map_err(|e| format!("Failed to reach the Java VM: {e}"))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|e| format!("Failed to attach the JNI thread: {e}"))?;
    let activity = unsafe { JObject::from_raw(context.context_jobject.cast()) };

    let result = env.with_local_frame(64, |env| f(env, &activity));
    if matches!(result, Err(JniError::JavaException)) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    result.map_err(|e| e.to_string())
}

pub fn verify_shared_jni_context() -> Result<(), String> {
    let tao = tauri::tao::platform::android::prelude::main_android_context()
        .ok_or("Android activity is not available")?;
    let shared = std::panic::catch_unwind(ndk_context::android_context)
        .map_err(|_| "The NDK context was not initialized by Tao")?;
    if shared.vm() != tao.java_vm.cast() || shared.context().is_null() {
        return Err("The NDK context does not belong to Tao's Java VM".to_string());
    }
    Ok(())
}

pub fn load_app_class<'local>(
    env: &mut JNIEnv<'local>,
    context: &JObject,
    name: &str,
) -> Result<JClass<'local>, JniError> {
    let loader = env
        .call_method(context, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
        .l()?;
    let class_name = env.new_string(name)?;
    let class = env
        .call_method(
            &loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[(&class_name).into()],
        )?
        .l()?;
    Ok(JClass::from(class))
}

pub fn package_name(env: &mut JNIEnv, context: &JObject) -> Result<String, JniError> {
    let name = env
        .call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    Ok(env.get_string(&JString::from(name))?.into())
}

pub fn open_file(path: &std::path::Path, mime_type: &str) -> Result<(), String> {
    const FLAG_GRANT_READ_URI_PERMISSION: i32 = 1;
    const FLAG_ACTIVITY_NEW_TASK: i32 = 0x1000_0000;

    let path = path
        .to_str()
        .ok_or_else(|| "Attachment path is not valid UTF-8".to_string())?;
    let mime_type = if mime_type.is_empty() {
        "*/*"
    } else {
        mime_type
    };

    with_env(|env, context| {
        let file = {
            let path = env.new_string(path)?;
            env.new_object("java/io/File", "(Ljava/lang/String;)V", &[(&path).into()])?
        };
        let package = package_name(env, context)?;
        let authority = env.new_string(format!("{package}.fileprovider"))?;
        let provider = load_app_class(env, context, "androidx.core.content.FileProvider")?;
        let uri = env
            .call_static_method(
                provider,
                "getUriForFile",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/io/File;)Landroid/net/Uri;",
                &[(&*context).into(), (&authority).into(), (&file).into()],
            )?
            .l()?;

        let action = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[(&action).into()],
        )?;
        let mime = env.new_string(mime_type)?;
        env.call_method(
            &intent,
            "setDataAndType",
            "(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;",
            &[(&uri).into(), (&mime).into()],
        )?;
        env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[(FLAG_GRANT_READ_URI_PERMISSION | FLAG_ACTIVITY_NEW_TASK).into()],
        )?;
        env.call_method(
            context,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[(&intent).into()],
        )?;
        Ok(())
    })
}
