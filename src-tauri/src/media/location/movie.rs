use std::ops::Range;

use super::isobmff::movie_created_at_unix_seconds;

#[derive(Default)]
pub(super) struct MovieDetails {
    pub camera: Option<String>,
    pub place: Option<String>,
    pub video: Option<String>,
    pub sound: Option<String>,
    pub embedded: bool,
}

struct Atom {
    kind: [u8; 4],
    at: usize,
    data: Range<usize>,
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn atoms(bytes: &[u8], range: Range<usize>) -> Option<Vec<Atom>> {
    let mut result = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let size = number(bytes, at)? as usize;
        let kind = bytes.get(at + 4..at + 8)?.try_into().ok()?;
        let header = if size == 1 { 16 } else { 8 };
        let size = match size {
            0 => range.end - at,
            1 => usize::try_from(u64::from_be_bytes(
                bytes.get(at + 8..at + 16)?.try_into().ok()?,
            ))
            .ok()?,
            other => other,
        };
        let end = at.checked_add(size)?;
        if size < header || end > range.end {
            return None;
        }
        result.push(Atom {
            kind,
            at,
            data: at + header..end,
        });
        at = end;
    }
    Some(result)
}

fn find<'a>(atoms: &'a [Atom], name: &[u8; 4]) -> Option<&'a Atom> {
    atoms.iter().find(|item| &item.kind == name)
}

fn children(bytes: &[u8], atom: &Atom) -> Option<Vec<Atom>> {
    atoms(bytes, atom.data.clone())
}

fn tracks(bytes: &[u8], atom: &Atom) -> Option<Vec<Atom>> {
    let list = children(bytes, atom)?;
    children(bytes, find(&list, b"mdia")?)
}

fn handler(bytes: &[u8], media: &[Atom]) -> Option<[u8; 4]> {
    let atom = find(media, b"hdlr")?;
    bytes
        .get(atom.data.start + 8..atom.data.start + 12)?
        .try_into()
        .ok()
}

fn payload(bytes: &[u8], atom: &Atom, skip: usize) -> Option<String> {
    let text = std::str::from_utf8(bytes.get(atom.data.start + skip..atom.data.end)?).ok()?;
    let text = text.trim_matches(|c: char| c.is_control() || c.is_whitespace());
    (!text.is_empty()).then(|| text.chars().take(160).collect())
}

fn read_keys(bytes: &[u8], atom: &Atom, details: &mut MovieDetails) -> Option<()> {
    let metadata =
        atoms(bytes, atom.data.start + 4..atom.data.end).or_else(|| children(bytes, atom))?;
    let keys = find(&metadata, b"keys")?;
    let values = children(bytes, find(&metadata, b"ilst")?)?;
    let keys = atoms(bytes, keys.data.start + 8..keys.data.end)?;
    for (index, key) in keys.iter().enumerate() {
        let name = bytes.get(key.data.clone())?;
        let entry = find(&values, &u32::try_from(index + 1).ok()?.to_be_bytes());
        let value = entry
            .and_then(|entry| children(bytes, entry))
            .and_then(|values| payload(bytes, find(&values, b"data")?, 8));
        match name {
            b"com.apple.quicktime.model" if value.is_some() => details.camera = value,
            b"com.apple.quicktime.location.ISO6709" if value.is_some() => details.place = value,
            _ => {}
        }
    }
    Some(())
}

fn read_movie_tags(bytes: &[u8], list: &[Atom], details: &mut MovieDetails) {
    for atom in list {
        match &atom.kind {
            b"udta" => {
                details.embedded |= !atom.data.is_empty();
                if let Some(nested) = children(bytes, atom) {
                    read_movie_tags(bytes, &nested, details);
                }
            }
            b"meta" => {
                details.embedded = true;
                let _ = read_keys(bytes, atom, details);
            }
            b"\xa9xyz" => details.place = payload(bytes, atom, 4),
            b"\xa9mod" | b"\xa9mak" if details.camera.is_none() => {
                details.camera = payload(bytes, atom, 4)
            }
            b"uuid" | b"XMP_" => details.embedded = true,
            _ => {}
        }
    }
}

fn codec(bytes: &[u8], media: &[Atom], video: bool) -> Option<String> {
    let minf = children(bytes, find(media, b"minf")?)?;
    let table = children(bytes, find(&minf, b"stbl")?)?;
    let description = find(&table, b"stsd")?;
    let entries = atoms(bytes, description.data.start + 8..description.data.end)?;
    let stream = entries.first()?;
    let label = match &stream.kind {
        b"avc1" | b"avc3" => "H.264",
        b"hvc1" | b"hev1" => "HEVC",
        b"vp09" => "VP9",
        b"av01" => "AV1",
        b"mp4a" => "AAC",
        b"alac" => "ALAC",
        b"Opus" => "Opus",
        _ => std::str::from_utf8(&stream.kind).ok()?,
    };
    if !video {
        let channels = bytes
            .get(stream.data.start + 16..stream.data.start + 18)
            .map(|value| u16::from_be_bytes([value[0], value[1]]));
        return Some(match channels {
            Some(1) => format!("{label} · mono"),
            Some(2) => format!("{label} · stereo"),
            Some(n) if n > 2 => format!("{label} · {n} channels"),
            _ => label.into(),
        });
    }
    let mdhd = find(media, b"mdhd")?;
    let offset = if *bytes.get(mdhd.data.start)? == 1 {
        20
    } else {
        12
    };
    let scale = number(bytes, mdhd.data.start + offset)? as f64;
    let rate = find(&table, b"stts").and_then(|timing| {
        let entries = number(bytes, timing.data.start + 4)? as usize;
        let table = bytes.get(timing.data.start + 8..timing.data.end)?;
        if entries.checked_mul(8)? > table.len() {
            return None;
        }
        let (count, ticks) =
            table
                .chunks_exact(8)
                .take(entries)
                .fold((0.0, 0.0), |(count, ticks), entry| {
                    let samples = number(entry, 0).unwrap_or(0) as f64;
                    let delta = number(entry, 4).unwrap_or(0) as f64;
                    (count + samples, ticks + samples * delta)
                });
        (count > 0.0 && ticks > 0.0).then_some(count * scale / ticks)
    });
    Some(match rate {
        Some(rate) if (rate - rate.round()).abs() < 0.01 => format!("{label} · {rate:.0} fps"),
        Some(rate) => format!("{label} · {rate:.2} fps"),
        None => label.into(),
    })
}

pub(super) fn inspect(bytes: &[u8]) -> Option<MovieDetails> {
    let top = atoms(bytes, 0..bytes.len())?;
    let movie = children(bytes, find(&top, b"moov")?)?;
    let mut result = MovieDetails {
        embedded: movie_created_at_unix_seconds(bytes).is_some(),
        ..MovieDetails::default()
    };
    read_movie_tags(bytes, &top, &mut result);
    read_movie_tags(bytes, &movie, &mut result);
    for track in movie.iter().filter(|atom| &atom.kind == b"trak") {
        let media = tracks(bytes, track)?;
        match &handler(bytes, &media)? {
            b"vide" if result.video.is_none() => result.video = codec(bytes, &media, true),
            b"soun" if result.sound.is_none() => result.sound = codec(bytes, &media, false),
            b"vide" | b"soun" => {}
            _ => result.embedded = true,
        }
    }
    Some(result)
}

fn erase(bytes: &mut [u8], atom: &Atom) {
    bytes[atom.at + 4..atom.at + 8].copy_from_slice(b"free");
    bytes[atom.data.clone()].fill(0);
}

fn scrub(bytes: &mut [u8], list: Vec<Atom>, depth: usize) -> Option<()> {
    if depth > 12 {
        return None;
    }
    for atom in list {
        match &atom.kind {
            b"udta" | b"meta" | b"uuid" | b"XMP_" | b"free" | b"skip" | b"wide" => {
                erase(bytes, &atom)
            }
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"moof" | b"traf" => {
                let nested = children(bytes, &atom)?;
                scrub(bytes, nested, depth + 1)?;
            }
            b"mvhd" | b"tkhd" | b"mdhd" => {
                let time_size = match *bytes.get(atom.data.start)? {
                    0 => 8,
                    1 => 16,
                    _ => return None,
                };
                if atom.data.len() < 4 + time_size {
                    return None;
                }
                bytes[atom.data.start + 4..atom.data.start + 4 + time_size].fill(0);
            }
            b"hdlr" => {
                if atom.data.len() < 24 {
                    return None;
                }
                bytes[atom.data.start + 24..atom.data.end].fill(0);
            }
            b"stsd" => {
                let entries = atoms(bytes, atom.data.start + 8..atom.data.end)?;
                for entry in entries {
                    if matches!(
                        &entry.kind,
                        b"avc1"
                            | b"avc3"
                            | b"hvc1"
                            | b"hev1"
                            | b"vp09"
                            | b"av01"
                            | b"mp4v"
                            | b"jpeg"
                    ) {
                        if entry.data.len() < 78 {
                            return None;
                        }
                        bytes[entry.data.start + 42..entry.data.start + 74].fill(0);
                        let nested = atoms(bytes, entry.data.start + 78..entry.data.end)?;
                        scrub(bytes, nested, depth + 1)?;
                    }
                }
            }
            kind if kind[0] == 0xa9 => erase(bytes, &atom),
            _ => {}
        }
    }
    Some(())
}

pub(super) fn strip(bytes: &mut [u8]) -> Result<(), String> {
    let unreadable = || "Metadata could not be removed from this video.".to_string();
    let top = atoms(bytes, 0..bytes.len()).ok_or_else(unreadable)?;
    let movie = find(&top, b"moov")
        .and_then(|atom| children(bytes, atom))
        .ok_or_else(unreadable)?;
    for track in movie.iter().filter(|atom| &atom.kind == b"trak") {
        let kind = tracks(bytes, track)
            .and_then(|media| handler(bytes, &media))
            .ok_or_else(unreadable)?;
        if !matches!(&kind, b"vide" | b"soun") {
            return Err("This video has additional tracks that cannot be cleaned safely.".into());
        }
    }
    scrub(bytes, top, 0).ok_or_else(unreadable)
}
