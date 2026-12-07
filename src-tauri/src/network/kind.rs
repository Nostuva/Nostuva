use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NetworkKind {
    Unknown,
    Offline,
    Wifi,
    Ethernet,
    Cellular,
    Other,
}

impl NetworkKind {
    #[cfg(any(target_os = "android", test))]
    pub fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Offline,
            2 => Self::Wifi,
            3 => Self::Ethernet,
            4 => Self::Cellular,
            5 => Self::Other,
            _ => Self::Unknown,
        }
    }

    #[cfg(any(debug_assertions, test))]
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "unknown" => Some(Self::Unknown),
            "offline" => Some(Self::Offline),
            "wifi" => Some(Self::Wifi),
            "ethernet" => Some(Self::Ethernet),
            "cellular" => Some(Self::Cellular),
            "other" => Some(Self::Other),
            _ => None,
        }
    }

    pub fn is_wifi_or_wired(self) -> bool {
        matches!(self, Self::Wifi | Self::Ethernet)
    }

    pub fn blocks_only_on_wifi(self) -> bool {
        matches!(self, Self::Offline | Self::Cellular | Self::Other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_from_the_android_monitor_map_to_kinds() {
        assert_eq!(NetworkKind::from_code(0), NetworkKind::Unknown);
        assert_eq!(NetworkKind::from_code(1), NetworkKind::Offline);
        assert_eq!(NetworkKind::from_code(2), NetworkKind::Wifi);
        assert_eq!(NetworkKind::from_code(3), NetworkKind::Ethernet);
        assert_eq!(NetworkKind::from_code(4), NetworkKind::Cellular);
        assert_eq!(NetworkKind::from_code(5), NetworkKind::Other);
        assert_eq!(NetworkKind::from_code(99), NetworkKind::Unknown);
    }

    #[test]
    fn only_a_known_non_wifi_link_blocks_only_on_wifi_sync() {
        assert!(NetworkKind::Cellular.blocks_only_on_wifi());
        assert!(NetworkKind::Offline.blocks_only_on_wifi());
        assert!(NetworkKind::Other.blocks_only_on_wifi());
        assert!(!NetworkKind::Wifi.blocks_only_on_wifi());
        assert!(!NetworkKind::Ethernet.blocks_only_on_wifi());
        assert!(!NetworkKind::Unknown.blocks_only_on_wifi());
    }

    #[test]
    fn debug_names_parse_case_insensitively() {
        assert_eq!(
            NetworkKind::parse(" Cellular\n"),
            Some(NetworkKind::Cellular)
        );
        assert_eq!(NetworkKind::parse("wifi"), Some(NetworkKind::Wifi));
        assert_eq!(NetworkKind::parse("carrier pigeon"), None);
    }
}
