use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::error::ProtocolError;
use super::frames::{Frame, CHUNK_BYTES, MAX_FRAME_BYTES, MAX_META_BYTES};

const LENGTH_PREFIX: usize = 4;
const META_PREFIX: usize = 4;

pub struct FrameIo<R, W> {
    reader: R,
    writer: W,
    idle_timeout: Duration,
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> FrameIo<R, W> {
    pub fn new(reader: R, writer: W, idle_timeout: Duration) -> Self {
        Self {
            reader,
            writer,
            idle_timeout,
        }
    }

    pub async fn send(&mut self, frame: &Frame) -> Result<(), ProtocolError> {
        self.send_with_data(frame, &[]).await
    }

    pub async fn send_with_data(
        &mut self,
        frame: &Frame,
        data: &[u8],
    ) -> Result<(), ProtocolError> {
        if !data.is_empty() && !frame.carries_data() {
            return Err(ProtocolError::Malformed(format!(
                "{} cannot carry data",
                frame.name()
            )));
        }
        if data.len() > CHUNK_BYTES {
            return Err(ProtocolError::FrameTooLarge(data.len()));
        }
        let meta =
            serde_json::to_vec(frame).map_err(|e| ProtocolError::Malformed(e.to_string()))?;
        if meta.len() > MAX_META_BYTES {
            return Err(ProtocolError::FrameTooLarge(meta.len()));
        }
        let body_len = META_PREFIX + meta.len() + data.len();
        let mut buffer = Vec::with_capacity(LENGTH_PREFIX + body_len);
        buffer.extend_from_slice(&(body_len as u32).to_be_bytes());
        buffer.extend_from_slice(&(meta.len() as u32).to_be_bytes());
        buffer.extend_from_slice(&meta);
        buffer.extend_from_slice(data);
        let writer = &mut self.writer;
        within_timeout(self.idle_timeout, async {
            writer.write_all(&buffer).await?;
            writer.flush().await
        })
        .await
    }

    pub async fn receive(&mut self) -> Result<(Frame, Vec<u8>), ProtocolError> {
        let idle = self.idle_timeout;
        let reader = &mut self.reader;
        tokio::time::timeout(idle, read_frame(reader))
            .await
            .map_err(|_| ProtocolError::Timeout)?
    }

    pub async fn receive_frame(&mut self) -> Result<Frame, ProtocolError> {
        let (frame, data) = self.receive().await?;
        if !data.is_empty() {
            return Err(ProtocolError::Malformed(format!(
                "{} carried data",
                frame.name()
            )));
        }
        Ok(frame)
    }

    pub async fn finish(&mut self) -> Result<(), ProtocolError> {
        within_timeout(self.idle_timeout, self.writer.shutdown()).await
    }
}

async fn within_timeout<F>(idle: Duration, operation: F) -> Result<(), ProtocolError>
where
    F: std::future::Future<Output = std::io::Result<()>>,
{
    tokio::time::timeout(idle, operation)
        .await
        .map_err(|_| ProtocolError::Timeout)?
        .map_err(ProtocolError::from)
}

async fn read_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<(Frame, Vec<u8>), ProtocolError> {
    let mut prefix = [0u8; LENGTH_PREFIX];
    reader.read_exact(&mut prefix).await?;
    let body_len = u32::from_be_bytes(prefix) as usize;
    if !(META_PREFIX..=MAX_FRAME_BYTES).contains(&body_len) {
        return Err(ProtocolError::FrameTooLarge(body_len));
    }
    let mut body = vec![0u8; body_len];
    reader.read_exact(&mut body).await?;
    let meta_len = u32::from_be_bytes([body[0], body[1], body[2], body[3]]) as usize;
    if meta_len == 0 || meta_len > MAX_META_BYTES || META_PREFIX + meta_len > body_len {
        return Err(ProtocolError::Malformed("bad metadata length".to_string()));
    }
    let frame: Frame = serde_json::from_slice(&body[META_PREFIX..META_PREFIX + meta_len])
        .map_err(|e| ProtocolError::Malformed(e.to_string()))?;
    let data = body.split_off(META_PREFIX + meta_len);
    if data.len() > CHUNK_BYTES || (!data.is_empty() && !frame.carries_data()) {
        return Err(ProtocolError::Malformed(format!(
            "{} carried unexpected data",
            frame.name()
        )));
    }
    Ok((frame, data))
}
