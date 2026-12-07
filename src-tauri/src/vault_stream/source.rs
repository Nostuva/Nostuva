use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

use zeroize::Zeroizing;

use super::pipe::pipe;
use crate::vault::{open_object, ObjectId, ObjectRole, UnlockedSpace, VaultError};

#[derive(Clone)]
pub enum OriginalSource {
    Memory(Arc<Zeroizing<Vec<u8>>>),
    Library {
        path: PathBuf,
        len: u64,
    },
    Sealed {
        path: PathBuf,
        space: Arc<UnlockedSpace>,
        object_id: ObjectId,
        role: ObjectRole,
        len: u64,
    },
}

impl OriginalSource {
    #[cfg(test)]
    pub fn memory(bytes: Vec<u8>) -> Self {
        Self::Memory(Arc::new(Zeroizing::new(bytes)))
    }

    pub fn library_file(path: PathBuf) -> io::Result<Self> {
        let len = std::fs::metadata(&path)?.len();
        Ok(Self::Library { path, len })
    }

    pub fn len(&self) -> u64 {
        match self {
            Self::Memory(bytes) => bytes.len() as u64,
            Self::Library { len, .. } | Self::Sealed { len, .. } => *len,
        }
    }

    pub fn write_to<W: Write>(&self, sink: &mut W) -> Result<(), VaultError> {
        match self {
            Self::Memory(bytes) => sink.write_all(bytes)?,
            Self::Library { path, .. } => {
                io::copy(&mut BufReader::new(File::open(path)?), sink)?;
            }
            Self::Sealed {
                path,
                space,
                object_id,
                role,
                ..
            } => {
                open_object(
                    space,
                    *object_id,
                    *role,
                    &mut BufReader::new(File::open(path)?),
                    sink,
                )?;
            }
        }
        Ok(())
    }

    pub fn with_reader<T>(
        &self,
        consume: impl FnOnce(&mut dyn Read) -> Result<T, VaultError>,
    ) -> Result<T, VaultError> {
        match self {
            Self::Memory(bytes) => consume(&mut &bytes[..]),
            Self::Library { path, .. } => consume(&mut BufReader::new(File::open(path)?)),
            Self::Sealed { .. } => self.through_pipe(consume),
        }
    }

    pub fn read_all(&self, limit: u64) -> Result<Zeroizing<Vec<u8>>, VaultError> {
        if self.len() > limit {
            return Err(VaultError::TooLarge {
                bytes: self.len(),
                limit,
            });
        }
        let mut out = Zeroizing::new(Vec::with_capacity(self.len() as usize));
        self.write_to(&mut *out)?;
        Ok(out)
    }

    fn through_pipe<T>(
        &self,
        consume: impl FnOnce(&mut dyn Read) -> Result<T, VaultError>,
    ) -> Result<T, VaultError> {
        std::thread::scope(|scope| {
            let (mut writer, mut reader) = pipe();
            let producer = scope.spawn(move || {
                let produced = self.write_to(&mut writer);
                match &produced {
                    Ok(()) => {
                        let _ = writer.flush();
                    }
                    Err(error) => writer.fail(io::Error::other(error.to_string())),
                }
                produced
            });
            let consumed = consume(&mut reader);
            drop(reader);
            let produced = producer.join();
            settle(consumed, produced)
        })
    }
}

fn settle<T>(
    consumed: Result<T, VaultError>,
    produced: std::thread::Result<Result<(), VaultError>>,
) -> Result<T, VaultError> {
    match (consumed, produced) {
        (Ok(value), Ok(Ok(()))) => Ok(value),
        (_, Ok(Err(root_cause))) if !is_closed_pipe(&root_cause) => Err(root_cause),
        (Err(error), _) => Err(error),
        (Ok(_), _) => Err(VaultError::InvalidObject("the source stream stopped early")),
    }
}

fn is_closed_pipe(error: &VaultError) -> bool {
    matches!(error, VaultError::Io(io) if io.kind() == io::ErrorKind::BrokenPipe)
}
