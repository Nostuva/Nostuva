use std::fs;

use zeroize::Zeroizing;

use super::{pattern, space};
use crate::testing::png_of;
use crate::vault::{open_object, ObjectRole};
use crate::vault_files;
use crate::vault_stream::{UploadBook, UploadRequest};

fn request(mime: &str, len: usize) -> UploadRequest {
    UploadRequest {
        name: Some("clip.bin".to_string()),
        mime_type: mime.to_string(),
        declared_len: len as u64,
    }
}

fn feed(book: &UploadBook, id: &str, bytes: &[u8], chunk_len: usize) {
    for chunk in bytes.chunks(chunk_len) {
        book.push(id, Zeroizing::new(chunk.to_vec())).unwrap();
    }
}

#[test]
fn a_chunked_upload_seals_to_the_uploads_folder_and_claiming_stages_it() {
    let dir = tempfile::tempdir().unwrap();
    let space = space();
    let plaintext = pattern(700_000);
    let book = UploadBook::default();
    let id = book
        .begin(
            space.clone(),
            dir.path(),
            request("application/octet-stream", plaintext.len()),
        )
        .unwrap();

    feed(&book, &id, &plaintext, 100_000);
    let summary = book.finish(&id).unwrap();
    let finished = book.claim(&id).unwrap();

    assert_eq!(summary.byte_size, plaintext.len() as u64);
    assert_eq!(summary.content_hash, finished.content_hash);
    assert!(!summary.has_thumbnail);
    let object_id = finished.original.object_id.to_hex();
    let staged = vault_files::staged_path(dir.path(), &object_id).unwrap();
    assert!(staged.is_file());
    assert!(!vault_files::upload_path(dir.path(), &object_id)
        .unwrap()
        .exists());
    let mut opened = Vec::new();
    open_object(
        &space,
        finished.original.object_id,
        ObjectRole::Original,
        &mut std::io::BufReader::new(fs::File::open(staged).unwrap()),
        &mut opened,
    )
    .unwrap();
    assert_eq!(opened, plaintext);
    assert_eq!(book.pending(), 0);
}

#[test]
fn an_upload_that_ends_early_is_refused_and_leaves_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let book = UploadBook::default();
    let id = book
        .begin(space(), dir.path(), request("video/mp4", 500_000))
        .unwrap();
    feed(&book, &id, &pattern(200_000), 50_000);

    let outcome = book.finish(&id);

    assert!(outcome.is_err());
    assert!(uploads_folder_is_empty(dir.path()));
}

#[test]
fn bytes_beyond_the_declared_size_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let book = UploadBook::default();
    let id = book
        .begin(space(), dir.path(), request("video/mp4", 1_000))
        .unwrap();

    let outcome = book.push(&id, Zeroizing::new(vec![1u8; 1_001]));

    assert!(outcome.is_err());
    book.cancel(&id);
    assert!(uploads_folder_is_empty(dir.path()));
}

#[test]
fn abandoning_every_upload_removes_receiving_and_finished_files() {
    let dir = tempfile::tempdir().unwrap();
    let book = UploadBook::default();
    let finished = book
        .begin(space(), dir.path(), request("video/mp4", 300_000))
        .unwrap();
    feed(&book, &finished, &pattern(300_000), 64 * 1024);
    book.finish(&finished).unwrap();
    let receiving = book
        .begin(space(), dir.path(), request("video/mp4", 300_000))
        .unwrap();
    feed(&book, &receiving, &pattern(100_000), 64 * 1024);
    assert!(!uploads_folder_is_empty(dir.path()));

    book.abandon_all();

    assert_eq!(book.pending(), 0);
    assert!(uploads_folder_is_empty(dir.path()));
}

#[test]
fn dropping_the_book_abandons_what_is_pending() {
    let dir = tempfile::tempdir().unwrap();
    {
        let book = UploadBook::default();
        let id = book
            .begin(space(), dir.path(), request("video/mp4", 300_000))
            .unwrap();
        feed(&book, &id, &pattern(300_000), 64 * 1024);
        book.finish(&id).unwrap();
    }

    assert!(uploads_folder_is_empty(dir.path()));
}

#[test]
fn an_image_upload_gets_a_sealed_thumbnail_and_its_dimensions() {
    let dir = tempfile::tempdir().unwrap();
    let png = png_of(640, 480);
    let book = UploadBook::default();
    let id = book
        .begin(space(), dir.path(), request("image/png", png.len()))
        .unwrap();

    feed(&book, &id, &png, 32 * 1024);
    let summary = book.finish(&id).unwrap();
    let finished = book.claim(&id).unwrap();

    assert!(summary.has_thumbnail);
    assert_eq!((finished.width, finished.height), (Some(640), Some(480)));
    let thumbnail = finished.thumbnail.unwrap();
    assert!(thumbnail.width <= 640 && thumbnail.height <= 480);
    let staged = vault_files::staged_path(dir.path(), &thumbnail.part.object_id.to_hex()).unwrap();
    assert!(staged.is_file());
}

fn uploads_folder_is_empty(root: &std::path::Path) -> bool {
    let uploads = root.join("vault").join("uploads");
    !uploads.exists() || fs::read_dir(uploads).unwrap().next().is_none()
}
