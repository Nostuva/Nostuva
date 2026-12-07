use std::net::IpAddr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteScope {
    RegistrableSite,
    ExactHost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteError {
    InvalidUrl,
    InvalidHost,
    BareSuffix,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SiteKey {
    pub key: String,
    pub scope: SiteScope,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SiteIdentity {
    site: SiteKey,
    origin: String,
}

impl SiteIdentity {
    pub fn from_url(value: &str) -> Result<Self, SiteError> {
        let url = crate::validate_url(value).map_err(|_| SiteError::InvalidUrl)?;
        let host = normalize_host(url.host_str().ok_or(SiteError::InvalidHost)?)?;
        let (site, bare_suffix) = classify(&host)?;
        if bare_suffix {
            return Err(SiteError::BareSuffix);
        }
        Ok(Self {
            site,
            origin: url.origin().ascii_serialization(),
        })
    }

    pub fn key(&self) -> &str {
        &self.site.key
    }

    pub fn scope(&self) -> SiteScope {
        self.site.scope
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }
}

pub fn site_key_for_host(value: &str) -> Result<SiteKey, SiteError> {
    let host = normalize_host(value.strip_prefix('.').unwrap_or(value))?;
    Ok(classify(&host)?.0)
}

pub fn normalize_host(value: &str) -> Result<String, SiteError> {
    let host = value.trim_end_matches('.');
    let address_host = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host);
    if let Ok(address) = address_host.parse::<IpAddr>() {
        return Ok(match address {
            IpAddr::V4(address) => address.to_string(),
            IpAddr::V6(address) => format!("[{address}]"),
        });
    }
    if host.is_empty()
        || host.starts_with('.')
        || host.contains("..")
        || host.chars().any(|c| c.is_control() || c.is_whitespace())
        || host.contains(['/', '\\', ':', '?', '#', '@', '%', '[', ']'])
    {
        return Err(SiteError::InvalidHost);
    }
    let url =
        crate::validate_url(&format!("https://{host}/")).map_err(|_| SiteError::InvalidHost)?;
    url.host_str()
        .map(String::from)
        .ok_or(SiteError::InvalidHost)
}

fn classify(host: &str) -> Result<(SiteKey, bool), SiteError> {
    let exact = |bare| {
        Ok((
            SiteKey {
                key: host.into(),
                scope: SiteScope::ExactHost,
            },
            bare,
        ))
    };
    if host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok()
        || !host.contains('.')
        || host.ends_with(".local")
        || host.ends_with(".localhost")
        || host == "home.arpa"
        || host.ends_with(".home.arpa")
    {
        return exact(false);
    }
    let suffix = psl::suffix(host.as_bytes()).ok_or(SiteError::InvalidHost)?;
    if suffix.typ().is_none() {
        return exact(false);
    }
    match psl::domain_str(host) {
        Some(domain) => Ok((
            SiteKey {
                key: domain.into(),
                scope: SiteScope::RegistrableSite,
            },
            false,
        )),
        None => exact(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registrable_site_keys_keep_private_suffix_tenants_separate() {
        let cases = [
            (
                "https://login.example.co.uk/a?token=discard#fragment",
                "example.co.uk",
                "https://login.example.co.uk",
            ),
            (
                "https://first.github.io/path",
                "first.github.io",
                "https://first.github.io",
            ),
            (
                "https://second.github.io/path",
                "second.github.io",
                "https://second.github.io",
            ),
            (
                "https://one.blogspot.com/path",
                "one.blogspot.com",
                "https://one.blogspot.com",
            ),
            (
                "https://Sub.EXAMPLE.com.:8443/private",
                "example.com",
                "https://sub.example.com.:8443",
            ),
            (
                "https://bücher.de/private",
                "xn--bcher-kva.de",
                "https://xn--bcher-kva.de",
            ),
            (
                "https://www.пример.рф/private",
                "xn--e1afmkfd.xn--p1ai",
                "https://www.xn--e1afmkfd.xn--p1ai",
            ),
        ];
        for (url, key, origin) in cases {
            let site = SiteIdentity::from_url(url).unwrap();
            assert_eq!(site.key(), key);
            assert_eq!(site.origin(), origin);
            assert_eq!(site.scope(), SiteScope::RegistrableSite);
        }
    }

    #[test]
    fn local_hosts_ports_and_addresses_keep_their_own_site_identity() {
        let cases = [
            ("http://NAS:8080/private", "nas", "http://nas:8080"),
            ("http://dev:8080/private", "dev", "http://dev:8080"),
            (
                "http://nas.home.arpa/private",
                "nas.home.arpa",
                "http://nas.home.arpa",
            ),
            (
                "http://printer.home.arpa/private",
                "printer.home.arpa",
                "http://printer.home.arpa",
            ),
            (
                "http://one.nas.local/private",
                "one.nas.local",
                "http://one.nas.local",
            ),
            (
                "http://two.nas.local/private",
                "two.nas.local",
                "http://two.nas.local",
            ),
            (
                "http://one.home.internal/private",
                "one.home.internal",
                "http://one.home.internal",
            ),
            (
                "http://127.1:8080/private",
                "127.0.0.1",
                "http://127.0.0.1:8080",
            ),
            (
                "http://[fd00::1]:8080/private",
                "[fd00::1]",
                "http://[fd00::1]:8080",
            ),
        ];
        for (url, key, origin) in cases {
            let site = SiteIdentity::from_url(url).unwrap();
            assert_eq!(site.key(), key);
            assert_eq!(site.origin(), origin);
            assert_eq!(site.scope(), SiteScope::ExactHost);
        }
        assert_eq!(
            SiteIdentity::from_url("http://nas/a").unwrap().key(),
            SiteIdentity::from_url("https://nas:8443/b").unwrap().key()
        );
    }

    #[test]
    fn inventory_keeps_bare_suffix_cookies_as_exact_hosts() {
        for host in ["com", "co.uk", ".github.io", ".blogspot.com"] {
            let site = site_key_for_host(host).unwrap();
            assert_eq!(site.key, host.trim_start_matches('.'));
            assert_eq!(site.scope, SiteScope::ExactHost);
        }
        for host in [".Login.EXAMPLE.co.uk.", "login.example.co.uk"] {
            let site = site_key_for_host(host).unwrap();
            assert_eq!(site.key, "example.co.uk");
            assert_eq!(site.scope, SiteScope::RegistrableSite);
        }
        assert_eq!(
            site_key_for_host(".www.пример.рф").unwrap().key,
            "xn--e1afmkfd.xn--p1ai"
        );
        assert_eq!(site_key_for_host("FD00::1").unwrap().key, "[fd00::1]");
        for host in [
            "..example.com",
            "example.com/path",
            "user@example.com",
            "example.com:443",
            "[[::1]]",
        ] {
            assert!(site_key_for_host(host).is_err());
        }
    }

    #[test]
    fn invalid_and_bare_public_suffixes_cannot_become_enrollment_groups() {
        for url in [
            "file:///tmp/example",
            "https://user:secret@example.com/",
            "https://co.uk/",
            "https://github.io/",
            "https://example..com/",
        ] {
            assert!(SiteIdentity::from_url(url).is_err());
        }
    }
}
