struct Span {
    start: usize,
    end: usize,
    positional: bool,
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
}

fn is_gps_name(local: &[u8]) -> bool {
    local.len() >= 3 && local[..3].eq_ignore_ascii_case(b"gps")
}

fn is_positional(local: &[u8]) -> bool {
    let lowered = local.to_ascii_lowercase();
    ["latitude", "longitude", "altitude"]
        .iter()
        .any(|word| lowered.windows(word.len()).any(|window| window == word.as_bytes()))
}

fn find_from(haystack: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    haystack
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|position| from + position)
}

fn element_span(text: &[u8], name_end: usize, name: &[u8]) -> Option<usize> {
    let close_of_start = text[name_end..].iter().position(|&b| b == b'>')? + name_end;
    if text[close_of_start - 1] == b'/' {
        return Some(close_of_start + 1);
    }
    let mut closing = b"</".to_vec();
    closing.extend_from_slice(name);
    let closing_at = find_from(text, close_of_start, &closing)?;
    let end = text[closing_at..].iter().position(|&b| b == b'>')? + closing_at;
    Some(end + 1)
}

fn attribute_span(text: &[u8], name_end: usize) -> Option<usize> {
    let mut at = name_end;
    while text.get(at)?.is_ascii_whitespace() {
        at += 1;
    }
    if *text.get(at)? != b'=' {
        return None;
    }
    at += 1;
    while text.get(at)?.is_ascii_whitespace() {
        at += 1;
    }
    let quote = *text.get(at)?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let close = text[at + 1..].iter().position(|&b| b == quote)? + at + 1;
    Some(close + 1)
}

fn spans(text: &[u8]) -> Vec<Span> {
    let mut found: Vec<Span> = Vec::new();
    let mut colon = 0;
    while colon + 4 < text.len() {
        if text[colon] != b':' || !is_gps_name(&text[colon + 1..colon + 4]) {
            colon += 1;
            continue;
        }
        let mut start = colon;
        while start > 0 && is_name_byte(text[start - 1]) {
            start -= 1;
        }
        let mut name_end = colon + 1;
        while name_end < text.len() && is_name_byte(text[name_end]) {
            name_end += 1;
        }
        let name = &text[start..name_end];
        let local = &text[colon + 1..name_end];
        let covered = found.last().is_some_and(|span| start < span.end);
        if start == colon || covered {
            colon = name_end;
            continue;
        }
        let opens_element = start > 0 && text[start - 1] == b'<';
        let closes_element = start > 1 && text[start - 1] == b'/' && text[start - 2] == b'<';
        let span = if opens_element {
            element_span(text, name_end, name).map(|end| (start - 1, end))
        } else if !closes_element && start > 0 && text[start - 1].is_ascii_whitespace() {
            attribute_span(text, name_end).map(|end| (start, end))
        } else {
            None
        };
        if let Some((from, to)) = span {
            found.push(Span {
                start: from,
                end: to,
                positional: is_positional(local),
            });
        }
        colon = name_end;
    }
    found
}

pub fn carries_location(text: &[u8]) -> bool {
    spans(text).iter().any(|span| span.positional)
}

pub fn blank_location(text: &mut [u8]) -> bool {
    let found = spans(text);
    for span in &found {
        text[span.start..span.end].fill(b' ');
    }
    !found.is_empty()
}
