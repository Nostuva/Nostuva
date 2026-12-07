use sqlx::SqliteConnection;

use crate::sync::versions::DeviceId;

pub const THIS_DEVICE: &str = "This device";
pub const UNKNOWN_DEVICE: &str = "Another device";

pub async fn device_label(conn: &mut SqliteConnection, local: &DeviceId, device: &str) -> String {
    if device == local.as_str() {
        return THIS_DEVICE.to_string();
    }
    let name: Option<String> = sqlx::query_scalar(
        "SELECT device_name FROM account_devices WHERE lower(hex(device_pub)) = lower($1)",
    )
    .bind(device)
    .fetch_optional(conn)
    .await
    .ok()
    .flatten();
    name.unwrap_or_else(|| UNKNOWN_DEVICE.to_string())
}
