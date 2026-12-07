use std::path::Path;

use sqlx::SqlitePool;

use crate::commands::spaces::protect::Dirs;
use crate::sync::versions::DeviceId;

pub struct WriteContext<'a> {
    pub pool: &'a SqlitePool,
    pub dirs: &'a Dirs,
    pub device: &'a DeviceId,
}

impl WriteContext<'_> {
    pub fn attachments(&self) -> &Path {
        &self.dirs.attachments
    }
}
