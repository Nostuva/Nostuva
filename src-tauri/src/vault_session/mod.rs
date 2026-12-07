mod error;
mod http_media;
mod index;
mod load_sealed;
mod media;
mod projection;
mod protocol;
mod session;
mod text;
mod unlock;
mod view;

#[cfg(test)]
mod tests;

pub use error::{SessionError, SessionResult};
pub use http_media::MediaServer;
pub(crate) use http_media::{
    media_reply, plain, preflight, read_request, write_reply, write_reply_while, Reply, Request,
    LOOPBACK,
};
pub(crate) use load_sealed::project_space;
pub use load_sealed::{latest_profile, load_sealed, project_single_head, thumbnail_of};
pub use projection::{Lineage, MediaTable, ProjectedMemory, Projection};
pub use protocol::respond as respond_to_media_request;
pub use session::{Session, SessionEpoch, Sessions, SESSIONS};
pub use unlock::{
    retired_key, retired_with_password, unlock_key_only, unlock_space, unlock_with_password,
};
pub use view::{
    card_view, detail_view, space_view, summary, trashed_views, MemoryCardView, MemoryDetailView,
    SearchHitView, SessionSummary, SpaceView, TrashedMemoryView,
};

#[cfg(test)]
pub(crate) use media::slice_in_memory;
pub(crate) use media::MediaContext;
pub(crate) use text::plain_text_of_body;

#[cfg(test)]
pub use media::{Delivery, MAX_RANGE_BYTES};

pub(crate) use index::matchable_fingerprint;
