use std::io::Cursor;

use chrono::{FixedOffset, TimeZone, Utc};
use chrono_tz::America::New_York;

use super::{capture_date_ms, capture_date_ms_in};
use crate::media::location::{self, Treatment};

const PHOTO_FORMATS: [(&str, &str); 6] = [
    ("jpg", "image/jpeg"),
    ("png", "image/png"),
    ("webp", "image/webp"),
    ("tiff", "image/tiff"),
    ("avif", "image/avif"),
    ("heic", "image/heic"),
];

const VIDEO_FORMATS: [(&str, &str); 2] = [("mp4", "video/mp4"), ("mov", "video/quicktime")];

fn fixture(name: &str, extension: &str) -> Vec<u8> {
    let path = format!(
        "{}/fixtures/location/{name}.{extension}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

fn utc_ms(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> i64 {
    Utc.with_ymd_and_hms(year, month, day, hour, minute, second)
        .unwrap()
        .timestamp_millis()
}

fn shot_at_utc() -> i64 {
    utc_ms(2021, 7, 14, 9, 30, 15)
}

fn push_entry(buffer: &mut Vec<u8>, tag: u16, count: usize, value: u32) {
    buffer.extend_from_slice(&tag.to_le_bytes());
    buffer.extend_from_slice(&2u16.to_le_bytes());
    buffer.extend_from_slice(&(count as u32).to_le_bytes());
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn ascii(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn tiff_with(date_time: Option<&str>, exif: &[(u16, &str)]) -> Vec<u8> {
    let main_entries = usize::from(date_time.is_some()) + usize::from(!exif.is_empty());
    let main_size = 2 + main_entries * 12 + 4;
    let exif_size = if exif.is_empty() {
        0
    } else {
        2 + exif.len() * 12 + 4
    };
    let exif_at = 8 + main_size;
    let data_at = exif_at + exif_size;
    let mut data: Vec<u8> = Vec::new();
    let mut place = |text: &str| {
        let bytes = ascii(text);
        let at = data_at + data.len();
        data.extend_from_slice(&bytes);
        (bytes.len(), at as u32)
    };

    let mut main = Vec::new();
    main.extend_from_slice(&(main_entries as u16).to_le_bytes());
    if let Some(text) = date_time {
        let (count, at) = place(text);
        push_entry(&mut main, 0x0132, count, at);
    }
    if !exif.is_empty() {
        main.extend_from_slice(&0x8769u16.to_le_bytes());
        main.extend_from_slice(&4u16.to_le_bytes());
        main.extend_from_slice(&1u32.to_le_bytes());
        main.extend_from_slice(&(exif_at as u32).to_le_bytes());
    }
    main.extend_from_slice(&0u32.to_le_bytes());

    let mut exif_ifd = Vec::new();
    if !exif.is_empty() {
        exif_ifd.extend_from_slice(&(exif.len() as u16).to_le_bytes());
        for (tag, text) in exif {
            let (count, at) = place(text);
            push_entry(&mut exif_ifd, *tag, count, at);
        }
        exif_ifd.extend_from_slice(&0u32.to_le_bytes());
    }

    let mut blob = b"II*\0".to_vec();
    blob.extend_from_slice(&8u32.to_le_bytes());
    blob.extend_from_slice(&main);
    blob.extend_from_slice(&exif_ifd);
    blob.extend_from_slice(&data);
    blob
}

fn mvhd_movie(version: u8, since_1904: u64) -> Vec<u8> {
    let mut mvhd = vec![version, 0, 0, 0];
    if version == 1 {
        mvhd.extend_from_slice(&since_1904.to_be_bytes());
    } else {
        mvhd.extend_from_slice(&(since_1904 as u32).to_be_bytes());
    }
    mvhd.extend_from_slice(&[0; 20]);
    let mvhd_box = boxed(b"mvhd", &mvhd);
    let mut movie = boxed(b"ftyp", b"isom\0\0\0\0isom");
    movie.extend_from_slice(&boxed(b"free", &[0; 8]));
    movie.extend_from_slice(&boxed(b"moov", &mvhd_box));
    movie
}

fn boxed(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut whole = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    whole.extend_from_slice(kind);
    whole.extend_from_slice(payload);
    whole
}

#[test]
fn every_photo_container_gives_the_date_taken() {
    for (extension, mime) in PHOTO_FORMATS {
        assert_eq!(
            capture_date_ms_in(&fixture("date-original", extension), mime, &Utc),
            Some(shot_at_utc()),
            "{extension}"
        );
    }
}

#[test]
fn the_fixtures_carry_the_dates_for_an_independent_reader() {
    for (extension, _) in PHOTO_FORMATS {
        let bytes = fixture("date-original", extension);
        let exif = exif::Reader::new()
            .read_from_container(&mut Cursor::new(&bytes))
            .unwrap_or_else(|error| panic!("{extension}: {error}"));
        let original = exif
            .get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
            .unwrap_or_else(|| panic!("{extension} has no DateTimeOriginal"));
        assert_eq!(
            original.display_value().to_string(),
            "2021-07-14 09:30:15",
            "{extension}"
        );
        let saved = exif
            .get_field(exif::Tag::DateTime, exif::In::PRIMARY)
            .unwrap_or_else(|| panic!("{extension} has no DateTime"));
        assert_eq!(
            saved.display_value().to_string(),
            "2023-01-01 10:00:00",
            "{extension}"
        );
    }
}

#[test]
fn the_time_the_shutter_fired_beats_the_time_the_file_was_edited() {
    let both = tiff_with(
        Some("2023:01:01 10:00:00"),
        &[(0x9003, "2021:07:14 09:30:15")],
    );
    assert_eq!(
        capture_date_ms_in(&both, "image/tiff", &Utc),
        Some(shot_at_utc())
    );
}

#[test]
fn a_digitized_time_stands_in_when_there_is_no_original() {
    let digitized = tiff_with(
        Some("2023:01:01 10:00:00"),
        &[(0x9004, "2021:07:14 09:30:16")],
    );
    assert_eq!(
        capture_date_ms_in(&digitized, "image/tiff", &Utc),
        Some(shot_at_utc() + 1000)
    );
}

#[test]
fn the_edit_time_is_the_last_resort() {
    let edited = tiff_with(Some("2023:01:01 10:00:00"), &[]);
    assert_eq!(
        capture_date_ms_in(&edited, "image/tiff", &Utc),
        Some(utc_ms(2023, 1, 1, 10, 0, 0))
    );
}

#[test]
fn a_photo_without_exif_dates_has_no_capture_date() {
    for (extension, mime) in PHOTO_FORMATS {
        assert_eq!(
            capture_date_ms(&fixture("plain", extension), mime),
            None,
            "{extension}"
        );
        assert_eq!(
            capture_date_ms(&fixture("geotagged", extension), mime),
            None,
            "{extension} geotagged"
        );
    }
}

#[test]
fn an_unset_camera_clock_is_not_a_date() {
    for text in [
        "0000:00:00 00:00:00",
        "    :  :     :  :  ",
        "2021:13:40 25:61:61",
        "soon",
    ] {
        let unset = tiff_with(None, &[(0x9003, text)]);
        assert_eq!(
            capture_date_ms_in(&unset, "image/tiff", &Utc),
            None,
            "{text}"
        );
    }
}

#[test]
fn a_time_without_an_offset_is_read_in_the_importing_devices_zone() {
    let bytes = fixture("date-original", "jpg");
    let six_hours_behind = FixedOffset::west_opt(6 * 3600).unwrap();
    assert_eq!(
        capture_date_ms_in(&bytes, "image/jpeg", &six_hours_behind),
        Some(utc_ms(2021, 7, 14, 15, 30, 15))
    );
    let local = chrono::Local
        .with_ymd_and_hms(2021, 7, 14, 9, 30, 15)
        .earliest()
        .unwrap()
        .timestamp_millis();
    assert_eq!(capture_date_ms(&bytes, "image/jpeg"), Some(local));
}

#[test]
fn an_offset_in_the_photo_wins_over_the_importing_devices_zone() {
    let with_offset = tiff_with(None, &[(0x9003, "2021:07:14 09:30:15"), (0x9011, "+02:00")]);
    let elsewhere = FixedOffset::west_opt(9 * 3600).unwrap();
    assert_eq!(
        capture_date_ms_in(&with_offset, "image/tiff", &elsewhere),
        Some(utc_ms(2021, 7, 14, 7, 30, 15))
    );
    let negative = tiff_with(None, &[(0x9003, "2021:07:14 09:30:15"), (0x9011, "-05:30")]);
    assert_eq!(
        capture_date_ms_in(&negative, "image/tiff", &Utc),
        Some(utc_ms(2021, 7, 14, 15, 0, 15))
    );
}

#[test]
fn a_time_skipped_by_daylight_saving_still_gets_a_date() {
    let skipped = tiff_with(None, &[(0x9003, "2021:03:14 02:30:00")]);
    assert!(capture_date_ms_in(&skipped, "image/tiff", &New_York).is_some());
}

#[test]
fn both_video_containers_give_the_creation_time() {
    for (extension, mime) in VIDEO_FORMATS {
        assert_eq!(
            capture_date_ms_in(&fixture("date-original", extension), mime, &Utc),
            Some(shot_at_utc()),
            "{extension}"
        );
    }
}

#[test]
fn a_video_creation_time_is_the_same_instant_in_every_zone() {
    let bytes = fixture("date-original", "mp4");
    let zone = FixedOffset::east_opt(9 * 3600).unwrap();
    assert_eq!(
        capture_date_ms_in(&bytes, "video/mp4", &zone),
        Some(shot_at_utc())
    );
}

#[test]
fn the_wide_movie_header_is_read_too() {
    let since_1904 = 2_082_844_800 + shot_at_utc() as u64 / 1000;
    for version in [0, 1] {
        assert_eq!(
            capture_date_ms_in(&mvhd_movie(version, since_1904), "video/mp4", &Utc),
            Some(shot_at_utc()),
            "version {version}"
        );
    }
}

#[test]
fn a_video_with_no_creation_time_has_no_capture_date() {
    for since_1904 in [0, 5, 2_082_844_800] {
        assert_eq!(
            capture_date_ms_in(&mvhd_movie(0, since_1904), "video/mp4", &Utc),
            None,
            "{since_1904}"
        );
    }
}

#[test]
fn only_videos_are_read_as_movies() {
    let bytes = fixture("date-original", "mp4");
    assert_eq!(capture_date_ms(&bytes, "audio/mp4"), None);
    assert_eq!(capture_date_ms(&bytes, "application/octet-stream"), None);
}

#[test]
fn damaged_files_give_no_date_and_do_not_panic() {
    for (extension, mime) in PHOTO_FORMATS.into_iter().chain(VIDEO_FORMATS) {
        let whole = fixture("date-original", extension);
        for cut in [0, 3, 9, 20, whole.len() / 2, whole.len() - 1] {
            let _ = capture_date_ms(&whole[..cut], mime);
        }
    }
}

#[test]
fn removing_all_metadata_still_leaves_the_date_readable_beforehand() {
    for (extension, mime) in PHOTO_FORMATS {
        let original = fixture("date-original", extension);
        let before = capture_date_ms_in(&original, mime, &Utc);
        let stripped =
            location::treat(original.clone(), mime, Treatment::RemoveAllMetadata).unwrap();
        assert_ne!(stripped, original, "{extension} was not changed");
        assert_eq!(before, Some(shot_at_utc()), "{extension}");
        assert_eq!(
            capture_date_ms_in(&stripped, mime, &Utc),
            None,
            "{extension} still carries the date after stripping"
        );
    }
}
