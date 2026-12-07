use std::ops::Range;

use super::{tiff, xmp};
use crate::media::capture_date::CaptureTime;

const EXIF_PREFIX: &[u8] = b"Exif\0\0";
const XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const XMP_EXTENSION_PREFIX: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";
const XMP_EXTENSION_HEADER: usize = XMP_EXTENSION_PREFIX.len() + 32 + 4 + 4;
const ICC_PREFIX: &[u8] = b"ICC_PROFILE\0";
const ADOBE_PREFIX: &[u8] = b"Adobe";

const SOI: u8 = 0xD8;
const EOI: u8 = 0xD9;
const APP0: u8 = 0xE0;
const APP1: u8 = 0xE1;
const APP2: u8 = 0xE2;
const APP14: u8 = 0xEE;
const COM: u8 = 0xFE;

struct Marker {
    code: u8,
    whole: Range<usize>,
    payload: Range<usize>,
}

enum Piece {
    Marker(Marker),
    Data(Range<usize>),
}

fn walk(bytes: &[u8]) -> Option<Vec<Piece>> {
    if bytes.get(..3)? != [0xFF, SOI, 0xFF] {
        return None;
    }
    let mut pieces = vec![Piece::Marker(Marker {
        code: SOI,
        whole: 0..2,
        payload: 2..2,
    })];
    let mut at = 2;
    let mut data_start = 2;
    while at + 1 < bytes.len() {
        if bytes[at] != 0xFF {
            at += 1;
            continue;
        }
        let code = bytes[at + 1];
        if code == 0x00 || (0xD0..=0xD7).contains(&code) {
            at += 2;
            continue;
        }
        if code == 0xFF {
            at += 1;
            continue;
        }
        if data_start < at {
            pieces.push(Piece::Data(data_start..at));
        }
        if code == EOI || code == 0x01 {
            pieces.push(Piece::Marker(Marker {
                code,
                whole: at..at + 2,
                payload: at + 2..at + 2,
            }));
            at += 2;
            data_start = at;
            if code == EOI {
                return Some(pieces);
            }
            continue;
        }
        let length = u16::from_be_bytes([*bytes.get(at + 2)?, *bytes.get(at + 3)?]) as usize;
        let end = at.checked_add(2 + length)?;
        if length < 2 || end > bytes.len() {
            return None;
        }
        pieces.push(Piece::Marker(Marker {
            code,
            whole: at..end,
            payload: at + 4..end,
        }));
        at = end;
        data_start = at;
    }
    if data_start < bytes.len() {
        pieces.push(Piece::Data(data_start..bytes.len()));
    }
    Some(pieces)
}

fn markers(pieces: &[Piece]) -> impl Iterator<Item = &Marker> {
    pieces.iter().filter_map(|piece| match piece {
        Piece::Marker(marker) => Some(marker),
        Piece::Data(_) => None,
    })
}

enum Block {
    Exif(Range<usize>),
    Xmp(Range<usize>),
}

fn metadata_blocks(bytes: &[u8], pieces: &[Piece]) -> Vec<Block> {
    markers(pieces)
        .filter(|marker| marker.code == APP1)
        .filter_map(|marker| {
            let payload = &bytes[marker.payload.clone()];
            let start = marker.payload.start;
            if payload.starts_with(EXIF_PREFIX) {
                Some(Block::Exif(start + EXIF_PREFIX.len()..marker.payload.end))
            } else if payload.starts_with(XMP_PREFIX) {
                Some(Block::Xmp(start + XMP_PREFIX.len()..marker.payload.end))
            } else if payload.starts_with(XMP_EXTENSION_PREFIX)
                && payload.len() >= XMP_EXTENSION_HEADER
            {
                Some(Block::Xmp(start + XMP_EXTENSION_HEADER..marker.payload.end))
            } else {
                None
            }
        })
        .collect()
}

pub fn carries_location(bytes: &[u8]) -> bool {
    let Some(pieces) = walk(bytes) else {
        return false;
    };
    metadata_blocks(bytes, &pieces)
        .into_iter()
        .any(|block| match block {
            Block::Exif(range) => tiff::carries_location(&bytes[range]),
            Block::Xmp(range) => xmp::carries_location(&bytes[range]),
        })
}

pub fn capture_time(bytes: &[u8]) -> Option<CaptureTime> {
    let pieces = walk(bytes)?;
    metadata_blocks(bytes, &pieces)
        .into_iter()
        .find_map(|block| match block {
            Block::Exif(range) => tiff::capture_time(&bytes[range]),
            Block::Xmp(_) => None,
        })
}

pub fn remove_location(bytes: &mut [u8]) -> bool {
    let Some(pieces) = walk(bytes) else {
        return false;
    };
    let mut changed = false;
    for block in metadata_blocks(bytes, &pieces) {
        changed |= match block {
            Block::Exif(range) => tiff::remove_gps(&mut bytes[range]),
            Block::Xmp(range) => xmp::blank_location(&mut bytes[range]),
        };
    }
    changed
}

fn orientation_of(bytes: &[u8], pieces: &[Piece]) -> Option<u16> {
    metadata_blocks(bytes, pieces)
        .into_iter()
        .find_map(|block| match block {
            Block::Exif(range) => tiff::orientation(&bytes[range]),
            Block::Xmp(_) => None,
        })
}

fn orientation_segment(orientation: u16) -> Vec<u8> {
    let tiff = tiff::minimal_orientation(orientation);
    let length = (2 + EXIF_PREFIX.len() + tiff.len()) as u16;
    let mut segment = vec![0xFF, APP1];
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(EXIF_PREFIX);
    segment.extend_from_slice(&tiff);
    segment
}

fn keeps_in_full_strip(bytes: &[u8], marker: &Marker) -> bool {
    let payload = &bytes[marker.payload.clone()];
    match marker.code {
        APP0 => true,
        APP2 => payload.starts_with(ICC_PREFIX),
        APP14 => payload.starts_with(ADOBE_PREFIX),
        APP1 | COM | 0xE3..=0xED | 0xEF => false,
        _ => true,
    }
}

pub fn strip_all(bytes: &[u8]) -> Option<Vec<u8>> {
    strip(bytes, true)
}

pub(super) fn strip(bytes: &[u8], keep_orientation: bool) -> Option<Vec<u8>> {
    let pieces = walk(bytes)?;
    let orientation = orientation_of(bytes, &pieces).filter(|_| keep_orientation);
    let mut stripped = Vec::with_capacity(bytes.len());
    let mut pending_orientation = orientation.map(orientation_segment);
    for piece in &pieces {
        match piece {
            Piece::Data(range) => stripped.extend_from_slice(&bytes[range.clone()]),
            Piece::Marker(marker) => {
                if marker.code != SOI && marker.code != APP0 {
                    if let Some(segment) = pending_orientation.take() {
                        stripped.extend_from_slice(&segment);
                    }
                }
                let app0_metadata = !keep_orientation
                    && marker.code == APP0
                    && (marker.payload.len() != 14
                        || !bytes[marker.payload.clone()].starts_with(b"JFIF\0"));
                if !app0_metadata && keeps_in_full_strip(bytes, marker) {
                    stripped.extend_from_slice(&bytes[marker.whole.clone()]);
                }
            }
        }
    }
    Some(stripped)
}
