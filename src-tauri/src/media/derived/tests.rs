use super::build::{encode_jpeg, encode_webp, is_animated, with_icc_profile};
use super::*;
use crate::storage_paths::attachment_relpath;
use image::{DynamicImage, ImageDecoder, ImageEncoder, Rgb, RgbImage, Rgba, RgbaImage};
use std::io::Cursor;

fn icc_profile() -> Vec<u8> {
    let mut profile = vec![0u8; 132];
    profile[16..20].copy_from_slice(b"RGB ");
    profile[36..40].copy_from_slice(b"acsp");
    profile[131] = 7;
    profile
}

fn gradient(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
    })
}

fn jpeg(image: &RgbImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
        .unwrap();
    bytes
}

fn png_with_profile(image: &RgbImage, profile: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = image::codecs::png::PngEncoder::new(&mut bytes);
    encoder.set_icc_profile(profile.to_vec()).unwrap();
    encoder
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    bytes
}

struct Stored {
    _dir: tempfile::TempDir,
    source: Source,
}

fn stored(bytes: &[u8], mime_type: &str, long_edge: Option<u32>) -> Stored {
    let dir = tempfile::tempdir().unwrap();
    let hash = crate::commands::ingest::compute_hash(bytes);
    let original = dir.path().join(attachment_relpath(&hash, mime_type));
    fs::create_dir_all(original.parent().unwrap()).unwrap();
    fs::write(&original, bytes).unwrap();
    Stored {
        source: Source {
            root: dir.path().to_path_buf(),
            hash,
            mime_type: mime_type.to_string(),
            original,
            long_edge,
        },
        _dir: dir,
    }
}

fn plain() -> bool {
    true
}

fn copies(source: &Source) -> Vec<(u32, u32, u32, String)> {
    source
        .manifest()
        .map(|manifest| {
            manifest
                .copies
                .into_iter()
                .map(|copy| (copy.edge, copy.width, copy.height, copy.extension))
                .collect()
        })
        .unwrap_or_default()
}

fn copy_of(picked: Pick) -> std::path::PathBuf {
    match picked {
        Pick::Copy(path) => path,
        other => panic!("expected a copy, got {other:?}"),
    }
}

fn edge_of(path: &Path) -> u32 {
    let name = path.file_stem().unwrap().to_str().unwrap();
    name.rsplit('_').next().unwrap().parse().unwrap()
}

#[test]
fn a_request_names_the_box_in_device_pixels() {
    assert_eq!(
        Want::from_query("fit=cover&w=800&h=600"),
        Some(Want {
            fit: Fit::Cover,
            width: 800,
            height: 600
        })
    );
    assert_eq!(
        Want::from_query("w=2940&fit=contain&h=1912").map(|want| want.fit),
        Some(Fit::Contain)
    );
    assert_eq!(Want::from_query("fit=cover"), None);
    assert_eq!(Want::from_query("fit=stretch&w=10"), None);
    assert_eq!(Want::from_query("w=10&h=10"), None);
    assert_eq!(Want::from_query("fit=cover&w=ten"), None);
    assert_eq!(
        Want::from_query("fit=cover&w=99999").map(|want| want.width),
        Some(16_384)
    );
}

#[test]
fn cover_needs_both_sides_and_contain_either() {
    let cover = Want::from_query("fit=cover&w=800&h=600").unwrap();
    assert!(cover.met_by(800, 600));
    assert!(!cover.met_by(1600, 599));
    let contain = Want::from_query("fit=contain&w=2900&h=1900").unwrap();
    assert!(contain.met_by(2900, 1000));
    assert!(contain.met_by(1200, 1900));
    assert!(!contain.met_by(2899, 1899));
    let width_only = Want::from_query("fit=cover&w=1400").unwrap();
    assert!(width_only.met_by(1400, 1));
}

#[test]
fn copies_are_made_only_below_the_original_size() {
    assert_eq!(edges_below(4032, &EDGES), vec![400, 800, 1600, 3200]);
    assert_eq!(edges_below(3500, &EDGES), vec![400, 800, 1600]);
    assert_eq!(edges_below(420, &EDGES), Vec::<u32>::new());
    assert!(may_derive("image/jpeg") && may_derive("image/png"));
    assert!(!may_derive("image/gif") && !may_derive("image/svg+xml"));
    assert!(!may_derive("video/mp4"));
}

#[test]
fn every_cache_path_of_a_hash_is_listed_for_removal() {
    let hash = "ab".repeat(32);
    let paths = cache_relpaths(&hash);
    assert!(paths.contains(&crate::storage_paths::display_relpath(&hash)));
    assert!(paths.contains(&format!("derived/ab/ab/{hash}_3200.jpg")));
    assert!(paths.contains(&format!("derived/ab/ab/{hash}_3200.webp")));
    assert!(paths.contains(&format!("derived/ab/ab/{hash}_5120.jpg")));
    assert!(paths.contains(&format!("derived/ab/ab/{hash}_done")));
}

#[test]
fn an_icc_profile_survives_in_the_webp() {
    let profile = icc_profile();
    let image = DynamicImage::ImageRgb8(gradient(64, 48));
    let bytes = encode_webp(&image, Some(&profile)).unwrap();
    let mut decoder = image::codecs::webp::WebPDecoder::new(Cursor::new(&bytes)).unwrap();
    assert_eq!(decoder.icc_profile().unwrap(), Some(profile.clone()));
    assert_eq!(decoder.dimensions(), (64, 48));
    let jpeg = encode_jpeg(&image, Some(&profile)).unwrap();
    let mut decoder = image::codecs::jpeg::JpegDecoder::new(Cursor::new(&jpeg)).unwrap();
    assert_eq!(decoder.icc_profile().unwrap(), Some(profile));
    assert_eq!(decoder.dimensions(), (64, 48));
}

#[test]
fn transparency_is_kept_and_an_odd_profile_is_padded() {
    let rgba = RgbaImage::from_fn(33, 17, |x, _| {
        Rgba([200, 30, 30, if x < 10 { 0 } else { 255 }])
    });
    let bytes = encode_webp(&DynamicImage::ImageRgba8(rgba), None).unwrap();
    let mut odd = icc_profile();
    odd.push(1);
    let tagged = with_icc_profile(&bytes, &odd, 33, 17).unwrap();
    let decoded = image::load_from_memory(&tagged).unwrap().into_rgba8();
    assert_eq!(decoded.dimensions(), (33, 17));
    assert_eq!(decoded.get_pixel(0, 0).0[3], 0);
    assert_eq!(decoded.get_pixel(20, 0).0[3], 255);
}

#[test]
fn animated_pictures_are_recognised() {
    let mut apng = b"\x89PNG\r\n\x1a\n".to_vec();
    apng.extend_from_slice(&[0, 0, 0, 13]);
    apng.extend_from_slice(b"IHDR");
    apng.extend_from_slice(&[0; 17]);
    apng.extend_from_slice(&[0, 0, 0, 8]);
    apng.extend_from_slice(b"acTL");
    assert!(is_animated(&apng));
    let still = png_with_profile(&gradient(4, 4), &icc_profile());
    assert!(!is_animated(&still));
    let mut animated_webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
    animated_webp.extend_from_slice(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert!(is_animated(&animated_webp));
}

#[test]
fn a_card_never_waits_for_copies_that_are_not_built() {
    let stored = stored(&jpeg(&gradient(2000, 1000)), "image/jpeg", Some(2000));
    let want = Want::from_query("fit=cover&w=600&h=300").unwrap();

    let picked = pick(&stored.source, &want, &|| panic!("a card builds nothing"));

    assert_eq!(picked, Pick::NotYet);
    assert!(files_of(&stored.source.root, &stored.source.hash).is_empty());
    assert!(!stored.source.is_settled());
}

#[test]
fn a_card_with_no_thumbnail_to_show_gets_a_built_copy() {
    let stored = stored(&jpeg(&gradient(2000, 1000)), "image/jpeg", Some(2000));
    let want = Want::from_query("fit=cover&w=600&h=300").unwrap();

    let picked = copy_of(pick_built(&stored.source, &want, &plain));

    assert_eq!(edge_of(&picked), 800);
    assert!(stored.source.is_settled());
}

#[test]
fn the_image_page_builds_the_copies_before_it_answers() {
    let stored = stored(&jpeg(&gradient(2000, 1000)), "image/jpeg", Some(2000));
    let want = Want::from_query("fit=contain&w=1400&h=900").unwrap();

    let picked = copy_of(pick(&stored.source, &want, &plain));

    assert_eq!(edge_of(&picked), 1600);
    assert!(stored.source.is_settled());
}

#[test]
fn a_card_gets_the_smallest_copy_that_covers_it() {
    let stored = stored(&jpeg(&gradient(2000, 1000)), "image/jpeg", Some(2000));
    let want = Want::from_query("fit=cover&w=600&h=300").unwrap();
    settle(&stored.source, &plain).unwrap();

    let picked = copy_of(pick(&stored.source, &want, &plain));

    assert_eq!(edge_of(&picked), 800);
    let jpg = || "jpg".to_string();
    assert_eq!(
        copies(&stored.source),
        vec![
            (400, 400, 200, jpg()),
            (800, 800, 400, jpg()),
            (1600, 1600, 800, jpg())
        ]
    );
    assert!(picked.is_file());
}

#[test]
fn a_card_of_a_very_tall_picture_gets_the_largest_copy_not_the_original() {
    let stored = stored(&jpeg(&gradient(400, 6000)), "image/jpeg", Some(6000));
    let want = Want::from_query("fit=cover&w=600&h=800").unwrap();

    let picked = copy_of(pick_built(&stored.source, &want, &plain));

    assert_eq!(edge_of(&picked), 3200);
    assert!(!copies(&stored.source)
        .iter()
        .any(|copy| copy.0 == LARGE_EDGE));
}

#[test]
fn a_box_larger_than_every_copy_keeps_the_original() {
    let stored = stored(&jpeg(&gradient(2000, 1000)), "image/jpeg", Some(2000));
    let want = Want::from_query("fit=contain&w=1800&h=1200").unwrap();
    assert_eq!(pick(&stored.source, &want, &plain), Pick::Original);
}

#[test]
fn a_small_image_gets_no_copies() {
    let stored = stored(&jpeg(&gradient(420, 300)), "image/jpeg", Some(420));
    let want = Want::from_query("fit=cover&w=200&h=200").unwrap();
    assert_eq!(pick(&stored.source, &want, &plain), Pick::Original);
    assert!(copies(&stored.source).is_empty());
}

#[test]
fn the_profile_of_the_original_reaches_its_copies() {
    let profile = icc_profile();
    let stored = stored(
        &png_with_profile(&gradient(1000, 1500), &profile),
        "image/png",
        None,
    );
    let want = Want::from_query("fit=cover&w=300&h=400").unwrap();
    settle(&stored.source, &plain).unwrap();

    let picked = copy_of(pick(&stored.source, &want, &plain));

    let bytes = fs::read(&picked).unwrap();
    let mut decoder = image::codecs::jpeg::JpegDecoder::new(Cursor::new(&bytes)).unwrap();
    assert_eq!(decoder.icc_profile().unwrap(), Some(profile));
    assert_eq!(decoder.dimensions(), (533, 800));
}

#[test]
fn nothing_is_written_once_the_image_is_no_longer_plain() {
    let stored = stored(&jpeg(&gradient(1200, 900)), "image/jpeg", Some(1200));
    let want = Want::from_query("fit=contain&w=300&h=200").unwrap();
    assert_eq!(pick(&stored.source, &want, &|| false), Pick::Original);
    assert!(copies(&stored.source).is_empty());
}

#[test]
fn an_undecodable_file_is_remembered_and_served_as_is() {
    let stored = stored(b"not really a jpeg", "image/jpeg", Some(3000));
    let want = Want::from_query("fit=contain&w=300&h=200").unwrap();
    assert_eq!(pick(&stored.source, &want, &plain), Pick::Original);
    assert!(stored.source.is_settled());
    assert_eq!(pick(&stored.source, &want, &plain), Pick::Original);
}

#[test]
fn settling_builds_the_background_set_once() {
    let stored = stored(&jpeg(&gradient(1800, 1200)), "image/jpeg", Some(1800));
    settle(&stored.source, &plain).unwrap();
    let edges: Vec<u32> = copies(&stored.source).iter().map(|copy| copy.0).collect();
    assert_eq!(edges, vec![400, 800, 1600]);
    settle(&stored.source, &|| panic!("a settled image is not rebuilt")).unwrap();
}

#[test]
fn a_transparent_picture_gets_webp_copies_that_keep_it() {
    let rgba = RgbaImage::from_fn(1200, 600, |x, _| {
        Rgba([20, 120, 200, if x < 300 { 0 } else { 255 }])
    });
    let mut bytes = Vec::new();
    DynamicImage::ImageRgba8(rgba)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    let stored = stored(&bytes, "image/png", Some(1200));
    let want = Want::from_query("fit=cover&w=300&h=100").unwrap();
    settle(&stored.source, &plain).unwrap();

    let picked = copy_of(pick(&stored.source, &want, &plain));

    assert_eq!(picked.extension().unwrap(), "webp");
    let decoded = image::open(&picked).unwrap().into_rgba8();
    assert_eq!(decoded.dimensions(), (400, 200));
    assert_eq!(decoded.get_pixel(10, 100).0[3], 0);
    assert_eq!(decoded.get_pixel(390, 100).0[3], 255);
}

#[test]
fn a_large_copy_is_added_only_when_a_window_asks_for_one() {
    let stored = stored(&jpeg(&gradient(6000, 2000)), "image/jpeg", Some(6000));
    let fit = Want::from_query("fit=contain&w=3000&h=1000").unwrap();
    assert_eq!(edge_of(&copy_of(pick(&stored.source, &fit, &plain))), 3200);
    assert!(!copies(&stored.source)
        .iter()
        .any(|copy| copy.0 == LARGE_EDGE));

    let wide = Want::from_query("fit=contain&w=5000&h=1600").unwrap();
    assert_eq!(
        edge_of(&copy_of(pick(&stored.source, &wide, &plain))),
        LARGE_EDGE
    );
    let edges: Vec<u32> = copies(&stored.source).iter().map(|copy| copy.0).collect();
    assert_eq!(edges, vec![400, 800, 1600, 3200, LARGE_EDGE]);
}

fn files_of(root: &Path, hash: &str) -> Vec<String> {
    let mut found = Vec::new();
    for folder in ["derived", "display"] {
        for entry in walk(&root.join(folder)) {
            let name = entry.file_name().unwrap().to_string_lossy().into_owned();
            if name.starts_with(hash) {
                found.push(name);
            }
        }
    }
    found
}

fn walk(path: &Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    entries
        .flatten()
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                walk(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

#[test]
fn a_protection_during_the_build_leaves_no_copy_behind() {
    let stored = stored(&jpeg(&gradient(1800, 1200)), "image/jpeg", Some(1800));
    let asked = std::cell::Cell::new(0);
    let plain_until_the_end = || {
        asked.set(asked.get() + 1);
        asked.get() < 3
    };
    assert!(settle(&stored.source, &plain_until_the_end).is_err());
    assert_eq!(asked.get(), 3);
    assert!(files_of(&stored.source.root, &stored.source.hash).is_empty());
}

#[test]
fn discarding_a_hash_removes_its_copies_temporaries_and_display_copy_only() {
    let first = stored(&jpeg(&gradient(1800, 1200)), "image/jpeg", Some(1800));
    settle(&first.source, &plain).unwrap();
    let root = &first.source.root;
    let hash = &first.source.hash;
    let other = "ab".repeat(32);
    for relpath in [
        crate::storage_paths::display_relpath(hash),
        format!(
            "{}.0123.tmp",
            crate::storage_paths::derived_relpath(hash, 800, "jpg")
        ),
        crate::storage_paths::derived_relpath(&other, 800, "jpg"),
    ] {
        let path = root.join(relpath);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }
    assert!(files_of(root, hash).len() >= 5);

    super::discard(root, hash);

    assert!(files_of(root, hash).is_empty());
    assert_eq!(files_of(root, &other).len(), 1);
}

#[test]
fn the_background_never_waits_for_a_window_build_slot_for_an_ordinary_original() {
    let stored = stored(&jpeg(&gradient(1800, 1200)), "image/jpeg", Some(1800));
    let source = stored.source.clone();
    let _windows = super::build::acquire(super::build::CAPACITY);
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        done.send(settle(&source, &plain)).unwrap();
    });
    let built = finished.recv_timeout(std::time::Duration::from_secs(30));
    assert!(matches!(built, Ok(Ok(()))));
    assert!(stored.source.is_settled());
}

fn job(hash: &str) -> Job {
    sized_job(hash, 4000)
}

fn sized_job(hash: &str, long_edge: u32) -> Job {
    Job {
        hash: hash.to_string(),
        mime_type: "image/jpeg".to_string(),
        long_edge: Some(long_edge),
    }
}

#[test]
fn images_asked_for_come_before_the_walk_newest_first() {
    let mut queue = super::worker::Queue::default();
    queue.walk(vec![job("walk-1"), job("walk-2")]);
    queue.ask(job("seen-1"));
    queue.ask(job("seen-2"));
    queue.ask(job("seen-1"));

    let order: Vec<String> = std::iter::from_fn(|| queue.next())
        .map(|job| job.hash)
        .collect();

    assert_eq!(order, ["seen-1", "seen-2", "walk-1", "walk-2"]);
}

#[test]
fn the_heaviest_originals_come_before_any_ask() {
    let mut queue = super::worker::Queue::default();
    queue.ask(job("seen"));
    queue.walk(vec![
        sized_job("huge", 38_204),
        sized_job("big", 12_000),
        job("walk"),
    ]);

    let order: Vec<String> = std::iter::from_fn(|| queue.next())
        .map(|job| job.hash)
        .collect();

    assert_eq!(order, ["huge", "big", "seen", "walk"]);
}

#[test]
fn stored_images_are_never_dropped_and_come_after_the_asks() {
    let mut queue = super::worker::Queue::default();
    queue.walk(vec![job("walk")]);
    for index in 0..super::worker::ASKED_LIMIT + 10 {
        queue.store(job(&format!("stored-{index}")));
    }
    queue.store(sized_job("stored-huge", 20_000));
    queue.ask(job("seen"));

    let order: Vec<String> = std::iter::from_fn(|| queue.next())
        .map(|job| job.hash)
        .collect();

    assert_eq!(order.len(), super::worker::ASKED_LIMIT + 13);
    assert_eq!(order[..3], ["stored-huge", "seen", "stored-0"]);
    assert_eq!(order.last().map(String::as_str), Some("walk"));
}

#[test]
fn a_large_original_never_builds_beside_another_but_an_ordinary_one_may() {
    use super::build::{fits, takes_slots, Priority, LARGE_WEIGHT};
    assert!(!takes_slots(Priority::Background, 1));
    assert!(takes_slots(Priority::Background, LARGE_WEIGHT));
    assert!(takes_slots(Priority::Foreground, 1));
    assert!(fits(LARGE_WEIGHT, 1));
    assert!(!fits(LARGE_WEIGHT, LARGE_WEIGHT));
}

#[test]
fn an_ordinary_window_build_does_not_wait_behind_a_large_one() {
    let stored = stored(&jpeg(&gradient(1800, 1200)), "image/jpeg", Some(1800));
    let source = stored.source.clone();
    let _large = super::build::acquire(super::build::LARGE_WEIGHT);
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let want = Want::from_query("fit=contain&w=1400&h=900").unwrap();
        done.send(pick(&source, &want, &plain)).unwrap();
    });
    let picked = finished.recv_timeout(std::time::Duration::from_secs(30));
    assert_eq!(edge_of(&copy_of(picked.unwrap())), 1600);
}

#[test]
fn only_the_latest_asks_are_kept_ahead_of_the_walk() {
    let mut queue = super::worker::Queue::default();
    for index in 0..super::worker::ASKED_LIMIT + 10 {
        queue.ask(job(&format!("seen-{index}")));
    }
    let asked = std::iter::from_fn(|| queue.next()).count();
    assert_eq!(asked, super::worker::ASKED_LIMIT);
}

#[test]
fn a_build_waits_until_no_file_was_asked_for_a_moment() {
    use super::worker::{quiet_left, QUIET};
    assert_eq!(quiet_left(1_000, 1_000), QUIET);
    assert_eq!(
        quiet_left(1_000, 1_100),
        QUIET - std::time::Duration::from_millis(100)
    );
    assert!(quiet_left(1_000, 1_000 + QUIET.as_millis() as u64).is_zero());
    assert_eq!(quiet_left(2_000, 1_000), QUIET);
}

#[tokio::test]
async fn the_walk_starts_with_the_largest_plain_images() {
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::testing::migrated_pool(&dir.path().join("test.db")).await;
    for (id, width, height, created_at) in [
        ("small-new", 1200, 900, 3),
        ("huge-old", 30000, 20000, 1),
        ("tiny", 300, 200, 4),
        ("large", 8000, 6000, 2),
    ] {
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, width, height,
                storage_relpath, created_at) VALUES ($1, $1, 'image/jpeg', 1, $2, $3, $1, $4)",
        )
        .bind(id)
        .bind(width)
        .bind(height)
        .bind(created_at)
        .execute(&pool)
        .await
        .unwrap();
    }

    let jobs = super::worker::backfill_jobs(&pool).await.unwrap();

    let hashes: Vec<&str> = jobs.iter().map(|job| job.hash.as_str()).collect();
    assert_eq!(hashes, ["huge-old", "large", "small-new"]);
}
