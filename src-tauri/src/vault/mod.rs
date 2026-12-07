mod blob;
mod chunk_cipher;
mod conflict_seal;
mod descriptor;
mod error;
mod gc;
mod header;
mod ids;
mod kdf;
mod keys;
mod object;
mod object_range;
mod padding;
pub mod private_membership;
pub(crate) mod profile;
mod store;
#[cfg(test)]
mod tests;

pub use blob::{
    inspect_blob, open_memory, seal_memory, OuterHeader, SealedBlob, SealedMemory, BLOB_FORMAT,
    MAX_BLOB_LEN, OUTER_HEADER_LEN,
};
pub use conflict_seal::{open_conflict_record, seal_conflict_record};
pub use descriptor::{SpaceKeyDescriptor, DESCRIPTOR_LEN};
pub use error::VaultError;
pub use gc::{GcList, GcSigner, MAX_GC_BLOB_IDS};
pub use header::{ObjectRef, ObjectRole, SealedHeaderV1, HEADER_FORMAT, MAX_OBJECT_REFS};
pub use ids::{BlobId, ObjectId, SpaceId};
pub use kdf::KdfParams;
pub use keys::{SpaceKey, UnlockedSpace};
pub use object::{
    ciphertext_len_for, inspect_object_header, open_object, open_object_bytes, seal_object,
    seal_object_bytes, ObjectDigest, ObjectHeader, CHUNK_PLAIN_LEN, MAX_OBJECT_PLAINTEXT,
    OBJECT_FORMAT, OBJECT_HEADER_LEN,
};
pub use object_range::{open_object_range, ObjectRange};
pub use padding::{is_bucket, padded_len, BUCKET_CAP, CHUNK_BUCKET, MIN_BUCKET};
pub use profile::{open_profile, seal_profile, SealedProfile, PROFILE_FORMAT};
pub use store::{
    apply_signed_gc_list, blob_ids, get_blob, get_descriptor, object_manifest, put_blob,
    put_descriptor, put_object_manifest, replace_descriptor_after_rewrap, ObjectManifestEntry,
    Stored,
};
