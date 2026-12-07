mod borrow;
mod commit;
mod conflict;
mod context;
mod delete_protected;
mod files;
mod garbage;
mod header;
mod library;
mod link_capture;
mod move_between;
mod move_in;
mod move_out;
mod patch;
mod poster;
mod private_membership;
mod profile;
mod remove_protection;
mod restore;
pub(crate) mod restore_journal;
pub use restore_journal::{
    recover_restores, require_supported_platform, restore_pending_for, resume as resume_restore,
    run_open as restore_run_open, Drained, NOT_ON_WINDOWS,
};
mod salvage;
mod save;
mod seal;
mod trash;

#[cfg(test)]
mod tests;

pub use borrow::{find_held_original, BorrowedFile, HeldLookup, HELD_FILE_LOCKED_MESSAGE};
pub use conflict::resolve_protected;
pub use context::WriteContext;
pub use delete_protected::{
    confirmation_of, delete_protected_space, delete_protected_space_observed,
};
#[cfg(test)]
pub use files::sealed_source;
#[cfg(test)]
pub use files::Original;
pub use files::{
    discard_staged_ids, normalized_mime, presealed_file, staged_object_ids, PortableFile,
};
pub use garbage::{collect_garbage, sweep_orphan_objects};
#[cfg(test)]
pub use garbage::{collect_garbage_aged, plan_garbage, Collected, Retention};
pub(crate) use link_capture::{
    apply_link_capture, apply_link_capture_guarded, link_analysis_fingerprint, LinkCaptureContent,
    LinkCaptureReplacement,
};
pub use move_between::{move_between_spaces, move_to_locked_space};
pub use move_in::{move_in_with_key, move_in_with_session};
#[cfg(test)]
pub use move_out::move_out_to_library;
pub use move_out::{move_out_to_space, MoveOutcome};
#[cfg(test)]
pub use patch::TagEdit;
pub use patch::{explicit_among, patch_memory, MemoryPatch, TagPlacement};
pub use poster::attach_poster;
pub use profile::{patch_space_profile, SpaceProfilePatch};
pub use remove_protection::{
    remove_protection, remove_protection_observed, remove_protection_on, RemovedProtection,
};
pub use restore::reconcile_session_holds;
pub use salvage::{
    deleted_survivors, recover_deleted, recover_deleted_observed, salvage_retired,
    settle_pending_links, Salvaged, SurvivorView,
};
pub use save::{create_memory, save_memory, save_pdf_layer, MemoryDraft, WriteOutcome};
#[cfg(debug_assertions)]
pub use trash::age_trash_for_dev;
#[cfg(test)]
pub use trash::purge_expired;
#[cfg(test)]
pub use trash::TRASH_RETENTION_MS;
pub use trash::{delete_trashed, restore_memories, tidy_after_unlock, trash_memories};

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

pub(crate) fn fresh_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

pub use private_membership::{keep_automatic_member, save_automatic_query};

#[cfg(test)]
pub(crate) use move_in::move_in_automatic_observed;

pub(crate) use move_in::move_in_automatic_at;
