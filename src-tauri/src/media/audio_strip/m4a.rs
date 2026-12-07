//! An M4A's AAC sound as plain ADTS frames: the codec settings come from the audio track's `esds`, and each
//! sample is read where the sample tables place it, inside `mdat`. Nothing else in the file (`udta`, `meta`,
//! location, device, cover art, other tracks) is read into the copy.

use super::unreadable;

#[derive(Clone, Copy)]
struct Mp4Box<'a> {
    kind: [u8; 4],
    /// Offset of `data` in the whole file.
    at: usize,
    data: &'a [u8],
}

fn not_aac() -> String {
    "Cloud AI sends M4A files only when they hold AAC sound, so this one wasn't sent.".into()
}

fn be32(bytes: &[u8]) -> usize {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize
}

/// The boxes that exactly tile `bytes`, which start at `base` in the file.
fn boxes(bytes: &[u8], base: usize) -> Result<Vec<Mp4Box<'_>>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let head = bytes.get(at..at + 8).ok_or_else(unreadable)?;
        let (header, size) = match be32(head) {
            0 => (8, bytes.len() - at),
            1 => {
                let large = bytes.get(at + 8..at + 16).ok_or_else(unreadable)?;
                let large = u64::from_be_bytes(large.try_into().unwrap_or_default());
                (16, usize::try_from(large).map_err(|_| unreadable())?)
            }
            size => (8, size),
        };
        if size < header || size > bytes.len() - at {
            return Err(unreadable());
        }
        out.push(Mp4Box {
            kind: head[4..8].try_into().unwrap_or_default(),
            at: base + at + header,
            data: &bytes[at + header..at + size],
        });
        at += size;
    }
    Ok(out)
}

fn children(parent: Mp4Box<'_>) -> Result<Vec<Mp4Box<'_>>, String> {
    boxes(parent.data, parent.at)
}

fn only<'a>(list: &[Mp4Box<'a>], kind: &[u8; 4]) -> Result<Mp4Box<'a>, String> {
    let mut found = list.iter().filter(|b| &b.kind == kind);
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(*one),
        _ => Err(unreadable()),
    }
}

/// A full box's payload after its version and flags, holding exactly `entry` bytes per counted entry.
fn table(full_box: Mp4Box<'_>, head: usize, entry: usize) -> Result<(usize, &[u8]), String> {
    let data = full_box.data;
    let count = be32(data.get(head - 4..head).ok_or_else(unreadable)?);
    if count
        .checked_mul(entry)
        .and_then(|size| size.checked_add(head))
        != Some(data.len())
    {
        return Err(unreadable());
    }
    Ok((count, &data[head..]))
}

pub(super) fn adts(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let top = boxes(bytes, 0)?;
    if top.first().map(|b| &b.kind) != Some(b"ftyp") {
        return Err(unreadable());
    }
    let media: Vec<_> = top
        .iter()
        .filter(|b| &b.kind == b"mdat")
        .map(|b| b.at..b.at + b.data.len())
        .collect();
    let mut sound = None;
    for trak in children(only(&top, b"moov")?)?
        .into_iter()
        .filter(|b| &b.kind == b"trak")
    {
        let mdia = children(only(&children(trak)?, b"mdia")?)?;
        if only(&mdia, b"hdlr")?.data.get(8..12) == Some(b"soun")
            && sound.replace(only(&mdia, b"minf")?).is_some()
        {
            return Err(unreadable());
        }
    }
    let tables = children(only(&children(sound.ok_or_else(not_aac)?)?, b"stbl")?)?;
    let header = adts_header(only(&tables, b"stsd")?)?;

    let stsz = only(&tables, b"stsz")?;
    let fixed = be32(stsz.data.get(4..8).ok_or_else(unreadable)?);
    let (count, listed) = table(stsz, 12, if fixed == 0 { 4 } else { 0 })?;
    if fixed > 0 && count > bytes.len() / fixed {
        return Err(unreadable());
    }
    let size_of = |sample: usize| {
        if fixed == 0 {
            be32(&listed[sample * 4..])
        } else {
            fixed
        }
    };
    let offsets: Vec<usize> = match (only(&tables, b"stco"), only(&tables, b"co64")) {
        (Ok(stco), Err(_)) => table(stco, 8, 4)?.1.chunks(4).map(be32).collect(),
        (Err(_), Ok(co64)) => table(co64, 8, 8)?
            .1
            .chunks(8)
            .map(|c| {
                usize::try_from(u64::from_be_bytes(c.try_into().unwrap_or_default()))
                    .unwrap_or(usize::MAX)
            })
            .collect(),
        _ => return Err(unreadable()),
    };
    // Runs of chunks: (first chunk, samples per chunk), first chunks rising from 1, one sample description.
    let runs: Vec<(usize, usize)> = table(only(&tables, b"stsc")?, 8, 12)?
        .1
        .chunks(12)
        .map(|run| (be32(run), be32(&run[4..]), be32(&run[8..])))
        .map(|(first, per_chunk, description)| {
            if description == 1 && per_chunk > 0 {
                Ok((first, per_chunk))
            } else {
                Err(unreadable())
            }
        })
        .collect::<Result<_, _>>()?;
    if runs.first().map(|run| run.0) != Some(1)
        || runs.windows(2).any(|pair| pair[0].0 >= pair[1].0)
        || count == 0
    {
        return Err(unreadable());
    }

    let mut out = Vec::with_capacity(bytes.len());
    let (mut sample, mut run, mut previous_end) = (0, 0, 0);
    for (index, offset) in offsets.iter().enumerate() {
        while runs.get(run + 1).is_some_and(|next| next.0 <= index + 1) {
            run += 1;
        }
        // Chunks follow one another without overlapping, so the copy is never larger than `mdat`.
        if *offset < previous_end {
            return Err(unreadable());
        }
        let mut at = *offset;
        for _ in 0..runs[run].1 {
            if sample >= count {
                return Err(unreadable());
            }
            let size = size_of(sample);
            // ADTS holds at most 8,191 bytes with its 7-byte header.
            if !(1..=(1 << 13) - 8).contains(&size) {
                return Err(unreadable());
            }
            let end = at.checked_add(size).ok_or_else(unreadable)?;
            let length = size + 7;
            if !media.iter().any(|m| m.start <= at && end <= m.end) {
                return Err(unreadable());
            }
            out.extend_from_slice(&[
                0xFF,
                0xF1,
                header[0],
                header[1] | (length >> 11) as u8,
                (length >> 3) as u8,
                ((length & 7) << 5) as u8 | 0x1F,
                0xFC,
            ]);
            out.extend_from_slice(&bytes[at..end]);
            at = end;
            sample += 1;
        }
        previous_end = at;
    }
    if sample != count || count == 0 {
        return Err(unreadable());
    }
    Ok(out)
}

/// The fixed bytes 2 and 3 of every ADTS header, from the one `mp4a` entry's AudioSpecificConfig.
fn adts_header(stsd: Mp4Box<'_>) -> Result<[u8; 2], String> {
    if stsd.data.get(4..8).map(be32) != Some(1) {
        return Err(unreadable());
    }
    let entries = boxes(&stsd.data[8..], stsd.at + 8)?;
    let [entry] = entries.as_slice() else {
        return Err(unreadable());
    };
    if &entry.kind != b"mp4a" {
        return Err(not_aac());
    }
    // SampleEntry and AudioSampleEntry fields come first: 28 bytes, plus 16 or 36 in QuickTime's versions 1 and 2.
    let version = entry.data.get(8..10).ok_or_else(unreadable)?;
    let skip = match version {
        [0, 0] => 28,
        [0, 1] => 44,
        [0, 2] => 64,
        _ => return Err(unreadable()),
    };
    let inner = boxes(
        entry.data.get(skip..).ok_or_else(unreadable)?,
        entry.at + skip,
    )?;
    let esds = match only(&inner, b"esds") {
        Ok(esds) => esds,
        Err(_) => only(&children(only(&inner, b"wave")?)?, b"esds")?,
    };
    let es = descriptor(esds.data.get(4..).ok_or_else(unreadable)?, 0x03)?;
    let flags = *es.get(2).ok_or_else(unreadable)?;
    let mut at = 3;
    if flags & 0x80 != 0 {
        at += 2;
    }
    if flags & 0x40 != 0 {
        at += 1 + *es.get(at).ok_or_else(unreadable)? as usize;
    }
    if flags & 0x20 != 0 {
        at += 2;
    }
    let config = descriptor(es.get(at..).ok_or_else(unreadable)?, 0x04)?;
    if config.first() != Some(&0x40) {
        return Err(not_aac());
    }
    let audio = descriptor(config.get(13..).ok_or_else(unreadable)?, 0x05)?;
    let [first, second, ..] = audio else {
        return Err(unreadable());
    };
    let object = first >> 3;
    let rate = ((first & 7) << 1) | (second >> 7);
    let channels = (second >> 3) & 0x0F;
    // ADTS carries AAC Main, LC, SSR and LTP, a listed sample rate and a standard channel layout.
    if !(1..=4).contains(&object) {
        return Err(not_aac());
    }
    if rate > 12 || !(1..=7).contains(&channels) {
        return Err(unreadable());
    }
    Ok([
        ((object - 1) << 6) | (rate << 2) | (channels >> 2),
        (channels & 3) << 6,
    ])
}

/// The body of an MPEG-4 descriptor with `tag` at the start of `bytes`.
fn descriptor(bytes: &[u8], tag: u8) -> Result<&[u8], String> {
    if bytes.first() != Some(&tag) {
        return Err(unreadable());
    }
    let mut length = 0;
    let mut at = 1;
    loop {
        let byte = *bytes.get(at).ok_or_else(unreadable)?;
        length = (length << 7) | (byte & 0x7F) as usize;
        at += 1;
        if byte & 0x80 == 0 {
            break;
        }
        if at > 4 {
            return Err(unreadable());
        }
    }
    bytes.get(at..at + length).ok_or_else(unreadable)
}
