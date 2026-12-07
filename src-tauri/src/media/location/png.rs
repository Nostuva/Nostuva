use std::ops::Range;

use super::{tiff, xmp};
use crate::media::capture_date::CaptureTime;

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const XMP_KEYWORD: &[u8] = b"XML:com.adobe.xmp";

const KEPT_IN_FULL_STRIP: [&[u8; 4]; 19] = [
    b"IHDR", b"PLTE", b"IDAT", b"IEND", b"tRNS", b"cHRM", b"gAMA", b"iCCP", b"sBIT", b"sRGB",
    b"cICP", b"mDCv", b"cLLi", b"bKGD", b"hIST", b"pHYs", b"acTL", b"fcTL", b"fdAT",
];

struct Chunk {
    kind: [u8; 4],
    whole: Range<usize>,
    data: Range<usize>,
}

fn chunks(bytes: &[u8]) -> Option<Vec<Chunk>> {
    if !bytes.starts_with(SIGNATURE) {
        return None;
    }
    let mut found = Vec::new();
    let mut at = SIGNATURE.len();
    while at + 12 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[at..at + 4].try_into().ok()?) as usize;
        let kind: [u8; 4] = bytes[at + 4..at + 8].try_into().ok()?;
        let end = at.checked_add(12)?.checked_add(length)?;
        if end > bytes.len() {
            return None;
        }
        found.push(Chunk {
            kind,
            whole: at..end,
            data: at + 8..at + 8 + length,
        });
        at = end;
        if &kind == b"IEND" {
            break;
        }
    }
    Some(found)
}

fn refresh_crc(bytes: &mut [u8], chunk: &Chunk) {
    let crc = crc32fast::hash(&bytes[chunk.data.start - 4..chunk.data.end]);
    bytes[chunk.data.end..chunk.data.end + 4].copy_from_slice(&crc.to_be_bytes());
}

struct Text {
    uncompressed: Option<Range<usize>>,
}

fn xmp_text(bytes: &[u8], chunk: &Chunk) -> Option<Text> {
    if &chunk.kind != b"iTXt" {
        return None;
    }
    let data = &bytes[chunk.data.clone()];
    if !data.starts_with(XMP_KEYWORD) || data.get(XMP_KEYWORD.len()) != Some(&0) {
        return None;
    }
    let flag_at = XMP_KEYWORD.len() + 1;
    let compressed = *data.get(flag_at)? == 1;
    let language_end = data.get(flag_at + 2..)?.iter().position(|&b| b == 0)? + flag_at + 2;
    let translated_end =
        data.get(language_end + 1..)?.iter().position(|&b| b == 0)? + language_end + 1;
    let start = chunk.data.start + translated_end + 1;
    Some(Text {
        uncompressed: (!compressed).then_some(start..chunk.data.end),
    })
}

pub fn carries_location(bytes: &[u8]) -> bool {
    let Some(found) = chunks(bytes) else {
        return false;
    };
    found.iter().any(|chunk| {
        if &chunk.kind == b"eXIf" {
            return tiff::carries_location(&bytes[chunk.data.clone()]);
        }
        xmp_text(bytes, chunk)
            .and_then(|text| text.uncompressed)
            .is_some_and(|range| xmp::carries_location(&bytes[range]))
    })
}

pub fn capture_time(bytes: &[u8]) -> Option<CaptureTime> {
    chunks(bytes)?
        .iter()
        .filter(|chunk| &chunk.kind == b"eXIf")
        .find_map(|chunk| tiff::capture_time(&bytes[chunk.data.clone()]))
}

pub fn remove_location(bytes: &[u8]) -> Option<Vec<u8>> {
    let found = chunks(bytes)?;
    let mut edited = bytes.to_vec();
    let mut dropped: Vec<Range<usize>> = Vec::new();
    for chunk in &found {
        if &chunk.kind == b"eXIf" {
            if tiff::remove_gps(&mut edited[chunk.data.clone()]) {
                refresh_crc(&mut edited, chunk);
            }
        } else if let Some(text) = xmp_text(bytes, chunk) {
            match text.uncompressed {
                Some(range) => {
                    if xmp::blank_location(&mut edited[range]) {
                        refresh_crc(&mut edited, chunk);
                    }
                }
                None => dropped.push(chunk.whole.clone()),
            }
        }
    }
    if dropped.is_empty() {
        return Some(edited);
    }
    let mut kept = Vec::with_capacity(edited.len());
    let mut at = 0;
    for range in dropped {
        kept.extend_from_slice(&edited[at..range.start]);
        at = range.end;
    }
    kept.extend_from_slice(&edited[at..]);
    Some(kept)
}

fn chunk_bytes(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut whole = Vec::with_capacity(12 + data.len());
    whole.extend_from_slice(&(data.len() as u32).to_be_bytes());
    whole.extend_from_slice(kind);
    whole.extend_from_slice(data);
    let crc = crc32fast::hash(&whole[4..]);
    whole.extend_from_slice(&crc.to_be_bytes());
    whole
}

pub fn strip_all(bytes: &[u8]) -> Option<Vec<u8>> {
    strip(bytes, true)
}

pub(super) fn strip(bytes: &[u8], keep_orientation: bool) -> Option<Vec<u8>> {
    let found = chunks(bytes)?;
    let orientation = found
        .iter()
        .find(|chunk| &chunk.kind == b"eXIf")
        .and_then(|chunk| tiff::orientation(&bytes[chunk.data.clone()]));
    let mut stripped = Vec::with_capacity(bytes.len());
    stripped.extend_from_slice(SIGNATURE);
    let mut pending = orientation
        .filter(|_| keep_orientation)
        .map(|value| chunk_bytes(b"eXIf", &tiff::minimal_orientation(value)));
    for chunk in &found {
        if &chunk.kind == b"IDAT" {
            if let Some(exif) = pending.take() {
                stripped.extend_from_slice(&exif);
            }
        }
        if KEPT_IN_FULL_STRIP.contains(&&chunk.kind) {
            stripped.extend_from_slice(&bytes[chunk.whole.clone()]);
        }
    }
    Some(stripped)
}
