use std::collections::BTreeMap;
use std::ffi::{CStr, OsString};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

pub const ROOT_VARIABLE: &str = "NOSTUVA_MACOS_FIXTURE_ROOT";
pub const MARKER: &str = "nostuva-macos-fixture/1\n";
pub const IDENTIFIER: &str = "com.nostuva.app.fixture";

#[derive(Debug, Clone)]
pub struct Fixture {
    pub root: PathBuf,
    pub owner_home: PathBuf,
}

fn checked_tree(path: &Path, uid: u32) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if metadata.uid() != uid || metadata.mode() & 0o077 != 0 {
        return Err("fixture entries must be owned by this user and private".into());
    }
    if metadata.is_symlink() || !(metadata.is_dir() || metadata.is_file()) {
        return Err("fixture contains a symlink or special file".into());
    }
    if metadata.is_file() && metadata.nlink() != 1 {
        return Err("fixture contains a hard link".into());
    }
    if metadata.is_dir() {
        for entry in fs::read_dir(path).map_err(|e| e.to_string())? {
            checked_tree(&entry.map_err(|e| e.to_string())?.path(), uid)?;
        }
    }
    Ok(())
}

pub fn owner_home() -> Result<PathBuf, String> {
    unsafe {
        let record = libc::getpwuid(libc::getuid());
        if record.is_null() || (*record).pw_dir.is_null() {
            return Err("cannot resolve the login home for the read-denial boundary".into());
        }
        Ok(PathBuf::from(
            CStr::from_ptr((*record).pw_dir)
                .to_string_lossy()
                .into_owned(),
        ))
    }
}

impl Fixture {
    pub fn validate(
        environment: &BTreeMap<OsString, OsString>,
        owner_home: PathBuf,
    ) -> Result<Self, String> {
        let root = PathBuf::from(
            environment
                .get(&OsString::from(ROOT_VARIABLE))
                .ok_or("fixture build requires NOSTUVA_MACOS_FIXTURE_ROOT")?,
        );
        if !root.is_absolute()
            || root
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        {
            return Err("fixture root must be an absolute path without traversal".into());
        }
        if !root
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("nostuva-macos-fixture-"))
            || root.starts_with(owner_home.join("Library"))
        {
            return Err("fixture root is not a dedicated fixture directory".into());
        }
        if fs::canonicalize(&root).map_err(|e| e.to_string())? != root {
            return Err("fixture root contains a symlink or noncanonical component".into());
        }
        checked_tree(&root, unsafe { libc::getuid() })?;
        if fs::read_to_string(root.join(".nostuva-fixture")).map_err(|e| e.to_string())? != MARKER {
            return Err("fixture marker mismatch".into());
        }
        let fixture = Self { root, owner_home };
        for (name, path) in fixture.environment() {
            if environment.get(&OsString::from(&name)) != Some(&path.into_os_string()) {
                return Err(format!("inconsistent fixture environment: {name}"));
            }
        }
        for name in [
            "NOSTUVA_DEV_ANALYSIS",
            "NOSTUVA_SYNC_PROBE",
            "NOSTUVA_DEBUG_NETWORK_FILE",
        ] {
            if environment.contains_key(&OsString::from(name)) {
                return Err(format!("fixture refuses inherited {name}"));
            }
        }
        for path in fixture
            .directories()
            .values()
            .chain(fixture.environment().values())
        {
            if !path.is_dir() {
                return Err("fixture state directories must exist before startup".into());
            }
        }
        Ok(fixture)
    }

    pub fn environment(&self) -> BTreeMap<String, PathBuf> {
        [
            ("HOME", "home"),
            ("CFFIXED_USER_HOME", "home"),
            ("TMPDIR", "tmp"),
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_CACHE_HOME", "cache"),
        ]
        .into_iter()
        .map(|(key, value)| (key.into(), self.root.join(value)))
        .collect()
    }

    pub fn directories(&self) -> BTreeMap<String, PathBuf> {
        [
            "config",
            "data",
            "local-data",
            "cache",
            "logs",
            "control",
            "home",
            "tmp",
        ]
        .into_iter()
        .map(|key| (key.into(), self.root.join(key)))
        .collect()
    }

    pub fn configure(&self, config: &mut tauri::utils::config::Config) -> Result<(), String> {
        use tauri::utils::config::{AppDirectoriesOverride, AppDirectoryOverrides};
        if config.app.app_directories_override.is_some()
            || config.identifier != "com.nostuva.app.dev"
        {
            return Err("fixture refuses inconsistent compiled application configuration".into());
        }
        config.identifier = IDENTIFIER.into();
        config.app.app_directories_override =
            Some(AppDirectoriesOverride::Directories(AppDirectoryOverrides {
                config: Some(self.root.join("config")),
                data: Some(self.root.join("data")),
                local_data: Some(self.root.join("local-data")),
                cache: Some(self.root.join("cache")),
                log: Some(self.root.join("logs")),
            }));
        for window in &mut config.app.windows {
            window.incognito = true;
        }
        Ok(())
    }

    pub fn sandbox_profile(&self) -> Result<String, String> {
        let quoted_root =
            serde_json::to_string(&self.root.to_str().ok_or("non-UTF8 fixture root")?)
                .map_err(|e| e.to_string())?;
        let home = serde_json::to_string(&self.owner_home.to_str().ok_or("non-UTF8 login home")?)
            .map_err(|e| e.to_string())?;
        let siblings = serde_json::to_string(
            &self
                .root
                .parent()
                .ok_or("fixture parent missing")?
                .to_str()
                .ok_or("non-UTF8 fixture parent")?,
        )
        .map_err(|e| e.to_string())?;
        let executable = std::env::current_exe().map_err(|e| e.to_string())?;
        let resources = serde_json::to_string(
            &executable
                .parent()
                .ok_or("executable parent missing")?
                .to_str()
                .ok_or("non-UTF8 binary path")?,
        )
        .map_err(|e| e.to_string())?;
        let mut ancestor_metadata = String::new();
        for ancestor in self.root.ancestors().skip(1) {
            let literal =
                serde_json::to_string(&ancestor.to_str().ok_or("non-UTF8 fixture ancestor")?)
                    .map_err(|e| e.to_string())?;
            ancestor_metadata.push_str(&format!("(allow file-read-metadata (literal {literal}))"));
        }
        Ok(format!("(version 1)(allow default)(deny file-write*)(allow file-write* (subpath {quoted_root}))(deny file-read* (subpath {home}))(deny file-read* (subpath {siblings})){ancestor_metadata}(allow file-read* (subpath {resources}))(allow file-read* (subpath {quoted_root}))"))
    }
}
