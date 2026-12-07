use sqlx::SqliteConnection;

use super::fixture::*;
use crate::identity::keys::{derive_device_keypair, derive_master_keypair, sign_device_cert};
use crate::vault::{
    apply_signed_gc_list, blob_ids, get_blob, get_descriptor, object_manifest, put_blob,
    put_descriptor, put_object_manifest, replace_descriptor_after_rewrap, seal_memory,
    seal_object_bytes, BlobId, GcList, GcSigner, ObjectId, ObjectRole, SpaceKeyDescriptor, Stored,
    VaultError,
};

struct Library {
    _dir: tempfile::TempDir,
    pool: sqlx::SqlitePool,
}

impl Library {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::testing::migrated_pool(&dir.path().join("library.db")).await;
        Self { _dir: dir, pool }
    }

    async fn conn(&self) -> sqlx::pool::PoolConnection<sqlx::Sqlite> {
        self.pool.acquire().await.unwrap()
    }

    fn db_bytes(&self) -> Vec<u8> {
        std::fs::read(self._dir.path().join("library.db")).unwrap()
    }
}

async fn with_space(
    conn: &mut SqliteConnection,
) -> (SpaceKeyDescriptor, crate::vault::UnlockedSpace) {
    let (descriptor, unlocked) = SpaceKeyDescriptor::create(PASSWORD, cheap_kdf()).unwrap();
    put_descriptor(conn, &descriptor).await.unwrap();
    (descriptor, unlocked)
}

fn run<F: std::future::Future>(future: F) -> F::Output {
    tauri::async_runtime::block_on(future)
}

#[test]
fn a_descriptor_is_stored_once_and_read_back_verbatim() {
    run(async {
        let library = Library::new().await;
        let mut conn = library.conn().await;
        let (descriptor, _) = SpaceKeyDescriptor::create(PASSWORD, cheap_kdf()).unwrap();
        assert_eq!(
            put_descriptor(&mut conn, &descriptor).await.unwrap(),
            Stored::New
        );
        assert_eq!(
            put_descriptor(&mut conn, &descriptor).await.unwrap(),
            Stored::AlreadyHeld
        );
        let read = get_descriptor(&mut conn, descriptor.space_id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(read.encode(), descriptor.encode());
        read.unlock(PASSWORD).unwrap();
    });
}

#[test]
fn a_different_descriptor_for_a_known_space_is_never_accepted_from_a_peer() {
    run(async {
        let library = Library::new().await;
        let mut conn = library.conn().await;
        let (descriptor, unlocked) = with_space(&mut conn).await;
        let forged = descriptor
            .rewrap(&unlocked, "attacker chosen", cheap_kdf())
            .unwrap();
        assert!(matches!(
            put_descriptor(&mut conn, &forged).await,
            Err(VaultError::DescriptorMismatch)
        ));
        let held = get_descriptor(&mut conn, descriptor.space_id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(held.encode(), descriptor.encode());
    });
}

#[test]
fn a_local_password_change_replaces_the_descriptor_in_place() {
    run(async {
        let library = Library::new().await;
        let mut conn = library.conn().await;
        let (descriptor, unlocked) = with_space(&mut conn).await;
        let rewrapped = descriptor
            .rewrap(&unlocked, "new password", cheap_kdf())
            .unwrap();
        replace_descriptor_after_rewrap(&mut conn, &rewrapped)
            .await
            .unwrap();
        let held = get_descriptor(&mut conn, descriptor.space_id())
            .await
            .unwrap()
            .unwrap();
        assert!(held.unlock("new password").is_ok());
        let (stranger, _) = SpaceKeyDescriptor::create(PASSWORD, cheap_kdf()).unwrap();
        assert!(matches!(
            replace_descriptor_after_rewrap(&mut conn, &stranger).await,
            Err(VaultError::UnknownSpace)
        ));
    });
}

#[test]
fn blobs_need_their_descriptor_first_and_round_trip_untouched() {
    run(async {
        let library = Library::new().await;
        let mut conn = library.conn().await;
        let (_, unlocked) = SpaceKeyDescriptor::create(PASSWORD, cheap_kdf()).unwrap();
        let sealed = seal_memory(&unlocked, &sentinel_memory()).unwrap();
        assert!(matches!(
            put_blob(&mut conn, &sealed.bytes).await,
            Err(VaultError::UnknownSpace)
        ));

        let (descriptor, unlocked) = with_space(&mut conn).await;
        let sealed = seal_memory(&unlocked, &sentinel_memory()).unwrap();
        assert_eq!(
            put_blob(&mut conn, &sealed.bytes).await.unwrap(),
            Stored::New
        );
        assert_eq!(
            put_blob(&mut conn, &sealed.bytes).await.unwrap(),
            Stored::AlreadyHeld
        );
        assert_eq!(
            get_blob(&mut conn, sealed.blob_id).await.unwrap().unwrap(),
            sealed.bytes
        );
        assert_eq!(
            blob_ids(&mut conn, descriptor.space_id()).await.unwrap(),
            vec![sealed.blob_id]
        );
    });
}

#[test]
fn a_blob_id_cannot_be_reused_for_different_bytes() {
    run(async {
        let library = Library::new().await;
        let mut conn = library.conn().await;
        let (_, unlocked) = with_space(&mut conn).await;
        let sealed = seal_memory(&unlocked, &sentinel_memory()).unwrap();
        put_blob(&mut conn, &sealed.bytes).await.unwrap();
        let mut altered = sealed.bytes.clone();
        let last = altered.len() - 1;
        altered[last] ^= 1;
        assert!(matches!(
            put_blob(&mut conn, &altered).await,
            Err(VaultError::BlobConflict)
        ));
    });
}

#[test]
fn malformed_blobs_are_refused_without_a_key() {
    run(async {
        let library = Library::new().await;
        let mut conn = library.conn().await;
        let (_, unlocked) = with_space(&mut conn).await;
        let sealed = seal_memory(&unlocked, &sentinel_memory()).unwrap();
        assert!(put_blob(&mut conn, &sealed.bytes[..sealed.bytes.len() - 1])
            .await
            .is_err());
        assert!(put_blob(&mut conn, &[]).await.is_err());
        assert!(blob_ids(&mut conn, unlocked.space_id())
            .await
            .unwrap()
            .is_empty());
    });
}

fn gc_material() -> (
    ed25519_dalek::VerifyingKey,
    Vec<u8>,
    ed25519_dalek::SigningKey,
    u32,
) {
    let seed = b"synthetic store seed";
    let (master_private, master_public) = derive_master_keypair(seed);
    let (device_key, device_public) = derive_device_keypair(seed, 1);
    let cert = sign_device_cert(&master_private, &device_public, 1, 1_760_000_000);
    (master_public, cert, device_key, 1)
}

fn signed_list(
    space: &crate::vault::UnlockedSpace,
    blobs: Vec<BlobId>,
) -> (Vec<u8>, ed25519_dalek::VerifyingKey) {
    let (master_public, cert, device_key, index) = gc_material();
    let mut sorted = blobs;
    sorted.sort();
    let list = GcList {
        space_id: space.space_id(),
        issued_at: 1_760_555_000,
        obsolete_blobs: sorted,
    };
    let signer = GcSigner {
        device_key: &device_key,
        device_index: index,
        cert_created_at: 1_760_000_000,
        device_cert: &cert,
    };
    (list.sign(&signer).unwrap(), master_public)
}

#[test]
fn a_locked_device_deletes_only_what_an_account_signed_list_names() {
    run(async {
        let library = Library::new().await;
        let mut conn = library.conn().await;
        let (descriptor, unlocked) = with_space(&mut conn).await;
        let keep = seal_memory(&unlocked, &sentinel_memory()).unwrap();
        let drop_one = seal_memory(&unlocked, &sentinel_memory()).unwrap();
        let drop_two = seal_memory(&unlocked, &tombstone_memory()).unwrap();
        for blob in [&keep, &drop_one, &drop_two] {
            put_blob(&mut conn, &blob.bytes).await.unwrap();
        }
        let unknown = BlobId::random();
        let (signed, account_key) =
            signed_list(&unlocked, vec![drop_one.blob_id, drop_two.blob_id, unknown]);
        assert_eq!(
            apply_signed_gc_list(&mut conn, &signed, &account_key)
                .await
                .unwrap(),
            2
        );
        assert_eq!(
            blob_ids(&mut conn, descriptor.space_id()).await.unwrap(),
            vec![keep.blob_id]
        );
    });
}

#[test]
fn lists_from_another_account_or_with_altered_ids_delete_nothing() {
    run(async {
        let library = Library::new().await;
        let mut conn = library.conn().await;
        let (descriptor, unlocked) = with_space(&mut conn).await;
        let victim = seal_memory(&unlocked, &sentinel_memory()).unwrap();
        put_blob(&mut conn, &victim.bytes).await.unwrap();

        let (signed, _) = signed_list(&unlocked, vec![victim.blob_id]);
        let (_, other_account) = derive_master_keypair(b"another account");
        assert!(apply_signed_gc_list(&mut conn, &signed, &other_account)
            .await
            .is_err());

        let (_, account_key) = signed_list(&unlocked, vec![victim.blob_id]);
        let mut altered = signed.clone();
        altered[40] ^= 1;
        assert!(apply_signed_gc_list(&mut conn, &altered, &account_key)
            .await
            .is_err());
        assert_eq!(
            blob_ids(&mut conn, descriptor.space_id())
                .await
                .unwrap()
                .len(),
            1
        );
    });
}

#[test]
fn a_list_for_one_space_cannot_remove_the_blobs_of_another() {
    run(async {
        let library = Library::new().await;
        let mut conn = library.conn().await;
        let (first, first_space) = with_space(&mut conn).await;
        let (_, second_space) = with_space(&mut conn).await;
        let blob = seal_memory(&first_space, &sentinel_memory()).unwrap();
        put_blob(&mut conn, &blob.bytes).await.unwrap();
        let (signed, account_key) = signed_list(&second_space, vec![blob.blob_id]);
        assert_eq!(
            apply_signed_gc_list(&mut conn, &signed, &account_key)
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            blob_ids(&mut conn, first.space_id()).await.unwrap().len(),
            1
        );
    });
}

#[test]
fn the_object_manifest_keeps_only_opaque_ids_lengths_and_digests() {
    run(async {
        let library = Library::new().await;
        let mut conn = library.conn().await;
        let (descriptor, unlocked) = with_space(&mut conn).await;
        let object_id = ObjectId::random();
        let (bytes, digest) =
            seal_object_bytes(&unlocked, object_id, ObjectRole::Original, &pattern(3000)).unwrap();
        assert_eq!(
            put_object_manifest(&mut conn, &bytes[..65], &digest)
                .await
                .unwrap(),
            Stored::New
        );
        assert_eq!(
            put_object_manifest(&mut conn, &bytes[..65], &digest)
                .await
                .unwrap(),
            Stored::AlreadyHeld
        );
        let manifest = object_manifest(&mut conn, descriptor.space_id())
            .await
            .unwrap();
        assert_eq!(manifest.len(), 1);
        assert_eq!(manifest[0].object_id, object_id);
        assert_eq!(manifest[0].ciphertext_len, bytes.len() as u64);
        assert_eq!(
            manifest[0].ciphertext_sha256,
            digest.ciphertext_sha256_hex()
        );
    });
}

#[test]
fn the_database_file_never_holds_memory_ids_timestamps_or_sentinel_text() {
    run(async {
        let library = Library::new().await;
        {
            let mut conn = library.conn().await;
            let (_, unlocked) = with_space(&mut conn).await;
            for _ in 0..3 {
                let sealed = seal_memory(&unlocked, &sentinel_memory()).unwrap();
                put_blob(&mut conn, &sealed.bytes).await.unwrap();
            }
            sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                .execute(&mut *conn)
                .await
                .unwrap();
        }
        let file = library.db_bytes();
        for needle in [SENTINEL, MEMORY_ID, VERSION_ID, DEVICE] {
            assert!(!contains(&file, needle.as_bytes()), "{needle}");
        }
        for needle in [
            VERSION_CREATED_AT.to_string(),
            MEMORY_UPDATED_AT.to_string(),
        ] {
            assert!(!contains(&file, needle.as_bytes()));
        }
    });
}
