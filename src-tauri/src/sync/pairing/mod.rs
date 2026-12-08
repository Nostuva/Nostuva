//! Adding a device with a code from one already in the account.
//!
//! The inviting device opens a one-time invitation and shows a code (and QR code) holding its
//! endpoint address, an invitation id and a 32-byte secret. The new device dials that endpoint
//! on [`ALPN`], which authenticates the inviting device's endpoint key in the QUIC handshake,
//! and proves it holds the secret: HMAC-SHA256 keyed with the secret over a domain label, the
//! invitation id and 32 bytes exported from this connection's TLS session, so a proof is
//! worthless on any other connection. Both devices show four digits derived from the same TLS
//! session under another label, so the person can tell their device from someone else who
//! read the code. After the person approves "Add <name>?" on the inviting device, it sends the
//! account signing key and the account values every device stores.

pub mod code;
mod frames;
pub mod invites;
#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use iroh::endpoint::Connection;
use iroh::EndpointId;
use once_cell::sync::Lazy;
use ring::hmac;
use serde::{Deserialize, Serialize};

use code::PairingCode;
use frames::{read_frame, write_frame};
pub use invites::{Invites, Refusal};

pub const ALPN: &[u8] = b"nostuva/pair/1";
const EXPORTER_LABEL: &[u8] = b"nostuva/pair/v1/exporter";
const PROOF_DOMAIN: &[u8] = b"nostuva/pair/v1/proof";
const CHECK_LABEL: &[u8] = b"nostuva/pair/v1/check";
/// Connections that may be waiting in the request window at once; the rest are refused.
const MAX_PAIRING_CONNECTIONS: usize = 4;
/// A connection that hasn't sent its request by then is closed, freeing its slot.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const DIAL_TIMEOUT: Duration = Duration::from_secs(15);
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(3 * 60);
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(30);
const CLOSE_DONE: u32 = 0x5000;

/// The invitation this device shows, if any. Pairing connections reach it through the sync
/// transport, which knows nothing else about pairing.
pub static INVITES: Lazy<Invites> = Lazy::new(Invites::default);

static PAIRING_CONNECTIONS: tokio::sync::Semaphore =
    tokio::sync::Semaphore::const_new(MAX_PAIRING_CONNECTIONS);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JoinRequest {
    #[serde(with = "hex::serde")]
    pub invite_id: [u8; 16],
    #[serde(with = "hex::serde")]
    pub proof: [u8; 32],
    pub device_name: String,
    pub platform: String,
}

/// Everything a new device of the account needs. Travels only inside the authenticated
/// connection, after approval.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Welcome {
    #[serde(with = "secret_hex")]
    pub master_secret: [u8; 32],
    #[serde(with = "hex::serde")]
    pub master_pub: [u8; 32],
    #[serde(with = "hex::serde")]
    pub x25519_pub: [u8; 32],
    #[serde(with = "secret_hex")]
    pub sync_enc_key: [u8; 32],
    pub device_index: u32,
    pub inviter_name: String,
    pub inviter_platform: String,
    pub relay_url: Option<String>,
}

/// Hex for secret bytes whose text form is zeroized too.
mod secret_hex {
    use serde::{de::Error, Deserialize, Deserializer, Serializer};
    use zeroize::Zeroizing;

    pub fn serialize<S: Serializer>(bytes: &[u8; 32], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&Zeroizing::new(hex::encode(bytes)))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[u8; 32], D::Error> {
        let text = Zeroizing::new(String::deserialize(deserializer)?);
        let mut bytes = [0u8; 32];
        hex::decode_to_slice(text.as_bytes(), &mut bytes).map_err(D::Error::custom)?;
        Ok(bytes)
    }
}

impl std::fmt::Debug for Welcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Welcome")
            .field("device_index", &self.device_index)
            .field("inviter_name", &self.inviter_name)
            .finish_non_exhaustive()
    }
}

impl Drop for Welcome {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.master_secret.zeroize();
        self.sync_enc_key.zeroize();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Reply {
    Refused { reason: String },
    Welcome(Welcome),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Confirm {
    Added,
}

/// The inviting device's side, implemented by the app (and by tests).
#[async_trait::async_trait]
pub trait InviterHost: Send + Sync {
    /// Asks "Add <name>? Check that it shows <check>." and waits for the answer.
    async fn approve(&self, request: &JoinRequest, check: &str) -> bool;
    /// Registers the new device and returns what it needs.
    async fn welcome(
        &self,
        joiner: EndpointId,
        seen_at: Vec<SocketAddr>,
        request: &JoinRequest,
    ) -> Result<Welcome, String>;
    /// The welcome couldn't be sent: undo what `welcome` registered.
    async fn not_sent(&self, _welcome: &Welcome) {}
    /// The pairing ended: added once the welcome was sent, or refused for `Refusal`.
    fn finished(&self, request: &JoinRequest, outcome: Result<(), Refusal>);
}

pub fn proof(secret: &[u8; 32], invite_id: &[u8; 16], keying: &[u8; 32]) -> [u8; 32] {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let mut context = hmac::Context::with_key(&key);
    context.update(PROOF_DOMAIN);
    context.update(invite_id);
    context.update(keying);
    context
        .sign()
        .as_ref()
        .try_into()
        .expect("HMAC-SHA256 is 32 bytes")
}

pub fn proof_matches(
    secret: &[u8; 32],
    invite_id: &[u8; 16],
    keying: &[u8; 32],
    proof: &[u8],
) -> bool {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let mut message = Vec::with_capacity(PROOF_DOMAIN.len() + 48);
    message.extend_from_slice(PROOF_DOMAIN);
    message.extend_from_slice(invite_id);
    message.extend_from_slice(keying);
    hmac::verify(&key, &message, proof).is_ok()
}

/// 32 bytes both ends derive from this connection's TLS session (RFC 5705 exporter).
pub fn keying_material(connection: &Connection, invite_id: &[u8; 16]) -> Result<[u8; 32], String> {
    let mut output = [0u8; 32];
    connection
        .export_keying_material(&mut output, EXPORTER_LABEL, invite_id)
        .map_err(|e| format!("Couldn't secure the pairing connection: {e:?}"))?;
    Ok(output)
}

/// Four digits both devices show while the person approves, from this connection's TLS
/// session under a label of their own, so they reveal nothing about the proof's input.
pub fn check_code(connection: &Connection, invite_id: &[u8; 16]) -> Result<String, String> {
    let mut output = [0u8; 8];
    connection
        .export_keying_material(&mut output, CHECK_LABEL, invite_id)
        .map_err(|e| format!("Couldn't secure the pairing connection: {e:?}"))?;
    #[cfg(test)]
    EXPORTED_CHECKS
        .lock()
        .unwrap()
        .entry(*invite_id)
        .or_default()
        .push(output);
    Ok(check_digits(&output))
}

/// The raw material behind each check code, by invitation, so a test can compare 64 bits
/// rather than four digits that two connections share one time in 10,000.
#[cfg(test)]
pub static EXPORTED_CHECKS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<[u8; 16], Vec<[u8; 8]>>>,
> = std::sync::LazyLock::new(Default::default);

pub fn check_digits(material: &[u8; 8]) -> String {
    format!("{:04}", u64::from_be_bytes(*material) % 10_000)
}

pub fn seen_addresses(connection: &Connection) -> Vec<SocketAddr> {
    connection
        .paths()
        .iter()
        .filter_map(|path| match path.remote_addr() {
            iroh::TransportAddr::Ip(addr) => Some(*addr),
            _ => None,
        })
        .collect()
}

/// Serves one pairing connection against the open invitation.
pub async fn serve(connection: Connection, invites: &Invites) {
    let joiner = connection.remote_id();
    let Ok(_slot) = PAIRING_CONNECTIONS.try_acquire() else {
        log::warn!("Pairing: too many connections at once, refusing one");
        connection.close(CLOSE_DONE.into(), b"busy");
        return;
    };
    let outcome = async {
        let (mut send, mut recv, request) = tokio::time::timeout(REQUEST_TIMEOUT, async {
            let (send, mut recv) = connection.accept_bi().await.map_err(|e| e.to_string())?;
            let request: JoinRequest = read_frame(&mut recv).await?;
            Ok::<_, String>((send, recv, request))
        })
        .await
        .map_err(|_| "no request in time".to_string())??;
        let keying = keying_material(&connection, &request.invite_id)?;
        let check = check_code(&connection, &request.invite_id)?;
        let peer = Peer {
            endpoint: joiner,
            seen_at: seen_addresses(&connection),
        };
        let result = answer(
            request,
            keying,
            &check,
            peer,
            &mut send,
            &mut recv,
            invites,
            connection.closed(),
        )
        .await;
        let _ = send.finish();
        let _ = tokio::time::timeout(Duration::from_secs(2), send.stopped()).await;
        result
    }
    .await;
    if let Err(error) = outcome {
        log::info!("Pairing with {} ended: {error}", joiner.fmt_short());
    }
    connection.close(CLOSE_DONE.into(), b"done");
}

pub struct Peer {
    pub endpoint: EndpointId,
    pub seen_at: Vec<SocketAddr>,
}

/// The inviting device's answer to one request, over any stream pair.
#[allow(clippy::too_many_arguments)]
pub async fn answer<W, R>(
    request: JoinRequest,
    keying: [u8; 32],
    check: &str,
    peer: Peer,
    send: &mut W,
    recv: &mut R,
    invites: &Invites,
    gone: impl std::future::Future,
) -> Result<(), String>
where
    W: tokio::io::AsyncWrite + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    let host = match invites.claim(&request.invite_id, &request.proof, &keying, Instant::now()) {
        Ok(host) => host,
        Err(refusal) => {
            refuse(send, refusal).await;
            return Err(refusal.to_string());
        }
    };
    let approved = tokio::select! {
        answer = tokio::time::timeout(APPROVAL_TIMEOUT, host.approve(&request, check)) => answer.unwrap_or(false),
        _ = gone => false,
    };
    if !approved {
        invites.close(Some(&request.invite_id));
        refuse(send, Refusal::Declined).await;
        host.finished(&request, Err(Refusal::Declined));
        return Err(Refusal::Declined.to_string());
    }
    invites.close(Some(&request.invite_id));
    let welcome = match host.welcome(peer.endpoint, peer.seen_at, &request).await {
        Ok(welcome) => welcome,
        Err(error) => {
            host.finished(&request, Err(Refusal::Failed));
            return Err(error);
        }
    };
    if let Err(error) = write_frame(send, &Reply::Welcome(welcome.clone())).await {
        host.not_sent(&welcome).await;
        host.finished(&request, Err(Refusal::Failed));
        return Err(error);
    }
    // Once sent, the new device holds the account key whether or not its confirmation arrives.
    host.finished(&request, Ok(()));
    match tokio::time::timeout(CONFIRM_TIMEOUT, read_frame::<_, Confirm>(recv)).await {
        Ok(Ok(Confirm::Added)) => Ok(()),
        _ => {
            log::info!("Pairing: the new device didn't confirm; it may still have joined");
            Ok(())
        }
    }
}

async fn refuse<W: tokio::io::AsyncWrite + Unpin>(send: &mut W, refusal: Refusal) {
    let reply = Reply::Refused {
        reason: refusal.code().to_string(),
    };
    let _ = write_frame(send, &reply).await;
}

/// The new device's side: a welcome waiting for this device to store it and confirm.
pub struct Joined {
    pub welcome: Welcome,
    send: iroh::endpoint::SendStream,
    connection: Connection,
}

impl Joined {
    pub async fn confirm(mut self) {
        if confirm_over(&mut self.send).await.is_ok() {
            let _ = self.send.finish();
            let _ = tokio::time::timeout(Duration::from_secs(5), self.send.stopped()).await;
        }
        self.connection.close(CLOSE_DONE.into(), b"done");
    }
}

pub async fn confirm_over<W: tokio::io::AsyncWrite + Unpin>(send: &mut W) -> Result<(), String> {
    write_frame(send, &Confirm::Added).await
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinError {
    Unreachable(String),
    Refused(Refusal),
    Protocol(String),
}

impl std::fmt::Display for JoinError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JoinError::Unreachable(_) => f.write_str(
                "Couldn't reach your other device. Keep Nostuva open on it, on the same network or with the same relay.",
            ),
            JoinError::Refused(refusal) => refusal.fmt(f),
            JoinError::Protocol(reason) => write!(f, "Pairing didn't finish: {reason}"),
        }
    }
}

impl From<JoinError> for String {
    fn from(error: JoinError) -> Self {
        error.to_string()
    }
}

/// Dials the inviting device named in `code`, proves the secret and waits for the answer.
/// `on_check` receives the digits to show while the other device asks for approval.
pub async fn join(
    endpoint: &iroh::Endpoint,
    code: &PairingCode,
    device_name: &str,
    platform: &str,
    on_check: impl FnOnce(&str),
) -> Result<Joined, JoinError> {
    let connection =
        tokio::time::timeout(DIAL_TIMEOUT, endpoint.connect(code.endpoint_addr(), ALPN))
            .await
            .map_err(|_| JoinError::Unreachable("timed out".to_string()))?
            .map_err(|e| JoinError::Unreachable(e.to_string()))?;
    let keying = keying_material(&connection, &code.invite_id).map_err(JoinError::Protocol)?;
    on_check(&check_code(&connection, &code.invite_id).map_err(JoinError::Protocol)?);
    let (mut send, mut recv) = connection
        .open_bi()
        .await
        .map_err(|e| JoinError::Unreachable(e.to_string()))?;
    match ask(&mut send, &mut recv, code, &keying, device_name, platform).await {
        Ok(welcome) => Ok(Joined {
            welcome,
            send,
            connection,
        }),
        Err(error) => {
            connection.close(CLOSE_DONE.into(), b"refused");
            Err(error)
        }
    }
}

/// The new device's request and the answer to it, over any stream pair.
pub async fn ask<W, R>(
    send: &mut W,
    recv: &mut R,
    code: &PairingCode,
    keying: &[u8; 32],
    device_name: &str,
    platform: &str,
) -> Result<Welcome, JoinError>
where
    W: tokio::io::AsyncWrite + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    let request = JoinRequest {
        invite_id: code.invite_id,
        proof: proof(&code.secret, &code.invite_id, keying),
        device_name: device_name.to_string(),
        platform: platform.to_string(),
    };
    write_frame(send, &request)
        .await
        .map_err(JoinError::Protocol)?;
    let reply: Reply = tokio::time::timeout(APPROVAL_TIMEOUT + REQUEST_TIMEOUT, read_frame(recv))
        .await
        .map_err(|_| JoinError::Refused(Refusal::Failed))?
        .map_err(JoinError::Protocol)?;
    match reply {
        Reply::Refused { reason } => Err(JoinError::Refused(Refusal::from_code(&reason))),
        Reply::Welcome(welcome) => {
            let master = ed25519_dalek::SigningKey::from_bytes(&welcome.master_secret);
            if master.verifying_key().to_bytes() != welcome.master_pub {
                return Err(JoinError::Protocol(
                    "the account key doesn't match".to_string(),
                ));
            }
            Ok(welcome)
        }
    }
}
