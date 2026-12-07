use std::ops::Range;

use super::xmp;
use crate::media::capture_date::CaptureTime;

const TAG_XMP: u16 = 700;
pub const TAG_ORIENTATION: u16 = 0x0112;
const TAG_EXIF_IFD: u16 = 0x8769;
const TAG_GPS_IFD: u16 = 0x8825;
const TAG_INTEROP_IFD: u16 = 0xA005;

const TAG_DATE_TIME: u16 = 0x0132;
const TAG_DATE_TIME_ORIGINAL: u16 = 0x9003;
const TAG_DATE_TIME_DIGITIZED: u16 = 0x9004;
const TAG_OFFSET_TIME: u16 = 0x9010;
const TAG_OFFSET_TIME_ORIGINAL: u16 = 0x9011;
const TAG_OFFSET_TIME_DIGITIZED: u16 = 0x9012;
const KIND_ASCII: u16 = 2;

const GPS_LATITUDE: u16 = 2;
const GPS_LONGITUDE: u16 = 4;
const GPS_ALTITUDE: u16 = 6;
const GPS_DEST_LATITUDE: u16 = 20;
const GPS_DEST_LONGITUDE: u16 = 22;
const GPS_POSITION_TAGS: [u16; 5] = [
    GPS_LATITUDE,
    GPS_LONGITUDE,
    GPS_ALTITUDE,
    GPS_DEST_LATITUDE,
    GPS_DEST_LONGITUDE,
];

const STRUCTURAL_TAGS: [u16; 41] = [
    254, 255, 256, 257, 258, 259, 262, 263, 264, 265, 266, 273, 274, 277, 278, 279, 280, 281, 282,
    283, 284, 296, 317, 318, 319, 320, 322, 323, 324, 325, 330, 332, 333, 334, 336, 337, 338, 339,
    340, 341, 342,
];
const STRUCTURAL_RANGES: [Range<u16>; 3] = [512..522, 529..533, 34675..34676];

const MAX_IFD_CHAIN: usize = 16;
const MAX_NESTING: usize = 4;
const MAX_ENTRIES: usize = 4096;

#[derive(Clone, Copy)]
struct Order {
    little: bool,
}

impl Order {
    fn read_u16(self, data: &[u8], at: usize) -> Option<u16> {
        let bytes: [u8; 2] = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    }

    fn read_u32(self, data: &[u8], at: usize) -> Option<u32> {
        let bytes: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    }

    fn write_u16(self, data: &mut [u8], at: usize, value: u16) {
        let bytes = if self.little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        };
        data[at..at + 2].copy_from_slice(&bytes);
    }
}

#[derive(Clone, Copy)]
struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    value_at: usize,
}

struct Ifd {
    offset: usize,
    entries: Vec<Entry>,
    next_at: usize,
}

impl Ifd {
    fn entry_at(&self, index: usize) -> usize {
        self.offset + 2 + index * 12
    }
}

fn header(data: &[u8]) -> Option<(Order, usize)> {
    let little = match data.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let order = Order { little };
    Some((order, order.read_u32(data, 4)? as usize))
}

pub fn is_tiff(data: &[u8]) -> bool {
    header(data).is_some()
}

fn read_ifd(order: Order, data: &[u8], offset: usize) -> Option<Ifd> {
    let count = order.read_u16(data, offset)? as usize;
    if count > MAX_ENTRIES {
        return None;
    }
    let entries = (0..count)
        .map(|index| {
            let at = offset + 2 + index * 12;
            Some(Entry {
                tag: order.read_u16(data, at)?,
                kind: order.read_u16(data, at + 2)?,
                count: order.read_u32(data, at + 4)?,
                value_at: at + 8,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let next_at = offset + 2 + count * 12;
    order.read_u32(data, next_at)?;
    Some(Ifd {
        offset,
        entries,
        next_at,
    })
}

fn kind_size(kind: u16) -> usize {
    match kind {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 | 16..=18 => 8,
        _ => 1,
    }
}

fn external_value(order: Order, data: &[u8], entry: &Entry) -> Option<Range<usize>> {
    let length = kind_size(entry.kind).checked_mul(entry.count as usize)?;
    if length <= 4 {
        return None;
    }
    let start = order.read_u32(data, entry.value_at)? as usize;
    let end = start.checked_add(length)?;
    (end <= data.len()).then_some(start..end)
}

fn ifds(order: Order, data: &[u8], first: usize) -> Vec<Ifd> {
    let mut found = Vec::new();
    let mut offset = first;
    while found.len() < MAX_IFD_CHAIN && offset != 0 {
        let Some(ifd) = read_ifd(order, data, offset) else {
            break;
        };
        let next = order.read_u32(data, ifd.next_at).unwrap_or(0) as usize;
        found.push(ifd);
        if found.iter().any(|seen| seen.offset == next) {
            break;
        }
        offset = next;
    }
    found
}

fn pointer(order: Order, data: &[u8], entry: &Entry) -> Option<usize> {
    let target = order.read_u32(data, entry.value_at)? as usize;
    (target != 0).then_some(target)
}

fn holds_a_value(order: Order, data: &[u8], entry: &Entry) -> bool {
    if entry.count == 0 {
        return false;
    }
    if !matches!(entry.kind, 5 | 10) {
        return true;
    }
    external_value(order, data, entry).is_some_and(|range| {
        data[range].chunks_exact(8).any(|pair| {
            order
                .read_u32(pair, 4)
                .is_some_and(|denominator| denominator != 0)
        })
    })
}

fn has_position(order: Order, data: &[u8], gps_offset: usize) -> bool {
    read_ifd(order, data, gps_offset).is_some_and(|gps| {
        gps.entries.iter().any(|entry| {
            GPS_POSITION_TAGS.contains(&entry.tag) && holds_a_value(order, data, entry)
        })
    })
}

pub fn carries_location(data: &[u8]) -> bool {
    let Some((order, first)) = header(data) else {
        return false;
    };
    ifds(order, data, first).iter().any(|ifd| {
        let in_gps_block = ifd
            .entries
            .iter()
            .filter(|entry| entry.tag == TAG_GPS_IFD)
            .filter_map(|entry| pointer(order, data, entry))
            .any(|gps_offset| has_position(order, data, gps_offset));
        in_gps_block
            || ifd
                .entries
                .iter()
                .filter(|entry| entry.tag == TAG_XMP)
                .filter_map(|entry| external_value(order, data, entry))
                .any(|range| xmp::carries_location(&data[range]))
    })
}

fn ascii<'a>(order: Order, data: &'a [u8], entry: &Entry) -> Option<&'a [u8]> {
    if entry.kind != KIND_ASCII {
        return None;
    }
    let length = entry.count as usize;
    let range = if length <= 4 {
        entry.value_at..entry.value_at.checked_add(length)?
    } else {
        external_value(order, data, entry)?
    };
    let text = data.get(range)?;
    Some(text.split(|&byte| byte == 0).next().unwrap_or_default())
}

fn text_of<'a>(order: Order, data: &'a [u8], ifd: &Ifd, tag: u16) -> Option<&'a [u8]> {
    let entry = ifd.entries.iter().find(|entry| entry.tag == tag)?;
    ascii(order, data, entry)
}

pub fn capture_time(data: &[u8]) -> Option<CaptureTime> {
    let (order, first) = header(data)?;
    let main = read_ifd(order, data, first)?;
    let exif = main
        .entries
        .iter()
        .find(|entry| entry.tag == TAG_EXIF_IFD)
        .and_then(|entry| pointer(order, data, entry))
        .and_then(|offset| read_ifd(order, data, offset));
    let main = Some(main);
    let candidates = [
        (&exif, TAG_DATE_TIME_ORIGINAL, TAG_OFFSET_TIME_ORIGINAL),
        (&exif, TAG_DATE_TIME_DIGITIZED, TAG_OFFSET_TIME_DIGITIZED),
        (&main, TAG_DATE_TIME, TAG_OFFSET_TIME),
    ];
    candidates.iter().find_map(|(ifd, date_tag, offset_tag)| {
        let ifd = ifd.as_ref()?;
        let offsets = exif.as_ref().unwrap_or(ifd);
        let text = text_of(order, data, ifd, *date_tag)?;
        CaptureTime::from_exif(text, text_of(order, data, offsets, *offset_tag))
    })
}

pub fn orientation(data: &[u8]) -> Option<u16> {
    let (order, first) = header(data)?;
    let ifd = read_ifd(order, data, first)?;
    let entry = ifd
        .entries
        .iter()
        .find(|entry| entry.tag == TAG_ORIENTATION && entry.kind == 3 && entry.count == 1)?;
    let value = order.read_u16(data, entry.value_at)?;
    (1..=8).contains(&value).then_some(value)
}

pub fn minimal_orientation(orientation: u16) -> Vec<u8> {
    let mut blob = Vec::with_capacity(26);
    blob.extend_from_slice(b"II*\0");
    blob.extend_from_slice(&8u32.to_le_bytes());
    blob.extend_from_slice(&1u16.to_le_bytes());
    blob.extend_from_slice(&TAG_ORIENTATION.to_le_bytes());
    blob.extend_from_slice(&3u16.to_le_bytes());
    blob.extend_from_slice(&1u32.to_le_bytes());
    blob.extend_from_slice(&orientation.to_le_bytes());
    blob.extend_from_slice(&[0, 0]);
    blob.extend_from_slice(&0u32.to_le_bytes());
    blob
}

fn erase_ifd(order: Order, data: &mut [u8], offset: usize, depth: usize) {
    let Some(ifd) = read_ifd(order, data, offset) else {
        return;
    };
    for entry in &ifd.entries {
        let nested = matches!(
            entry.tag,
            TAG_EXIF_IFD | TAG_GPS_IFD | TAG_INTEROP_IFD
        );
        if nested && depth < MAX_NESTING {
            if let Some(target) = pointer(order, data, entry) {
                erase_ifd(order, data, target, depth + 1);
            }
        }
        if let Some(range) = external_value(order, data, entry) {
            data[range].fill(0);
        }
    }
    let end = ifd.next_at + 4;
    data[ifd.offset..end].fill(0);
}

fn drop_entry(order: Order, data: &mut [u8], offset: usize, index: usize, tag: u16) -> bool {
    let Some(ifd) = read_ifd(order, data, offset) else {
        return false;
    };
    if ifd.entries.get(index).map(|entry| entry.tag) != Some(tag) {
        return false;
    }
    let after_entry = ifd.entry_at(index + 1);
    let end = ifd.next_at + 4;
    data.copy_within(after_entry..end, after_entry - 12);
    data[end - 12..end].fill(0);
    order.write_u16(data, offset, (ifd.entries.len() - 1) as u16);
    true
}

fn erase_matching(data: &mut [u8], wanted: impl Fn(&Entry) -> bool) -> bool {
    let Some((order, first)) = header(data) else {
        return false;
    };
    let offsets: Vec<usize> = ifds(order, data, first)
        .iter()
        .map(|ifd| ifd.offset)
        .collect();
    let mut changed = false;
    for offset in offsets {
        while let Some((index, entry)) = read_ifd(order, data, offset).and_then(|ifd| {
            ifd.entries
                .iter()
                .enumerate()
                .find(|(_, entry)| wanted(entry))
                .map(|(index, entry)| (index, *entry))
        }) {
            let nested = matches!(
                entry.tag,
                TAG_EXIF_IFD | TAG_GPS_IFD | TAG_INTEROP_IFD
            );
            if nested {
                if let Some(target) = pointer(order, data, &entry) {
                    erase_ifd(order, data, target, 1);
                }
            }
            if let Some(range) = external_value(order, data, &entry) {
                data[range].fill(0);
            }
            if !drop_entry(order, data, offset, index, entry.tag) {
                break;
            }
            changed = true;
        }
    }
    changed
}

fn blank_xmp_locations(data: &mut [u8]) -> bool {
    let Some((order, first)) = header(data) else {
        return false;
    };
    let ranges: Vec<Range<usize>> = ifds(order, data, first)
        .iter()
        .flat_map(|ifd| ifd.entries.iter())
        .filter(|entry| entry.tag == TAG_XMP)
        .filter_map(|entry| external_value(order, data, entry))
        .collect();
    let mut changed = false;
    for range in ranges {
        changed |= xmp::blank_location(&mut data[range]);
    }
    changed
}

pub fn remove_gps(data: &mut [u8]) -> bool {
    let removed = erase_matching(data, |entry| entry.tag == TAG_GPS_IFD);
    blank_xmp_locations(data) || removed
}

pub fn keep_structure_only(data: &mut [u8]) -> bool {
    erase_matching(data, |entry| {
        !STRUCTURAL_TAGS.contains(&entry.tag)
            && !STRUCTURAL_RANGES
                .iter()
                .any(|range| range.contains(&entry.tag))
    })
}
