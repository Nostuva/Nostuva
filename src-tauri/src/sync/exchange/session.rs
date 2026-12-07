use std::sync::Arc;

use iroh::endpoint::Connection;
use tokio::sync::Semaphore;

use super::context::{PeerIdentity, SyncContext};
use super::provider::serve;
use super::puller::pull;
use super::report::PullReport;
use crate::sync::protocol::{FrameIo, ProtocolError};
use crate::sync::transport::certificate::VerifiedPeer;
use crate::sync::versions::DeviceId;

const MAX_CONCURRENT_SERVED_STREAMS: usize = 2;

pub fn peer_identity(peer: &VerifiedPeer) -> Result<PeerIdentity, ProtocolError> {
    let device = DeviceId::parse(&hex::encode(peer.device_pub))
        .map_err(|e| ProtocolError::Local(e.to_string()))?;
    Ok(PeerIdentity { device })
}

pub async fn pull_from_peer(
    ctx: &SyncContext,
    connection: &Connection,
    peer: &PeerIdentity,
) -> Result<PullReport, ProtocolError> {
    let (send, recv) = connection
        .open_bi()
        .await
        .map_err(|e| ProtocolError::Io(e.to_string()))?;
    let mut io = FrameIo::new(recv, send, ctx.idle_timeout);
    let report = pull(ctx, peer, &mut io).await?;
    if !report.stream_interrupted {
        io.finish().await?;
    }
    Ok(report)
}

pub async fn serve_connection(ctx: Arc<SyncContext>, connection: Connection, peer: PeerIdentity) {
    let limit = Arc::new(Semaphore::new(MAX_CONCURRENT_SERVED_STREAMS));
    loop {
        let (send, recv) = match connection.accept_bi().await {
            Ok(streams) => streams,
            Err(_) => return,
        };
        let Ok(permit) = limit.clone().acquire_owned().await else {
            return;
        };
        let ctx = Arc::clone(&ctx);
        let peer = peer.clone();
        tokio::spawn(async move {
            let mut io = FrameIo::new(recv, send, ctx.idle_timeout);
            if let Err(error) = serve(&ctx, &peer, &mut io).await {
                log::warn!(
                    "Sync: serving a pull from {} ended: {error}",
                    peer.device.as_str()
                );
            }
            let _ = io.finish().await;
            drop(permit);
        });
    }
}
