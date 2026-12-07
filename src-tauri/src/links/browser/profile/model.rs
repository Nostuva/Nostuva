use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::super::sites::{key_for_host, BrowserSite};
use super::super::{BrowserProfileKey, BrowserSiteScope, NativeSiteTarget};

pub const MAX_LEDGER_BYTES: usize = 1024 * 1024;
pub const MAX_PROFILE_BYTES: usize = 128 * 1024;
pub const MAX_SITES: usize = 1024;
pub const MAX_ORIGINS: usize = 32;
pub const MAX_ERASE_ORIGINS: usize = MAX_ORIGINS * 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileError {
    Busy,
    Stale,
    Quarantined,
    Storage,
    Limit,
    InvalidSite,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EraseTarget {
    All,
    Site { site: NativeSiteTarget },
}

impl EraseTarget {
    pub fn validate(&self) -> Result<(), ProfileError> {
        match self {
            Self::All => Ok(()),
            Self::Site { site } => validate_site(site, MAX_ERASE_ORIGINS),
        }
    }

    pub fn validate_request(&self) -> Result<(), ProfileError> {
        match self {
            Self::All => Ok(()),
            Self::Site { site } => validate_site(site, MAX_ORIGINS),
        }
    }

    pub fn removes(&self, key: &str) -> bool {
        match self {
            Self::All => true,
            Self::Site { site } => site.site_key == key,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProfileState {
    Active,
    Erasing { target: EraseTarget },
    Quarantined,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileDocument {
    pub profile: BrowserProfileKey,
    pub state: ProfileState,
}

impl ProfileDocument {
    pub fn validate(&self) -> Result<(), ProfileError> {
        validate_profile(&self.profile)?;
        if matches!(self.state, ProfileState::Quarantined) {
            return Err(ProfileError::Quarantined);
        }
        if let ProfileState::Erasing { target } = &self.state {
            target.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SiteRecord {
    pub site_key: String,
    pub scope: BrowserSiteScope,
    pub origins: Vec<String>,
    pub enrolled_for_automatic: bool,
}

impl SiteRecord {
    pub fn target(&self) -> NativeSiteTarget {
        NativeSiteTarget {
            site_key: self.site_key.clone(),
            scope: self.scope,
            origins: self.origins.clone(),
        }
    }

    pub fn for_site(site: &BrowserSite, enrolled: bool) -> Self {
        Self {
            site_key: site.key().into(),
            scope: site.scope(),
            origins: vec![site.origin().into()],
            enrolled_for_automatic: enrolled,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SitesDocument {
    pub profile: BrowserProfileKey,
    pub sites: Vec<SiteRecord>,
}

impl SitesDocument {
    pub fn validate(&self) -> Result<(), ProfileError> {
        validate_profile(&self.profile)?;
        if self.sites.len() > MAX_SITES {
            return Err(ProfileError::Quarantined);
        }
        let mut known = BTreeSet::new();
        for site in &self.sites {
            validate_site(&site.target(), MAX_ORIGINS)?;
            if !known.insert(&site.site_key) || site.origins.is_empty() {
                return Err(ProfileError::Quarantined);
            }
        }
        Ok(())
    }
}

fn validate_profile(profile: &BrowserProfileKey) -> Result<(), ProfileError> {
    let id = uuid::Uuid::parse_str(&profile.profile_id).map_err(|_| ProfileError::Quarantined)?;
    if id.to_string() != profile.profile_id {
        return Err(ProfileError::Quarantined);
    }
    Ok(())
}

fn validate_site(site: &NativeSiteTarget, origin_limit: usize) -> Result<(), ProfileError> {
    if site.site_key.len() > 253 || site.origins.len() > origin_limit {
        return Err(ProfileError::Quarantined);
    }
    let key = key_for_host(&site.site_key).map_err(|_| ProfileError::Quarantined)?;
    if key.key != site.site_key || key.scope != site.scope {
        return Err(ProfileError::Quarantined);
    }
    let mut known = BTreeSet::new();
    for origin in &site.origins {
        if origin.len() > 1024 || !known.insert(origin) {
            return Err(ProfileError::Quarantined);
        }
        let url =
            crate::links::validation::page_url(origin).map_err(|_| ProfileError::Quarantined)?;
        let origin_key = key_for_host(url.host_str().ok_or(ProfileError::Quarantined)?)
            .map_err(|_| ProfileError::Quarantined)?;
        if url.origin().ascii_serialization() != *origin
            || origin_key.key != site.site_key
            || origin_key.scope != site.scope
        {
            return Err(ProfileError::Quarantined);
        }
    }
    Ok(())
}
