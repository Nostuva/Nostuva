use std::net::{IpAddr, SocketAddr};

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use serde::{Deserialize, Serialize};

use crate::address::{address_kind, AddressError, AddressKind};
use crate::{normalize_host, site_key_for_host, SiteScope};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkScope {
    PublicOnly,
    SavedLocal,
}

#[derive(Clone)]
pub struct NetworkAccess {
    scope: NetworkScope,
    original_host: Option<String>,
    original_site: Option<String>,
}

impl NetworkAccess {
    pub fn public_only() -> Self {
        Self {
            scope: NetworkScope::PublicOnly,
            original_host: None,
            original_site: None,
        }
    }

    pub fn for_native(saved_url: &str, scope: NetworkScope) -> Result<Self, String> {
        let url = crate::validate_url(saved_url)?;
        let host = normalize_host(url.host_str().ok_or("Page URL has no host")?)
            .map_err(|_| "Invalid page host")?;
        let site = site_key_for_host(&host).map_err(|_| "Invalid page host")?;
        Ok(Self {
            scope,
            original_host: Some(host),
            original_site: (site.scope == SiteScope::RegistrableSite).then_some(site.key),
        })
    }

    pub async fn from_saved_url(saved_url: &str) -> Result<Self, crate::PageError> {
        let url = crate::validate_url(saved_url)?;
        let host = url
            .host_str()
            .ok_or("Page URL has no host")?
            .trim_matches(['[', ']']);
        let addresses = crate::dns::lookup(
            host,
            url.port_or_known_default().ok_or("Page URL has no port")?,
        )
        .await?;
        let scope = scope_for_answers(&addresses)?;
        Self::for_native(saved_url, scope).map_err(Into::into)
    }

    pub fn scope(&self) -> NetworkScope {
        self.scope
    }

    pub fn original_host(&self) -> Option<&str> {
        self.original_host.as_deref()
    }

    pub fn original_site(&self) -> Option<&str> {
        self.original_site.as_deref()
    }

    pub fn permits_address(&self, host: &str, address: IpAddr) -> bool {
        match address_kind(address) {
            AddressKind::Public => true,
            AddressKind::Local => {
                self.scope == NetworkScope::SavedLocal && self.permits_local_host(host)
            }
            AddressKind::Denied => false,
        }
    }

    pub fn permits_url(&self, value: &str) -> bool {
        let Ok(url) = crate::validate_url(value) else {
            return false;
        };
        if self.scope == NetworkScope::PublicOnly && crate::is_private_literal(&url) {
            return false;
        }
        let Some(host) = url.host_str() else {
            return false;
        };
        match host.trim_matches(['[', ']']).parse::<IpAddr>() {
            Ok(address) => self.permits_address(host, address),
            Err(_) => normalize_host(host).is_ok(),
        }
    }

    pub async fn resolve_url(&self, value: &str) -> Result<Vec<SocketAddr>, String> {
        self.resolve(value).await.map_err(|error| error.to_string())
    }

    pub(crate) async fn resolve(&self, value: &str) -> Result<Vec<SocketAddr>, AddressError> {
        let url = crate::validate_url(value).map_err(AddressError::Lookup)?;
        if !self.permits_url(value) {
            return Err(AddressError::Private);
        }
        let host = url
            .host_str()
            .ok_or_else(|| AddressError::Lookup("Page URL has no host".into()))?
            .trim_matches(['[', ']']);
        self.resolve_host(
            host,
            url.port_or_known_default()
                .ok_or_else(|| AddressError::Lookup("Page URL has no port".into()))?,
        )
        .await
    }

    async fn resolve_host(&self, host: &str, port: u16) -> Result<Vec<SocketAddr>, AddressError> {
        let addresses = crate::dns::lookup(host, port).await?;
        if addresses
            .iter()
            .all(|address| self.permits_address(host, address.ip()))
        {
            Ok(addresses)
        } else {
            Err(AddressError::Private)
        }
    }

    fn permits_local_host(&self, host: &str) -> bool {
        let Ok(host) = normalize_host(host) else {
            return false;
        };
        if host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok()
            || self.original_host.as_deref() == Some(host.as_str())
        {
            return true;
        }
        let Ok(site) = site_key_for_host(&host) else {
            return false;
        };
        match site.scope {
            SiteScope::RegistrableSite => self.original_site.as_deref() == Some(site.key.as_str()),
            SiteScope::ExactHost => {
                !host.contains('.')
                    || host.ends_with(".local")
                    || host.ends_with(".localhost")
                    || host == "home.arpa"
                    || host.ends_with(".home.arpa")
                    || psl::suffix(host.as_bytes()).is_some_and(|suffix| suffix.typ().is_none())
            }
        }
    }
}

fn scope_for_answers(addresses: &[SocketAddr]) -> Result<NetworkScope, AddressError> {
    if !addresses.is_empty()
        && addresses
            .iter()
            .all(|address| address_kind(address.ip()) == AddressKind::Public)
    {
        Ok(NetworkScope::PublicOnly)
    } else if !addresses.is_empty()
        && addresses
            .iter()
            .all(|address| address_kind(address.ip()) == AddressKind::Local)
    {
        Ok(NetworkScope::SavedLocal)
    } else {
        Err(AddressError::Private)
    }
}

pub(crate) struct ScopedResolver {
    pub access: NetworkAccess,
    pub work: crate::work::WorkGroup,
}

impl Resolve for ScopedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let access = self.access.clone();
        let work = self.work.clone();
        Box::pin(async move {
            work.check()
                .map_err(|_| std::io::Error::other("Page session closed"))?;
            let addresses = access.resolve_host(name.as_str(), 0).await?;
            work.check()
                .map_err(|_| std::io::Error::other("Page session closed"))?;
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_local_keeps_sibling_sso_and_tailnets_inside_the_original_site() {
        let private: IpAddr = "192.168.1.3".parse().unwrap();
        let public: IpAddr = "8.8.8.8".parse().unwrap();
        let access =
            NetworkAccess::for_native("http://nas.example.com", NetworkScope::SavedLocal).unwrap();
        for host in [
            "nas.example.com",
            "auth.example.com",
            "NAS.EXAMPLE.COM.",
            "127.0.0.1",
            "[fd00::1]",
            "nas",
            "dev",
            "printer.local",
            "app.localhost",
            "nas.home.arpa",
            "box.internal",
        ] {
            assert!(access.permits_address(host, private), "{host}");
        }
        for host in [
            "attacker.com",
            "github.io",
            "other.example.net",
            "foo.github.io",
        ] {
            assert!(!access.permits_address(host, private), "{host}");
            assert!(access.permits_address(host, public), "{host}");
        }
        let tailnet =
            NetworkAccess::for_native("http://nas.tail123.ts.net", NetworkScope::SavedLocal)
                .unwrap();
        assert!(tailnet.permits_address("auth.tail123.ts.net", private));
        assert!(!tailnet.permits_address("auth.tail999.ts.net", private));
        let tenant =
            NetworkAccess::for_native("http://first.github.io", NetworkScope::SavedLocal).unwrap();
        assert!(!tenant.permits_address("second.github.io", private));
        assert!(!NetworkAccess::public_only().permits_address("nas.example.com", private));
    }

    #[test]
    fn saved_scope_requires_a_uniform_safe_full_answer_set() {
        let public: SocketAddr = "8.8.8.8:80".parse().unwrap();
        let local: SocketAddr = "192.168.1.3:80".parse().unwrap();
        let denied: SocketAddr = "198.18.0.1:80".parse().unwrap();
        assert_eq!(
            scope_for_answers(&[public]).unwrap(),
            NetworkScope::PublicOnly
        );
        assert_eq!(
            scope_for_answers(&[local]).unwrap(),
            NetworkScope::SavedLocal
        );
        for answers in [
            vec![],
            vec![public, local],
            vec![local, denied],
            vec![public, denied],
        ] {
            assert!(scope_for_answers(&answers).is_err());
        }
    }

    #[test]
    fn literal_redirects_and_resources_share_the_same_address_authority() {
        let access =
            NetworkAccess::for_native("http://127.0.0.1", NetworkScope::SavedLocal).unwrap();
        for url in [
            "http://127.1/",
            "http://2130706433/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::127.0.0.1]/",
            "http://[64:ff9b::7f00:1]/",
        ] {
            assert!(access.permits_url(url), "{url}");
            assert!(!NetworkAccess::public_only().permits_url(url), "{url}");
        }
        for url in [
            "http://0.0.0.0/",
            "http://198.18.0.1/",
            "http://[2002:7f00:1::]/",
            "http://[2001::1]/",
            "http://[64:ff9b::c612:1]/",
            "file:///test",
        ] {
            assert!(!access.permits_url(url), "{url}");
        }
    }
}
