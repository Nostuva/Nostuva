use sqlx::SqliteConnection;

use super::error::VersionError;
use super::model::{VersionBundle, VersionHeader};
use super::store;
use crate::aggregate::{Package, TagDescriptorV1};
use crate::sync::capture::ResourceKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spelling {
    Local,
    Remote,
}

pub(super) async fn winning_spelling(
    conn: &mut SqliteConnection,
    head: &VersionHeader,
    incoming: &VersionBundle,
) -> Result<Option<Spelling>, VersionError> {
    if incoming.header.resource.kind != ResourceKind::Tag {
        return Ok(None);
    }
    let Some(remote_bytes) = &incoming.payload else {
        return Ok(None);
    };
    let Some(local_bytes) = store::load_payload(conn, &head.version_id).await? else {
        return Ok(None);
    };
    let (Ok(local), Ok(remote)) = (
        TagDescriptorV1::decode(&local_bytes),
        TagDescriptorV1::decode(remote_bytes),
    ) else {
        return Ok(None);
    };
    if !differ_only_in_spelling(&local, &remote) {
        return Ok(None);
    }
    Ok(Some(if preference(&local) <= preference(&remote) {
        Spelling::Local
    } else {
        Spelling::Remote
    }))
}

fn differ_only_in_spelling(local: &TagDescriptorV1, remote: &TagDescriptorV1) -> bool {
    let respelled = TagDescriptorV1 {
        tag_name: remote.tag_name.clone(),
        ..local.clone()
    };
    respelled == *remote
}

fn preference(descriptor: &TagDescriptorV1) -> (bool, &[u8]) {
    (
        descriptor.tag_name == descriptor.tag_key,
        descriptor.tag_name.as_bytes(),
    )
}
