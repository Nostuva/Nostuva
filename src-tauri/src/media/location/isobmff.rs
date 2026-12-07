use std::ops::Range;

use super::{tiff, xmp};
use crate::media::capture_date::CaptureTime;

const SECONDS_FROM_1904_TO_1970: u64 = 2_082_844_800;
const XMP_CONTENT_TYPE: &[u8] = b"application/rdf+xml";
const NEUTRAL_ITEM_TYPE: &[u8; 4] = b"free";
/// HEIF image brands, shared with link sniffing so every file kept as HEIC/HEIF/AVIF is scrubbed.
pub const AVIF_BRANDS: [&[u8; 4]; 2] = [b"avif", b"avis"];
pub const HEIC_BRANDS: [&[u8; 4]; 8] = [
    b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"hevm", b"hevs",
];
pub const HEIF_BRANDS: [&[u8; 4]; 4] = [b"mif1", b"msf1", b"mif2", b"miaf"];

struct BoxRef {
    kind: [u8; 4],
    payload: Range<usize>,
}

fn read_uint(bytes: &[u8], at: usize, width: usize) -> Option<u64> {
    let slice = bytes.get(at..at.checked_add(width)?)?;
    Some(
        slice
            .iter()
            .fold(0u64, |value, &byte| (value << 8) | byte as u64),
    )
}

fn boxes(bytes: &[u8], range: Range<usize>) -> Vec<BoxRef> {
    let mut found = Vec::new();
    let mut at = range.start;
    while at + 8 <= range.end {
        let Some(size) = read_uint(bytes, at, 4) else {
            break;
        };
        let Ok(kind) = <[u8; 4]>::try_from(&bytes[at + 4..at + 8]) else {
            break;
        };
        let (header, total) = match size {
            0 => (8, range.end - at),
            1 => match read_uint(bytes, at + 8, 8) {
                Some(large) => (16, large as usize),
                None => break,
            },
            _ => (8, size as usize),
        };
        if total < header || at + total > range.end {
            break;
        }
        found.push(BoxRef {
            kind,
            payload: at + header..at + total,
        });
        at += total;
    }
    found
}

pub fn is_isobmff_image(bytes: &[u8]) -> bool {
    if bytes.get(4..8) != Some(b"ftyp") {
        return false;
    }
    let Some(size) = read_uint(bytes, 0, 4).map(|size| size as usize) else {
        return false;
    };
    let end = size.min(bytes.len());
    if end < 16 {
        return false;
    }
    bytes[8..end].chunks_exact(4).any(|brand| {
        AVIF_BRANDS
            .iter()
            .chain(&HEIC_BRANDS)
            .chain(&HEIF_BRANDS)
            .any(|known| known.as_slice() == brand)
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Exif,
    Xmp,
}

pub(super) struct MetadataItem {
    role: Role,
    pub(super) type_at: usize,
    pub(super) ranges: Vec<Range<usize>>,
}

struct Extent {
    offset: u64,
    length: u64,
}

struct Placement {
    id: u32,
    from_idat: bool,
    base: u64,
    extents: Vec<Extent>,
}

struct Described {
    id: u32,
    role: Role,
    type_at: usize,
}

fn describe_items(bytes: &[u8], iinf: &BoxRef) -> Option<Vec<Described>> {
    let version = *bytes.get(iinf.payload.start)?;
    let count_width = if version == 0 { 2 } else { 4 };
    let first = iinf.payload.start + 4 + count_width;
    let mut described = Vec::new();
    for entry in boxes(bytes, first..iinf.payload.end) {
        if &entry.kind != b"infe" {
            continue;
        }
        let at = entry.payload.start;
        let entry_version = *bytes.get(at)?;
        if entry_version < 2 {
            continue;
        }
        let id_width = if entry_version == 2 { 2 } else { 4 };
        let id = read_uint(bytes, at + 4, id_width)? as u32;
        let type_at = at + 4 + id_width + 2;
        let kind = bytes.get(type_at..type_at + 4)?;
        let role = match kind {
            b"Exif" => Role::Exif,
            b"mime" => {
                let names = bytes.get(type_at + 4..entry.payload.end)?;
                let name_end = names.iter().position(|&b| b == 0)?;
                let rest = &names[name_end + 1..];
                let type_end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
                if &rest[..type_end] != XMP_CONTENT_TYPE {
                    continue;
                }
                Role::Xmp
            }
            _ => continue,
        };
        described.push(Described { id, role, type_at });
    }
    Some(described)
}

fn describe_placements(bytes: &[u8], iloc: &BoxRef) -> Option<Vec<Placement>> {
    let at = iloc.payload.start;
    let version = *bytes.get(at)?;
    let sizes = *bytes.get(at + 4)?;
    let base_and_index = *bytes.get(at + 5)?;
    let offset_width = (sizes >> 4) as usize;
    let length_width = (sizes & 0x0F) as usize;
    let base_width = (base_and_index >> 4) as usize;
    let index_width = if version >= 1 {
        (base_and_index & 0x0F) as usize
    } else {
        0
    };
    let (count, mut cursor) = if version < 2 {
        (read_uint(bytes, at + 6, 2)?, at + 8)
    } else {
        (read_uint(bytes, at + 6, 4)?, at + 10)
    };
    let mut placements = Vec::new();
    for _ in 0..count {
        let id_width = if version < 2 { 2 } else { 4 };
        let id = read_uint(bytes, cursor, id_width)? as u32;
        cursor += id_width;
        let mut from_idat = false;
        if version >= 1 {
            from_idat = read_uint(bytes, cursor, 2)? & 0x0F == 1;
            cursor += 2;
        }
        cursor += 2;
        let base = read_uint(bytes, cursor, base_width)?;
        cursor += base_width;
        let extent_count = read_uint(bytes, cursor, 2)?;
        cursor += 2;
        let mut extents = Vec::new();
        for _ in 0..extent_count {
            cursor += index_width;
            let offset = read_uint(bytes, cursor, offset_width)?;
            cursor += offset_width;
            let length = read_uint(bytes, cursor, length_width)?;
            cursor += length_width;
            extents.push(Extent { offset, length });
        }
        placements.push(Placement {
            id,
            from_idat,
            base,
            extents,
        });
    }
    Some(placements)
}

pub(super) fn metadata_items(bytes: &[u8]) -> Vec<MetadataItem> {
    let Some(meta) = boxes(bytes, 0..bytes.len())
        .into_iter()
        .find(|candidate| &candidate.kind == b"meta")
    else {
        return Vec::new();
    };
    let children = boxes(bytes, meta.payload.start + 4..meta.payload.end);
    let find = |kind: &[u8; 4]| children.iter().find(|child| &child.kind == kind);
    let (Some(iinf), Some(iloc)) = (find(b"iinf"), find(b"iloc")) else {
        return Vec::new();
    };
    let idat_start = find(b"idat").map(|idat| idat.payload.start);
    let (Some(described), Some(placements)) = (
        describe_items(bytes, iinf),
        describe_placements(bytes, iloc),
    ) else {
        return Vec::new();
    };
    described
        .into_iter()
        .filter_map(|item| {
            let placement = placements
                .iter()
                .find(|placement| placement.id == item.id)?;
            let origin = if placement.from_idat {
                idat_start? as u64
            } else {
                0
            };
            let ranges = placement
                .extents
                .iter()
                .map(|extent| {
                    let start = origin
                        .checked_add(placement.base)?
                        .checked_add(extent.offset)?;
                    let end = start.checked_add(extent.length)?;
                    (end as usize <= bytes.len()).then_some(start as usize..end as usize)
                })
                .collect::<Option<Vec<_>>>()?;
            Some(MetadataItem {
                role: item.role,
                type_at: item.type_at,
                ranges,
            })
        })
        .collect()
}

fn gather(bytes: &[u8], ranges: &[Range<usize>]) -> Vec<u8> {
    ranges
        .iter()
        .flat_map(|range| bytes[range.clone()].iter().copied())
        .collect()
}

fn scatter(bytes: &mut [u8], ranges: &[Range<usize>], payload: &[u8]) {
    let mut taken = 0;
    for range in ranges {
        let length = range.len();
        bytes[range.clone()].copy_from_slice(&payload[taken..taken + length]);
        taken += length;
    }
}

fn exif_tiff_start(payload: &[u8]) -> Option<usize> {
    let skip = u32::from_be_bytes(payload.get(..4)?.try_into().ok()?) as usize;
    let start = 4usize.checked_add(skip)?;
    (start <= payload.len()).then_some(start)
}

pub fn carries_location(bytes: &[u8]) -> bool {
    metadata_items(bytes).iter().any(|item| {
        let payload = gather(bytes, &item.ranges);
        match item.role {
            Role::Exif => exif_tiff_start(&payload)
                .is_some_and(|start| tiff::carries_location(&payload[start..])),
            Role::Xmp => xmp::carries_location(&payload),
        }
    })
}

pub fn capture_time(bytes: &[u8]) -> Option<CaptureTime> {
    metadata_items(bytes)
        .iter()
        .filter(|item| item.role == Role::Exif)
        .find_map(|item| {
            let payload = gather(bytes, &item.ranges);
            let start = exif_tiff_start(&payload)?;
            tiff::capture_time(&payload[start..])
        })
}

pub fn movie_created_at_unix_seconds(bytes: &[u8]) -> Option<u64> {
    if bytes.get(4..8) != Some(b"ftyp") {
        return None;
    }
    let find = |kind: &[u8; 4], range: Range<usize>| {
        boxes(bytes, range)
            .into_iter()
            .find(|candidate| &candidate.kind == kind)
    };
    let moov = find(b"moov", 0..bytes.len())?;
    let mvhd = find(b"mvhd", moov.payload)?;
    let wide = *bytes.get(mvhd.payload.start)? == 1;
    let since_1904 = read_uint(bytes, mvhd.payload.start + 4, if wide { 8 } else { 4 })?;
    since_1904
        .checked_sub(SECONDS_FROM_1904_TO_1970)
        .filter(|&seconds| seconds > 0)
}

pub fn remove_location(bytes: &mut [u8]) -> bool {
    let mut changed = false;
    for item in metadata_items(bytes) {
        let mut payload = gather(bytes, &item.ranges);
        let edited = match item.role {
            Role::Exif => match exif_tiff_start(&payload) {
                Some(start) => tiff::remove_gps(&mut payload[start..]),
                None => false,
            },
            Role::Xmp => xmp::blank_location(&mut payload),
        };
        if edited {
            scatter(bytes, &item.ranges, &payload);
            changed = true;
        }
    }
    changed
}

pub fn strip_all(bytes: &mut [u8]) -> bool {
    strip(bytes, true)
}

pub(super) fn strip(bytes: &mut [u8], keep_orientation: bool) -> bool {
    let mut changed = false;
    for item in metadata_items(bytes) {
        let payload = gather(bytes, &item.ranges);
        let orientation = match item.role {
            Role::Exif => {
                exif_tiff_start(&payload).and_then(|start| tiff::orientation(&payload[start..]))
            }
            Role::Xmp => None,
        };
        let mut replacement = vec![0u8; payload.len()];
        let kept = orientation
            .filter(|_| keep_orientation)
            .map(tiff::minimal_orientation)
            .filter(|blob| 4 + blob.len() <= replacement.len());
        match kept {
            Some(blob) => replacement[4..4 + blob.len()].copy_from_slice(&blob),
            None => bytes[item.type_at..item.type_at + 4].copy_from_slice(NEUTRAL_ITEM_TYPE),
        }
        scatter(bytes, &item.ranges, &replacement);
        changed = true;
    }
    changed
}
