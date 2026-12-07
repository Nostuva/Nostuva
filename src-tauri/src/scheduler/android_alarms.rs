use jni::errors::Error as JniError;
use jni::objects::{JClass, JObject, JString};
use jni::JNIEnv;

use super::alarm_payload::{AlarmJson, ShownJson};
use crate::android_jni::{load_app_class, with_env};
use crate::scheduler::notifications::OutgoingNotification;
use crate::scheduler::os_alarms::{AlarmBackend, OsAlarm};

const ALARMS_CLASS: &str = "com.nostuva.app.ReminderAlarms";
const CONTEXT_ARG: &str = "Landroid/content/Context;";

pub struct AndroidAlarms;

fn with_alarms_class<T>(
    f: impl FnOnce(&mut JNIEnv, &JClass, &JObject) -> Result<T, JniError>,
) -> Result<T, String> {
    with_env(|env, context| {
        let class = load_app_class(env, context, ALARMS_CLASS)?;
        f(env, &class, context)
    })
}

fn read_string(env: &mut JNIEnv, value: JObject) -> Result<Option<String>, JniError> {
    if value.is_null() {
        return Ok(None);
    }
    Ok(Some(env.get_string(&JString::from(value))?.into()))
}

fn error_or_ok(error: Option<String>) -> Result<(), String> {
    error.map_or(Ok(()), Err)
}

pub fn show_now(notification: &OutgoingNotification) -> Result<(), String> {
    let json = serde_json::to_string(&ShownJson {
        memory_id: &notification.memory_id,
        title: &notification.title,
        body: &notification.body,
        channel: &notification.channel,
        thumbnail: notification
            .icon
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned()),
    })
    .map_err(|e| format!("Failed to encode the notification: {e}"))?;
    let error = with_alarms_class(|env, class, context| {
        let json = env.new_string(&json)?;
        let value = env
            .call_static_method(
                class,
                "show",
                format!("({CONTEXT_ARG}Ljava/lang/String;)Ljava/lang/String;"),
                &[context.into(), (&json).into()],
            )?
            .l()?;
        read_string(env, value)
    })?;
    error_or_ok(error)
}

impl AlarmBackend for AndroidAlarms {
    fn schedule(&self, alarm: &OsAlarm) -> Result<(), String> {
        let json = serde_json::to_string(&AlarmJson::from(alarm))
            .map_err(|e| format!("Failed to encode the alarm: {e}"))?;
        let error = with_alarms_class(|env, class, context| {
            let json = env.new_string(&json)?;
            let value = env
                .call_static_method(
                    class,
                    "schedule",
                    format!("({CONTEXT_ARG}Ljava/lang/String;)Ljava/lang/String;"),
                    &[context.into(), (&json).into()],
                )?
                .l()?;
            read_string(env, value)
        })?;
        error_or_ok(error)
    }

    fn cancel(&self, ids: &[i32]) -> Result<(), String> {
        let error = with_alarms_class(|env, class, context| {
            let array = env.new_int_array(ids.len() as i32)?;
            env.set_int_array_region(&array, 0, ids)?;
            let value = env
                .call_static_method(
                    class,
                    "cancel",
                    format!("({CONTEXT_ARG}[I)Ljava/lang/String;"),
                    &[context.into(), (&array).into()],
                )?
                .l()?;
            read_string(env, value)
        })?;
        error_or_ok(error)
    }

    fn pending(&self) -> Result<Vec<OsAlarm>, String> {
        let json = with_alarms_class(|env, class, context| {
            let value = env
                .call_static_method(
                    class,
                    "pending",
                    format!("({CONTEXT_ARG})Ljava/lang/String;"),
                    &[context.into()],
                )?
                .l()?;
            read_string(env, value)
        })?
        .unwrap_or_else(|| "[]".to_string());
        let alarms: Vec<AlarmJson> = serde_json::from_str(&json)
            .map_err(|e| format!("Failed to read the pending alarms: {e}"))?;
        Ok(alarms.into_iter().map(OsAlarm::from).collect())
    }

    fn exact_alarms_allowed(&self) -> bool {
        with_alarms_class(|env, class, context| {
            env.call_static_method(
                class,
                "canScheduleExact",
                format!("({CONTEXT_ARG})Z"),
                &[context.into()],
            )?
            .z()
        })
        .unwrap_or(false)
    }

    fn request_exact_alarms(&self) -> Result<(), String> {
        let error = with_alarms_class(|env, class, context| {
            let value = env
                .call_static_method(
                    class,
                    "requestExactAccess",
                    format!("({CONTEXT_ARG})Ljava/lang/String;"),
                    &[context.into()],
                )?
                .l()?;
            read_string(env, value)
        })?;
        error_or_ok(error)
    }
}
