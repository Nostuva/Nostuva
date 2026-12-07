use serde_json::Value;
use tauri::{AppHandle, Manager};

pub const SOURCE_PREFIX: &str = "nostuva-dev-parity-7cb0d6a9:";

fn require_dev(debug: bool, path: &std::path::Path) -> Result<(), String> {
    if !debug
        || !path
            .components()
            .any(|part| part.as_os_str() == "com.nostuva.app.dev")
    {
        return Err("Seed/gallery refused: requires a debug build in com.nostuva.app.dev".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn dev_seed_control(
    app: AppHandle,
    action: String,
    input: Value,
) -> Result<Value, String> {
    let directory = app.path().app_config_dir().map_err(|e| e.to_string())?;
    #[cfg(feature = "diagnostics-test")]
    if action == "check" {
        require_dev(true, &directory)?;
        return Ok(serde_json::json!({"dev": true, "directory": directory}));
    }
    require_dev(cfg!(debug_assertions), &directory)?;
    #[cfg(debug_assertions)]
    return debug::control(app, directory, action, input).await;
    #[cfg(not(debug_assertions))]
    {
        let _ = (app, action, input);
        Err("Seed/gallery refused: release build".into())
    }
}

#[cfg(debug_assertions)]
mod debug {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde_json::json;
    use sqlx::Row;
    use std::{fs, path::PathBuf};

    pub async fn control(
        app: AppHandle,
        directory: PathBuf,
        action: String,
        input: Value,
    ) -> Result<Value, String> {
        if action == "check" {
            return Ok(json!({"dev": true, "directory": directory}));
        }
        #[cfg(target_os = "macos")]
        if action == "link-capture" {
            return crate::links::macos::probe(app, input).await;
        }
        if action == "resize" {
            let window = app
                .get_webview_window("main")
                .ok_or("Main window missing")?;
            let width = input["width"].as_f64().ok_or("width missing")?;
            let height = input["height"].as_f64().ok_or("height missing")?;
            window
                .set_size(tauri::LogicalSize::new(width, height))
                .map_err(|e| e.to_string())?;
            return Ok(json!({"width":width,"height":height}));
        }
        if action == "age-vault-trash" {
            let space_id = input["spaceId"].as_str().ok_or("spaceId missing")?;
            let days = input["days"].as_i64().unwrap_or(31);
            let aged = crate::commands::spaces::vault_commands::age_trash_for_dev(
                &app,
                space_id,
                input["epoch"].as_u64(),
                days,
            )
            .await?;
            return Ok(json!(aged));
        }
        let pool = crate::db::get_pool(&app)?;
        let manifest_path = directory.join("dev-seed-spaces.json");
        let mut spaces: Vec<String> = if manifest_path.exists() {
            serde_json::from_slice(&fs::read(&manifest_path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
        } else {
            vec![]
        };
        match action.as_str() {
            "backup" => {
                let backup = directory.join("dev-seed-before-first-run.db");
                if !backup.exists() {
                    sqlx::query("VACUUM INTO ?")
                        .bind(backup.to_string_lossy().as_ref())
                        .execute(&pool)
                        .await
                        .map_err(|e| e.to_string())?;
                }
                Ok(json!({"backup":backup}))
            }
            "track-space" => {
                let id = input["id"].as_str().ok_or("Space id missing")?.to_string();
                if !spaces.contains(&id) {
                    spaces.push(id);
                }
                fs::write(
                    manifest_path,
                    serde_json::to_vec(&spaces).map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
                Ok(json!(spaces))
            }
            "spaces" => Ok(json!(spaces)),
            "voice" => {
                // The heavy set passes its own recording path, duration, waveform and title.
                let bytes = match input["path"].as_str() {
                    Some(path) => fs::read(path).map_err(|e| e.to_string())?,
                    None => STANDARD
                        .decode(input["bytes"].as_str().ok_or("Voice bytes missing")?)
                        .map_err(|e| e.to_string())?,
                };
                let waveform = match input["waveform"].as_array() {
                    Some(bars) => bars
                        .iter()
                        .map(|bar| bar.as_u64().unwrap_or(0).min(100) as u8)
                        .collect(),
                    None => fixture_waveform(),
                };
                let saved = crate::commands::ingest::finalize_voice_recording(
                    &app,
                    &pool,
                    &bytes,
                    &crate::commands::ingest::VoiceRecordingMeta {
                        duration_ms: input["durationMs"].as_i64().unwrap_or(5962),
                        sample_rate: 48000,
                        channels: 1,
                        source: "microphone",
                        waveform: &waveform,
                    },
                    Some(
                        input["title"]
                            .as_str()
                            .unwrap_or("Voice note from Osaka (synthesized fixture)")
                            .into(),
                    ),
                )
                .await?;
                Ok(json!(saved.memory_id))
            }
            "remove" => {
                let set = input["set"].as_str();
                if set.is_some_and(|set| !["parity", "scale", "heavy"].contains(&set)) {
                    return Err("Unknown seed set".into());
                }
                let pattern = format!(
                    "{}{}%",
                    SOURCE_PREFIX,
                    set.map(|set| format!("{set}:")).unwrap_or_default()
                );
                if set == Some("scale") || set == Some("heavy") {
                    spaces.clear();
                }
                let attachments = sqlx::query("SELECT DISTINCT a.id, a.storage_relpath, t.storage_relpath AS thumb FROM attachments a JOIN memory_attachments ma ON ma.attachment_id = a.id JOIN memories m ON m.id = ma.memory_id LEFT JOIN attachment_thumbs t ON t.attachment_id = a.id WHERE m.source_kind LIKE ?")
                    .bind(&pattern).fetch_all(&pool).await.map_err(|e| e.to_string())?;
                let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
                for id in &spaces {
                    let nonseed: i64 = sqlx::query_scalar("SELECT count(*) FROM space_memories sm JOIN memories m ON m.id = sm.memory_id WHERE sm.space_id = ? AND (m.source_kind IS NULL OR m.source_kind NOT LIKE ?)")
                        .bind(id).bind(&pattern).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
                    if nonseed > 0 {
                        return Err(format!(
                            "Refusing to remove seeded space {id}: now contains nonseed memories"
                        ));
                    }
                    for statement in [
                        "DELETE FROM vault_blobs WHERE space_id = ?",
                        "DELETE FROM vault_objects WHERE space_id = ?",
                        "DELETE FROM vault_conflicts WHERE space_id = ?",
                        "DELETE FROM vault_conversions WHERE vault_space_id = ?",
                        "DELETE FROM vault_spaces WHERE space_id = ?",
                    ] {
                        sqlx::query(statement)
                            .bind(id)
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                    sqlx::query("DELETE FROM spaces WHERE id = ?")
                        .bind(id)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                }
                let removed = sqlx::query("DELETE FROM memories WHERE source_kind LIKE ?")
                    .bind(&pattern)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?
                    .rows_affected();
                let mut paths = vec![];
                for attachment in attachments {
                    let id: String = attachment.get("id");
                    let references: i64 = sqlx::query_scalar("SELECT (SELECT count(*) FROM memory_attachments WHERE attachment_id = ?) + (SELECT count(*) FROM spaces WHERE image_attachment_id = ?)")
                        .bind(&id).bind(&id).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
                    if references == 0 {
                        paths.push(attachment.get::<String, _>("storage_relpath"));
                        if let Some(thumb) = attachment.get::<Option<String>, _>("thumb") {
                            paths.push(thumb);
                        }
                        sqlx::query("DELETE FROM attachments WHERE id = ?")
                            .bind(&id)
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                }
                tx.commit().await.map_err(|e| e.to_string())?;
                let root = crate::db::get_attachments_dir(&app)?;
                for path in paths {
                    let path = root.join(path);
                    if path.exists() {
                        fs::remove_file(path).map_err(|e| e.to_string())?;
                    }
                }
                if set != Some("scale") && set != Some("heavy") {
                    fs::write(manifest_path, b"[]").map_err(|e| e.to_string())?;
                }
                Ok(json!({"removed":removed}))
            }
            _ => Err(format!("Unknown dev seed action: {action}")),
        }
    }
}

fn fixture_waveform() -> Vec<u8> {
    (0..96)
        .map(|bar| {
            let phrase = ((bar as f32 * 0.22).sin() * 0.5 + 0.5).powf(1.4);
            let texture = ((bar as f32 * 1.7).sin() * 0.5 + 0.5) * 0.35 + 0.65;
            (8.0 + 92.0 * phrase * texture).round() as u8
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn release_and_release_data_are_refused() {
        let dev = Path::new("/data/user/0/com.nostuva.app.dev/files");
        let release = Path::new("/Users/example/Library/Application Support/com.nostuva.app");
        assert!(require_dev(true, dev).is_ok());
        println!("{}", require_dev(false, dev).unwrap_err());
        assert!(require_dev(false, dev).is_err());
        assert!(require_dev(true, release).is_err());
        assert!(require_dev(true, Path::new("/com.nostuva.app.dev.fake")).is_err());
    }

    #[test]
    fn this_build_profile_decides_whether_dev_seed_is_allowed() {
        let dev = Path::new("/data/user/0/com.nostuva.app.dev");
        let outcome = require_dev(cfg!(debug_assertions), dev);
        println!(
            "debug_assertions={} -> {:?}",
            cfg!(debug_assertions),
            outcome
        );
        assert_eq!(outcome.is_ok(), cfg!(debug_assertions));
    }
}
