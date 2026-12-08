//! The one open invitation of this device: its id, its one-time secret and its expiry.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use super::{proof_matches, InviterHost};

pub const INVITE_LIFETIME: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NoInvite,
    Expired,
    AlreadyUsed,
    BadProof,
    Declined,
    Failed,
}

impl Refusal {
    pub fn code(self) -> &'static str {
        match self {
            Refusal::NoInvite => "no_invite",
            Refusal::Expired => "expired",
            Refusal::AlreadyUsed => "already_used",
            Refusal::BadProof => "bad_proof",
            Refusal::Declined => "declined",
            Refusal::Failed => "failed",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "no_invite" => Refusal::NoInvite,
            "expired" => Refusal::Expired,
            "already_used" => Refusal::AlreadyUsed,
            "bad_proof" => Refusal::BadProof,
            "declined" => Refusal::Declined,
            _ => Refusal::Failed,
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refusal::NoInvite => {
                "That code is no longer open on your other device. Show a new one there."
            }
            Refusal::Expired => "That code has expired. Show a new one on your other device.",
            Refusal::AlreadyUsed => {
                "That code was already used. Show a new one on your other device."
            }
            Refusal::BadProof => "That code doesn't match. Copy it again from your other device.",
            Refusal::Declined => "Your other device didn't add this one.",
            Refusal::Failed => "Pairing didn't finish. Try again with a new code.",
        })
    }
}

/// An invitation as shown: never more than one per device, used at most once.
pub struct Invite {
    pub id: [u8; 16],
    pub secret: Zeroizing<[u8; 32]>,
    pub expires_at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Open,
    Claimed,
}

struct Slot {
    id: [u8; 16],
    secret: Zeroizing<[u8; 32]>,
    expires_at: Instant,
    stage: Stage,
    host: Arc<dyn InviterHost>,
}

#[derive(Default)]
pub struct Invites {
    slot: Mutex<Option<Slot>>,
}

impl Invites {
    /// Opens a new invitation, replacing any earlier one.
    pub fn open(&self, host: Arc<dyn InviterHost>, now: Instant) -> Invite {
        let mut id = [0u8; 16];
        let mut secret = Zeroizing::new([0u8; 32]);
        rand::fill(&mut id);
        rand::fill(&mut *secret);
        let expires_at = now + INVITE_LIFETIME;
        *self.lock() = Some(Slot {
            id,
            secret: secret.clone(),
            expires_at,
            stage: Stage::Open,
            host,
        });
        Invite {
            id,
            secret,
            expires_at,
        }
    }

    /// Closes the invitation `id`, or any when None.
    pub fn close(&self, id: Option<&[u8; 16]>) {
        let mut slot = self.lock();
        if id.is_none() || slot.as_ref().map(|open| &open.id) == id {
            *slot = None;
        }
    }

    #[cfg(test)]
    pub fn is_open(&self, now: Instant) -> bool {
        self.lock()
            .as_ref()
            .is_some_and(|open| open.stage == Stage::Open && now < open.expires_at)
    }

    /// Accepts a proof once: the secret must match, bound to this connection's keying material,
    /// before the invitation expires. A wrong proof leaves the invitation open.
    pub fn claim(
        &self,
        id: &[u8; 16],
        proof: &[u8],
        keying: &[u8; 32],
        now: Instant,
    ) -> Result<Arc<dyn InviterHost>, Refusal> {
        let mut slot = self.lock();
        let open = slot
            .as_mut()
            .filter(|open| &open.id == id)
            .ok_or(Refusal::NoInvite)?;
        if now >= open.expires_at {
            return Err(Refusal::Expired);
        }
        if open.stage != Stage::Open {
            return Err(Refusal::AlreadyUsed);
        }
        if !proof_matches(&open.secret, id, keying, proof) {
            return Err(Refusal::BadProof);
        }
        open.stage = Stage::Claimed;
        Ok(open.host.clone())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Slot>> {
        self.slot.lock().unwrap_or_else(|p| p.into_inner())
    }
}
