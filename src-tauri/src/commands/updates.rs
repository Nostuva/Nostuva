#[tauri::command]
pub fn update_bundle_type() -> &'static str {
    if cfg!(target_os = "macos") {
        return "macos";
    }

    if cfg!(target_os = "android") {
        return "apk";
    }

    if cfg!(target_os = "linux") {
        if std::env::var_os("APPIMAGE").is_some() {
            return "appimage";
        }

        if std::path::Path::new("/var/lib/dpkg/status").exists() {
            return "deb";
        }
    }

    "unknown"
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct ManualRelease {
    pub version: String,
    pub url: String,
}

/// Sideloaded APKs and .deb installs have no updater: a plain GET of the public downloads list, nothing about the user is sent.
#[tauri::command]
pub async fn newer_manual_release(app: tauri::AppHandle) -> Result<Option<ManualRelease>, String> {
    let (Some(url), Some(file)) = (downloads_url(), manual_download_file()) else {
        return Ok(None);
    };
    let body = crate::network::http::client_builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?
        .get(url)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let current = app.package_info().version.to_string();
    Ok(newer_release(&body, &current, file))
}

fn manual_download_file() -> Option<&'static str> {
    match update_bundle_type() {
        "apk" => Some("android_apk"),
        "deb" if cfg!(target_arch = "x86_64") => Some("linux_deb"),
        _ => None,
    }
}

// Debug builds check only when built with a test list, so a dev build never asks the real host.
#[cfg(debug_assertions)]
fn downloads_url() -> Option<&'static str> {
    option_env!("NOSTUVA_DEV_DOWNLOADS_URL")
}

#[cfg(not(debug_assertions))]
fn downloads_url() -> Option<&'static str> {
    Some("https://nostuva.com/releases/downloads.json")
}

fn newer_release(body: &str, current: &str, file: &str) -> Option<ManualRelease> {
    let list: serde_json::Value = serde_json::from_str(body).ok()?;
    let version = list.get("version")?.as_str()?;
    let url = list.get("files")?.get(file)?.get("url")?.as_str()?;
    if !url.starts_with("https://") || version_parts(version)? <= version_parts(current)? {
        return None;
    }
    Some(ManualRelease {
        version: version.to_string(),
        url: url.to_string(),
    })
}

fn version_parts(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(version: &str, url: &str) -> String {
        serde_json::json!({
            "version": version,
            "pub_date": "2026-12-01T00:00:00Z",
            "files": {
                "android_apk": { "url": url, "sha256": "ab", "size": 1, "certificate_sha256": "cd" },
                "linux_deb": { "url": DEB, "sha256": "ef", "size": 2 }
            }
        })
        .to_string()
    }

    const APK: &str = "https://github.com/nostuva/nostuva/releases/download/v2026.12.1/nostuva_2026.12.1_aarch64.apk";
    const DEB: &str = "https://github.com/nostuva/nostuva/releases/download/v2026.12.1/nostuva_2026.12.1_amd64.deb";

    fn newer_apk(body: &str, current: &str) -> Option<ManualRelease> {
        newer_release(body, current, "android_apk")
    }

    #[test]
    fn a_deb_install_gets_the_listed_deb() {
        assert_eq!(
            newer_release(&list("2026.12.1", APK), "0.6.5", "linux_deb"),
            Some(ManualRelease { version: "2026.12.1".into(), url: DEB.into() })
        );
    }

    #[test]
    fn a_newer_version_names_the_apk() {
        assert_eq!(
            newer_apk(&list("2026.12.1", APK), "0.6.5"),
            Some(ManualRelease { version: "2026.12.1".into(), url: APK.into() })
        );
    }

    #[test]
    fn versions_compare_numerically_per_part() {
        assert!(newer_apk(&list("2026.12.10", APK), "2026.12.9").is_some());
        assert!(newer_apk(&list("2026.12.9", APK), "2026.12.10").is_none());
        assert!(newer_apk(&list("2027.1.1", APK), "2026.12.31").is_some());
    }

    #[test]
    fn an_equal_or_older_version_shows_nothing() {
        assert!(newer_apk(&list("2026.12.1", APK), "2026.12.1").is_none());
        assert!(newer_apk(&list("2026.11.3", APK), "2026.12.1").is_none());
    }

    #[test]
    fn a_malformed_list_shows_nothing() {
        assert!(newer_apk("not json", "0.6.5").is_none());
        assert!(newer_apk(r#"{"version":"9.0.0","files":{}}"#, "0.6.5").is_none());
        assert!(newer_apk(&list("9.0.0-beta", APK), "0.6.5").is_none());
        assert!(newer_apk(&list("", APK), "0.6.5").is_none());
        assert!(newer_apk(&list("9.0.0", "http://evil.example/x.apk"), "0.6.5").is_none());
        assert!(newer_apk(r#"{"version":9,"files":{"android_apk":{"url":"https://x"}}}"#, "0.6.5").is_none());
    }
}
