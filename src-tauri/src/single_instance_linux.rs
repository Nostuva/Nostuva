//! Every Linux app on a desktop session shares one D-Bus session bus, so the
//! single-instance name is derived from the library directory, not the identifier.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tauri::utils::config::AppDirectoriesOverride;

pub fn dbus_id(config: &tauri::Config) -> String {
    dbus_id_for(&library_dir(config))
}

// ponytail: an override relative to a `$VAR` is hashed as written, not resolved.
fn library_dir(config: &tauri::Config) -> PathBuf {
    let overridden = match &config.app.app_directories_override {
        Some(AppDirectoriesOverride::Root(root)) => Some(root.clone()),
        Some(AppDirectoriesOverride::Directories(directories)) => directories.config.clone(),
        None => None,
    };
    overridden.unwrap_or_else(|| xdg_config_home().join(&config.identifier))
}

// Same rule as Tauri's `dirs::config_dir` on Linux: a relative XDG_CONFIG_HOME is ignored.
fn xdg_config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
}

// A D-Bus name element may not start with a digit, hence the letter before the hash.
fn dbus_id_for(library_dir: &Path) -> String {
    let normalized: PathBuf = library_dir.components().collect();
    let digest = Sha256::digest(normalized.as_os_str().as_encoded_bytes());
    format!("com.nostuva.app.library.l{}", hex::encode(&digest[..8]))
}

#[cfg(test)]
mod tests {
    use super::dbus_id_for;
    use std::path::Path;

    fn is_valid_dbus_name(name: &str) -> bool {
        name.len() <= 255
            && name.split('.').count() >= 2
            && name.split('.').all(|element| {
                element
                    .chars()
                    .next()
                    .is_some_and(|first| !first.is_ascii_digit())
                    && element
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            })
    }

    #[test]
    fn names_one_library_per_directory() {
        let id = dbus_id_for(Path::new("/tmp/a/com.nostuva.app.dev"));
        assert!(is_valid_dbus_name(&format!("{id}.SingleInstance")), "{id}");
        assert_eq!(id, dbus_id_for(Path::new("/tmp/a/com.nostuva.app.dev/")));
        assert_eq!(id, dbus_id_for(Path::new("/tmp/a//com.nostuva.app.dev//")));
        assert_ne!(id, dbus_id_for(Path::new("/tmp/b/com.nostuva.app.dev")));
    }
}
