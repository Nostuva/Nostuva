use std::io::Cursor;

use exif::{Context, In, Tag};

use super::{carries_location, isobmff, treat, Treatment};

const FORMATS: [(&str, &str); 6] = [
    ("jpg", "image/jpeg"),
    ("png", "image/png"),
    ("webp", "image/webp"),
    ("tiff", "image/tiff"),
    ("avif", "image/avif"),
    ("heic", "image/heic"),
];

fn fixture(name: &str, extension: &str) -> Vec<u8> {
    let path = format!(
        "{}/fixtures/location/{name}.{extension}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

fn exif_of(bytes: &[u8]) -> Option<exif::Exif> {
    exif::Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .ok()
}

fn pixels(bytes: &[u8], extension: &str) -> Option<Vec<u8>> {
    if matches!(extension, "avif" | "heic") {
        return None;
    }
    Some(
        image::load_from_memory(bytes)
            .unwrap()
            .to_rgba8()
            .into_raw(),
    )
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

const GPS_TAGS: [Tag; 6] = [
    Tag::GPSVersionID,
    Tag::GPSLatitude,
    Tag::GPSLongitude,
    Tag::GPSAltitude,
    Tag::GPSTimeStamp,
    Tag::GPSDateStamp,
];

#[test]
fn gps_is_detected_in_every_supported_format() {
    for (extension, _) in FORMATS {
        assert!(
            carries_location(&fixture("geotagged", extension)),
            "{extension} geotagged"
        );
        assert!(
            !carries_location(&fixture("plain", extension)),
            "{extension} plain"
        );
    }
}

#[test]
fn the_fixtures_really_carry_gps_for_an_independent_reader() {
    for (extension, _) in FORMATS {
        let exif = exif_of(&fixture("geotagged", extension))
            .unwrap_or_else(|| panic!("{extension} unreadable"));
        for tag in GPS_TAGS {
            assert!(
                exif.get_field(tag, In::PRIMARY).is_some(),
                "{extension} {tag}"
            );
        }
    }
}

#[test]
fn remove_location_strips_gps_and_nothing_else() {
    for (extension, mime) in FORMATS {
        let before = fixture("geotagged", extension);
        let after = treat(before.clone(), mime, Treatment::RemoveLocation).unwrap();

        assert!(!carries_location(&after), "{extension}");
        assert_eq!(after.len(), before.len(), "{extension} keeps its size");
        assert!(!contains(&after, b"GPSLatitude"), "{extension} xmp");
        assert!(contains(&after, b"Test Owner"), "{extension} keeps xmp");

        let kept = exif_of(&after).unwrap_or_else(|| panic!("{extension} unreadable"));
        let original = exif_of(&before).unwrap();
        for tag in GPS_TAGS {
            assert!(
                kept.get_field(tag, In::PRIMARY).is_none(),
                "{extension} {tag}"
            );
        }
        assert_eq!(
            kept.get_field(Tag::Orientation, In::PRIMARY)
                .and_then(|field| field.value.get_uint(0)),
            Some(6),
            "{extension} orientation"
        );
        let summary = |exif: &exif::Exif| -> Vec<(String, String)> {
            exif.fields()
                .filter(|field| field.tag.context() != Context::Gps && field.tag.number() != 700)
                .map(|field| (field.tag.to_string(), field.display_value().to_string()))
                .collect()
        };
        assert_eq!(
            summary(&kept),
            summary(&original),
            "{extension} other fields"
        );
        assert_eq!(
            pixels(&after, extension),
            pixels(&before, extension),
            "{extension} pixels"
        );
    }
}

#[test]
fn heif_edits_stay_inside_the_metadata_items() {
    for extension in ["avif", "heic"] {
        let before = fixture("geotagged", extension);
        let items = isobmff::metadata_items(&before);
        assert!(!items.is_empty());
        for treatment in [Treatment::RemoveLocation, Treatment::RemoveAllMetadata] {
            let after = treat(before.clone(), "image/heic", treatment).unwrap();
            assert_eq!(after.len(), before.len());
            for (offset, (a, b)) in before.iter().zip(&after).enumerate() {
                let allowed = items.iter().any(|item| {
                    item.ranges.iter().any(|range| range.contains(&offset))
                        || (item.type_at..item.type_at + 4).contains(&offset)
                });
                assert!(
                    a == b || allowed,
                    "{extension} byte {offset} outside metadata"
                );
            }
        }
    }
}

#[test]
fn remove_all_metadata_keeps_orientation_colour_and_pixels() {
    for (extension, mime) in FORMATS {
        let before = fixture("geotagged", extension);
        let after = treat(before.clone(), mime, Treatment::RemoveAllMetadata).unwrap();

        assert!(!carries_location(&after), "{extension}");
        for needle in [
            &b"Test Owner"[..],
            b"Nokozu Test",
            b"Fixture",
            b"GPSLatitude",
            b"Paris",
            b"Image::ExifTool",
        ] {
            assert!(
                !contains(&after, needle),
                "{extension} still holds {}",
                String::from_utf8_lossy(needle)
            );
        }
        let kept = exif_of(&after);
        if let Some(exif) = &kept {
            for tag in [
                Tag::Make,
                Tag::Model,
                Tag::Artist,
                Tag::Copyright,
                Tag::ImageDescription,
                Tag::DateTime,
            ] {
                assert!(
                    exif.get_field(tag, In::PRIMARY).is_none(),
                    "{extension} {tag}"
                );
            }
            for tag in GPS_TAGS {
                assert!(
                    exif.get_field(tag, In::PRIMARY).is_none(),
                    "{extension} {tag}"
                );
            }
            if extension != "tiff" {
                assert!(
                    exif.fields().all(|field| field.tag == Tag::Orientation),
                    "{extension} leftover {:?}",
                    exif.fields().map(|f| f.tag.to_string()).collect::<Vec<_>>()
                );
            }
        }
        if !matches!(extension, "avif" | "heic") {
            assert_eq!(
                kept.as_ref()
                    .and_then(|exif| exif.get_field(Tag::Orientation, In::PRIMARY))
                    .and_then(|field| field.value.get_uint(0)),
                Some(6),
                "{extension} orientation"
            );
            let profile_marker: &[u8] = if extension == "png" { b"iCCP" } else { b"lcms" };
            assert!(
                contains(&after, profile_marker),
                "{extension} keeps its colour profile"
            );
            assert_eq!(
                pixels(&after, extension),
                pixels(&before, extension),
                "{extension} pixels"
            );
        }
    }
}

#[test]
fn a_photo_without_a_location_comes_back_unchanged_when_removing_the_location() {
    for (extension, mime) in FORMATS {
        let plain = fixture("plain", extension);
        assert_eq!(
            treat(plain.clone(), mime, Treatment::RemoveLocation).unwrap(),
            plain,
            "{extension}"
        );
    }
}

#[test]
fn other_files_pass_through_untouched() {
    let text = b"just some text, not a photo".to_vec();
    assert!(!carries_location(&text));
    assert_eq!(
        treat(text.clone(), "text/plain", Treatment::RemoveAllMetadata).unwrap(),
        text
    );
}

fn with_xmp_segment(jpeg: &[u8], packet: &str) -> Vec<u8> {
    let mut payload = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    payload.extend_from_slice(packet.as_bytes());
    let mut segment = vec![0xFF, 0xE1];
    segment.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    segment.extend_from_slice(&payload);
    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&segment);
    out.extend_from_slice(&jpeg[2..]);
    out
}

#[test]
fn a_location_that_lives_only_in_xmp_is_found_and_blanked() {
    let plain = fixture("plain", "jpg");
    for packet in [
        r#"<x:xmpmeta><rdf:RDF><rdf:Description exif:GPSLatitude="48,51.5N" exif:GPSLongitude="2,17.6E" dc:title="keep"/></rdf:RDF></x:xmpmeta>"#,
        r#"<x:xmpmeta><rdf:RDF><rdf:Description><exif:GPSLatitude>48,51.5N</exif:GPSLatitude><exif:GPSLongitude>2,17.6E</exif:GPSLongitude></rdf:Description></rdf:RDF></x:xmpmeta>"#,
        r#"<x:xmpmeta><rdf:RDF><rdf:Description drone-dji:GpsLatitude='+48.8584' drone-dji:GpsLongitude='+2.2945'/></rdf:RDF></x:xmpmeta>"#,
    ] {
        let tagged = with_xmp_segment(&plain, packet);
        assert!(carries_location(&tagged), "{packet}");
        let cleaned = treat(tagged.clone(), "image/jpeg", Treatment::RemoveLocation).unwrap();
        assert!(!carries_location(&cleaned), "{packet}");
        assert_eq!(cleaned.len(), tagged.len());
        assert!(!contains(&cleaned, b"48"), "{packet}");
        assert_eq!(
            contains(&cleaned, b"dc:title=\"keep\""),
            contains(&tagged, b"dc:title=\"keep\"")
        );
    }
}

#[test]
fn the_zeroed_gps_block_android_leaves_when_it_hides_a_location_is_not_a_location() {
    let redacted = fixture("android-redacted", "jpg");
    assert!(!carries_location(&redacted));
    let exif = exif_of(&redacted).unwrap();
    assert!(exif.get_field(Tag::GPSLatitude, In::PRIMARY).is_some());
}

#[test]
fn a_gps_ifd_without_coordinates_is_not_a_location() {
    let mut blob = Vec::new();
    blob.extend_from_slice(b"II*\0");
    blob.extend_from_slice(&8u32.to_le_bytes());
    blob.extend_from_slice(&1u16.to_le_bytes());
    blob.extend_from_slice(&0x8825u16.to_le_bytes());
    blob.extend_from_slice(&4u16.to_le_bytes());
    blob.extend_from_slice(&1u32.to_le_bytes());
    blob.extend_from_slice(&26u32.to_le_bytes());
    blob.extend_from_slice(&0u32.to_le_bytes());
    blob.extend_from_slice(&1u16.to_le_bytes());
    blob.extend_from_slice(&0u16.to_le_bytes());
    blob.extend_from_slice(&1u16.to_le_bytes());
    blob.extend_from_slice(&4u32.to_le_bytes());
    blob.extend_from_slice(&[2, 3, 0, 0]);
    blob.extend_from_slice(&0u32.to_le_bytes());
    assert!(!super::tiff::carries_location(&blob));
}

#[test]
fn damaged_files_never_panic() {
    for (extension, mime) in FORMATS {
        let bytes = fixture("geotagged", extension);
        for cut in (0..bytes.len()).step_by(7) {
            let truncated = bytes[..cut].to_vec();
            let _ = carries_location(&truncated);
            for treatment in [Treatment::RemoveLocation, Treatment::RemoveAllMetadata] {
                let _ = treat(truncated.clone(), mime, treatment);
            }
        }
        for at in (0..bytes.len()).step_by(5) {
            let mut flipped = bytes.clone();
            flipped[at] ^= 0xFF;
            let _ = carries_location(&flipped);
            for treatment in [Treatment::RemoveLocation, Treatment::RemoveAllMetadata] {
                let _ = treat(flipped.clone(), mime, treatment);
            }
        }
    }
}

#[test]
fn copy_and_replacement_remove_exif_xmp_iptc_and_gps_without_changing_jpeg_pixels() {
    let fixture = fixture("geotagged", "jpg");
    let mut original = with_xmp_segment(&fixture, r#"<x:xmpmeta exif:GPSLatitude="48.85"/>"#);
    let iptc = b"Photoshop 3.0\0fake IPTC photo caption";
    let mut segment = vec![0xff, 0xed];
    segment.extend_from_slice(&((iptc.len() + 2) as u16).to_be_bytes());
    segment.extend_from_slice(iptc);
    original.splice(2..2, segment);
    assert!(carries_location(&original));
    assert!(exif_of(&original).is_some());
    let cleaned = super::clean(original.clone(), "image/jpeg").unwrap();
    assert!(!carries_location(&cleaned));
    assert!(exif_of(&cleaned).is_none());
    assert!(!contains(&cleaned, b"x:xmpmeta"));
    assert!(!contains(&cleaned, iptc));
    if exif_of(&original)
        .and_then(|exif| {
            exif.get_field(Tag::Orientation, In::PRIMARY)?
                .value
                .get_uint(0)
        })
        .unwrap_or(1)
        == 1
    {
        assert_eq!(pixels(&cleaned, "jpg"), pixels(&original, "jpg"));
    }
    assert_eq!(
        super::clean(cleaned.clone(), "image/jpeg").unwrap(),
        cleaned
    );
}
