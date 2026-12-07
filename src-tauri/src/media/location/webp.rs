use std::ops::Range;

use super::{tiff, xmp};
use crate::media::capture_date::CaptureTime;

const EXIF_PREFIX: &[u8] = b"Exif\0\0";
const FLAG_EXIF: u8 = 0x08;
const FLAG_XMP: u8 = 0x04;

const KEPT_IN_FULL_STRIP: [&[u8; 4]; 7] = [
    b"VP8X", b"ICCP", b"ANIM", b"ANMF", b"ALPH", b"VP8 ", b"VP8L",
];

struct Chunk {
    kind: [u8; 4],
    whole: Range<usize>,
    data: Range<usize>,
}

fn chunks(bytes: &[u8]) -> Option<Vec<Chunk>> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WEBP" {
        return None;
    }
    let declared = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize + 8;
    let end_of_file = declared.min(bytes.len());
    let mut found = Vec::new();
    let mut at = 12;
    while at + 8 <= end_of_file {
        let kind: [u8; 4] = bytes[at..at + 4].try_into().ok()?;
        let length = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let data_end = at.checked_add(8)?.checked_add(length)?;
        let whole_end = data_end + (length & 1);
        if data_end > end_of_file {
            return None;
        }
        found.push(Chunk {
            kind,
            whole: at..whole_end.min(bytes.len()),
            data: at + 8..data_end,
        });
        at = whole_end;
    }
    Some(found)
}

fn exif_range(bytes: &[u8], chunk: &Chunk) -> Range<usize> {
    if bytes[chunk.data.clone()].starts_with(EXIF_PREFIX) {
        chunk.data.start + EXIF_PREFIX.len()..chunk.data.end
    } else {
        chunk.data.clone()
    }
}

pub fn carries_location(bytes: &[u8]) -> bool {
    let Some(found) = chunks(bytes) else {
        return false;
    };
    found.iter().any(|chunk| match &chunk.kind {
        b"EXIF" => tiff::carries_location(&bytes[exif_range(bytes, chunk)]),
        b"XMP " => xmp::carries_location(&bytes[chunk.data.clone()]),
        _ => false,
    })
}

pub fn capture_time(bytes: &[u8]) -> Option<CaptureTime> {
    chunks(bytes)?
        .iter()
        .filter(|chunk| &chunk.kind == b"EXIF")
        .find_map(|chunk| tiff::capture_time(&bytes[exif_range(bytes, chunk)]))
}

pub fn remove_location(bytes: &mut [u8]) -> bool {
    let Some(found) = chunks(bytes) else {
        return false;
    };
    let mut changed = false;
    for chunk in &found {
        changed |= match &chunk.kind {
            b"EXIF" => {
                let range = exif_range(bytes, chunk);
                tiff::remove_gps(&mut bytes[range])
            }
            b"XMP " => xmp::blank_location(&mut bytes[chunk.data.clone()]),
            _ => false,
        };
    }
    changed
}

fn chunk_bytes(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut whole = Vec::with_capacity(8 + data.len() + 1);
    whole.extend_from_slice(kind);
    whole.extend_from_slice(&(data.len() as u32).to_le_bytes());
    whole.extend_from_slice(data);
    if data.len() % 2 == 1 {
        whole.push(0);
    }
    whole
}

pub fn strip_all(bytes: &[u8]) -> Option<Vec<u8>> {
    strip(bytes, true)
}

pub(super) fn strip(bytes: &[u8], keep_orientation: bool) -> Option<Vec<u8>> {
    let found = chunks(bytes)?;
    let extended = found.iter().any(|chunk| &chunk.kind == b"VP8X");
    let orientation = found
        .iter()
        .find(|chunk| &chunk.kind == b"EXIF")
        .filter(|_| extended)
        .and_then(|chunk| tiff::orientation(&bytes[exif_range(bytes, chunk)]));
    let orientation = orientation.filter(|_| keep_orientation);
    let mut body = Vec::with_capacity(bytes.len());
    for chunk in &found {
        if !KEPT_IN_FULL_STRIP.contains(&&chunk.kind) {
            continue;
        }
        let start = body.len();
        body.extend_from_slice(&bytes[chunk.whole.clone()]);
        if &chunk.kind == b"VP8X" && body.len() - start >= 9 {
            let flags = &mut body[start + 8];
            *flags &= !(FLAG_EXIF | FLAG_XMP);
            if orientation.is_some() {
                *flags |= FLAG_EXIF;
            }
        }
    }
    if let Some(value) = orientation {
        body.extend_from_slice(&chunk_bytes(b"EXIF", &tiff::minimal_orientation(value)));
    }
    let mut stripped = Vec::with_capacity(12 + body.len());
    stripped.extend_from_slice(b"RIFF");
    stripped.extend_from_slice(&((body.len() + 4) as u32).to_le_bytes());
    stripped.extend_from_slice(b"WEBP");
    stripped.extend_from_slice(&body);
    Some(stripped)
}
