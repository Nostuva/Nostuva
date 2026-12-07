use iroh::{RelayMode, RelayUrl};
use serde::{Deserialize, Serialize};

/// Nostuva runs no relay; this host was the pre-launch default.
const RETIRED_NOSTUVA_RELAY_HOST: &str = "relay.nostuva.com";
pub const RELAY_URL_ENV: &str = "NOSTUVA_RELAY_URL";

const N0_RELAY_DOMAINS: [&str; 2] = ["iroh.link", "n0.computer"];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum RelayConfig {
    #[default]
    Disabled,
    Custom {
        urls: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    NoRelayUrls,
    InvalidRelayUrl(String),
    PublicN0Relay(String),
    RetiredNostuvaRelay,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::NoRelayUrls => f.write_str("a custom relay needs at least one URL"),
            ConfigError::InvalidRelayUrl(url) => write!(f, "invalid relay URL: {url}"),
            ConfigError::PublicN0Relay(_) => {
                f.write_str("Nostuva only uses a relay you run yourself.")
            }
            ConfigError::RetiredNostuvaRelay => {
                f.write_str("Nostuva doesn't run a relay. Enter the address of one you run.")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

impl RelayConfig {
    pub fn single(url: &str) -> Self {
        RelayConfig::Custom {
            urls: vec![url.to_string()],
        }
    }

    pub fn relay_urls(&self) -> Result<Vec<RelayUrl>, ConfigError> {
        match self {
            RelayConfig::Disabled => Ok(Vec::new()),
            RelayConfig::Custom { urls } => {
                if urls.is_empty() {
                    return Err(ConfigError::NoRelayUrls);
                }
                urls.iter().map(|url| parse_relay_url(url)).collect()
            }
        }
    }

    pub fn relay_mode(&self) -> Result<RelayMode, ConfigError> {
        match self {
            RelayConfig::Disabled => Ok(RelayMode::Disabled),
            RelayConfig::Custom { .. } => Ok(RelayMode::custom(self.relay_urls()?)),
        }
    }
}

fn parse_relay_url(raw: &str) -> Result<RelayUrl, ConfigError> {
    let invalid = || ConfigError::InvalidRelayUrl(raw.to_string());
    let url: RelayUrl = raw.trim().parse().map_err(|_| invalid())?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err(invalid());
    }
    if is_n0_relay(&url) {
        return Err(ConfigError::PublicN0Relay(raw.to_string()));
    }
    if is_retired_nostuva_relay(&url) {
        return Err(ConfigError::RetiredNostuvaRelay);
    }
    Ok(url)
}

fn is_retired_nostuva_relay(url: &RelayUrl) -> bool {
    url.host_str().unwrap_or_default().trim_end_matches('.') == RETIRED_NOSTUVA_RELAY_HOST
}

fn is_n0_relay(url: &RelayUrl) -> bool {
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    N0_RELAY_DOMAINS
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransportConfig {
    #[serde(default)]
    pub relay: RelayConfig,
}

impl TransportConfig {
    pub fn resolve(
        stored: Option<TransportConfig>,
        env_override: Option<&str>,
        env_override_allowed: bool,
    ) -> TransportConfig {
        let overridden = env_override
            .map(str::trim)
            .filter(|url| env_override_allowed && !url.is_empty());
        match overridden {
            Some(url) => TransportConfig {
                relay: RelayConfig::single(url),
            },
            None => stored.unwrap_or_default(),
        }
    }

    pub fn from_environment(stored: Option<TransportConfig>) -> TransportConfig {
        Self::resolve(
            stored,
            std::env::var(RELAY_URL_ENV).ok().as_deref(),
            cfg!(debug_assertions),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_install_has_no_relay() {
        let config = TransportConfig::default();
        assert_eq!(config.relay, RelayConfig::Disabled);
        assert!(matches!(
            config.relay.relay_mode().unwrap(),
            RelayMode::Disabled
        ));
        assert_eq!(TransportConfig::resolve(None, None, false), config);
    }

    #[test]
    fn missing_relay_field_deserializes_to_no_relay() {
        let config: TransportConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config.relay, RelayConfig::Disabled);
    }

    #[test]
    fn the_nostuva_relay_cannot_be_entered() {
        assert_eq!(
            RelayConfig::single("https://relay.nostuva.com/")
                .relay_urls()
                .unwrap_err(),
            ConfigError::RetiredNostuvaRelay
        );
    }

    #[test]
    fn disabled_relay_still_round_trips_for_lan_only_use() {
        let config: TransportConfig =
            serde_json::from_str(r#"{"relay":{"mode":"disabled"}}"#).unwrap();
        assert_eq!(config.relay, RelayConfig::Disabled);
        assert!(matches!(
            config.relay.relay_mode().unwrap(),
            RelayMode::Disabled
        ));
        assert!(config.relay.relay_urls().unwrap().is_empty());
    }

    #[test]
    fn custom_relay_round_trips_through_json() {
        let config = TransportConfig {
            relay: RelayConfig::single("https://relay.example.com"),
        };
        let json = serde_json::to_string(&config).unwrap();
        assert_eq!(
            json,
            r#"{"relay":{"mode":"custom","urls":["https://relay.example.com"]}}"#
        );
        assert_eq!(
            serde_json::from_str::<TransportConfig>(&json).unwrap(),
            config
        );
    }

    #[test]
    fn custom_relay_builds_a_custom_relay_map() {
        let config = RelayConfig::Custom {
            urls: vec![
                "https://relay.example.com".to_string(),
                "http://127.0.0.1:3340".to_string(),
            ],
        };
        let RelayMode::Custom(map) = config.relay_mode().unwrap() else {
            panic!("expected a custom relay mode");
        };
        assert_eq!(map.urls::<Vec<_>>().len(), 2);
    }

    #[test]
    fn custom_relay_without_urls_is_rejected() {
        let config = RelayConfig::Custom { urls: Vec::new() };
        assert_eq!(config.relay_mode().unwrap_err(), ConfigError::NoRelayUrls);
    }

    #[test]
    fn custom_relay_rejects_unparseable_and_non_http_urls() {
        for bad in ["not a url", "ftp://relay.example.com", ""] {
            let config = RelayConfig::single(bad);
            assert_eq!(
                config.relay_mode().unwrap_err(),
                ConfigError::InvalidRelayUrl(bad.to_string())
            );
        }
    }

    #[test]
    fn stored_config_wins_over_the_default() {
        let stored = TransportConfig {
            relay: RelayConfig::single("https://sync.example.org"),
        };
        let resolved = TransportConfig::resolve(Some(stored.clone()), None, true);
        assert_eq!(resolved, stored);
    }

    #[test]
    fn environment_override_wins_when_allowed() {
        let stored = TransportConfig {
            relay: RelayConfig::single("https://sync.example.org"),
        };
        let resolved =
            TransportConfig::resolve(Some(stored), Some(" http://127.0.0.1:3340 "), true);
        assert_eq!(resolved.relay, RelayConfig::single("http://127.0.0.1:3340"));
    }

    #[test]
    fn environment_override_is_ignored_when_not_allowed_or_blank() {
        let release = TransportConfig::resolve(None, Some("http://127.0.0.1:3340"), false);
        assert_eq!(release, TransportConfig::default());
        let blank = TransportConfig::resolve(None, Some("  "), true);
        assert_eq!(blank, TransportConfig::default());
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn release_builds_ignore_the_environment_override() {
        std::env::set_var(RELAY_URL_ENV, "http://127.0.0.1:3340");
        assert_eq!(
            TransportConfig::from_environment(None),
            TransportConfig::default()
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn debug_builds_honour_the_environment_override() {
        std::env::set_var(RELAY_URL_ENV, "http://127.0.0.1:3340");
        assert_eq!(
            TransportConfig::from_environment(None).relay,
            RelayConfig::single("http://127.0.0.1:3340")
        );
        std::env::remove_var(RELAY_URL_ENV);
    }

    #[test]
    fn n0_public_relays_are_rejected_wherever_they_come_from() {
        let prod = iroh::defaults::prod::default_relay_map();
        let staging = iroh::defaults::staging::default_relay_map();
        let n0_urls: Vec<String> = prod
            .urls::<Vec<_>>()
            .into_iter()
            .chain(staging.urls::<Vec<_>>())
            .map(|url| url.to_string())
            .collect();
        assert!(n0_urls.len() >= 4);
        for url in n0_urls {
            let config = RelayConfig::single(&url);
            assert!(
                matches!(
                    config.relay_mode().unwrap_err(),
                    ConfigError::PublicN0Relay(_)
                ),
                "{url} must be rejected"
            );
        }
    }
}
