use std::time::Duration;

use iroh::endpoint::{Connection, ConnectionError};
use iroh::EndpointId;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::{timeout_at, Instant};

use super::certificate::{CertificateError, EndpointCertificate, SyncCredentials, VerifiedPeer};

pub const ALPN: &[u8] = b"nostuva/sync/2";
pub const PROTOCOL_VERSION: u16 = 1;

pub const CLOSE_AUTH_FAILED: u32 = 0x4001;
pub const CLOSE_COOLING_DOWN: u32 = 0x4003;
const FLUSH_GRACE: Duration = Duration::from_millis(500);
const REJECT_LINGER: Duration = Duration::from_secs(2);
const LENGTH_PREFIX_BYTES: usize = 4;

#[derive(Debug, Clone, Copy)]
pub struct HandshakeLimits {
    pub timeout: Duration,
    pub max_frame_bytes: usize,
}

impl Default for HandshakeLimits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
            max_frame_bytes: 4096,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Dialer,
    Listener,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectReason {
    UnsupportedProtocol,
    NotSameAccount,
    Malformed,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "frame", rename_all = "snake_case")]
enum AuthFrame {
    Hello {
        protocol: u16,
        certificate: EndpointCertificate,
    },
    Accept,
    Reject {
        reason: RejectReason,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum HandshakeError {
    Timeout,
    Io(String),
    FrameTooLarge(usize),
    Malformed(String),
    UnsupportedProtocol(u16),
    Certificate(CertificateError),
    PeerRejected(RejectReason),
    Refused,
}

impl std::fmt::Display for HandshakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HandshakeError::Timeout => f.write_str("authentication timed out"),
            HandshakeError::Io(message) => write!(f, "authentication stream failed: {message}"),
            HandshakeError::FrameTooLarge(len) => {
                write!(f, "authentication frame of {len} bytes exceeds the limit")
            }
            HandshakeError::Malformed(message) => {
                write!(f, "malformed authentication frame: {message}")
            }
            HandshakeError::UnsupportedProtocol(version) => {
                write!(f, "unsupported sync protocol version {version}")
            }
            HandshakeError::Certificate(error) => write!(f, "peer not accepted: {error}"),
            HandshakeError::PeerRejected(reason) => {
                write!(f, "peer rejected this device: {reason:?}")
            }
            HandshakeError::Refused => {
                f.write_str("peer is not accepting connections from this device right now")
            }
        }
    }
}

impl std::error::Error for HandshakeError {}

impl HandshakeError {
    fn reject_reason(&self) -> RejectReason {
        match self {
            HandshakeError::UnsupportedProtocol(_) => RejectReason::UnsupportedProtocol,
            HandshakeError::Certificate(_) => RejectReason::NotSameAccount,
            _ => RejectReason::Malformed,
        }
    }

    pub fn is_account_mismatch(&self) -> bool {
        matches!(
            self,
            HandshakeError::Certificate(_)
                | HandshakeError::PeerRejected(RejectReason::NotSameAccount)
        )
    }
}

async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    frame: &AuthFrame,
    max_frame_bytes: usize,
) -> Result<(), HandshakeError> {
    let body = serde_json::to_vec(frame).map_err(|e| HandshakeError::Malformed(e.to_string()))?;
    if body.len() > max_frame_bytes {
        return Err(HandshakeError::FrameTooLarge(body.len()));
    }
    let mut buffer = Vec::with_capacity(LENGTH_PREFIX_BYTES + body.len());
    buffer.extend_from_slice(&(body.len() as u32).to_be_bytes());
    buffer.extend_from_slice(&body);
    writer
        .write_all(&buffer)
        .await
        .map_err(|e| HandshakeError::Io(e.to_string()))?;
    writer
        .flush()
        .await
        .map_err(|e| HandshakeError::Io(e.to_string()))
}

async fn read_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
    max_frame_bytes: usize,
) -> Result<AuthFrame, HandshakeError> {
    let mut prefix = [0u8; LENGTH_PREFIX_BYTES];
    reader
        .read_exact(&mut prefix)
        .await
        .map_err(|e| HandshakeError::Io(e.to_string()))?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 || length > max_frame_bytes {
        return Err(HandshakeError::FrameTooLarge(length));
    }
    let mut body = vec![0u8; length];
    reader
        .read_exact(&mut body)
        .await
        .map_err(|e| HandshakeError::Io(e.to_string()))?;
    serde_json::from_slice(&body).map_err(|e| HandshakeError::Malformed(e.to_string()))
}

fn judge_hello(
    frame: AuthFrame,
    credentials: &SyncCredentials,
    remote_id: EndpointId,
) -> Result<VerifiedPeer, HandshakeError> {
    match frame {
        AuthFrame::Hello {
            protocol,
            certificate,
        } => {
            if protocol != PROTOCOL_VERSION {
                return Err(HandshakeError::UnsupportedProtocol(protocol));
            }
            credentials
                .verify_peer(&certificate, remote_id)
                .map_err(HandshakeError::Certificate)
        }
        _ => Err(HandshakeError::Malformed(
            "expected a hello frame".to_string(),
        )),
    }
}

async fn run_exchange<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut R,
    writer: &mut W,
    remote_id: EndpointId,
    credentials: &SyncCredentials,
    max_frame_bytes: usize,
) -> Result<VerifiedPeer, HandshakeError> {
    let hello = AuthFrame::Hello {
        protocol: PROTOCOL_VERSION,
        certificate: credentials.certificate().clone(),
    };
    write_frame(writer, &hello, max_frame_bytes).await?;
    let peer_hello = read_frame(reader, max_frame_bytes).await?;
    let local_verdict = judge_hello(peer_hello, credentials, remote_id);
    let verdict_frame = match &local_verdict {
        Ok(_) => AuthFrame::Accept,
        Err(error) => AuthFrame::Reject {
            reason: error.reject_reason(),
        },
    };
    let verdict_written = write_frame(writer, &verdict_frame, max_frame_bytes).await;
    let verified = local_verdict?;
    verdict_written?;
    match read_frame(reader, max_frame_bytes).await? {
        AuthFrame::Accept => Ok(verified),
        AuthFrame::Reject { reason } => Err(HandshakeError::PeerRejected(reason)),
        AuthFrame::Hello { .. } => Err(HandshakeError::Malformed(
            "expected a verdict frame".to_string(),
        )),
    }
}

pub async fn exchange<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut R,
    writer: &mut W,
    remote_id: EndpointId,
    credentials: &SyncCredentials,
    limits: HandshakeLimits,
    deadline: Instant,
) -> Result<VerifiedPeer, HandshakeError> {
    timeout_at(
        deadline,
        run_exchange(
            reader,
            writer,
            remote_id,
            credentials,
            limits.max_frame_bytes,
        ),
    )
    .await
    .map_err(|_| HandshakeError::Timeout)?
}

#[derive(Debug, Clone)]
pub struct AuthenticatedConnection {
    connection: Connection,
    peer: VerifiedPeer,
}

impl AuthenticatedConnection {
    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn peer(&self) -> &VerifiedPeer {
        &self.peer
    }
}

async fn open_handshake_stream(
    connection: &Connection,
    role: Role,
    deadline: Instant,
) -> Result<(iroh::endpoint::SendStream, iroh::endpoint::RecvStream), HandshakeError> {
    let opening = async {
        match role {
            Role::Dialer => connection.open_bi().await,
            Role::Listener => connection.accept_bi().await,
        }
    };
    timeout_at(deadline, opening)
        .await
        .map_err(|_| HandshakeError::Timeout)?
        .map_err(|e| HandshakeError::Io(e.to_string()))
}

async fn authenticate_streams(
    connection: &Connection,
    role: Role,
    credentials: &SyncCredentials,
    limits: HandshakeLimits,
) -> Result<VerifiedPeer, HandshakeError> {
    let deadline = Instant::now() + limits.timeout;
    let (mut send, mut recv) = open_handshake_stream(connection, role, deadline).await?;
    let outcome = exchange(
        &mut recv,
        &mut send,
        connection.remote_id(),
        credentials,
        limits,
        deadline,
    )
    .await;
    if send.finish().is_ok() {
        let _ = tokio::time::timeout(FLUSH_GRACE, send.stopped()).await;
    }
    outcome
}

fn refused_by_peer(connection: &Connection) -> bool {
    matches!(
        connection.close_reason(),
        Some(ConnectionError::ApplicationClosed(close))
            if close.error_code == CLOSE_COOLING_DOWN.into()
    )
}

fn close_after_peer_has_read(connection: Connection) {
    tokio::spawn(async move {
        let _ = tokio::time::timeout(REJECT_LINGER, connection.closed()).await;
        connection.close(CLOSE_AUTH_FAILED.into(), b"authentication failed");
    });
}

pub async fn authenticate(
    connection: Connection,
    role: Role,
    credentials: &SyncCredentials,
    limits: HandshakeLimits,
) -> Result<AuthenticatedConnection, HandshakeError> {
    let remote_id = connection.remote_id();
    match authenticate_streams(&connection, role, credentials, limits).await {
        Ok(peer) => {
            log::info!(
                "Sync auth: {role:?} accepted device {} ({}) on both ends",
                peer.device_index,
                remote_id.fmt_short()
            );
            Ok(AuthenticatedConnection { connection, peer })
        }
        Err(error) => {
            let error = if refused_by_peer(&connection) {
                HandshakeError::Refused
            } else {
                error
            };
            log::warn!(
                "Sync auth: {role:?} rejected {}: {error}",
                remote_id.fmt_short()
            );
            close_after_peer_has_read(connection);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::certificate::testing::device;
    use super::*;
    use tokio::io::{duplex, split};

    fn short_limits() -> HandshakeLimits {
        HandshakeLimits {
            timeout: Duration::from_millis(300),
            max_frame_bytes: 4096,
        }
    }

    async fn run_pair(
        left: &super::super::certificate::testing::TestDevice,
        right: &super::super::certificate::testing::TestDevice,
    ) -> (
        Result<VerifiedPeer, HandshakeError>,
        Result<VerifiedPeer, HandshakeError>,
    ) {
        let (left_io, right_io) = duplex(16 * 1024);
        let (mut left_read, mut left_write) = split(left_io);
        let (mut right_read, mut right_write) = split(right_io);
        let limits = short_limits();
        let deadline = Instant::now() + limits.timeout;
        tokio::join!(
            exchange(
                &mut left_read,
                &mut left_write,
                right.endpoint_key.public(),
                &left.credentials,
                limits,
                deadline
            ),
            exchange(
                &mut right_read,
                &mut right_write,
                left.endpoint_key.public(),
                &right.credentials,
                limits,
                deadline
            )
        )
    }

    #[tokio::test]
    async fn same_account_devices_accept_each_other() {
        let left = device(7, 0);
        let right = device(7, 1);
        let (left_result, right_result) = run_pair(&left, &right).await;
        let left_sees = left_result.unwrap();
        let right_sees = right_result.unwrap();
        assert_eq!(left_sees.endpoint_id, right.endpoint_key.public());
        assert_eq!(left_sees.device_index, 1);
        assert_eq!(right_sees.endpoint_id, left.endpoint_key.public());
        assert_eq!(right_sees.device_index, 0);
    }

    #[tokio::test]
    async fn wrong_seed_is_rejected_locally_on_both_ends() {
        let left = device(7, 0);
        let right = device(8, 0);
        let (left_result, right_result) = run_pair(&left, &right).await;
        assert_eq!(
            left_result.unwrap_err(),
            HandshakeError::Certificate(CertificateError::NotSignedByAccount)
        );
        assert_eq!(
            right_result.unwrap_err(),
            HandshakeError::Certificate(CertificateError::NotSignedByAccount)
        );
    }

    #[tokio::test]
    async fn certificate_replayed_on_a_different_transport_key_is_rejected() {
        let left = device(7, 0);
        let right = device(7, 1);
        let impostor = device(7, 1);
        let (left_io, right_io) = duplex(16 * 1024);
        let (mut left_read, mut left_write) = split(left_io);
        let (mut right_read, mut right_write) = split(right_io);
        let limits = short_limits();
        let deadline = Instant::now() + limits.timeout;
        let (left_result, _) = tokio::join!(
            exchange(
                &mut left_read,
                &mut left_write,
                impostor.endpoint_key.public(),
                &left.credentials,
                limits,
                deadline
            ),
            exchange(
                &mut right_read,
                &mut right_write,
                left.endpoint_key.public(),
                &right.credentials,
                limits,
                deadline
            )
        );
        assert_eq!(
            left_result.unwrap_err(),
            HandshakeError::Certificate(CertificateError::EndpointMismatch)
        );
    }

    async fn run_against_raw_peer(raw_peer_bytes: Vec<u8>) -> Result<VerifiedPeer, HandshakeError> {
        run_against_raw_peer_closing(raw_peer_bytes, false).await
    }

    async fn run_against_raw_peer_closing(
        raw_peer_bytes: Vec<u8>,
        hang_up_after_writing: bool,
    ) -> Result<VerifiedPeer, HandshakeError> {
        let local = device(7, 0);
        let remote_id = device(7, 1).endpoint_key.public();
        let (local_io, mut raw_io) = duplex(16 * 1024);
        let (mut local_read, mut local_write) = split(local_io);
        let limits = short_limits();
        let deadline = Instant::now() + limits.timeout;
        tokio::spawn(async move {
            raw_io.write_all(&raw_peer_bytes).await.ok();
            if hang_up_after_writing {
                raw_io.shutdown().await.ok();
            }
            let mut sink = Vec::new();
            raw_io.read_to_end(&mut sink).await.ok();
        });
        exchange(
            &mut local_read,
            &mut local_write,
            remote_id,
            &local.credentials,
            limits,
            deadline,
        )
        .await
    }

    struct WriteOnce<W> {
        inner: W,
        writes: usize,
    }

    impl<W: AsyncWrite + Unpin> AsyncWrite for WriteOnce<W> {
        fn poll_write(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &[u8],
        ) -> std::task::Poll<std::io::Result<usize>> {
            if self.writes >= 1 {
                return std::task::Poll::Ready(Err(std::io::ErrorKind::BrokenPipe.into()));
            }
            self.writes += 1;
            std::pin::Pin::new(&mut self.inner).poll_write(cx, buf)
        }

        fn poll_flush(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::pin::Pin::new(&mut self.inner).poll_flush(cx)
        }

        fn poll_shutdown(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
        }
    }

    #[tokio::test]
    async fn local_rejection_wins_when_the_peer_already_stopped_reading() {
        let local = device(7, 0);
        let stranger = device(8, 0);
        let (local_io, raw_io) = duplex(16 * 1024);
        let (mut local_read, local_write) = split(local_io);
        let mut local_write = WriteOnce {
            inner: local_write,
            writes: 0,
        };
        let (mut raw_read, mut raw_write) = split(raw_io);
        let limits = short_limits();
        let hello = serde_json::json!({
            "frame": "hello",
            "protocol": PROTOCOL_VERSION,
            "certificate": stranger.credentials.certificate(),
        })
        .to_string();
        tokio::spawn(async move {
            raw_write.write_all(&raw_frame(&hello)).await.ok();
            let mut sink = Vec::new();
            raw_read.read_to_end(&mut sink).await.ok();
        });
        let error = exchange(
            &mut local_read,
            &mut local_write,
            stranger.endpoint_key.public(),
            &local.credentials,
            limits,
            Instant::now() + limits.timeout,
        )
        .await
        .unwrap_err();
        assert_eq!(
            error,
            HandshakeError::Certificate(CertificateError::NotSignedByAccount)
        );
    }

    #[tokio::test]
    async fn oversized_length_prefix_is_refused_without_allocating() {
        let error = run_against_raw_peer(u32::MAX.to_be_bytes().to_vec())
            .await
            .unwrap_err();
        assert_eq!(error, HandshakeError::FrameTooLarge(u32::MAX as usize));
    }

    #[tokio::test]
    async fn length_just_over_the_bound_is_refused() {
        let error = run_against_raw_peer(4097u32.to_be_bytes().to_vec())
            .await
            .unwrap_err();
        assert_eq!(error, HandshakeError::FrameTooLarge(4097));
    }

    #[tokio::test]
    async fn zero_length_frame_is_refused() {
        let error = run_against_raw_peer(0u32.to_be_bytes().to_vec())
            .await
            .unwrap_err();
        assert_eq!(error, HandshakeError::FrameTooLarge(0));
    }

    fn raw_frame(body: &str) -> Vec<u8> {
        let mut bytes = (body.len() as u32).to_be_bytes().to_vec();
        bytes.extend_from_slice(body.as_bytes());
        bytes
    }

    #[tokio::test]
    async fn garbage_body_is_malformed() {
        let error = run_against_raw_peer(raw_frame("not json at all"))
            .await
            .unwrap_err();
        assert!(matches!(error, HandshakeError::Malformed(_)));
    }

    #[tokio::test]
    async fn verdict_before_hello_is_malformed() {
        let error = run_against_raw_peer(raw_frame(r#"{"frame":"accept"}"#))
            .await
            .unwrap_err();
        assert!(matches!(error, HandshakeError::Malformed(_)));
    }

    #[tokio::test]
    async fn truncated_frame_fails_instead_of_hanging() {
        let mut bytes = 100u32.to_be_bytes().to_vec();
        bytes.extend_from_slice(b"{\"frame\":");
        let error = run_against_raw_peer_closing(bytes, true).await.unwrap_err();
        assert!(matches!(error, HandshakeError::Io(_)));
    }

    #[tokio::test]
    async fn silent_peer_times_out() {
        let local = device(7, 0);
        let remote_id = device(7, 1).endpoint_key.public();
        let (local_io, _silent) = duplex(16 * 1024);
        let (mut local_read, mut local_write) = split(local_io);
        let limits = short_limits();
        let started = Instant::now();
        let error = exchange(
            &mut local_read,
            &mut local_write,
            remote_id,
            &local.credentials,
            limits,
            started + limits.timeout,
        )
        .await
        .unwrap_err();
        assert_eq!(error, HandshakeError::Timeout);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn unsupported_protocol_version_is_rejected_and_reported() {
        let remote = device(7, 1);
        let hello = serde_json::json!({
            "frame": "hello",
            "protocol": PROTOCOL_VERSION + 1,
            "certificate": remote.credentials.certificate(),
        });
        let error = run_against_raw_peer(raw_frame(&hello.to_string()))
            .await
            .unwrap_err();
        assert_eq!(
            error,
            HandshakeError::UnsupportedProtocol(PROTOCOL_VERSION + 1)
        );
    }

    #[tokio::test]
    async fn peer_that_accepts_then_withdraws_fails_the_handshake() {
        let local = device(7, 0);
        let remote = device(7, 1);
        let (local_io, raw_io) = duplex(16 * 1024);
        let (mut local_read, mut local_write) = split(local_io);
        let (mut raw_read, mut raw_write) = split(raw_io);
        let limits = short_limits();
        let hello = serde_json::json!({
            "frame": "hello",
            "protocol": PROTOCOL_VERSION,
            "certificate": remote.credentials.certificate(),
        })
        .to_string();
        let reject = r#"{"frame":"reject","reason":"not_same_account"}"#;
        tokio::spawn(async move {
            raw_write.write_all(&raw_frame(&hello)).await.ok();
            raw_write.write_all(&raw_frame(reject)).await.ok();
            let mut sink = Vec::new();
            raw_read.read_to_end(&mut sink).await.ok();
        });
        let error = exchange(
            &mut local_read,
            &mut local_write,
            remote.endpoint_key.public(),
            &local.credentials,
            limits,
            Instant::now() + limits.timeout,
        )
        .await
        .unwrap_err();
        assert_eq!(
            error,
            HandshakeError::PeerRejected(RejectReason::NotSameAccount)
        );
        assert!(error.is_account_mismatch());
    }

    #[tokio::test]
    async fn hello_frames_fit_well_inside_the_frame_bound() {
        let peer = device(7, 0);
        let hello = AuthFrame::Hello {
            protocol: PROTOCOL_VERSION,
            certificate: peer.credentials.certificate().clone(),
        };
        let (mut a, _b) = duplex(16 * 1024);
        write_frame(&mut a, &hello, 4096).await.unwrap();
        let tiny = write_frame(&mut a, &hello, 64).await.unwrap_err();
        assert!(matches!(tiny, HandshakeError::FrameTooLarge(_)));
    }
}
