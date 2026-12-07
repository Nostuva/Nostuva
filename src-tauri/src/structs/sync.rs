use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceIdentityResponse {
    pub device_index: u32,
    pub device_name: String,
    pub device_platform: String,
    pub master_pub_hex: String,
    pub device_pub_hex: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedDeviceResponse {
    pub device_index: u32,
    pub device_name: String,
    pub device_platform: String,
    pub device_pub_hex: String,
    pub last_seen_at: Option<i64>,
    pub added_at: i64,
    pub is_current: bool,
}
