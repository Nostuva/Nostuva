use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use reqwest::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AddressKind {
    Public,
    Local,
    Denied,
}

pub fn is_public_address(address: IpAddr) -> bool {
    address_kind(address) == AddressKind::Public
}

pub(crate) fn address_kind(address: IpAddr) -> AddressKind {
    let address = match address {
        IpAddr::V6(value) if !value.is_loopback() && !value.is_unspecified() => {
            if let Some(v4) = value.to_ipv4() {
                IpAddr::V4(v4)
            } else if u128::from(value) >> 32 == 0x0064ff9b0000000000000000 {
                IpAddr::V4(Ipv4Addr::from(u128::from(value) as u32))
            } else {
                address
            }
        }
        _ => address,
    };
    match address {
        IpAddr::V4(value) => {
            let number = u32::from(value);
            let local = [
                (0x0a000000, 8),
                (0x64400000, 10),
                (0x7f000000, 8),
                (0xa9fe0000, 16),
                (0xac100000, 12),
                (0xc0a80000, 16),
            ];
            if local
                .iter()
                .any(|(network, prefix)| number & (u32::MAX << (32 - prefix)) == *network)
            {
                AddressKind::Local
            } else if public_v4(value) {
                AddressKind::Public
            } else {
                AddressKind::Denied
            }
        }
        IpAddr::V6(value) => {
            let number = u128::from(value);
            if value.is_loopback() || number >> 121 == 0x7e || number >> 118 == 0x3fa {
                AddressKind::Local
            } else if public_v6(value) {
                AddressKind::Public
            } else {
                AddressKind::Denied
            }
        }
    }
}

fn public_v4(address: Ipv4Addr) -> bool {
    let value = u32::from(address);
    let denied = [
        (0x00000000, 8),
        (0x0a000000, 8),
        (0x64400000, 10),
        (0x7f000000, 8),
        (0xa9fe0000, 16),
        (0xac100000, 12),
        (0xc0000000, 24),
        (0xc0000200, 24),
        (0xc0586300, 24),
        (0xc0a80000, 16),
        (0xc6120000, 15),
        (0xc6336400, 24),
        (0xcb007100, 24),
        (0xe0000000, 4),
        (0xf0000000, 4),
    ];
    !denied
        .iter()
        .any(|(network, prefix)| value & (u32::MAX << (32 - prefix)) == *network)
}

fn public_v6(address: Ipv6Addr) -> bool {
    let value = u128::from(address);
    if value >> 32 == 0x0064ff9b0000000000000000 {
        return public_v4(Ipv4Addr::from(value as u32));
    }
    if value >> 125 != 1 {
        return false;
    }
    let denied = [
        (0x20010000000000000000000000000000u128, 23),
        (0x20010db8000000000000000000000000, 32),
        (0x20020000000000000000000000000000, 16),
        (0x3fff0000000000000000000000000000, 20),
    ];
    !denied
        .iter()
        .any(|(network, prefix)| value & (u128::MAX << (128 - prefix)) == *network)
}

pub fn is_private_literal(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return true;
    };
    if let Ok(address) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        return !is_public_address(address);
    }
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "localhost" || host.ends_with(".localhost")
}

pub async fn resolve_public_url(value: &str) -> Result<Vec<SocketAddr>, String> {
    resolve_checked(value)
        .await
        .map_err(|error| error.to_string())
}

#[derive(Debug)]
pub(crate) enum AddressError {
    Busy,
    Private,
    Lookup(String),
}

impl std::fmt::Display for AddressError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy => formatter.write_str("Page address lookup is busy"),
            Self::Private => formatter.write_str("Page address is not public"),
            Self::Lookup(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for AddressError {}

pub(crate) async fn resolve_checked(value: &str) -> Result<Vec<SocketAddr>, AddressError> {
    crate::NetworkAccess::public_only().resolve(value).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::dns::Resolve;

    #[test]
    fn refuses_private_and_special_address_ranges() {
        for address in [
            "0.0.0.0",
            "10.0.0.1",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.1.1",
            "172.31.255.255",
            "192.0.0.1",
            "192.0.2.1",
            "192.88.99.1",
            "192.168.0.1",
            "198.18.1.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "64:ff9b::a00:1",
            "fc00::1",
            "fe80::1",
            "ff02::1",
            "2001::1",
            "2001:db8::1",
            "2002:7f00:1::",
            "3fff::1",
        ] {
            assert!(!is_public_address(address.parse().unwrap()), "{address}");
        }
        for address in [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "2001:4860:4860::8888",
            "2606:4700:4700::1111",
            "64:ff9b::808:808",
        ] {
            assert!(is_public_address(address.parse().unwrap()), "{address}");
        }
    }

    #[tokio::test]
    async fn refuses_dns_and_numeric_loopback_forms() {
        for url in [
            "http://localhost/",
            "http://localhost./",
            "http://app.localhost/",
            "http://127.1/",
            "http://2130706433/",
            "http://[::1]/",
        ] {
            assert!(resolve_public_url(url).await.is_err(), "{url}");
        }
        assert!(crate::access::ScopedResolver {
            access: crate::NetworkAccess::public_only(),
            work: crate::work::WorkGroup::default()
        }
        .resolve("localhost".parse().unwrap())
        .await
        .is_err());
    }
}
