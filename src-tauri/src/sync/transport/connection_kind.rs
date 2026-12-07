use iroh::endpoint::Connection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionKind {
    Direct,
    Relayed,
}

pub fn connection_kind(connection: &Connection) -> Option<ConnectionKind> {
    let paths = connection.paths();
    let in_use = paths
        .iter()
        .find(|path| path.is_selected())
        .or_else(|| paths.iter().next())?;
    Some(if in_use.is_ip() {
        ConnectionKind::Direct
    } else {
        ConnectionKind::Relayed
    })
}
