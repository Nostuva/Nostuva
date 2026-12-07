use std::collections::BTreeMap;

use super::profile::{BrowserProfileStore, EraseTarget};
use super::sites::key_for_host;
use super::{
    BrowserCapabilities, BrowserProfileState, BrowserSiteData, BrowserSiteInventory,
    BrowserSiteScope, BrowserSiteSummary, CookiePresence, NativeBrowserSite,
};

pub(crate) fn project(
    store: &BrowserProfileStore,
    capabilities: BrowserCapabilities,
    native: Option<Vec<NativeBrowserSite>>,
    supports_erase: impl Fn(BrowserSiteScope) -> bool,
    requires_restart: bool,
) -> BrowserSiteData {
    let inventory = capabilities.site_inventory;
    let Ok((profile, records, pending)) = store.settings_records() else {
        return BrowserSiteData {
            profile: None,
            profile_state: BrowserProfileState::Quarantined,
            inventory,
            inventory_incomplete: true,
            clearing_all: false,
            requires_restart,
            can_delete_all: false,
            sites: Vec::new(),
        };
    };
    let mut inventory_incomplete =
        inventory == BrowserSiteInventory::CookieSites && native.is_none();
    let native = if inventory == BrowserSiteInventory::CookieSites {
        native
    } else {
        None
    };
    let observed = native.is_some();
    let mut rows = BTreeMap::new();
    for record in records {
        rows.insert(
            record.site_key.clone(),
            BrowserSiteSummary {
                site_key: record.site_key,
                scope: record.scope,
                enrolled_for_automatic: record.enrolled_for_automatic,
                cookie_presence: if observed {
                    CookiePresence::Absent
                } else {
                    CookiePresence::Unknown
                },
                clearing: false,
                can_delete: capabilities.kept_profile
                    && !requires_restart
                    && pending.is_none()
                    && supports_erase(record.scope),
            },
        );
    }
    for site in native.unwrap_or_default() {
        let Ok(key) = key_for_host(&site.host) else {
            inventory_incomplete = true;
            continue;
        };
        let row = rows.entry(key.key.clone()).or_insert(BrowserSiteSummary {
            site_key: key.key,
            scope: key.scope,
            enrolled_for_automatic: false,
            cookie_presence: CookiePresence::Absent,
            clearing: false,
            can_delete: capabilities.kept_profile
                && !requires_restart
                && pending.is_none()
                && supports_erase(key.scope),
        });
        row.cookie_presence = combine_presence(row.cookie_presence, site.cookie_presence);
    }
    if inventory_incomplete {
        for row in rows.values_mut() {
            if row.cookie_presence == CookiePresence::Absent {
                row.cookie_presence = CookiePresence::Unknown;
            }
        }
    }
    if let Some(EraseTarget::Site { site }) = &pending {
        let row = rows
            .entry(site.site_key.clone())
            .or_insert(BrowserSiteSummary {
                site_key: site.site_key.clone(),
                scope: site.scope,
                enrolled_for_automatic: false,
                cookie_presence: CookiePresence::Unknown,
                clearing: true,
                can_delete: false,
            });
        row.clearing = true;
        row.enrolled_for_automatic = false;
    }
    let clearing_all = matches!(pending, Some(EraseTarget::All));
    if clearing_all {
        for row in rows.values_mut() {
            row.clearing = true;
            row.enrolled_for_automatic = false;
        }
    }
    BrowserSiteData {
        profile: Some(profile),
        profile_state: if pending.is_some() {
            BrowserProfileState::Clearing
        } else {
            BrowserProfileState::Active
        },
        inventory,
        inventory_incomplete,
        clearing_all,
        requires_restart,
        can_delete_all: capabilities.kept_profile && !requires_restart && pending.is_none(),
        sites: rows.into_values().collect(),
    }
}

fn combine_presence(left: CookiePresence, right: CookiePresence) -> CookiePresence {
    match (left, right) {
        (CookiePresence::Present, _) | (_, CookiePresence::Present) => CookiePresence::Present,
        (CookiePresence::Unknown, _) | (_, CookiePresence::Unknown) => CookiePresence::Unknown,
        _ => CookiePresence::Absent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capabilities(inventory: BrowserSiteInventory) -> BrowserCapabilities {
        BrowserCapabilities {
            prepared_screenshots: true,
            kept_profile: true,
            memory_only: true,
            site_inventory: inventory,
            saved_local_http: super::super::SavedLocalHttpSupport::Unavailable,
        }
    }

    #[test]
    fn pending_site_remains_visible_after_ledger_removal_and_restart_without_a_grant() {
        let directory = tempfile::tempdir().unwrap();
        let mut store = BrowserProfileStore::open(directory.path()).unwrap();
        let profile = store.profile().unwrap();
        store
            .set_enrolled(&profile, "https://login.example.com", true)
            .unwrap();
        store
            .set_enrolled(&profile, "https://other.org", true)
            .unwrap();
        let record = store
            .sites()
            .unwrap()
            .iter()
            .find(|row| row.site_key == "example.com")
            .unwrap()
            .clone();
        let erasing = store
            .begin_erase(
                &profile,
                EraseTarget::Site {
                    site: record.target(),
                },
            )
            .unwrap();
        store.prepare_erase(&erasing).unwrap();
        drop(store);
        let mut store = BrowserProfileStore::open(directory.path()).unwrap();
        let snapshot = project(
            &store,
            capabilities(BrowserSiteInventory::KnownSites),
            None,
            |_| true,
            true,
        );
        let clearing = snapshot
            .sites
            .iter()
            .find(|row| row.site_key == "example.com")
            .unwrap();
        assert!(clearing.clearing);
        assert!(!clearing.enrolled_for_automatic);
        assert!(!clearing.can_delete);
        assert!(snapshot.requires_restart);
        assert_eq!(snapshot.profile_state, BrowserProfileState::Clearing);
        assert!(!snapshot.can_delete_all);
        assert!(snapshot
            .sites
            .iter()
            .any(|row| row.site_key == "other.org" && !row.clearing && row.enrolled_for_automatic));
        assert!(store.profile().is_err());
        store.complete_erase(&erasing).unwrap();
        let done = project(
            &store,
            capabilities(BrowserSiteInventory::KnownSites),
            None,
            |_| true,
            false,
        );
        assert!(done.sites.iter().all(|row| row.site_key != "example.com"));
        assert!(!store.is_enrolled("https://login.example.com").unwrap());
    }

    #[test]
    fn inventory_groups_cookie_hosts_without_granting_enrollment_or_broad_erasure() {
        let directory = tempfile::tempdir().unwrap();
        let store = BrowserProfileStore::open(directory.path()).unwrap();
        let native = [
            ".login.example.com",
            "www.example.com",
            ".github.io",
            "one.github.io",
            "two.github.io",
            "bad/host",
        ]
        .into_iter()
        .map(|host| NativeBrowserSite {
            host: host.into(),
            cookie_presence: CookiePresence::Present,
        })
        .collect();
        let snapshot = project(
            &store,
            capabilities(BrowserSiteInventory::CookieSites),
            Some(native),
            |scope| scope == BrowserSiteScope::RegistrableSite,
            false,
        );
        assert_eq!(snapshot.sites.len(), 4);
        assert!(snapshot.inventory_incomplete);
        assert!(snapshot.can_delete_all);
        assert!(snapshot.sites.iter().all(|row| !row.enrolled_for_automatic));
        assert!(snapshot
            .sites
            .iter()
            .all(|row| row.cookie_presence == CookiePresence::Present));
        let suffix = snapshot
            .sites
            .iter()
            .find(|row| row.site_key == "github.io")
            .unwrap();
        assert_eq!(suffix.scope, BrowserSiteScope::ExactHost);
        assert!(!suffix.can_delete);
        assert!(
            snapshot
                .sites
                .iter()
                .find(|row| row.site_key == "example.com")
                .unwrap()
                .can_delete
        );
        let invalid = vec![NativeBrowserSite {
            host: "bad/host".into(),
            cookie_presence: CookiePresence::Present,
        }];
        let incomplete = project(
            &store,
            capabilities(BrowserSiteInventory::CookieSites),
            Some(invalid),
            |_| true,
            false,
        );
        assert!(incomplete.inventory_incomplete);
        assert!(incomplete.can_delete_all);
    }

    #[test]
    fn delete_all_intent_survives_an_empty_ledger_as_profile_clearing() {
        let directory = tempfile::tempdir().unwrap();
        let mut store = BrowserProfileStore::open(directory.path()).unwrap();
        let profile = store.profile().unwrap();
        let erasing = store.begin_erase(&profile, EraseTarget::All).unwrap();
        store.prepare_erase(&erasing).unwrap();
        let snapshot = project(
            &store,
            capabilities(BrowserSiteInventory::KnownSites),
            None,
            |_| false,
            false,
        );
        assert!(snapshot.clearing_all);
        assert_eq!(snapshot.profile_state, BrowserProfileState::Clearing);
        assert!(!snapshot.can_delete_all);
        assert!(snapshot.sites.is_empty());
        assert!(store.is_enrolled("https://example.com").is_err());
    }
}
