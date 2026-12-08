//! The pairing code shown as text and as a QR code: the inviting device's endpoint address
//! and a one-time secret, packed into bytes and written in URL-safe base64.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use base64::Engine;
use iroh::{EndpointAddr, EndpointId, TransportAddr};

use crate::sync::transport::config::RelayConfig;

pub const PREFIX: &str = "nostuva-pair:";
const VERSION: u8 = 1;
const MAX_ADDRS: usize = 8;
const MAX_RELAY_BYTES: usize = 200;

#[derive(Clone, PartialEq, Eq)]
pub struct PairingCode {
    pub endpoint_id: EndpointId,
    pub relay_url: Option<String>,
    pub addrs: Vec<SocketAddr>,
    pub invite_id: [u8; 16],
    pub secret: [u8; 32],
}

impl std::fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingCode")
            .field("endpoint_id", &self.endpoint_id)
            .field("relay_url", &self.relay_url)
            .field("addrs", &self.addrs)
            .finish_non_exhaustive()
    }
}

impl Drop for PairingCode {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.secret);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidCode;

impl std::fmt::Display for InvalidCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("That isn't a Nostuva pairing code. Copy it again from your other device.")
    }
}

impl PairingCode {
    pub fn encode(&self) -> String {
        let mut bytes = vec![VERSION];
        bytes.extend_from_slice(self.endpoint_id.as_bytes());
        bytes.extend_from_slice(&self.invite_id);
        bytes.extend_from_slice(&self.secret);
        let addrs: Vec<&SocketAddr> = self.addrs.iter().take(MAX_ADDRS).collect();
        bytes.push(addrs.len() as u8);
        for addr in addrs {
            match addr.ip() {
                IpAddr::V4(ip) => {
                    bytes.push(4);
                    bytes.extend_from_slice(&ip.octets());
                }
                IpAddr::V6(ip) => {
                    bytes.push(6);
                    bytes.extend_from_slice(&ip.octets());
                }
            }
            bytes.extend_from_slice(&addr.port().to_be_bytes());
        }
        let relay = self.relay_url.as_deref().unwrap_or_default().as_bytes();
        let relay = &relay[..relay.len().min(MAX_RELAY_BYTES)];
        bytes.push(relay.len() as u8);
        bytes.extend_from_slice(relay);
        format!(
            "{PREFIX}{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
        )
    }

    pub fn decode(text: &str) -> Result<Self, InvalidCode> {
        let body = text.trim().strip_prefix(PREFIX).ok_or(InvalidCode)?;
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(body.trim())
            .map_err(|_| InvalidCode)?;
        let mut reader = Reader(&bytes);
        if reader.take(1)?[0] != VERSION {
            return Err(InvalidCode);
        }
        let endpoint_id =
            EndpointId::from_bytes(&reader.array::<32>()?).map_err(|_| InvalidCode)?;
        let invite_id = reader.array::<16>()?;
        let secret = reader.array::<32>()?;
        let count = reader.take(1)?[0] as usize;
        if count > MAX_ADDRS {
            return Err(InvalidCode);
        }
        let mut addrs = Vec::with_capacity(count);
        for _ in 0..count {
            let ip = match reader.take(1)?[0] {
                4 => IpAddr::V4(Ipv4Addr::from(reader.array::<4>()?)),
                6 => IpAddr::V6(Ipv6Addr::from(reader.array::<16>()?)),
                _ => return Err(InvalidCode),
            };
            let port = u16::from_be_bytes(reader.array::<2>()?);
            addrs.push(SocketAddr::new(ip, port));
        }
        let relay_len = reader.take(1)?[0] as usize;
        let relay = std::str::from_utf8(reader.take(relay_len)?).map_err(|_| InvalidCode)?;
        if !reader.0.is_empty() {
            return Err(InvalidCode);
        }
        let relay_url = (!relay.is_empty()).then(|| relay.to_string());
        if let Some(url) = &relay_url {
            RelayConfig::single(url)
                .relay_urls()
                .map_err(|_| InvalidCode)?;
        }
        Ok(Self {
            endpoint_id,
            relay_url,
            addrs,
            invite_id,
            secret,
        })
    }

    pub fn relay(&self) -> RelayConfig {
        match &self.relay_url {
            Some(url) => RelayConfig::single(url),
            None => RelayConfig::Disabled,
        }
    }

    pub fn endpoint_addr(&self) -> EndpointAddr {
        let mut addr = EndpointAddr::new(self.endpoint_id)
            .with_addrs(self.addrs.iter().copied().map(TransportAddr::Ip));
        if let Some(url) = self
            .relay()
            .relay_urls()
            .ok()
            .and_then(|urls| urls.into_iter().next())
        {
            addr = addr.with_relay_url(url);
        }
        addr
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], InvalidCode> {
        if self.0.len() < count {
            return Err(InvalidCode);
        }
        let (head, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], InvalidCode> {
        self.take(N)?.try_into().map_err(|_| InvalidCode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PairingCode {
        PairingCode {
            endpoint_id: iroh::SecretKey::generate().public(),
            relay_url: Some("https://relay.example.org/".to_string()),
            addrs: vec![
                "100.101.102.103:41641".parse().unwrap(),
                "[fd7a:115c:a1e0::1]:41641".parse().unwrap(),
            ],
            invite_id: [3; 16],
            secret: [9; 32],
        }
    }

    #[test]
    fn a_code_round_trips_and_stays_short_enough_for_a_qr_code() {
        let code = sample();
        let text = code.encode();
        assert!(text.len() < 260, "{}", text.len());
        assert_eq!(PairingCode::decode(&format!("  {text}\n")).unwrap(), code);
    }

    #[test]
    fn damaged_or_foreign_codes_are_refused() {
        let text = sample().encode();
        assert_eq!(PairingCode::decode("hello"), Err(InvalidCode));
        assert_eq!(
            PairingCode::decode(&text[..text.len() - 4]),
            Err(InvalidCode)
        );
        assert_eq!(PairingCode::decode(&format!("{text}AA")), Err(InvalidCode));
        let mut n0 = sample();
        n0.relay_url = Some("https://euw1-1.relay.iroh.link/".to_string());
        assert_eq!(PairingCode::decode(&n0.encode()), Err(InvalidCode));
    }
}
