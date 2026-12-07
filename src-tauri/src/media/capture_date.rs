use chrono::{FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};

use super::location;

const EXIF_TIME_LENGTH: usize = 19;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptureTime {
    pub local: NaiveDateTime,
    pub offset_seconds: Option<i32>,
}

impl CaptureTime {
    pub fn from_exif(text: &[u8], offset: Option<&[u8]>) -> Option<Self> {
        Some(Self {
            local: parse_exif_time(text)?,
            offset_seconds: offset.and_then(parse_exif_offset),
        })
    }

    pub fn to_ms_in<Zone: TimeZone>(self, importing_zone: &Zone) -> Option<i64> {
        let ms = match self.offset_seconds.and_then(FixedOffset::east_opt) {
            Some(offset) => offset
                .from_local_datetime(&self.local)
                .single()?
                .timestamp_millis(),
            None => importing_zone
                .from_local_datetime(&self.local)
                .earliest()
                .or_else(|| importing_zone.from_local_datetime(&self.local).latest())
                .map(|moment| moment.timestamp_millis())
                .unwrap_or_else(|| Utc.from_utc_datetime(&self.local).timestamp_millis()),
        };
        (ms > 0).then_some(ms)
    }
}

fn digits(text: &[u8], at: usize, width: usize) -> Option<u32> {
    let slice = text.get(at..at + width)?;
    if !slice.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(slice).ok()?.parse().ok()
}

fn parse_exif_time(text: &[u8]) -> Option<NaiveDateTime> {
    let text = text.trim_ascii();
    if text.len() < EXIF_TIME_LENGTH {
        return None;
    }
    NaiveDate::from_ymd_opt(
        digits(text, 0, 4)? as i32,
        digits(text, 5, 2)?,
        digits(text, 8, 2)?,
    )?
    .and_hms_opt(
        digits(text, 11, 2)?,
        digits(text, 14, 2)?,
        digits(text, 17, 2)?,
    )
}

fn parse_exif_offset(text: &[u8]) -> Option<i32> {
    let text = text.trim_ascii();
    if text == b"Z" {
        return Some(0);
    }
    let sign = match text.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let hours = digits(text, 1, 2)? as i32;
    let minutes = digits(text, 4, 2)? as i32;
    Some(sign * (hours * 3600 + minutes * 60))
}

pub fn capture_date_ms_in<Zone: TimeZone>(
    bytes: &[u8],
    mime_type: &str,
    importing_zone: &Zone,
) -> Option<i64> {
    if let Some(time) = location::capture_time(bytes) {
        return time.to_ms_in(importing_zone);
    }
    if mime_type.starts_with("video/") {
        let seconds = location::movie_created_at_unix_seconds(bytes)?;
        return i64::try_from(seconds).ok()?.checked_mul(1000);
    }
    None
}

pub fn capture_date_ms(bytes: &[u8], mime_type: &str) -> Option<i64> {
    capture_date_ms_in(bytes, mime_type, &Local)
}

#[cfg(test)]
mod tests;
