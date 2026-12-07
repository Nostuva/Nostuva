use super::super::NativeSiteTarget;
use super::*;

fn site_target(store: &BrowserProfileStore, key: &str) -> EraseTarget {
    EraseTarget::Site {
        site: store
            .sites()
            .unwrap()
            .iter()
            .find(|site| site.site_key == key)
            .unwrap()
            .target(),
    }
}

#[test]
fn local_enrollment_survives_restart_without_saved_paths_or_query_values() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    let profile = store.profile().unwrap();
    assert!(!store.is_enrolled("https://one.github.io/").unwrap());
    store
        .set_enrolled(
            &profile,
            "https://one.github.io/PRIVATE_PATH?value=PRIVATE_QUERY",
            true,
        )
        .unwrap();
    store
        .set_enrolled(&profile, "http://one.github.io:8080/other", true)
        .unwrap();
    drop(store);
    let store = BrowserProfileStore::open(directory.path()).unwrap();
    assert_eq!(store.profile().unwrap(), profile);
    assert!(store
        .is_enrolled("https://one.github.io/different")
        .unwrap());
    assert!(!store.is_enrolled("https://two.github.io/").unwrap());
    assert_eq!(store.sites().unwrap().len(), 1);
    assert_eq!(store.sites().unwrap()[0].origins.len(), 2);
    let bytes = std::fs::read(
        directory
            .path()
            .join(BROWSER_DIRECTORY)
            .join(BROWSER_SITES_FILE),
    )
    .unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(!text.contains("PRIVATE_PATH"));
    assert!(!text.contains("PRIVATE_QUERY"));
    assert!(!directory.path().join("attachments").exists());
}

#[test]
fn interrupted_site_erase_replays_origins_without_reviving_an_old_grant() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    let old = store.profile().unwrap();
    store
        .set_enrolled(&old, "https://login.example.com/", true)
        .unwrap();
    store
        .set_enrolled(&old, "http://www.example.com:8080/", true)
        .unwrap();
    store
        .set_enrolled(&old, "https://other.test/", true)
        .unwrap();
    let target = site_target(&store, "example.com");
    let erasing = store.begin_erase(&old, target).unwrap();
    assert_eq!(store.profile(), Err(ProfileError::Busy));
    assert_eq!(
        store.is_enrolled("https://login.example.com/"),
        Err(ProfileError::Busy)
    );
    drop(store);
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    let (key, target) = store.pending_erase().unwrap();
    assert_eq!(key, erasing);
    match target {
        EraseTarget::Site { site } => assert_eq!(
            site.origins,
            vec!["https://login.example.com", "http://www.example.com:8080"]
        ),
        _ => panic!("site erase became a whole-profile erase"),
    }
    assert_eq!(
        store.set_enrolled(&old, "https://login.example.com/", true),
        Err(ProfileError::Stale)
    );
    store.prepare_erase(&key).unwrap();
    store.complete_erase(&key).unwrap();
    assert!(!store.is_enrolled("https://login.example.com/").unwrap());
    assert!(store.is_enrolled("https://other.test/").unwrap());
    assert_eq!(
        store.set_enrolled(&old, "https://login.example.com/", true),
        Err(ProfileError::Stale)
    );
}

#[test]
fn an_erase_is_idempotent_and_blocks_a_second_intent_until_native_completion() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    let profile = store.profile().unwrap();
    store
        .set_enrolled(&profile, "https://example.com/", true)
        .unwrap();
    let key = store.begin_erase(&profile, EraseTarget::All).unwrap();
    store.prepare_erase(&key).unwrap();
    assert_eq!(
        store.begin_erase(&key, EraseTarget::All),
        Err(ProfileError::Busy)
    );
    assert!(matches!(store.sites(), Err(ProfileError::Busy)));
    drop(store);
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    assert!(matches!(store.pending_erase(), Some((_, EraseTarget::All))));
    store.prepare_erase(&key).unwrap();
    store.prepare_erase(&key).unwrap();
    store.complete_erase(&key).unwrap();
    assert!(store.sites().unwrap().is_empty());
    assert_eq!(store.complete_erase(&key), Err(ProfileError::Stale));
    drop(store);
    let store = BrowserProfileStore::open(directory.path()).unwrap();
    assert!(!store.is_enrolled("https://example.com/").unwrap());
}

#[test]
fn one_os_lock_owns_the_profile_and_a_dropped_owner_releases_it() {
    let directory = tempfile::tempdir().unwrap();
    let first = BrowserProfileStore::open(directory.path()).unwrap();
    assert!(matches!(
        BrowserProfileStore::open(directory.path()),
        Err(ProfileError::Busy)
    ));
    drop(first);
    assert!(BrowserProfileStore::open(directory.path()).is_ok());
}

#[test]
fn invalid_or_oversized_metadata_cannot_fall_back_to_a_new_profile() {
    for invalid in [b"not json".to_vec(), vec![b' '; MAX_PROFILE_BYTES + 1]] {
        let directory = tempfile::tempdir().unwrap();
        let store = BrowserProfileStore::open(directory.path()).unwrap();
        drop(store);
        let file = directory
            .path()
            .join(BROWSER_DIRECTORY)
            .join(BROWSER_PROFILE_FILE);
        std::fs::write(&file, &invalid).unwrap();
        assert!(matches!(
            BrowserProfileStore::open(directory.path()),
            Err(ProfileError::Quarantined)
        ));
        assert_eq!(std::fs::read(&file).unwrap(), invalid);
    }
}

#[test]
fn identity_revision_and_origin_mismatches_quarantine_the_ledger() {
    for fault in 0..5 {
        let directory = tempfile::tempdir().unwrap();
        let mut store = BrowserProfileStore::open(directory.path()).unwrap();
        let key = store.profile().unwrap();
        store
            .set_enrolled(&key, "https://example.com/", true)
            .unwrap();
        let mut sites = store.sites.clone();
        drop(store);
        match fault {
            0 => sites.profile.profile_id = uuid::Uuid::new_v4().to_string(),
            1 => sites.profile.revision += 1,
            2 => sites.sites[0].origins.push("https://other.com".into()),
            3 => sites.sites.push(sites.sites[0].clone()),
            _ => sites.sites[0]
                .origins
                .push("https://example.com/path?query=not_an_origin".into()),
        }
        files::write(
            &directory
                .path()
                .join(BROWSER_DIRECTORY)
                .join(BROWSER_SITES_FILE),
            &sites,
            MAX_LEDGER_BYTES,
        )
        .unwrap();
        assert!(matches!(
            BrowserProfileStore::open(directory.path()),
            Err(ProfileError::Quarantined)
        ));
    }
}

#[test]
fn ledger_write_failure_keeps_the_durable_erase_intent_and_blocks_use() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    let key = store.profile().unwrap();
    store
        .set_enrolled(&key, "https://example.com/", true)
        .unwrap();
    let ledger = store.directory.join(BROWSER_SITES_FILE);
    let retained = std::fs::read(&ledger).unwrap();
    let erasing = store.begin_erase(&key, EraseTarget::All).unwrap();
    std::fs::remove_file(&ledger).unwrap();
    std::fs::create_dir(&ledger).unwrap();
    assert_eq!(store.prepare_erase(&erasing), Err(ProfileError::Storage));
    assert_eq!(store.profile(), Err(ProfileError::Busy));
    drop(store);
    std::fs::remove_dir(&ledger).unwrap();
    std::fs::write(&ledger, retained).unwrap();
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    assert!(store.pending_erase().is_some());
    store.complete_erase(&erasing).unwrap();
    assert!(!store.is_enrolled("https://example.com/").unwrap());
}

#[test]
fn a_site_intent_cannot_expand_to_an_unrelated_origin() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    let key = store.profile().unwrap();
    let target = EraseTarget::Site {
        site: NativeSiteTarget {
            site_key: "example.com".into(),
            scope: super::super::BrowserSiteScope::RegistrableSite,
            origins: vec!["https://other.com".into()],
        },
    };
    assert_eq!(
        store.begin_erase(&key, target),
        Err(ProfileError::InvalidSite)
    );
    assert_eq!(store.profile().unwrap(), key);
}

#[test]
fn a_missing_ledger_recovers_empty_without_granting_any_kept_access() {
    for erasing in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let mut store = BrowserProfileStore::open(directory.path()).unwrap();
        let key = store.profile().unwrap();
        store
            .set_enrolled(&key, "https://example.com/", true)
            .unwrap();
        let expected = if erasing {
            store
                .begin_erase(&key, site_target(&store, "example.com"))
                .unwrap()
        } else {
            key
        };
        drop(store);
        std::fs::remove_file(
            directory
                .path()
                .join(BROWSER_DIRECTORY)
                .join(BROWSER_SITES_FILE),
        )
        .unwrap();
        let mut store = BrowserProfileStore::open(directory.path()).unwrap();
        if erasing {
            assert!(store.pending_erase().is_some());
            store.complete_erase(&expected).unwrap();
        }
        assert_eq!(store.profile().unwrap(), expected);
        assert!(!store.is_enrolled("https://example.com/").unwrap());
        assert!(store.sites().unwrap().is_empty());
    }
}

#[test]
fn revision_exhaustion_persists_quarantine_without_wrapping() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    store.profile.profile.revision = u32::MAX;
    store.sites.profile.revision = u32::MAX;
    files::write(
        &store.directory.join(BROWSER_PROFILE_FILE),
        &store.profile,
        MAX_PROFILE_BYTES,
    )
    .unwrap();
    files::write(
        &store.directory.join(BROWSER_SITES_FILE),
        &store.sites,
        MAX_LEDGER_BYTES,
    )
    .unwrap();
    let key = store.profile().unwrap();
    assert_eq!(
        store.begin_erase(&key, EraseTarget::All),
        Err(ProfileError::Quarantined)
    );
    assert_eq!(store.profile(), Err(ProfileError::Quarantined));
    drop(store);
    assert!(matches!(
        BrowserProfileStore::open(directory.path()),
        Err(ProfileError::Quarantined)
    ));
}

#[test]
fn site_erase_intent_includes_ledger_origins_even_if_the_caller_omits_them() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    let key = store.profile().unwrap();
    store
        .set_enrolled(&key, "https://login.example.com/", true)
        .unwrap();
    store
        .set_enrolled(&key, "http://www.example.com:8080/", true)
        .unwrap();
    let mut target = site_target(&store, "example.com");
    if let EraseTarget::Site { site } = &mut target {
        site.origins.clear();
    }
    store.begin_erase(&key, target).unwrap();
    match store.pending_erase().unwrap().1 {
        EraseTarget::Site { site } => assert_eq!(site.origins.len(), 2),
        _ => panic!("site erase became a whole-profile erase"),
    }
}

#[test]
fn a_full_ledger_and_disjoint_request_still_fit_one_replayable_erase_intent() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    let key = store.profile().unwrap();
    for port in 10000..10032 {
        store
            .set_enrolled(&key, &format!("http://example.com:{port}/"), true)
            .unwrap();
    }
    let target = EraseTarget::Site {
        site: NativeSiteTarget {
            site_key: "example.com".into(),
            scope: super::super::BrowserSiteScope::RegistrableSite,
            origins: (10032..10064)
                .map(|port| format!("http://example.com:{port}"))
                .collect(),
        },
    };
    let erasing = store.begin_erase(&key, target).unwrap();
    drop(store);
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    match store.pending_erase().unwrap().1 {
        EraseTarget::Site { site } => assert_eq!(site.origins.len(), 64),
        _ => panic!("site erase became a whole-profile erase"),
    }
    store.complete_erase(&erasing).unwrap();
    assert!(!store.is_enrolled("https://example.com/").unwrap());
}

#[test]
fn quarantined_profile_settings_cannot_expose_an_active_key_or_delete_action() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = BrowserProfileStore::open(directory.path()).unwrap();
    store.profile.state = ProfileState::Quarantined;
    let snapshot = super::super::settings::project(
        &store,
        super::super::BrowserCapabilities {
            prepared_screenshots: true,
            kept_profile: true,
            memory_only: true,
            site_inventory: super::super::BrowserSiteInventory::KnownSites,
            saved_local_http: super::super::SavedLocalHttpSupport::Unavailable,
        },
        None,
        |_| true,
        false,
    );
    assert_eq!(
        snapshot.profile_state,
        super::super::BrowserProfileState::Quarantined
    );
    assert!(snapshot.profile.is_none());
    assert!(!snapshot.requires_restart);
    assert!(!snapshot.can_delete_all);
    assert!(snapshot.sites.is_empty());
}
