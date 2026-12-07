use std::ops::Range;

use super::movie::MovieDetails;

const EBML: u64 = 0x1a45dfa3;
const SEGMENT: u64 = 0x18538067;
const INFO: u64 = 0x1549a966;
const TRACKS: u64 = 0x1654ae6b;
const TRACK: u64 = 0xae;
const VOID: u64 = 0xec;

struct Element {
    id: u64,
    whole: Range<usize>,
    data: Range<usize>,
}

fn vint(bytes: &[u8], at: usize, size: bool) -> Option<(u64, usize)> {
    let first = *bytes.get(at)?;
    let width = first.leading_zeros() as usize + 1;
    let marker = 0x80u8.checked_shr((width - 1) as u32)?;
    let first = if size { first ^ marker } else { first };
    let rest = bytes.get(at + 1..at + width)?;
    Some((
        rest.iter()
            .fold(first as u64, |value, byte| value << 8 | *byte as u64),
        width,
    ))
}

fn elements(bytes: &[u8], range: Range<usize>, root: bool) -> Option<Vec<Element>> {
    let mut list = vec![];
    let mut at = range.start;
    while at < range.end {
        let (id, id_width) = vint(bytes, at, false)?;
        let (size, size_width) = vint(bytes, at + id_width, true)?;
        let start = at + id_width + size_width;
        let end = if size == (1 << (7 * size_width)) - 1 {
            if root && id == SEGMENT {
                range.end
            } else {
                return None;
            }
        } else {
            start.checked_add(usize::try_from(size).ok()?)?
        };
        if end > range.end || start > end {
            return None;
        }
        list.push(Element {
            id,
            whole: at..end,
            data: start..end,
        });
        at = end;
    }
    Some(list)
}

pub(super) fn recognizes(bytes: &[u8]) -> bool {
    bytes.starts_with(&(EBML as u32).to_be_bytes())
}

fn find<'a>(list: &'a [Element], id: u64) -> Option<&'a Element> {
    list.iter().find(|entry| entry.id == id)
}

fn children(bytes: &[u8], parent: &Element) -> Option<Vec<Element>> {
    elements(bytes, parent.data.clone(), false)
}

fn segment(bytes: &[u8]) -> Option<Vec<Element>> {
    let top = elements(bytes, 0..bytes.len(), true)?;
    children(bytes, find(&top, SEGMENT)?)
}

fn unsigned(bytes: &[u8], field: &Element) -> Option<u64> {
    if field.data.len() > 8 {
        return None;
    }
    Some(
        bytes[field.data.clone()]
            .iter()
            .fold(0, |value, byte| value << 8 | *byte as u64),
    )
}

fn track_label(bytes: &[u8], fields: &[Element], video: bool) -> Option<String> {
    let id = std::str::from_utf8(&bytes[find(fields, 0x86)?.data.clone()]).ok()?;
    let label = match id {
        "V_MPEG4/ISO/AVC" => "H.264",
        "V_MPEGH/ISO/HEVC" => "HEVC",
        "V_VP8" => "VP8",
        "V_VP9" => "VP9",
        "V_AV1" => "AV1",
        "A_OPUS" => "Opus",
        "A_VORBIS" => "Vorbis",
        "A_AAC" => "AAC",
        "A_FLAC" => "FLAC",
        other => other
            .split_once('_')
            .map(|(_, codec)| codec)
            .unwrap_or(other),
    };
    if video {
        let rate = find(fields, 0x23e383)
            .and_then(|field| unsigned(bytes, field))
            .filter(|value| *value > 0)
            .map(|duration| 1e9 / duration as f64);
        return Some(match rate {
            Some(rate) if (rate - rate.round()).abs() < 0.01 => format!("{label} · {rate:.0} fps"),
            Some(rate) => format!("{label} · {rate:.2} fps"),
            None => label.into(),
        });
    }
    let channels = find(fields, 0xe1)
        .and_then(|element| children(bytes, element))
        .and_then(|fields| unsigned(bytes, find(&fields, 0x9f)?))
        .unwrap_or(1);
    Some(match channels {
        1 => format!("{label} · mono"),
        2 => format!("{label} · stereo"),
        n => format!("{label} · {n} channels"),
    })
}

fn segment_metadata(id: u64) -> bool {
    matches!(id, 0x1254c367 | 0x1043a770 | 0x1941a469)
}

fn info_metadata(id: u64) -> bool {
    matches!(id, 0x4461 | 0x7ba9 | 0x4d80 | 0x5741 | 0x7384)
}

pub(super) fn inspect(bytes: &[u8]) -> Option<MovieDetails> {
    let container = segment(bytes)?;
    let mut details = MovieDetails {
        embedded: container.iter().any(|entry| segment_metadata(entry.id)),
        ..MovieDetails::default()
    };
    if let Some(info) = find(&container, INFO) {
        let fields = children(bytes, info)?;
        details.embedded |= fields.iter().any(|entry| {
            info_metadata(entry.id) && !bytes[entry.data.clone()].iter().all(|byte| *byte == 0)
        });
    }
    for track in children(bytes, find(&container, TRACKS)?)?
        .into_iter()
        .filter(|entry| entry.id == TRACK)
    {
        let fields = children(bytes, &track)?;
        let track_type = unsigned(bytes, find(&fields, 0x83)?)?;
        if track_type == 1 && details.video.is_none() {
            details.video = track_label(bytes, &fields, true);
        }
        if track_type == 2 && details.sound.is_none() {
            details.sound = track_label(bytes, &fields, false);
        }
        details.embedded |= fields
            .iter()
            .any(|field| matches!(field.id, 0x536e | 0x258688));
    }
    Some(details)
}

fn blank(bytes: &mut [u8], item: &Element) -> Option<()> {
    let size = item.whole.len();
    for width in 1..=8 {
        let Some(data) = size.checked_sub(width + 1) else {
            continue;
        };
        let max = (1u64 << (width * 7)) - 1;
        if data as u64 >= max {
            continue;
        }
        let encoded = ((data as u64) | (max + 1)).to_be_bytes();
        let target = &mut bytes[item.whole.clone()];
        target.fill(0);
        target[0] = VOID as u8;
        target[1..1 + width].copy_from_slice(&encoded[8 - width..]);
        return Some(());
    }
    None
}

pub(super) fn strip(bytes: &mut [u8]) -> Option<()> {
    let container = segment(bytes)?;
    for entry in &container {
        if segment_metadata(entry.id) || matches!(entry.id, VOID | 0xbf | 0x114d9b74) {
            blank(bytes, entry)?;
        } else if entry.id == INFO {
            for field in children(bytes, entry)? {
                if matches!(field.id, 0x4d80 | 0x5741) {
                    // Matroska requires these fields. Clear their values in place.
                    bytes[field.data].fill(0);
                } else if info_metadata(field.id) || matches!(field.id, VOID | 0xbf) {
                    blank(bytes, &field)?;
                }
            }
        } else if entry.id == TRACKS {
            for track in children(bytes, entry)? {
                if matches!(track.id, VOID | 0xbf) {
                    blank(bytes, &track)?;
                }
                if track.id != TRACK {
                    continue;
                }
                let fields = children(bytes, &track)?;
                if !matches!(unsigned(bytes, find(&fields, 0x83)?)?, 1 | 2 | 17) {
                    return None;
                }
                for field in fields {
                    if matches!(field.id, 0x536e | 0x258688 | VOID | 0xbf) {
                        blank(bytes, &field)?;
                    }
                }
            }
        }
    }
    Some(())
}
