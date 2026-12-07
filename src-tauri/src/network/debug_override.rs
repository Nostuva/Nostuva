use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::watch;

use super::kind::NetworkKind;

const FILE_VARIABLE: &str = "NOSTUVA_DEBUG_NETWORK_FILE";
const POLL: Duration = Duration::from_millis(250);

pub fn start() -> Option<watch::Receiver<NetworkKind>> {
    let path = PathBuf::from(std::env::var_os(FILE_VARIABLE)?);
    let changes = watch::Sender::new(read(&path).unwrap_or(NetworkKind::Unknown));
    let receiver = changes.subscribe();
    log::warn!("Network detection is overridden by {}", path.display());
    tokio::spawn(async move {
        while !changes.is_closed() {
            if let Some(kind) = read(&path) {
                changes.send_if_modified(|current| std::mem::replace(current, kind) != kind);
            }
            tokio::time::sleep(POLL).await;
        }
    });
    Some(receiver)
}

fn read(path: &std::path::Path) -> Option<NetworkKind> {
    NetworkKind::parse(&std::fs::read_to_string(path).ok()?)
}
