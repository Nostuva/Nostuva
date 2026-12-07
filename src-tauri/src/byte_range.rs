use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Most bytes one reply to an open-ended `bytes=N-` carries. WKWebView and WebView2 take a
/// custom-scheme body as one buffer, so an uncapped open-ended range read the rest of the file
/// into memory. Such a reader streams, and asks again from where a shorter 206 ended.
pub const OPEN_SPAN_BYTES: usize = 2 * 1024 * 1024;

/// Most bytes one reply to a closed or suffix range carries. WKWebView's media loader asks for
/// exactly one sample run per range and does not ask again for the rest of a shorter reply, so
/// closed ranges are served whole up to this bound, far above any single media sample.
pub const MAX_SPAN_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum RangeOutcome {
    Whole,
    Partial { start: usize, end: usize },
    Unsatisfiable,
}

pub fn parse_range(header: Option<&str>, total: usize) -> RangeOutcome {
    let Some(spec) = header.and_then(|value| value.trim().strip_prefix("bytes=")) else {
        return RangeOutcome::Whole;
    };
    let first_range = spec.split(',').next().unwrap_or("").trim();
    let Some((from, to)) = first_range.split_once('-') else {
        return RangeOutcome::Whole;
    };
    if total == 0 {
        return RangeOutcome::Unsatisfiable;
    }

    let (start, end) = match (from.trim(), to.trim()) {
        ("", suffix) => match suffix.parse::<usize>() {
            Ok(length) if length > 0 => (total.saturating_sub(length), total - 1),
            _ => return RangeOutcome::Unsatisfiable,
        },
        (from, "") => match from.parse::<usize>() {
            Ok(start) => (start, total - 1),
            Err(_) => return RangeOutcome::Whole,
        },
        (from, to) => match (from.parse::<usize>(), to.parse::<usize>()) {
            (Ok(start), Ok(end)) => (start, end.min(total - 1)),
            _ => return RangeOutcome::Whole,
        },
    };

    if start >= total || start > end {
        return RangeOutcome::Unsatisfiable;
    }
    RangeOutcome::Partial { start, end }
}

/// Shortens a satisfiable range to at most `max_bytes` from its start; the reply's
/// `Content-Range` then names the bytes actually sent.
pub fn cap_range(outcome: RangeOutcome, max_bytes: usize) -> RangeOutcome {
    match outcome {
        RangeOutcome::Partial { start, end } if max_bytes > 0 => RangeOutcome::Partial {
            start,
            end: end.min(start.saturating_add(max_bytes - 1)),
        },
        other => other,
    }
}

fn is_open_ended(header: Option<&str>) -> bool {
    let Some(spec) = header.and_then(|value| value.trim().strip_prefix("bytes=")) else {
        return false;
    };
    let first_range = spec.split(',').next().unwrap_or("").trim();
    matches!(first_range.split_once('-'), Some((from, to)) if !from.trim().is_empty() && to.trim().is_empty())
}

/// `parse_range` with each reply bounded: `OPEN_SPAN_BYTES` for `bytes=N-`, `MAX_SPAN_BYTES`
/// for closed and suffix ranges.
pub fn parse_bounded_range(header: Option<&str>, total: usize) -> RangeOutcome {
    let limit = if is_open_ended(header) {
        OPEN_SPAN_BYTES
    } else {
        MAX_SPAN_BYTES
    };
    cap_range(parse_range(header, total), limit)
}

pub fn read_file_span(path: &Path, start: usize, end: usize) -> std::io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(start as u64))?;
    let mut buffer = vec![0; end - start + 1];
    file.read_exact(&mut buffer)?;
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_header_serves_everything() {
        assert_eq!(parse_range(None, 100), RangeOutcome::Whole);
        assert_eq!(parse_range(Some("items=0-1"), 100), RangeOutcome::Whole);
    }

    #[test]
    fn closed_open_and_suffix_ranges() {
        assert_eq!(
            parse_range(Some("bytes=0-9"), 100),
            RangeOutcome::Partial { start: 0, end: 9 }
        );
        assert_eq!(
            parse_range(Some("bytes=90-"), 100),
            RangeOutcome::Partial { start: 90, end: 99 }
        );
        assert_eq!(
            parse_range(Some("bytes=-10"), 100),
            RangeOutcome::Partial { start: 90, end: 99 }
        );
        assert_eq!(
            parse_range(Some("bytes=50-500"), 100),
            RangeOutcome::Partial { start: 50, end: 99 }
        );
    }

    #[test]
    fn out_of_bounds_is_unsatisfiable() {
        assert_eq!(
            parse_range(Some("bytes=100-"), 100),
            RangeOutcome::Unsatisfiable
        );
        assert_eq!(
            parse_range(Some("bytes=9-3"), 100),
            RangeOutcome::Unsatisfiable
        );
        assert_eq!(
            parse_range(Some("bytes=0-1"), 0),
            RangeOutcome::Unsatisfiable
        );
    }

    fn counting_file(length: usize) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("counting.bin");
        let bytes: Vec<u8> = (0..length).map(|index| (index % 251) as u8).collect();
        std::fs::write(&path, bytes).unwrap();
        (dir, path)
    }

    fn served_from(path: &std::path::Path, length: usize, header: &str) -> Option<Vec<u8>> {
        match parse_range(Some(header), length) {
            RangeOutcome::Partial { start, end } => Some(read_file_span(path, start, end).unwrap()),
            _ => None,
        }
    }

    #[test]
    fn range_in_the_middle_reads_only_that_span() {
        let (_dir, path) = counting_file(1000);
        let served = served_from(&path, 1000, "bytes=300-399").unwrap();
        assert_eq!(served.len(), 100);
        assert_eq!(served[0], (300 % 251) as u8);
        assert_eq!(served[99], (399 % 251) as u8);
    }

    #[test]
    fn last_byte_is_served_alone() {
        let (_dir, path) = counting_file(1000);
        assert_eq!(
            served_from(&path, 1000, "bytes=999-999").unwrap(),
            vec![(999 % 251) as u8]
        );
        assert_eq!(
            served_from(&path, 1000, "bytes=-1").unwrap(),
            vec![(999 % 251) as u8]
        );
        assert_eq!(
            parse_range(Some("bytes=999-"), 1000),
            RangeOutcome::Partial {
                start: 999,
                end: 999
            }
        );
    }

    #[test]
    fn start_past_the_end_is_unsatisfiable_and_reads_nothing() {
        let (_dir, path) = counting_file(1000);
        assert_eq!(
            parse_range(Some("bytes=1000-1005"), 1000),
            RangeOutcome::Unsatisfiable
        );
        assert_eq!(served_from(&path, 1000, "bytes=5000-"), None);
    }

    fn capped(header: &str, total: usize) -> RangeOutcome {
        cap_range(parse_range(Some(header), total), 100)
    }

    #[test]
    fn open_ended_ranges_are_capped_from_their_start() {
        assert_eq!(
            capped("bytes=0-", 1000),
            RangeOutcome::Partial { start: 0, end: 99 }
        );
        assert_eq!(
            capped("bytes=950-", 1000),
            RangeOutcome::Partial {
                start: 950,
                end: 999
            }
        );
        assert_eq!(
            capped("bytes=900-", 1000),
            RangeOutcome::Partial {
                start: 900,
                end: 999
            }
        );
    }

    #[test]
    fn closed_ranges_within_the_cap_are_untouched() {
        assert_eq!(
            capped("bytes=0-0", 1000),
            RangeOutcome::Partial { start: 0, end: 0 }
        );
        assert_eq!(
            capped("bytes=10-109", 1000),
            RangeOutcome::Partial {
                start: 10,
                end: 109
            }
        );
        assert_eq!(
            capped("bytes=10-110", 1000),
            RangeOutcome::Partial {
                start: 10,
                end: 109
            }
        );
        assert_eq!(
            capped("bytes=0-999999", 50),
            RangeOutcome::Partial { start: 0, end: 49 }
        );
    }

    #[test]
    fn suffix_ranges_are_capped_from_their_start() {
        assert_eq!(
            capped("bytes=-500", 1000),
            RangeOutcome::Partial {
                start: 500,
                end: 599
            }
        );
        assert_eq!(
            capped("bytes=-50", 1000),
            RangeOutcome::Partial {
                start: 950,
                end: 999
            }
        );
        assert_eq!(
            capped("bytes=-5000", 1000),
            RangeOutcome::Partial { start: 0, end: 99 }
        );
        assert_eq!(capped("bytes=-0", 1000), RangeOutcome::Unsatisfiable);
    }

    #[test]
    fn capping_keeps_whole_and_unsatisfiable_answers() {
        assert_eq!(cap_range(parse_range(None, 1000), 100), RangeOutcome::Whole);
        assert_eq!(capped("bytes=1000-", 1000), RangeOutcome::Unsatisfiable);
        assert_eq!(capped("bytes=5000-6000", 1000), RangeOutcome::Unsatisfiable);
        assert_eq!(capped("bytes=0-", 0), RangeOutcome::Unsatisfiable);
        assert_eq!(capped("bytes=-1", 0), RangeOutcome::Unsatisfiable);
        assert_eq!(
            cap_range(RangeOutcome::Partial { start: 3, end: 9 }, 0),
            RangeOutcome::Partial { start: 3, end: 9 }
        );
    }

    #[test]
    fn bounded_ranges_cap_only_open_ended_requests_at_the_stream_span() {
        let total = MAX_SPAN_BYTES * 4;
        assert_eq!(
            parse_bounded_range(Some("bytes=0-"), total),
            RangeOutcome::Partial {
                start: 0,
                end: OPEN_SPAN_BYTES - 1
            }
        );
        assert_eq!(
            parse_bounded_range(Some("bytes= 500 - , 0-1"), total),
            RangeOutcome::Partial {
                start: 500,
                end: 500 + OPEN_SPAN_BYTES - 1
            }
        );
        assert_eq!(
            parse_bounded_range(Some(&format!("bytes={}-", total - 10)), total),
            RangeOutcome::Partial {
                start: total - 10,
                end: total - 1
            }
        );
        let sample = OPEN_SPAN_BYTES * 3;
        assert_eq!(
            parse_bounded_range(Some(&format!("bytes=100-{}", 100 + sample - 1)), total),
            RangeOutcome::Partial {
                start: 100,
                end: 100 + sample - 1
            }
        );
        assert_eq!(
            parse_bounded_range(Some(&format!("bytes=-{sample}")), total),
            RangeOutcome::Partial {
                start: total - sample,
                end: total - 1
            }
        );
    }

    #[test]
    fn bounded_ranges_cap_huge_closed_and_suffix_requests() {
        let total = MAX_SPAN_BYTES * 4;
        assert_eq!(
            parse_bounded_range(Some(&format!("bytes=0-{}", total - 1)), total),
            RangeOutcome::Partial {
                start: 0,
                end: MAX_SPAN_BYTES - 1
            }
        );
        assert_eq!(
            parse_bounded_range(Some(&format!("bytes=-{}", total)), total),
            RangeOutcome::Partial {
                start: 0,
                end: MAX_SPAN_BYTES - 1
            }
        );
    }

    #[test]
    fn bounded_ranges_keep_whole_and_unsatisfiable_answers() {
        assert_eq!(parse_bounded_range(None, 1000), RangeOutcome::Whole);
        assert_eq!(
            parse_bounded_range(Some("items=0-"), 1000),
            RangeOutcome::Whole
        );
        assert_eq!(
            parse_bounded_range(Some("bytes=1000-"), 1000),
            RangeOutcome::Unsatisfiable
        );
        assert_eq!(
            parse_bounded_range(Some("bytes=0-"), 0),
            RangeOutcome::Unsatisfiable
        );
        assert_eq!(
            parse_bounded_range(Some("bytes=-0"), 1000),
            RangeOutcome::Unsatisfiable
        );
        assert_eq!(
            parse_bounded_range(Some("bytes=0-"), 1),
            RangeOutcome::Partial { start: 0, end: 0 }
        );
    }

    #[test]
    fn capping_near_usize_max_does_not_overflow() {
        let last = RangeOutcome::Partial {
            start: usize::MAX - 1,
            end: usize::MAX - 1,
        };
        assert_eq!(
            cap_range(last, OPEN_SPAN_BYTES),
            RangeOutcome::Partial {
                start: usize::MAX - 1,
                end: usize::MAX - 1
            }
        );
    }

    #[test]
    fn span_past_the_end_of_a_shrunken_file_is_an_error() {
        let (_dir, path) = counting_file(10);
        assert!(read_file_span(&path, 5, 20).is_err());
    }
}
