use super::*;

const LOCATION: &[u8] = b"LOCATION=+51.5074-000.1278/";
const DEVICE: &[u8] = b"Pixel 9 Pro";
const VOICE: &[u8] = include_bytes!("../../../../src/lib/dev/fixtures/voice.ogg");

fn carries(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|window| window == needle)
}

fn assert_clean(sent: &[u8]) {
    for detail in [LOCATION, DEVICE, b"Pixel", b"LAME", b"Lavf"] {
        assert!(
            !carries(sent, detail),
            "{} left in",
            String::from_utf8_lossy(detail)
        );
    }
}

// ---------- Ogg Opus ----------

fn opus_tags(extra: &[u8]) -> Vec<u8> {
    let comments = [
        LOCATION.to_vec(),
        [b"ENCODER=".as_slice(), DEVICE, extra].concat(),
    ];
    let mut packet = b"OpusTags".to_vec();
    packet.extend_from_slice(&(DEVICE.len() as u32).to_le_bytes());
    packet.extend_from_slice(DEVICE);
    packet.extend_from_slice(&(comments.len() as u32).to_le_bytes());
    for comment in &comments {
        packet.extend_from_slice(&(comment.len() as u32).to_le_bytes());
        packet.extend_from_slice(comment);
    }
    packet
}

/// Writes one packet over as many pages as it needs, the way an Ogg muxer does.
fn write_packet(out: &mut Vec<u8>, packet: &[u8], sequence: &mut u32) {
    let mut lacing = vec![255u8; packet.len() / 255];
    lacing.push((packet.len() % 255) as u8);
    let mut rest = packet;
    for (index, chunk) in lacing.chunks(255).enumerate() {
        let size: usize = chunk.iter().map(|v| *v as usize).sum();
        let granule = if chunk.last() == Some(&255) {
            [0xFF; 8]
        } else {
            [0; 8]
        };
        write_page(
            out,
            if index > 0 { CONTINUED } else { 0 },
            granule,
            *sequence,
            chunk,
            &rest[..size],
        );
        rest = &rest[size..];
        *sequence += 1;
    }
}

/// The app's recording with its comment header replaced by `tags`.
fn voice_with(tags: &[u8]) -> Vec<u8> {
    let pages = ogg_pages(VOICE).unwrap();
    let mut out = Vec::new();
    write_page(&mut out, FIRST, [0; 8], 0, pages[0].lacing, pages[0].data);
    let mut sequence = 1;
    write_packet(&mut out, tags, &mut sequence);
    for page in &pages[2..] {
        write_page(
            &mut out,
            page.header_type,
            page.granule,
            sequence,
            page.lacing,
            page.data,
        );
        sequence += 1;
    }
    out
}

fn audio_pages(bytes: &[u8]) -> Vec<(u8, [u8; 8], Vec<u8>, Vec<u8>)> {
    let pages = ogg_pages(bytes).unwrap();
    let audio = pages
        .iter()
        .skip_while(|page| !page.data.starts_with(b"OpusTags"))
        .skip(1);
    audio
        .skip_while(|page| page.header_type & CONTINUED != 0)
        .map(|p| (p.header_type, p.granule, p.lacing.to_vec(), p.data.to_vec()))
        .collect()
}

#[test]
fn an_opus_recording_arrives_without_its_location_or_device() {
    let tagged = voice_with(&opus_tags(b""));
    assert!(
        carries(&tagged, LOCATION) && carries(&tagged, DEVICE),
        "the test file carries both"
    );
    let sent = strip("ogg", &tagged).unwrap();
    assert_clean(&sent);
    assert!(
        ogg_pages(&sent).is_ok(),
        "pages, order and checksums are valid"
    );
    assert_eq!(
        audio_pages(&sent),
        audio_pages(VOICE),
        "the sound is untouched"
    );
    assert_eq!(
        &ogg_pages(&sent).unwrap()[1].data,
        b"OpusTags\0\0\0\0\0\0\0\0"
    );
}

#[test]
fn comments_over_several_pages_such_as_cover_art_are_left_out() {
    let picture = [
        b"METADATA_BLOCK_PICTURE=".as_slice(),
        &vec![b'A'; 70_000],
        DEVICE,
    ]
    .concat();
    let tagged = voice_with(&opus_tags(&picture));
    assert!(
        ogg_pages(&tagged).unwrap()[2].header_type & CONTINUED != 0,
        "the comments span pages"
    );
    let sent = strip("ogg", &tagged).unwrap();
    assert_clean(&sent);
    assert_eq!(audio_pages(&sent), audio_pages(VOICE));
}

#[cfg(audio_capture)]
#[test]
fn a_rebuilt_opus_recording_still_plays_to_the_same_length() {
    let decoded = crate::audio::playback::ogg_opus_to_wav(
        &strip("ogg", &voice_with(&opus_tags(b""))).unwrap(),
    )
    .unwrap();
    assert_eq!(
        decoded.len(),
        crate::audio::playback::ogg_opus_to_wav(VOICE)
            .unwrap()
            .len()
    );
}

#[test]
fn an_ogg_file_that_doesnt_parse_fully_is_refused() {
    let good = voice_with(&opus_tags(b""));
    let pages = ogg_pages(&good).unwrap();
    let rebuilt = |edit: &dyn Fn(usize, &mut u8, &mut [u8; 8])| {
        let mut out = Vec::new();
        for (index, page) in pages.iter().enumerate() {
            let (mut kind, mut granule) = (page.header_type, page.granule);
            edit(index, &mut kind, &mut granule);
            write_page(
                &mut out,
                kind,
                granule,
                index as u32,
                page.lacing,
                page.data,
            );
        }
        out
    };
    let last = pages.len() - 1;
    let mut bad_crc = good.clone();
    bad_crc[good.len() - 1] ^= 1;
    let mut second_stream = good.clone();
    second_stream.extend_from_slice(&good);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("a damaged page", bad_crc),
        ("a chained second stream", second_stream),
        (
            "bytes after the last page",
            [good.clone(), b"ENCODER=Pixel".to_vec()].concat(),
        ),
        (
            "a first flag later on",
            rebuilt(&|i, kind, _| {
                if i == 2 {
                    *kind |= FIRST
                }
            }),
        ),
        (
            "a last flag before the end",
            rebuilt(&|i, kind, _| {
                if i == 1 {
                    *kind |= LAST
                }
            }),
        ),
        (
            "an unknown flag",
            rebuilt(&|i, kind, _| {
                if i == last {
                    *kind |= 0x08
                }
            }),
        ),
        (
            "a page that ends no packet with a position",
            rebuilt(&|i, _, granule| {
                if i == 2 {
                    *granule = [0xFF; 8]
                }
            }),
        ),
        (
            "audio continuing a header",
            rebuilt(&|i, kind, _| {
                if i == 2 {
                    *kind |= CONTINUED
                }
            }),
        ),
        (
            "no audio",
            good[..pages[0].data.len() + 28 + pages[1].data.len() + 28].to_vec(),
        ),
        ("a short identification header", voice_head_of(18)),
        (
            "a channel table holding text",
            voice_with_head(&opus_head(255, b"\x01\x00Pixel 9 Pro")),
        ),
        (
            "a table naming a stream it lacks",
            voice_with_head(&opus_head(1, &[1, 0, 0, 7])),
        ),
        (
            "no streams",
            voice_with_head(&opus_head(1, &[0, 0, 255, 255])),
        ),
    ];
    for (case, file) in cases {
        assert_eq!(strip("ogg", &file).unwrap_err(), unreadable(), "{case}");
    }
    let vorbis = [b"\x01vorbis".as_slice(), &[0; 23]].concat();
    let mut file = Vec::new();
    write_page(&mut file, FIRST, [0; 8], 0, &[vorbis.len() as u8], &vorbis);
    assert!(
        strip("ogg", &file).unwrap_err().contains("Opus"),
        "Vorbis is refused"
    );
}

fn voice_head_of(length: usize) -> Vec<u8> {
    voice_with_head(&ogg_pages(VOICE).unwrap()[0].data[..length])
}

/// The fixture's OpusHead with another mapping family and channel table (`streams, coupled, mapping...`).
fn opus_head(family: u8, table: &[u8]) -> Vec<u8> {
    let mut head = ogg_pages(VOICE).unwrap()[0].data[..18].to_vec();
    head[9] = (table.len() - 2) as u8;
    head.push(family);
    head.extend_from_slice(table);
    head
}

#[test]
fn a_surround_opus_file_keeps_its_valid_channel_table() {
    let sent = strip("ogg", &voice_with_head(&opus_head(1, &[1, 1, 0, 1]))).unwrap();
    assert_eq!(ogg_pages(&sent).unwrap()[0].data[18..], [1, 1, 1, 0, 1]);
}

fn voice_with_head(head: &[u8]) -> Vec<u8> {
    let pages = ogg_pages(VOICE).unwrap();
    let mut out = Vec::new();
    write_page(&mut out, FIRST, [0; 8], 0, &[head.len() as u8], head);
    for (index, page) in pages.iter().enumerate().skip(1) {
        write_page(
            &mut out,
            page.header_type,
            page.granule,
            index as u32,
            page.lacing,
            page.data,
        );
    }
    out
}

// ---------- MP3 and AAC ----------

const MP3_HEADER: [u8; 4] = [0xFF, 0xFB, 0x90, 0x64]; // MPEG 1 layer III, 128 kbps, 44.1 kHz: 417-byte frames

fn mp3_frame_of(fill: u8) -> Vec<u8> {
    let mut frame = MP3_HEADER.to_vec();
    frame.resize(417, fill);
    frame
}

fn id3(body: &[u8]) -> Vec<u8> {
    let size = body.len();
    let mut tag = b"ID3\x03\x00\x00".to_vec();
    tag.extend_from_slice(&[
        (size >> 21) as u8 & 0x7F,
        (size >> 14) as u8 & 0x7F,
        (size >> 7) as u8 & 0x7F,
        size as u8 & 0x7F,
    ]);
    tag.extend_from_slice(body);
    tag
}

fn trailing_tags() -> Vec<u8> {
    let items = [b"Location".as_slice(), LOCATION].concat();
    let mut ape = [b"APETAGEX".as_slice(), &[0; 24], &items].concat();
    let items = items.len() as u32;
    ape.extend_from_slice(b"APETAGEX");
    ape.extend_from_slice(&2000u32.to_le_bytes());
    ape.extend_from_slice(&(items + 32).to_le_bytes());
    ape.extend_from_slice(&[0; 20]);
    let mut v1 = [b"TAG".as_slice(), DEVICE].concat();
    v1.resize(128, 0);
    [ape, v1].concat()
}

#[test]
fn an_mp3_arrives_as_its_audio_frames_alone() {
    let info = [
        MP3_HEADER.as_slice(),
        &[0; 32],
        b"Info",
        &[0; 120],
        b"LAME3.100",
        DEVICE,
    ]
    .concat();
    let mut info = info;
    info.resize(417, 0);
    let tags = id3(&[b"TXXX".as_slice(), LOCATION, b"TSSE", b"Lavf", DEVICE].concat());
    let sound = [mp3_frame_of(1), mp3_frame_of(2), mp3_frame_of(3)].concat();
    let file = [
        tags.clone(),
        id3(DEVICE),
        info,
        sound.clone(),
        trailing_tags(),
    ]
    .concat();
    let sent = strip("mp3", &file).unwrap();
    assert_clean(&sent);
    assert_eq!(sent, sound);

    let cut_off = [tags.clone(), sound.clone(), mp3_frame_of(4)[..100].to_vec()].concat();
    assert_eq!(
        strip("mp3", &cut_off).unwrap(),
        sound,
        "a cut-off last frame isn't sent"
    );
    let mid_stream = [sound.clone(), id3(LOCATION), mp3_frame_of(5)].concat();
    assert_eq!(
        strip("mp3", &mid_stream).unwrap(),
        sound,
        "nothing after a tag in the stream is sent"
    );
}

#[test]
fn a_stereo_mp3_may_switch_between_plain_and_joint_stereo() {
    let plain = [[0xFF, 0xFB, 0x90, 0x04].as_slice(), &[1; 413]].concat();
    let sound = [mp3_frame_of(1), plain, mp3_frame_of(2)].concat();
    assert_eq!(strip("mp3", &sound).unwrap(), sound);
    let mono = [[0xFF, 0xFB, 0x90, 0xC4].as_slice(), &[1; 413]].concat();
    assert!(
        strip("mp3", &[mp3_frame_of(1), mono].concat()).is_err(),
        "a mono frame isn't this stream"
    );
}

#[test]
fn an_mp3_that_doesnt_parse_fully_is_refused() {
    let sound = mp3_frame_of(1);
    let mut oversized = id3(LOCATION);
    oversized[7] = 0x7F;
    let mut unsafe_size = id3(LOCATION);
    unsafe_size[8] = 0x80;
    let mut other_rate = mp3_frame_of(2);
    other_rate[2] = 0x94;
    let cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "junk after the frames",
            [sound.clone(), b"ENCODER=Pixel".to_vec()].concat(),
        ),
        (
            "junk before the frames",
            [id3(DEVICE), vec![0; 3], sound.clone()].concat(),
        ),
        (
            "an ID3 tag longer than the file",
            [oversized, sound.clone()].concat(),
        ),
        (
            "an ID3 size that isn't syncsafe",
            [unsafe_size, sound.clone()].concat(),
        ),
        (
            "a frame from another stream",
            [sound.clone(), other_rate].concat(),
        ),
        (
            "only a summary frame",
            [MP3_HEADER.as_slice(), b"Xing", &[0; 409]].concat(),
        ),
        ("no frames", id3(LOCATION)),
    ];
    for (case, file) in cases {
        assert_eq!(strip("mp3", &file).unwrap_err(), unreadable(), "{case}");
    }
}

#[test]
fn an_aac_stream_arrives_as_its_audio_frames_alone() {
    // ADTS, AAC LC, 44.1 kHz, stereo, no checksum, 20-byte frames.
    let frame = |fill: u8| {
        [
            [0xFF, 0xF1, 0x50, 0x80, 0x02, 0x9F, 0xFC].as_slice(),
            &[fill; 13],
        ]
        .concat()
    };
    let sound = [frame(1), frame(2)].concat();
    let sent = strip(
        "aac",
        &[id3(LOCATION), sound.clone(), trailing_tags()].concat(),
    )
    .unwrap();
    assert_clean(&sent);
    assert_eq!(sent, sound);
    assert_eq!(
        strip("aac", &[sound, DEVICE.to_vec()].concat()).unwrap_err(),
        unreadable()
    );
}

// ---------- WAV ----------

fn chunk(id: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn riff(body: &[u8]) -> Vec<u8> {
    [
        b"RIFF".as_slice(),
        &((body.len() + 4) as u32).to_le_bytes(),
        b"WAVE",
        body,
    ]
    .concat()
}

/// 16-bit mono PCM at 16 kHz.
fn pcm_format() -> Vec<u8> {
    let mut format = 1u16.to_le_bytes().to_vec();
    format.extend_from_slice(&1u16.to_le_bytes());
    format.extend_from_slice(&16_000u32.to_le_bytes());
    format.extend_from_slice(&32_000u32.to_le_bytes());
    format.extend_from_slice(&2u16.to_le_bytes());
    format.extend_from_slice(&16u16.to_le_bytes());
    format
}

/// WAVE_FORMAT_EXTENSIBLE for 16-bit mono with sub-format `kind` (1: PCM, 3: float).
fn extensible(kind: u8) -> Vec<u8> {
    let mut format = pcm_format();
    format[..2].copy_from_slice(&0xFFFEu16.to_le_bytes());
    format.extend_from_slice(&22u16.to_le_bytes());
    format.extend_from_slice(&16u16.to_le_bytes());
    format.extend_from_slice(&4u32.to_le_bytes());
    format.extend_from_slice(&[
        kind, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
    ]);
    format
}

#[test]
fn an_extensible_pcm_wav_is_sent() {
    let file = riff(&[chunk(b"fmt ", &extensible(1)), chunk(b"data", b"pcm!")].concat());
    assert_eq!(strip("wav", &file).unwrap(), file);
}

#[test]
fn a_wav_arrives_as_its_format_and_samples_alone() {
    let info = [
        b"INFO".as_slice(),
        &chunk(b"ICMT", LOCATION),
        &chunk(b"ISFT", DEVICE),
    ]
    .concat();
    let file = riff(
        &[
            chunk(b"LIST", &info),
            chunk(b"fmt ", &pcm_format()),
            chunk(b"bext", DEVICE),
            chunk(b"data", b"pcm!"),
        ]
        .concat(),
    );
    let sent = strip("wav", &file).unwrap();
    assert_clean(&sent);
    assert_eq!(
        sent,
        riff(&[chunk(b"fmt ", &pcm_format()), chunk(b"data", b"pcm!")].concat())
    );
}

#[test]
fn a_wav_that_doesnt_parse_fully_is_refused() {
    let format = chunk(b"fmt ", &pcm_format());
    let samples = chunk(b"data", b"pcm!");
    let mut streaming = riff(&[format.clone(), samples.clone()].concat());
    streaming[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut oversized = riff(&[format.clone(), samples.clone()].concat());
    let at = oversized.len() - 8;
    oversized[at..at + 4].copy_from_slice(&100u32.to_le_bytes());
    let mut compressed = pcm_format();
    compressed[0] = 2;
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("an unknown length", streaming),
        ("a chunk longer than the file", oversized),
        (
            "two sample chunks",
            riff(&[format.clone(), samples.clone(), samples.clone()].concat()),
        ),
        ("no format", riff(&samples)),
        (
            "a compressed format",
            riff(&[chunk(b"fmt ", &compressed), samples.clone()].concat()),
        ),
        (
            "a half sample",
            riff(&[format.clone(), chunk(b"data", b"pcm")].concat()),
        ),
        (
            "no samples",
            riff(&[format.clone(), chunk(b"data", b"")].concat()),
        ),
        (
            "spare bytes after a plain format",
            riff(
                &[
                    chunk(
                        b"fmt ",
                        &[pcm_format(), vec![0; 2], DEVICE.to_vec(), vec![0; 11]].concat(),
                    ),
                    samples.clone(),
                ]
                .concat(),
            ),
        ),
        (
            "an extensible format of another kind",
            riff(&[chunk(b"fmt ", &extensible(2)), samples.clone()].concat()),
        ),
        (
            "bytes after the file",
            [riff(&[format, samples].concat()), DEVICE.to_vec()].concat(),
        ),
    ];
    for (case, file) in cases {
        assert_eq!(strip("wav", &file).unwrap_err(), unreadable(), "{case}");
    }
}

// ---------- M4A ----------

/// AAC LC mono at 48 kHz from ffmpeg, with a location, a device model and a title in its `udta` and `meta`.
const MEMO: &[u8] = include_bytes!("../../../fixtures/audio/tagged-memo.m4a");

fn edited(find: &[u8], change: impl Fn(&mut [u8])) -> Vec<u8> {
    let mut file = MEMO.to_vec();
    let at = file.windows(find.len()).position(|w| w == find).unwrap();
    change(&mut file[at..]);
    file
}

#[test]
fn an_m4a_arrives_as_its_aac_frames_alone() {
    assert!(
        carries(MEMO, b"+51.5074") && carries(MEMO, DEVICE),
        "the test file carries both"
    );
    let sent = strip("m4a", MEMO).unwrap();
    assert_clean(&sent);
    assert!(!carries(&sent, b"+51.5074"), "location left in");
    assert_eq!(
        frames(&sent, adts_frame).unwrap(),
        sent,
        "every byte sent is an ADTS frame"
    );
    let at = MEMO.windows(4).position(|w| w == b"stsz").unwrap();
    let count = u32::from_be_bytes(MEMO[at + 12..at + 16].try_into().unwrap()) as usize;
    let mut frames_sent = 0;
    let mut rest = sent.as_slice();
    while let Some((length, _)) = adts_frame(rest) {
        rest = &rest[length..];
        frames_sent += 1;
    }
    assert_eq!(frames_sent, count, "one frame per sample");
}

fn mp4_box(kind: &[u8], body: &[u8]) -> Vec<u8> {
    [&(body.len() as u32 + 8).to_be_bytes(), kind, body].concat()
}

fn full_box(kind: &[u8], body: &[u8]) -> Vec<u8> {
    mp4_box(kind, &[&[0; 4], body].concat())
}

fn be(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// An M4A with the fixture's codec settings, 9,000 bytes of `mdat` and the given sample tables. Chunk
/// offsets are counted from the start of `mdat`'s payload, and each chunk holds `per_chunk` samples.
fn built_m4a(fixed: u32, sizes: &[u32], per_chunk: u32, chunks: &[u32]) -> Vec<u8> {
    let at = MEMO.windows(4).position(|w| w == b"stsd").unwrap() - 4;
    let stsd = &MEMO[at..at + u32::from_be_bytes(MEMO[at..at + 4].try_into().unwrap()) as usize];
    let ftyp = mp4_box(b"ftyp", b"M4A \0\0\0\0M4A isom");
    let base = ftyp.len() as u32 + 8;
    let count = if fixed == 0 {
        sizes.len() as u32
    } else {
        sizes[0]
    };
    let stbl = [
        stsd.to_vec(),
        full_box(
            b"stsz",
            &[
                be(&[fixed, count]),
                if fixed == 0 { be(sizes) } else { vec![] },
            ]
            .concat(),
        ),
        full_box(b"stsc", &be(&[1, 1, per_chunk, 1])),
        full_box(
            b"stco",
            &be(&[
                [chunks.len() as u32].as_slice(),
                &chunks.iter().map(|c| c + base).collect::<Vec<_>>(),
            ]
            .concat()),
        ),
    ]
    .concat();
    let hdlr = full_box(b"hdlr", &[&[0; 4], b"soun".as_slice(), &[0; 13]].concat());
    let mdia = mp4_box(
        b"mdia",
        &[hdlr, mp4_box(b"minf", &mp4_box(b"stbl", &stbl))].concat(),
    );
    [
        ftyp,
        mp4_box(b"mdat", &[0x11; 9000]),
        mp4_box(b"moov", &mp4_box(b"trak", &mdia)),
    ]
    .concat()
}

#[test]
fn an_m4a_rebuild_is_bounded_by_its_sound() {
    let good = strip("m4a", &built_m4a(0, &[16, 16, 16], 1, &[0, 16, 64])).unwrap();
    assert_eq!(good.len(), 3 * (7 + 16));
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("chunks that overlap", built_m4a(0, &[16, 16], 1, &[0, 8])),
        ("one chunk read twice", built_m4a(0, &[16, 16], 1, &[0, 0])),
        (
            "more fixed-size samples than the file holds",
            built_m4a(1000, &[100_000], 1, &[0]),
        ),
        (
            "fewer samples than the chunks need",
            built_m4a(16, &[1], 2, &[0]),
        ),
        (
            "a sample too big for one frame",
            built_m4a(0, &[8185], 1, &[0]),
        ),
        ("an empty sample", built_m4a(0, &[0], 1, &[0])),
        ("a sample past mdat", built_m4a(0, &[16], 1, &[8990])),
    ];
    for (case, file) in cases {
        assert_eq!(strip("m4a", &file).unwrap_err(), unreadable(), "{case}");
    }
}

#[test]
fn an_m4a_that_isnt_aac_or_doesnt_parse_fully_is_refused() {
    let alac = edited(b"mp4a", |b| b[..4].copy_from_slice(b"alac"));
    assert!(
        strip("m4a", &alac).unwrap_err().contains("AAC"),
        "ALAC is refused"
    );
    let outside = edited(b"stco", |b| b[12..16].copy_from_slice(&0u32.to_be_bytes()));
    assert_eq!(
        strip("m4a", &outside).unwrap_err(),
        unreadable(),
        "a sample outside mdat"
    );
    let too_many = edited(b"stsz", |b| b[15] += 1);
    assert_eq!(
        strip("m4a", &too_many).unwrap_err(),
        unreadable(),
        "a table that disagrees"
    );
    assert_eq!(
        strip("m4a", &MEMO[..MEMO.len() - 1]).unwrap_err(),
        unreadable(),
        "a cut-off file"
    );
    let no_ftyp = edited(b"ftyp", |b| b[..4].copy_from_slice(b"free"));
    assert_eq!(strip("m4a", &no_ftyp).unwrap_err(), unreadable());
}

// ---------- Refused formats ----------

#[test]
fn formats_without_a_safe_rebuild_are_refused() {
    for (format, name) in [("flac", "FLAC"), ("aiff", "AIFF")] {
        let message = check(format).unwrap_err();
        assert!(message.contains(name), "{message}");
        assert_eq!(strip(format, b"anything").unwrap_err(), message);
    }
}
