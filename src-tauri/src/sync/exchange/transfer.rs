use std::path::PathBuf;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWrite};

use super::context::{FaultPoint, Faults};
use super::files::{open_regular_for_reading, StagedFile};
use super::partial::{hash_prefix, ResumePoint};
use crate::sync::protocol::{BlobKey, Frame, FrameIo, ProtocolError, CHUNK_BYTES};

pub enum Source {
    Bytes(Vec<u8>),
    Recorded {
        bytes: Vec<u8>,
        sha256: String,
    },
    File {
        path: PathBuf,
        len: u64,
        sha256: String,
    },
}

pub enum Sink<'a> {
    Discard,
    Memory(&'a mut Vec<u8>),
    File(&'a mut StagedFile),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    pub len: u64,
    pub sha256: String,
    pub declared_sha256: String,
    pub resumed_bytes: u64,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub async fn send_blob<R, W>(
    io: &mut FrameIo<R, W>,
    key: &BlobKey,
    source: Source,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    send_blob_from(io, key, source, 0, "").await
}

pub async fn send_blob_from<R, W>(
    io: &mut FrameIo<R, W>,
    key: &BlobKey,
    source: Source,
    from_chunk: u32,
    prefix_sha256: &str,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    match source {
        Source::Bytes(bytes) => {
            let sha256 = sha256_hex(&bytes);
            send_bytes(io, key, bytes, sha256).await
        }
        Source::Recorded { bytes, sha256 } => send_bytes(io, key, bytes, sha256).await,
        Source::File { path, len, sha256 } => {
            let start = verified_resume_chunk(&path, len, from_chunk, prefix_sha256).await?;
            send_file(io, key, path, len, sha256, start).await
        }
    }
}

async fn send_bytes<R, W>(
    io: &mut FrameIo<R, W>,
    key: &BlobKey,
    bytes: Vec<u8>,
    sha256: String,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let start = Frame::BlobStart {
        key: key.clone(),
        len: bytes.len() as u64,
        sha256,
        from_chunk: 0,
    };
    io.send(&start).await?;
    let total = bytes.chunks(CHUNK_BYTES).count();
    for (index, chunk) in bytes.chunks(CHUNK_BYTES).enumerate() {
        send_chunk(io, key, index, index + 1 == total, chunk).await?;
    }
    Ok(())
}

async fn verified_resume_chunk(
    path: &std::path::Path,
    len: u64,
    from_chunk: u32,
    prefix_sha256: &str,
) -> Result<u32, ProtocolError> {
    let prefix_len = from_chunk as u64 * CHUNK_BYTES as u64;
    if from_chunk == 0 || prefix_len >= len {
        return Ok(0);
    }
    let path = path.to_path_buf();
    let actual = tokio::task::spawn_blocking(move || hash_prefix(&path, prefix_len))
        .await
        .map_err(|error| ProtocolError::Local(error.to_string()))??;
    Ok(if actual == prefix_sha256 {
        from_chunk
    } else {
        0
    })
}

async fn send_file<R, W>(
    io: &mut FrameIo<R, W>,
    key: &BlobKey,
    path: PathBuf,
    len: u64,
    sha256: String,
    from_chunk: u32,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut file = open_regular_for_reading(&path).await?;
    let skipped = from_chunk as u64 * CHUNK_BYTES as u64;
    file.seek(std::io::SeekFrom::Start(skipped)).await?;
    io.send(&Frame::BlobStart {
        key: key.clone(),
        len,
        sha256,
        from_chunk,
    })
    .await?;
    let mut remaining = len - skipped;
    let mut index = from_chunk as usize;
    let mut buffer = vec![0u8; CHUNK_BYTES];
    while remaining > 0 {
        let want = remaining.min(CHUNK_BYTES as u64) as usize;
        file.read_exact(&mut buffer[..want]).await?;
        remaining -= want as u64;
        send_chunk(io, key, index, remaining == 0, &buffer[..want]).await?;
        index += 1;
    }
    Ok(())
}

async fn send_chunk<R, W>(
    io: &mut FrameIo<R, W>,
    key: &BlobKey,
    index: usize,
    last: bool,
    data: &[u8],
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let frame = Frame::BlobChunk {
        key: key.clone(),
        index: index as u32,
        last,
    };
    io.send_with_data(&frame, data).await
}

impl Sink<'_> {
    async fn restart(&mut self) -> Result<(), ProtocolError> {
        match self {
            Sink::Discard => {}
            Sink::Memory(buffer) => buffer.clear(),
            Sink::File(staged) => staged.reset().await?,
        }
        Ok(())
    }
}

pub async fn receive_blob<R, W>(
    io: &mut FrameIo<R, W>,
    key: &BlobKey,
    max_len: u64,
    mut sink: Sink<'_>,
    resume: ResumePoint,
    faults: &dyn Faults,
    chunks_seen: &mut u64,
) -> Result<Option<Received>, ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let asked_from = resume.from_chunk;
    let (declared_len, declared_sha256, started_from) = match io.receive_frame().await? {
        Frame::BlobStart {
            key: started,
            len,
            sha256,
            from_chunk,
        } if &started == key => (len, sha256, from_chunk),
        Frame::BlobUnavailable { key: missing } if &missing == key => return Ok(None),
        Frame::Fault { code, message } => return Err(ProtocolError::PeerFault { code, message }),
        _ => return Err(ProtocolError::Unexpected("the blob that was asked for")),
    };
    if declared_len > max_len {
        return Err(ProtocolError::Limit(format!(
            "a transfer of {declared_len} bytes exceeds the {max_len} byte limit"
        )));
    }
    let (mut hasher, mut next_index) = if started_from == asked_from {
        (resume.hasher, started_from)
    } else if started_from == 0 {
        sink.restart().await?;
        (Sha256::new(), 0)
    } else {
        return Err(ProtocolError::Malformed(
            "the other device resumed from a chunk that was not asked for".to_string(),
        ));
    };
    let mut received = next_index as u64 * CHUNK_BYTES as u64;
    let resumed_bytes = received;
    if received > declared_len || (received == declared_len && declared_len > 0) {
        return Err(ProtocolError::Malformed(
            "the resume point lies beyond the announced length".to_string(),
        ));
    }
    while received < declared_len {
        let (frame, data) = io.receive().await?;
        let last = match frame {
            Frame::BlobChunk {
                key: chunk_key,
                index,
                last,
            } if &chunk_key == key && index == next_index => last,
            Frame::Fault { code, message } => {
                return Err(ProtocolError::PeerFault { code, message })
            }
            _ => return Err(ProtocolError::Unexpected("the next chunk in order")),
        };
        received += data.len() as u64;
        if data.is_empty() || received > declared_len {
            return Err(ProtocolError::Malformed(
                "chunk sizes do not add up to the announced length".to_string(),
            ));
        }
        if !last && data.len() != CHUNK_BYTES {
            return Err(ProtocolError::Malformed(
                "a chunk before the last one is not a full chunk".to_string(),
            ));
        }
        hasher.update(&data);
        match &mut sink {
            Sink::Discard => {}
            Sink::Memory(buffer) => buffer.extend_from_slice(&data),
            Sink::File(staged) => staged.write(&data).await?,
        }
        next_index += 1;
        *chunks_seen += 1;
        faults.reached(FaultPoint::ChunkReceived {
            total: *chunks_seen,
        })?;
        if last != (received == declared_len) {
            return Err(ProtocolError::Malformed(
                "the last-chunk flag disagrees with the announced length".to_string(),
            ));
        }
    }
    Ok(Some(Received {
        len: declared_len,
        sha256: hex::encode(hasher.finalize()),
        declared_sha256,
        resumed_bytes,
    }))
}
