use tokio::io::{AsyncRead, AsyncWrite};

use super::context::{PeerIdentity, SyncContext};
use super::provider::{
    check_automatic_spaces_compatibility, check_dashboard_compatibility, check_hello,
    check_private_membership_compatibility, local_hello,
};
use super::references;
use super::report::PullReport;
use crate::sync::devices::note_profile;
use crate::sync::protocol::{
    AckEntry, Frame, FrameIo, HelloFrame, ManifestEntry, ManifestScope, ProtocolError,
    MANIFEST_PAGE_ENTRIES, MAX_ACK_ENTRIES,
};
use crate::sync::versions::commit_dirty;

pub const MAX_MANIFEST_ENTRIES: u64 = 5_000_000;

#[derive(Default)]
pub struct ManifestCursor {
    after: Option<String>,
    seen: u64,
    pub finished: bool,
}

pub struct Pull<'a, R, W> {
    pub ctx: &'a SyncContext,
    pub peer: &'a PeerIdentity,
    pub io: &'a mut FrameIo<R, W>,
    pub report: PullReport,
    pub chunks_seen: u64,
    pub peer_dashboard_visibility: bool,
    pub stream_usable: bool,
    pub peer_automatic_spaces: bool,
    pub peer_private_membership: bool,
}

pub async fn pull<R, W>(
    ctx: &SyncContext,
    peer: &PeerIdentity,
    io: &mut FrameIo<R, W>,
) -> Result<PullReport, ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    Pull {
        ctx,
        peer,
        io,
        report: PullReport::default(),
        chunks_seen: 0,
        peer_dashboard_visibility: false,
        stream_usable: true,
        peer_automatic_spaces: false,
        peer_private_membership: false,
    }
    .run()
    .await
}

impl<R, W> Pull<'_, R, W>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    async fn run(mut self) -> Result<PullReport, ProtocolError> {
        self.exchange_hello().await?;
        commit_dirty(&self.ctx.pool, &self.ctx.device)
            .await
            .map_err(|e| ProtocolError::Local(e.to_string()))?;
        // Vault versions land first: a retirement must be in place before the plain copies it made can arrive.
        let rejected_vaults = self.pull_vault().await?;
        let vault_complete = rejected_vaults.is_empty();
        if held_vault_among(&self.ctx.pool, &rejected_vaults).await? {
            self.report.plain_held_back = true;
            self.io.send(&Frame::Bye).await?;
            return Ok(self.report);
        }
        self.pull_plain().await?;
        if !self.stream_usable {
            return Ok(self.report);
        }
        if vault_complete {
            let mut tx = self.ctx.pool.begin_with("BEGIN IMMEDIATE").await?;
            let cleared =
                sqlx::query("DELETE FROM automatic_space_pending_receives WHERE peer_id = ?")
                    .bind(self.peer.device.as_str())
                    .execute(&mut *tx)
                    .await?
                    .rows_affected();
            if cleared > 0 {
                sqlx::query("UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1").execute(&mut *tx).await?;
            }
            tx.commit().await?;
        }
        references::repair(self.ctx).await?;
        {
            let mut conn = self.ctx.pool.acquire().await?;
            crate::vault_write::settle_pending_links(&mut conn).await?;
        }
        self.io.send(&Frame::Bye).await?;
        Ok(self.report)
    }

    async fn exchange_hello(&mut self) -> Result<(), ProtocolError> {
        self.io
            .send(&Frame::Hello(local_hello(self.ctx).await))
            .await?;
        match self.io.receive_frame().await? {
            Frame::Hello(hello) => {
                check_hello(self.ctx, self.peer, &hello).await?;
                if hello.requires_private_membership {
                    sqlx::query("INSERT OR IGNORE INTO vault_format_requirements VALUES ('private_membership')")
                        .execute(&self.ctx.pool).await?;
                }
                self.peer_dashboard_visibility = hello.space_dashboard_visibility;
                self.peer_automatic_spaces = hello.automatic_spaces;
                self.peer_private_membership = hello.protected_automatic_spaces;
                self.remember_peer_profile(&hello).await;
                Ok(())
            }
            Frame::Fault { code, message } => Err(ProtocolError::PeerFault { code, message }),
            _ => Err(ProtocolError::Unexpected("a hello")),
        }
    }

    async fn remember_peer_profile(&self, hello: &HelloFrame) {
        let Some(profile) = &hello.profile else {
            return;
        };
        match note_profile(&self.ctx.pool, self.peer.device.as_str(), profile).await {
            Ok(true) => self.ctx.observer.roster_changed(),
            Ok(false) => {}
            Err(error) => log::warn!("Could not save the details of a sync device: {error}"),
        }
    }

    pub fn publish_progress(&self) {
        self.ctx.observer.progress(self.report.progress());
    }

    pub async fn next_page(
        &mut self,
        scope: ManifestScope,
        cursor: &mut ManifestCursor,
    ) -> Result<Vec<ManifestEntry>, ProtocolError> {
        check_private_membership_compatibility(self.ctx, self.peer_private_membership).await?;
        check_dashboard_compatibility(self.ctx, self.peer_dashboard_visibility).await?;
        check_automatic_spaces_compatibility(self.ctx, self.peer_automatic_spaces).await?;
        self.io
            .send(&Frame::ManifestRequest {
                scope,
                after: cursor.after.clone(),
                limit: MANIFEST_PAGE_ENTRIES,
            })
            .await?;
        let (entries, next) = match self.io.receive_frame().await? {
            Frame::ManifestPage {
                scope: answered,
                entries,
                next,
                requires_private_membership,
            } if answered == scope => {
                if requires_private_membership {
                    sqlx::query("INSERT OR IGNORE INTO vault_format_requirements VALUES ('private_membership')")
                        .execute(&self.ctx.pool).await?;
                }
                (entries, next)
            }
            Frame::Fault { code, message } => {
                return Err(ProtocolError::PeerFault { code, message })
            }
            _ => return Err(ProtocolError::Unexpected("a manifest page")),
        };
        if entries.len() > MANIFEST_PAGE_ENTRIES as usize {
            return Err(ProtocolError::Limit("manifest page too long".to_string()));
        }
        cursor.seen += entries.len() as u64;
        if cursor.seen > MAX_MANIFEST_ENTRIES {
            return Err(ProtocolError::Limit(
                "the manifest has too many entries".to_string(),
            ));
        }
        match next {
            Some(next) if Some(&next) != cursor.after.as_ref() => cursor.after = Some(next),
            Some(_) => {
                return Err(ProtocolError::Malformed(
                    "the manifest cursor did not advance".to_string(),
                ))
            }
            None => cursor.finished = true,
        }
        Ok(entries)
    }

    pub async fn send_acks(&mut self, mut entries: Vec<AckEntry>) -> Result<(), ProtocolError> {
        while !entries.is_empty() {
            let rest = entries.split_off(entries.len().min(MAX_ACK_ENTRIES));
            let count = entries.len() as u32;
            self.io.send(&Frame::ApplyAck { entries }).await?;
            match self.io.receive_frame().await? {
                Frame::AckRecorded { recorded, refused } => {
                    self.report.acked += recorded;
                    self.publish_progress();
                    if refused > 0 {
                        log::warn!("Sync peer refused {refused} of {count} acknowledgements");
                    }
                }
                Frame::Fault { code, message } => {
                    return Err(ProtocolError::PeerFault { code, message })
                }
                _ => return Err(ProtocolError::Unexpected("an acknowledgement receipt")),
            }
            entries = rest;
        }
        Ok(())
    }
}

async fn held_vault_among(
    pool: &sqlx::SqlitePool,
    spaces: &std::collections::BTreeSet<String>,
) -> Result<bool, ProtocolError> {
    if spaces.contains("") {
        return Ok(true);
    }
    for space_id in spaces {
        let held: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM vault_spaces WHERE space_id = $1)")
                .bind(space_id)
                .fetch_one(pool)
                .await?;
        if held {
            return Ok(true);
        }
    }
    Ok(false)
}
