use super::MAX_FILE_BYTES;
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const BUFFER_BYTES: usize = 2 * 1024 * 1024;
pub const FAILURE_WINDOW: Duration = Duration::from_secs(10);
pub const TRACE_DURATION: Duration = Duration::from_secs(15 * 60);
pub const EXTRA_FILES: [&str; 4] = [
    "flight.log",
    "flight.previous.log",
    "trace.log",
    "trace.previous.log",
];

pub(super) struct ByteRing {
    bytes: Box<[u8]>,
    head: usize,
    len: usize,
}

impl ByteRing {
    pub fn new(capacity: usize) -> Self {
        Self {
            bytes: vec![0; capacity].into_boxed_slice(),
            head: 0,
            len: 0,
        }
    }

    pub fn push(&mut self, line: &str) {
        if line.len() + 1 > self.bytes.len() {
            return;
        }
        while self.len + line.len() + 1 > self.bytes.len() {
            loop {
                let byte = self.bytes[self.head];
                self.head = (self.head + 1) % self.bytes.len();
                self.len -= 1;
                if byte == b'\n' || self.len == 0 {
                    break;
                }
            }
        }
        for byte in line.bytes().chain(std::iter::once(b'\n')) {
            self.bytes[(self.head + self.len) % self.bytes.len()] = byte;
            self.len += 1;
        }
    }

    pub fn slices(&self) -> (&[u8], &[u8]) {
        let first = self.len.min(self.bytes.len() - self.head);
        (
            &self.bytes[self.head..self.head + first],
            &self.bytes[..self.len - first],
        )
    }

    pub fn len(&self) -> usize {
        self.len
    }
    pub fn capacity(&self) -> usize {
        self.bytes.len()
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceStatus {
    pub active: bool,
    pub remaining_ms: u64,
    pub buffered_bytes: usize,
    pub capacity_bytes: usize,
}

pub(super) struct Recorder {
    ring: ByteRing,
    directory: PathBuf,
    failure_until: Option<Duration>,
    trace_until: Option<Duration>,
}

impl Recorder {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            ring: ByteRing::new(BUFFER_BYTES),
            directory,
            failure_until: None,
            trace_until: None,
        }
    }

    pub fn status(&mut self, now: Duration) -> TraceStatus {
        let remaining = self.trace_until.unwrap_or_default().saturating_sub(now);
        if remaining.is_zero() {
            self.trace_until = None;
        }
        TraceStatus {
            active: self.trace_until.is_some(),
            remaining_ms: remaining.as_millis() as u64,
            buffered_bytes: self.ring.len(),
            capacity_bytes: self.ring.capacity(),
        }
    }

    pub fn set_trace(&mut self, active: bool, now: Duration) -> std::io::Result<TraceStatus> {
        if active {
            append_parts(&self.directory, "trace", &[])?;
            self.trace_until = Some(now + TRACE_DURATION);
        } else {
            self.trace_until = None;
        }
        Ok(self.status(now))
    }

    pub fn record(&mut self, line: &str, failure: bool, now: Duration) -> std::io::Result<()> {
        self.ring.push(line);
        let in_window = self.failure_until.is_some_and(|until| now < until);
        if failure {
            self.failure_until = Some(now + FAILURE_WINDOW);
            if !in_window {
                let (first, second) = self.ring.slices();
                append_parts(&self.directory, "flight", &[first, second])?;
            }
        }
        if in_window {
            append_line(&self.directory, "flight", line)?;
        }
        if self.status(now).active {
            append_line(&self.directory, "trace", line)?;
        }
        Ok(())
    }

    #[cfg(any(test, debug_assertions, feature = "diagnostics-test"))]
    pub fn buffered_text(&self) -> String {
        let (first, second) = self.ring.slices();
        String::from_utf8([first, second].concat()).unwrap()
    }
}

fn append_line(directory: &Path, stem: &str, line: &str) -> std::io::Result<()> {
    append_parts(directory, stem, &[line.as_bytes(), b"\n"])
}

fn append_parts(directory: &Path, stem: &str, parts: &[&[u8]]) -> std::io::Result<()> {
    let byte_count: usize = parts.iter().map(|part| part.len()).sum();
    std::fs::create_dir_all(directory)?;
    let current = directory.join(format!("{stem}.log"));
    let previous = directory.join(format!("{stem}.previous.log"));
    if std::fs::symlink_metadata(&current).is_ok_and(|metadata| !metadata.is_file()) {
        return Err(std::io::Error::other(
            "Diagnostic output is not a regular file",
        ));
    }
    if std::fs::metadata(&current).map_or(0, |metadata| metadata.len()) + byte_count as u64
        > MAX_FILE_BYTES
    {
        if previous.exists() {
            std::fs::remove_file(&previous)?;
        }
        if current.exists() {
            std::fs::rename(&current, &previous)?;
        }
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(current)?;
    for part in parts {
        file.write_all(part)?;
    }
    file.flush()
}
