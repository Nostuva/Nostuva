//! Builds the copy of a recording that cloud AI sends from its sound alone, so tags, cover art, a location,
//! the device and anything else stored inside the file are left out by construction. Every byte sent comes
//! from a part that parsed fully; a file that doesn't parse, or a format without a safe rebuild, is refused.
//! The stored file is never changed.

/// Fails for a format whose details can't be left out, before the file is read.
pub fn check(format: &str) -> Result<(), String> {
    let name = match format {
        "ogg" | "mp3" | "aac" | "wav" | "m4a" => return Ok(()),
        "flac" => "FLAC",
        "aiff" => "AIFF",
        other => other,
    };
    Err(format!(
        "Cloud AI doesn't send {name} files yet: the details stored inside them, such as a location, can't be left out safely."
    ))
}

/// The format of the copy `strip` makes: an M4A goes as the AAC frames it holds.
pub fn sent_format(format: &str) -> &str {
    if format == "m4a" {
        "aac"
    } else {
        format
    }
}

/// The copy of `bytes` to send, in `sent_format(format)`, rebuilt from the sound alone.
pub fn strip(format: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
    check(format)?;
    match format {
        "ogg" => opus(bytes),
        "m4a" => m4a::adts(bytes),
        "mp3" => frames(bytes, mp3_frame),
        "aac" => frames(bytes, adts_frame),
        _ => wav(bytes),
    }
}

fn unreadable() -> String {
    "Nostuva couldn't read every part of this recording, so it wasn't sent.".into()
}

// ---------- MP3 and AAC: only whole, consistent audio frames are kept ----------

/// A frame's length and the fields every frame of one stream shares, or `None` if `h` isn't a frame header.
type FrameHeader = fn(&[u8]) -> Option<(usize, u32)>;

fn mp3_frame(h: &[u8]) -> Option<(usize, u32)> {
    const MPEG1: [u32; 14] = [
        32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    const MPEG2: [u32; 14] = [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let h = h.get(..4)?;
    let version = (h[1] >> 3) & 3; // 0: MPEG 2.5, 1: reserved, 2: MPEG 2, 3: MPEG 1
    let layer_three = (h[1] >> 1) & 3 == 1;
    let (bitrate, rate) = ((h[2] >> 4) as usize, ((h[2] >> 2) & 3) as usize);
    if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 || version == 1 || !layer_three || h[3] & 3 == 2 {
        return None;
    }
    let table = if version == 3 { MPEG1 } else { MPEG2 };
    let kbps = table.get(bitrate.checked_sub(1)?)?;
    let hz = [44_100u32, 48_000, 32_000].get(rate)? >> [2, 0, 1, 0][version as usize];
    let samples = if version == 3 { 144 } else { 72 };
    let length = samples * kbps * 1000 / hz + ((h[2] >> 1) & 1) as u32;
    Some((
        length as usize,
        // Stereo frames may switch between plain and joint stereo; mono never changes.
        u32::from_be_bytes([0, h[1], h[2] & 0x0C, (h[3] & 0xC0 == 0xC0) as u8]),
    ))
}

fn adts_frame(h: &[u8]) -> Option<(usize, u32)> {
    let h = h.get(..7)?;
    let length = ((h[3] as usize & 3) << 11) | ((h[4] as usize) << 3) | (h[5] as usize >> 5);
    let header = if h[1] & 1 == 0 { 9 } else { 7 };
    if h[0] != 0xFF || h[1] & 0xF6 != 0xF0 || (h[2] >> 2) & 0x0F > 12 || length <= header {
        return None;
    }
    Some((length, u32::from_be_bytes([0, h[1], h[2], h[3] & 0xC0])))
}

/// Skips leading ID3v2 tags, then keeps frames up to the end of the sound. What follows the last frame
/// is never sent, and must be the end of the file, a cut-off final frame, or a known tag.
fn frames(bytes: &[u8], header: FrameHeader) -> Result<Vec<u8>, String> {
    let mut body = bytes;
    while body.starts_with(b"ID3") {
        body = body.get(id3_length(body)?..).ok_or_else(unreadable)?;
    }
    let (_, stream) = header(body).ok_or_else(unreadable)?;
    let mut kept = Vec::new();
    while let Some((length, _)) = header(body).filter(|(_, fields)| *fields == stream) {
        let Some(frame) = body.get(..length) else {
            break;
        };
        kept.push(frame);
        body = &body[length..];
    }
    let cut_off = header(body).is_some_and(|(length, _)| length > body.len());
    let tag = [b"TAG".as_slice(), b"ID3", b"APETAGEX", b"LYRICSBEGIN"]
        .iter()
        .any(|t| body.starts_with(t));
    if !(body.is_empty() || cut_off || tag) {
        return Err(unreadable());
    }
    // An encoder's summary frame (Xing, Info or VBRI) holds no sound.
    if kept.first().is_some_and(|first| {
        [b"Xing", b"Info", b"VBRI"]
            .iter()
            .any(|m| first.windows(4).any(|w| w == *m))
    }) {
        kept.remove(0);
    }
    if kept.is_empty() {
        return Err(unreadable());
    }
    Ok(kept.concat())
}

fn id3_length(tag: &[u8]) -> Result<usize, String> {
    let head = tag.get(..10).ok_or_else(unreadable)?;
    if !(2..=4).contains(&head[3]) || head[4] == 0xFF || head[6..10].iter().any(|b| b & 0x80 != 0) {
        return Err(unreadable());
    }
    let size = head[6..10]
        .iter()
        .fold(0, |size, b| (size << 7) | *b as usize);
    let footer = if head[3] == 4 && head[5] & 0x10 != 0 {
        10
    } else {
        0
    };
    Ok(10 + size + footer)
}

// ---------- WAV: a new file from the format description and the samples ----------

fn wav(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let le32 = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
    let le16 = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]) as usize;
    if bytes.len() < 12
        || &bytes[..4] != b"RIFF"
        || &bytes[8..12] != b"WAVE"
        || le32(&bytes[4..]).checked_add(8) != Some(bytes.len())
    {
        return Err(unreadable());
    }
    let (mut format, mut samples) = (None, None);
    let mut at = 12;
    while at < bytes.len() {
        let head = bytes.get(at..at + 8).ok_or_else(unreadable)?;
        let size = le32(&head[4..]);
        let data = bytes
            .get(at + 8..)
            .and_then(|rest| rest.get(..size))
            .ok_or_else(unreadable)?;
        let slot = match &head[..4] {
            b"fmt " => Some(&mut format),
            b"data" => Some(&mut samples),
            _ => None,
        };
        if slot.is_some_and(|slot| slot.replace(data).is_some()) {
            return Err(unreadable());
        }
        at += 8 + size + (size & 1);
    }
    let (Some(format), Some(samples)) = (format, samples) else {
        return Err(unreadable());
    };
    if at != bytes.len() || format.len() < 16 || samples.is_empty() {
        return Err(unreadable());
    }
    let (tag, channels, rate, byte_rate, align, bits) = (
        le16(format),
        le16(&format[2..]),
        le32(&format[4..]),
        le32(&format[8..]),
        le16(&format[12..]),
        le16(&format[14..]),
    );
    let extra = format.get(16..18).map_or(0, le16);
    let valid = match (tag, format.len()) {
        (1 | 3, 16) => true,
        (1 | 3, 18) => extra == 0,
        // WAVE_FORMAT_EXTENSIBLE: valid bits, a speaker mask and the PCM or float sub-format GUID.
        (0xFFFE, 40) => {
            let guid = [
                0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
            ];
            extra == 22
                && (1..=bits).contains(&le16(&format[18..]))
                && le32(&format[20..]) < 1 << 18
                && matches!(format[24], 1 | 3)
                && format[25..40] == guid
        }
        _ => false,
    };
    let wide = |value: usize| value as u64;
    if !valid
        || channels == 0
        || rate == 0
        || bits == 0
        || bits % 8 != 0
        || wide(align) != wide(channels) * wide(bits) / 8
        || wide(byte_rate) != wide(rate) * wide(align)
        || samples.len() % align != 0
    {
        return Err(unreadable());
    }
    let mut out = Vec::with_capacity(44 + format.len() + samples.len());
    let length = 4 + 8 + format.len() + 8 + samples.len() + (samples.len() & 1);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(length as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    for (id, data) in [(b"fmt ", format), (b"data", samples)] {
        out.extend_from_slice(id);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    if samples.len() & 1 == 1 {
        out.push(0);
    }
    Ok(out)
}

// ---------- Ogg Opus: the identification header, an empty comment header, then the audio pages ----------

const SERIAL: [u8; 4] = [1, 0, 0, 0];
const CONTINUED: u8 = 0x01;
const FIRST: u8 = 0x02;
const LAST: u8 = 0x04;

struct Page<'a> {
    header_type: u8,
    granule: [u8; 8],
    lacing: &'a [u8],
    data: &'a [u8],
}

impl Page<'_> {
    fn ends_packet(&self) -> bool {
        self.lacing.last().is_some_and(|value| *value < 255)
    }
}

/// Every page, checked: one stream, pages in order with valid checksums, the first flag only on the
/// first page, the last flag only on the last, and nothing between or after the pages.
fn ogg_pages(bytes: &[u8]) -> Result<Vec<Page<'_>>, String> {
    let mut pages = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let head = bytes.get(at..at + 27).ok_or_else(unreadable)?;
        let lacing = bytes
            .get(at + 27..at + 27 + head[26] as usize)
            .ok_or_else(unreadable)?;
        let end = at + 27 + lacing.len() + lacing.iter().map(|v| *v as usize).sum::<usize>();
        let page = bytes.get(at..end).ok_or_else(unreadable)?;
        let mut zeroed = page.to_vec();
        zeroed[22..26].fill(0);
        let sequence = u32::from_le_bytes([head[18], head[19], head[20], head[21]]);
        let header_type = head[5];
        if &head[..5] != b"OggS\0"
            || header_type & !(CONTINUED | FIRST | LAST) != 0
            || head[14..18] != bytes[14..18]
            || sequence as usize != pages.len()
            || ogg_crc(&zeroed).to_le_bytes() != head[22..26]
            || (header_type & FIRST != 0) != (at == 0)
            || (header_type & LAST != 0 && end != bytes.len())
        {
            return Err(unreadable());
        }
        pages.push(Page {
            header_type,
            granule: head[6..14].try_into().unwrap_or_default(),
            lacing,
            data: &page[27 + lacing.len()..],
        });
        at = end;
    }
    Ok(pages)
}

fn opus(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let pages = ogg_pages(bytes)?;
    let first = pages.first().ok_or_else(unreadable)?;
    let head = first.data;
    if !head.starts_with(b"OpusHead") {
        return Err("Cloud AI sends Ogg files only when they hold Opus sound, like Nostuva's own recordings.".into());
    }
    // OpusHead: 19 bytes for mono or stereo (family 0), or a channel table for up to 8 channels (family 1).
    let channels = *head.get(9).ok_or_else(unreadable)? as usize;
    let layout_holds = match head.get(18) {
        Some(0) => head.len() == 19 && channels <= 2,
        Some(1) if head.len() == 21 + channels && channels <= 8 => {
            let (streams, coupled) = (head[19] as usize, head[20] as usize);
            streams > 0
                && coupled <= streams
                && head[21..]
                    .iter()
                    .all(|index| *index == 255 || (*index as usize) < streams + coupled)
        }
        _ => false,
    };
    let one_packet = first.lacing.iter().filter(|v| **v < 255).count() == 1 && first.ends_packet();
    if first.header_type != FIRST
        || !layout_holds
        || head[8] & 0xF0 != 0
        || channels == 0
        || !one_packet
    {
        return Err(unreadable());
    }
    // The comment header starts on the second page and must end exactly where a page ends.
    let comments = pages[1..]
        .iter()
        .position(|page| page.lacing.iter().any(|v| *v < 255))
        .ok_or_else(unreadable)?
        + 1;
    let audio = &pages[comments + 1..];
    if !pages[1].data.starts_with(b"OpusTags")
        || pages[1].header_type & CONTINUED != 0
        || pages[2..=comments]
            .iter()
            .any(|page| page.header_type & CONTINUED == 0)
        || !pages[comments].ends_packet()
        || pages[comments].lacing.iter().filter(|v| **v < 255).count() != 1
        || audio
            .first()
            .is_none_or(|page| page.header_type & CONTINUED != 0)
        || !audio.last().is_some_and(Page::ends_packet)
    {
        return Err(unreadable());
    }
    for page in audio {
        let no_packet_ends = page.lacing.iter().all(|v| *v == 255);
        if no_packet_ends != (page.granule == [0xFF; 8]) {
            return Err(unreadable());
        }
    }

    let mut out = Vec::with_capacity(bytes.len());
    write_page(&mut out, FIRST, [0; 8], 0, first.lacing, head);
    let empty_tags = [b"OpusTags".as_slice(), &[0; 8]].concat();
    write_page(
        &mut out,
        0,
        [0; 8],
        1,
        &[empty_tags.len() as u8],
        &empty_tags,
    );
    for (index, page) in audio.iter().enumerate() {
        write_page(
            &mut out,
            page.header_type,
            page.granule,
            index as u32 + 2,
            page.lacing,
            page.data,
        );
    }
    Ok(out)
}

fn write_page(
    out: &mut Vec<u8>,
    header_type: u8,
    granule: [u8; 8],
    sequence: u32,
    lacing: &[u8],
    data: &[u8],
) {
    let start = out.len();
    out.extend_from_slice(b"OggS\0");
    out.push(header_type);
    out.extend_from_slice(&granule);
    out.extend_from_slice(&SERIAL);
    out.extend_from_slice(&sequence.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.push(lacing.len() as u8);
    out.extend_from_slice(lacing);
    out.extend_from_slice(data);
    let crc = ogg_crc(&out[start..]);
    out[start + 22..start + 26].copy_from_slice(&crc.to_le_bytes());
}

fn ogg_crc(bytes: &[u8]) -> u32 {
    let mut crc = 0u32;
    for byte in bytes {
        crc ^= (*byte as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
    }
    crc
}

mod m4a;

#[cfg(test)]
mod tests;
