mod files;
mod model;

use std::fs::File;
use std::path::{Path, PathBuf};

use super::sites::BrowserSite;
use super::{BrowserProfileKey, BROWSER_DIRECTORY, BROWSER_PROFILE_FILE, BROWSER_SITES_FILE};
pub use model::{EraseTarget, ProfileError, SiteRecord};
use model::{
    ProfileDocument, ProfileState, SitesDocument, MAX_LEDGER_BYTES, MAX_ORIGINS, MAX_PROFILE_BYTES,
    MAX_SITES,
};

pub struct BrowserProfileStore {
    directory: PathBuf,
    profile: ProfileDocument,
    sites: SitesDocument,
    _lock: File,
}

impl BrowserProfileStore {
    pub fn open(data_directory: &Path) -> Result<Self, ProfileError> {
        let directory = data_directory.join(BROWSER_DIRECTORY);
        let lock = files::lock(&directory)?;
        let profile = files::read::<ProfileDocument>(
            &directory.join(BROWSER_PROFILE_FILE),
            MAX_PROFILE_BYTES,
        )?;
        let sites =
            files::read::<SitesDocument>(&directory.join(BROWSER_SITES_FILE), MAX_LEDGER_BYTES)?;
        let (profile, sites) = match (profile, sites) {
            (None, None) => {
                let key = BrowserProfileKey {
                    profile_id: uuid::Uuid::new_v4().to_string(),
                    revision: 0,
                };
                let profile = ProfileDocument {
                    profile: key.clone(),
                    state: ProfileState::Active,
                };
                let sites = SitesDocument {
                    profile: key,
                    sites: Vec::new(),
                };
                files::write(
                    &directory.join(BROWSER_PROFILE_FILE),
                    &profile,
                    MAX_PROFILE_BYTES,
                )?;
                files::write(
                    &directory.join(BROWSER_SITES_FILE),
                    &sites,
                    MAX_LEDGER_BYTES,
                )?;
                (profile, sites)
            }
            (Some(profile), None) => {
                profile.validate()?;
                let sites = SitesDocument {
                    profile: profile.profile.clone(),
                    sites: Vec::new(),
                };
                files::write(
                    &directory.join(BROWSER_SITES_FILE),
                    &sites,
                    MAX_LEDGER_BYTES,
                )?;
                (profile, sites)
            }
            (Some(profile), Some(sites)) => (profile, sites),
            _ => return Err(ProfileError::Quarantined),
        };
        profile.validate()?;
        sites.validate()?;
        if sites.profile.profile_id != profile.profile.profile_id
            || sites.profile.revision > profile.profile.revision
            || matches!(profile.state, ProfileState::Quarantined)
        {
            return Err(ProfileError::Quarantined);
        }
        let mut store = Self {
            directory,
            profile,
            sites,
            _lock: lock,
        };
        if let ProfileState::Erasing { target } = store.profile.state.clone() {
            store.remove_sites(&target)?;
        } else if store.sites.profile != store.profile.profile {
            return Err(ProfileError::Quarantined);
        }
        Ok(store)
    }

    pub fn profile(&self) -> Result<BrowserProfileKey, ProfileError> {
        self.require_active()?;
        Ok(self.profile.profile.clone())
    }

    pub fn sites(&self) -> Result<&[SiteRecord], ProfileError> {
        self.require_active()?;
        Ok(&self.sites.sites)
    }

    pub(super) fn settings_records(
        &self,
    ) -> Result<(BrowserProfileKey, Vec<SiteRecord>, Option<EraseTarget>), ProfileError> {
        if matches!(self.profile.state, ProfileState::Quarantined) {
            return Err(ProfileError::Quarantined);
        }
        Ok((
            self.profile.profile.clone(),
            self.sites.sites.clone(),
            self.pending_erase().map(|(_, target)| target),
        ))
    }

    pub fn is_enrolled(&self, saved_url: &str) -> Result<bool, ProfileError> {
        self.require_active()?;
        let site = BrowserSite::from_url(saved_url).map_err(|_| ProfileError::InvalidSite)?;
        Ok(self
            .sites
            .sites
            .iter()
            .any(|record| record.site_key == site.key() && record.enrolled_for_automatic))
    }

    pub fn set_enrolled(
        &mut self,
        expected: &BrowserProfileKey,
        saved_url: &str,
        enrolled: bool,
    ) -> Result<(), ProfileError> {
        self.require_current(expected)?;
        let site = BrowserSite::from_url(saved_url).map_err(|_| ProfileError::InvalidSite)?;
        let mut sites = self.sites.clone();
        let has_capacity = sites.sites.len() < MAX_SITES;
        match sites
            .sites
            .iter_mut()
            .find(|record| record.site_key == site.key())
        {
            Some(record) => {
                if !record.origins.iter().any(|origin| origin == site.origin()) {
                    if record.origins.len() == MAX_ORIGINS {
                        return Err(ProfileError::Limit);
                    }
                    record.origins.push(site.origin().into());
                }
                record.enrolled_for_automatic = enrolled;
            }
            None if has_capacity => sites.sites.push(SiteRecord::for_site(&site, enrolled)),
            None => return Err(ProfileError::Limit),
        }
        sites.validate()?;
        files::write(
            &self.directory.join(BROWSER_SITES_FILE),
            &sites,
            MAX_LEDGER_BYTES,
        )?;
        self.sites = sites;
        Ok(())
    }

    pub fn begin_erase(
        &mut self,
        expected: &BrowserProfileKey,
        mut target: EraseTarget,
    ) -> Result<BrowserProfileKey, ProfileError> {
        self.require_current(expected)?;
        target
            .validate_request()
            .map_err(|_| ProfileError::InvalidSite)?;
        if let EraseTarget::Site { site } = &mut target {
            if let Some(known) = self
                .sites
                .sites
                .iter()
                .find(|record| record.site_key == site.site_key)
            {
                for origin in &known.origins {
                    if !site.origins.contains(origin) {
                        site.origins.push(origin.clone());
                    }
                }
            }
        }
        target.validate().map_err(|_| ProfileError::Limit)?;
        let mut profile = self.profile.clone();
        let Some(revision) = profile.profile.revision.checked_add(1) else {
            profile.state = ProfileState::Quarantined;
            let _ = self.write_profile(profile);
            return Err(ProfileError::Quarantined);
        };
        profile.profile.revision = revision;
        profile.state = ProfileState::Erasing { target };
        self.write_profile(profile)?;
        Ok(self.profile.profile.clone())
    }

    pub fn pending_erase(&self) -> Option<(BrowserProfileKey, EraseTarget)> {
        match &self.profile.state {
            ProfileState::Erasing { target } => {
                Some((self.profile.profile.clone(), target.clone()))
            }
            _ => None,
        }
    }

    pub fn prepare_erase(&mut self, expected: &BrowserProfileKey) -> Result<(), ProfileError> {
        let target = self.erase_for(expected)?;
        self.remove_sites(&target)
    }

    pub fn complete_erase(&mut self, expected: &BrowserProfileKey) -> Result<(), ProfileError> {
        let target = self.erase_for(expected)?;
        self.remove_sites(&target)?;
        let mut profile = self.profile.clone();
        profile.state = ProfileState::Active;
        self.write_profile(profile)
    }

    fn require_active(&self) -> Result<(), ProfileError> {
        match &self.profile.state {
            ProfileState::Active => Ok(()),
            ProfileState::Erasing { .. } => Err(ProfileError::Busy),
            ProfileState::Quarantined => Err(ProfileError::Quarantined),
        }
    }

    fn require_current(&self, expected: &BrowserProfileKey) -> Result<(), ProfileError> {
        if *expected != self.profile.profile {
            return Err(ProfileError::Stale);
        }
        self.require_active()
    }

    fn erase_for(&self, expected: &BrowserProfileKey) -> Result<EraseTarget, ProfileError> {
        if *expected != self.profile.profile {
            return Err(ProfileError::Stale);
        }
        match &self.profile.state {
            ProfileState::Erasing { target } => Ok(target.clone()),
            _ => Err(ProfileError::Stale),
        }
    }

    fn remove_sites(&mut self, target: &EraseTarget) -> Result<(), ProfileError> {
        let mut sites = self.sites.clone();
        sites.profile = self.profile.profile.clone();
        sites.sites.retain(|site| !target.removes(&site.site_key));
        files::write(
            &self.directory.join(BROWSER_SITES_FILE),
            &sites,
            MAX_LEDGER_BYTES,
        )?;
        self.sites = sites;
        Ok(())
    }

    fn write_profile(&mut self, profile: ProfileDocument) -> Result<(), ProfileError> {
        if let Err(error) = files::write(
            &self.directory.join(BROWSER_PROFILE_FILE),
            &profile,
            MAX_PROFILE_BYTES,
        ) {
            self.profile.state = ProfileState::Quarantined;
            return Err(error);
        }
        self.profile = profile;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
