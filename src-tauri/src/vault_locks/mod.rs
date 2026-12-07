#[cfg(test)]
pub use hold::simulate_legacy_hold;

mod guard;
mod hold;
mod placeholder;
mod reconcile;
mod route;

#[cfg(test)]
mod tests;

pub use guard::{
    attachment_lock, ensure_attachment_open, ensure_memory_open, has_plain_reference, hash_lock,
    is_sealed_resource, memory_lock, memory_shows_held_sql, open_session_for, Lock, LOCKED_MESSAGE,
};
pub use hold::{
    drop_hold, files_held_by, forget_scheduled_scrub, is_held_by_any_vault,
    release_held_attachments, remember_sealed, repoint_holds, HeldFile,
};
pub use placeholder::{sealed_placeholder, SEALED_PLACEHOLDER_MIME};
pub use reconcile::{
    memories_touching_vault, repair_plain_files_of_session, repair_present_plain_files,
};
pub use route::{route_attachment, Route};
