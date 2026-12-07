use std::io::{self, Read, Write};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};

use zeroize::Zeroizing;

pub const PIPE_SLOTS: usize = 4;
pub const PIPE_MESSAGE_LEN: usize = 256 * 1024;

pub type Message = io::Result<Zeroizing<Vec<u8>>>;

pub struct PipeWriter {
    sender: SyncSender<Message>,
    pending: Zeroizing<Vec<u8>>,
}

pub struct PipeReader {
    receiver: Receiver<Message>,
    current: Zeroizing<Vec<u8>>,
    offset: usize,
}

pub fn pipe() -> (PipeWriter, PipeReader) {
    let (sender, receiver) = sync_channel(PIPE_SLOTS);
    (PipeWriter::new(sender), PipeReader::new(receiver))
}

pub fn channel(slots: usize) -> (SyncSender<Message>, PipeReader) {
    let (sender, receiver) = sync_channel(slots);
    (sender, PipeReader::new(receiver))
}

impl PipeWriter {
    fn new(sender: SyncSender<Message>) -> Self {
        Self {
            sender,
            pending: Zeroizing::new(Vec::with_capacity(PIPE_MESSAGE_LEN)),
        }
    }

    pub fn fail(self, error: io::Error) {
        let _ = self.sender.send(Err(error));
    }

    fn send_pending(&mut self) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let full = std::mem::replace(
            &mut self.pending,
            Zeroizing::new(Vec::with_capacity(PIPE_MESSAGE_LEN)),
        );
        self.sender
            .send(Ok(full))
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "the reader stopped"))
    }
}

impl Write for PipeWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let room = PIPE_MESSAGE_LEN - self.pending.len();
        let take = room.min(buf.len());
        self.pending.extend_from_slice(&buf[..take]);
        if self.pending.len() >= PIPE_MESSAGE_LEN {
            self.send_pending()?;
        }
        Ok(take)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.send_pending()
    }
}

impl Drop for PipeWriter {
    fn drop(&mut self) {
        let _ = self.send_pending();
    }
}

impl PipeReader {
    fn new(receiver: Receiver<Message>) -> Self {
        Self {
            receiver,
            current: Zeroizing::new(Vec::new()),
            offset: 0,
        }
    }
}

impl Read for PipeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        while self.offset == self.current.len() {
            match self.receiver.recv() {
                Ok(Ok(next)) => {
                    self.current = next;
                    self.offset = 0;
                }
                Ok(Err(error)) => return Err(error),
                Err(_) => return Ok(0),
            }
        }
        let take = (self.current.len() - self.offset).min(buf.len());
        buf[..take].copy_from_slice(&self.current[self.offset..self.offset + take]);
        self.offset += take;
        Ok(take)
    }
}
