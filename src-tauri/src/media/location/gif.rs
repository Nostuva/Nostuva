fn skip_blocks(bytes: &[u8], mut offset: usize) -> Option<usize> {
    loop {
        let size = *bytes.get(offset)? as usize;
        offset = offset.checked_add(1 + size)?;
        if size == 0 {
            return Some(offset);
        }
    }
}

fn table_size(flags: u8) -> usize {
    if flags & 0x80 != 0 {
        3 * (1 << ((flags & 7) + 1))
    } else {
        0
    }
}

pub(super) fn recognizes(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")
}

pub(super) fn clean(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut offset = 13 + table_size(*bytes.get(10)?);
    let mut clean = bytes.get(..offset)?.to_vec();
    while offset < bytes.len() {
        let (next, keep) = match bytes[offset] {
            0x3b => {
                clean.push(0x3b);
                return Some(clean);
            }
            0x2c => {
                let image_data = offset + 10 + table_size(*bytes.get(offset + 9)?);
                (skip_blocks(bytes, image_data + 1)?, true)
            }
            0x21 => {
                let label = *bytes.get(offset + 1)?;
                let application = bytes.get(offset + 3..offset + 14);
                let keep = matches!(label, 0xf9 | 0x01)
                    || label == 0xff
                        && matches!(
                            application,
                            Some(b"NETSCAPE2.0" | b"ANIMEXTS1.0" | b"ICCRGBG1012")
                        );
                (skip_blocks(bytes, offset + 2)?, keep)
            }
            _ => return None,
        };
        if keep {
            clean.extend_from_slice(bytes.get(offset..next)?);
        }
        offset = next;
    }
    None
}
