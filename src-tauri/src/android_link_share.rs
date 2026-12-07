use crate::android_jni::{load_app_class, with_env};
use jni::objects::JString;
use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager};

pub fn start(app: AppHandle) {
    let mut foreground = app
        .state::<crate::sync::foreground::AppForeground>()
        .subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            if *foreground.borrow() {
                if let Err(error) = drain(&app).await {
                    log::warn!("Could not import Android shared links: {error}");
                }
            }
            if foreground.changed().await.is_err() {
                break;
            }
        }
    });
}

async fn drain(app: &AppHandle) -> Result<(), String> {
    let pool = crate::db::get_pool(app)?;
    let entries = tauri::async_runtime::spawn_blocking(pending)
        .await
        .map_err(|error| error.to_string())??;
    let mut imported = 0;
    for entry in entries {
        if let Err(error) = crate::links::validation::page_url(&entry.url) {
            retire(entry.id, error).await?;
            continue;
        }
        let result = crate::links::store::create(
            &pool,
            crate::links::model::CreateLinkInput {
                url: entry.url.clone(),
                request_id: Some(entry.id.clone()),
                space_id: None,
            },
        )
        .await;
        match result {
            Ok(_) => {
                tauri::async_runtime::spawn_blocking(move || acknowledge(&entry.id))
                    .await
                    .map_err(|error| error.to_string())??;
                imported += 1;
            }
            Err(error) => {
                let committed_replay =
                    crate::links::share_receipts::committed(&pool, &entry.id, &entry.url).await;
                if matches!(committed_replay, Ok(true)) {
                    log::info!(
                        "Android shared link {} already has a committed receipt",
                        entry.id
                    );
                    tauri::async_runtime::spawn_blocking(move || acknowledge(&entry.id))
                        .await
                        .map_err(|error| error.to_string())??;
                } else {
                    log::warn!("Android shared link remains pending: {error}");
                }
            }
        }
    }
    if imported > 0 {
        log::info!("Imported {imported} Android shared links");
        let _ = app.emit("links:imported", imported);
    }
    Ok(())
}

async fn retire(id: String, reason: String) -> Result<(), String> {
    log::warn!("Android shared link {id} could not be imported: {reason}");
    tauri::async_runtime::spawn_blocking(move || reject(&id, &reason))
        .await
        .map_err(|error| error.to_string())?
}

#[derive(Debug, Deserialize)]
pub struct SharedLink {
    pub id: String,
    pub url: String,
}

pub fn pending() -> Result<Vec<SharedLink>, String> {
    let json: String = with_env(|env, context| {
        let class = load_app_class(env, context, "com.nostuva.app.LinkShareInbox")?;
        let value = env
            .call_static_method(
                class,
                "pending",
                "(Landroid/content/Context;)Ljava/lang/String;",
                &[context.into()],
            )?
            .l()?;
        Ok(env.get_string(&JString::from(value))?.into())
    })?;
    serde_json::from_str(&json).map_err(|error| format!("Could not read shared links: {error}"))
}

pub fn acknowledge(id: &str) -> Result<(), String> {
    with_env(|env, context| {
        let class = load_app_class(env, context, "com.nostuva.app.LinkShareInbox")?;
        let id = env.new_string(id)?;
        env.call_static_method(
            class,
            "acknowledge",
            "(Landroid/content/Context;Ljava/lang/String;)V",
            &[context.into(), (&id).into()],
        )?;
        Ok(())
    })
}

fn reject(id: &str, reason: &str) -> Result<(), String> {
    with_env(|env, context| {
        let class = load_app_class(env, context, "com.nostuva.app.LinkShareInbox")?;
        let id = env.new_string(id)?;
        let reason = env.new_string(reason)?;
        env.call_static_method(
            class,
            "reject",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V",
            &[context.into(), (&id).into(), (&reason).into()],
        )?;
        Ok(())
    })
}
