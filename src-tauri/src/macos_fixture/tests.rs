use super::paths::{Fixture, IDENTIFIER, MARKER, ROOT_VARIABLE};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::PathBuf;
use tauri::Manager;

struct Synthetic {
    _parent: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    env: BTreeMap<OsString, OsString>,
}

impl Synthetic {
    fn new() -> Self {
        let parent = tempfile::tempdir().unwrap();
        let root = parent
            .path()
            .canonicalize()
            .unwrap()
            .join("nostuva-macos-fixture-unit");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let fixture = Fixture {
            root: root.clone(),
            owner_home: parent.path().join("synthetic-owner"),
        };
        for path in fixture.directories().values() {
            fs::create_dir(path).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::write(root.join(".nostuva-fixture"), MARKER).unwrap();
        fs::set_permissions(
            root.join(".nostuva-fixture"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        let mut env: BTreeMap<OsString, OsString> = fixture
            .environment()
            .into_iter()
            .map(|(k, v)| (k.into(), v.into_os_string()))
            .collect();
        env.insert(ROOT_VARIABLE.into(), root.clone().into_os_string());
        Self {
            _parent: parent,
            root,
            home: fixture.owner_home,
            env,
        }
    }

    fn validate(&self) -> Result<Fixture, String> {
        Fixture::validate(&self.env, self.home.clone())
    }
}

#[test]
fn all_real_tauri_app_resolvers_are_contained_before_plugins() {
    let child_variable = "NOSTUVA_FIXTURE_RESOLVER_CHILD";
    if std::env::var_os(child_variable).is_none() {
        let synthetic = Synthetic::new();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "macos_fixture::tests::all_real_tauri_app_resolvers_are_contained_before_plugins",
                "--nocapture",
                "--test-threads=1",
            ])
            .envs(&synthetic.env)
            .env(child_variable, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            stdout.contains("1 passed; 0 failed"),
            "resolver child must execute its exact test"
        );
        println!("{stdout}");
        return;
    }
    let fixture = Fixture::validate(
        &std::env::vars_os().collect(),
        super::paths::owner_home().unwrap(),
    )
    .unwrap();
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context.config_mut().identifier = "com.nostuva.app.dev".into();
    fixture.configure(context.config_mut()).unwrap();
    let app = tauri::test::mock_builder().build(context).unwrap();
    let paths = [
        (app.path().app_config_dir().unwrap(), "config"),
        (app.path().app_data_dir().unwrap(), "data"),
        (app.path().app_local_data_dir().unwrap(), "local-data"),
        (app.path().app_cache_dir().unwrap(), "cache"),
        (app.path().app_log_dir().unwrap(), "logs"),
        (app.path().home_dir().unwrap(), "home"),
        (app.path().temp_dir().unwrap(), "tmp"),
    ];
    for (actual, name) in &paths {
        assert_eq!(*actual, fixture.root.join(name));
        assert!(actual.starts_with(&fixture.root));
    }
    println!(
        "resolver containment: {}",
        serde_json::to_string(&paths).unwrap()
    );
    assert_eq!(app.config().identifier, IDENTIFIER);
    assert!(!fixture.root.join("config/memories.db").exists());
    assert!(!fixture.root.join("local-data/attachments").exists());
}

#[test]
fn missing_root_refuses() {
    let mut synthetic = Synthetic::new();
    synthetic.env.remove(&OsString::from(ROOT_VARIABLE));
    assert!(synthetic.validate().is_err());
}

#[test]
fn missing_relative_traversal_and_unsafe_roots_refuse() {
    for root in [
        "relative",
        "/",
        "/nonexistent/nostuva-macos-fixture-none",
        "/tmp/../nostuva-macos-fixture-unit",
    ] {
        let mut synthetic = Synthetic::new();
        synthetic.env.insert(ROOT_VARIABLE.into(), root.into());
        assert!(synthetic.validate().is_err(), "{root}");
    }
}

#[test]
fn original_library_is_not_a_fixture() {
    let mut synthetic = Synthetic::new();
    synthetic.home = synthetic.root.parent().unwrap().to_path_buf();
    let library = synthetic.home.join("Library");
    fs::create_dir(&library).unwrap();
    let moved = library.join("nostuva-macos-fixture-unit");
    fs::rename(&synthetic.root, &moved).unwrap();
    synthetic
        .env
        .insert(ROOT_VARIABLE.into(), moved.into_os_string());
    assert!(synthetic.validate().is_err());
}

#[test]
fn every_inconsistent_environment_root_refuses() {
    let synthetic = Synthetic::new();
    for name in [
        "HOME",
        "CFFIXED_USER_HOME",
        "TMPDIR",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
    ] {
        let mut env = synthetic.env.clone();
        env.remove(&OsString::from(name));
        assert!(
            Fixture::validate(&env, synthetic.home.clone()).is_err(),
            "missing {name}"
        );
        env.insert(name.into(), "/synthetic-outside".into());
        assert!(
            Fixture::validate(&env, synthetic.home.clone()).is_err(),
            "inconsistent {name}"
        );
    }
}

#[test]
fn marker_permissions_symlinks_hardlinks_and_special_files_refuse() {
    for kind in [
        "marker",
        "permissions",
        "root-symlink",
        "child-symlink",
        "traversal-symlink",
        "hardlink",
        "fifo",
    ] {
        let mut synthetic = Synthetic::new();
        match kind {
            "marker" => fs::write(synthetic.root.join(".nostuva-fixture"), "wrong").unwrap(),
            "permissions" => {
                fs::set_permissions(&synthetic.root, fs::Permissions::from_mode(0o755)).unwrap()
            }
            "root-symlink" => {
                let alias = synthetic.root.with_file_name("nostuva-macos-fixture-alias");
                symlink(&synthetic.root, &alias).unwrap();
                synthetic
                    .env
                    .insert(ROOT_VARIABLE.into(), alias.into_os_string());
            }
            "child-symlink" | "traversal-symlink" => {
                let target = if kind == "child-symlink" {
                    synthetic.home.clone()
                } else {
                    PathBuf::from("../../synthetic-owner")
                };
                symlink(target, synthetic.root.join("escape")).unwrap();
            }
            "hardlink" => fs::hard_link(
                synthetic.root.join(".nostuva-fixture"),
                synthetic.root.join("hardlink"),
            )
            .unwrap(),
            "fifo" => {
                let path =
                    std::ffi::CString::new(synthetic.root.join("fifo").to_str().unwrap()).unwrap();
                assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
            }
            _ => unreachable!(),
        }
        assert!(synthetic.validate().is_err(), "{kind}");
    }
}

#[test]
fn every_missing_state_directory_refuses() {
    for name in [
        "config",
        "data",
        "local-data",
        "cache",
        "logs",
        "control",
        "home",
        "tmp",
    ] {
        let synthetic = Synthetic::new();
        fs::remove_dir(synthetic.root.join(name)).unwrap();
        assert!(synthetic.validate().is_err(), "{name}");
    }
}

#[test]
fn conflicting_build_configuration_refuses_and_webview_is_nonpersistent() {
    let synthetic = Synthetic::new();
    let fixture = synthetic.validate().unwrap();
    let mut config: tauri::utils::config::Config =
        serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    assert!(fixture.configure(&mut config).is_err());
    config.identifier = "com.nostuva.app.dev".into();
    fixture.configure(&mut config).unwrap();
    assert!(config.app.windows.iter().all(|w| w.incognito));
    assert!(fixture.configure(&mut config).is_err());
}

#[test]
fn inherited_analysis_sync_and_network_overrides_refuse() {
    for name in [
        "NOSTUVA_DEV_ANALYSIS",
        "NOSTUVA_SYNC_PROBE",
        "NOSTUVA_DEBUG_NETWORK_FILE",
    ] {
        let mut synthetic = Synthetic::new();
        synthetic.env.insert(name.into(), "1".into());
        assert!(synthetic.validate().is_err(), "{name}");
    }
}

#[test]
fn sandbox_denies_original_library_and_all_writes_except_fixture() {
    let synthetic = Synthetic::new();
    let fixture = synthetic.validate().unwrap();
    let profile = fixture.sandbox_profile().unwrap();
    assert!(profile.contains("(deny file-write*)"));
    assert!(profile.contains("(deny file-read*"));
    assert!(profile.contains(fixture.owner_home.to_str().unwrap()));
    assert!(!profile.contains("allow file-write* (subpath \"/\")"));
    for ancestor in fixture.root.ancestors().skip(1) {
        let literal = serde_json::to_string(ancestor.to_str().unwrap()).unwrap();
        assert!(profile.contains(&format!("(allow file-read-metadata (literal {literal}))")));
    }
    assert!(!profile.contains("(allow file-read-metadata (subpath"));
}
