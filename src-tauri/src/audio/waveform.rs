pub const WAVEFORM_BARS: usize = 96;
const MIN_BAR: u8 = 4;

pub fn summarize(peaks: &[f32]) -> Vec<u8> {
    if peaks.is_empty() {
        return Vec::new();
    }
    let bars = WAVEFORM_BARS.min(peaks.len());
    let levels: Vec<f32> = (0..bars)
        .map(|bar| {
            let bucket = &peaks[bar * peaks.len() / bars..(bar + 1) * peaks.len() / bars];
            let mean =
                bucket.iter().map(|peak| peak.clamp(0.0, 1.0)).sum::<f32>() / bucket.len() as f32;
            mean.sqrt()
        })
        .collect();
    let loudest = levels.iter().cloned().fold(0.0_f32, f32::max);
    if loudest <= f32::EPSILON {
        return vec![MIN_BAR; bars];
    }
    levels
        .into_iter()
        .map(|level| ((level / loudest * 100.0).round() as u8).max(MIN_BAR))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_peaks_give_no_bars() {
        assert!(summarize(&[]).is_empty());
    }

    #[test]
    fn short_recordings_keep_one_bar_per_peak() {
        assert_eq!(summarize(&[0.0, 0.25, 1.0]).len(), 3);
    }

    #[test]
    fn long_recordings_collapse_to_the_bar_count() {
        let peaks = vec![0.5; 3000];
        assert_eq!(summarize(&peaks).len(), WAVEFORM_BARS);
    }

    #[test]
    fn loudest_bar_is_full_height_and_silence_keeps_a_floor() {
        let bars = summarize(&[0.0, 0.04, 1.0]);
        assert_eq!(bars, vec![MIN_BAR, 20, 100]);
    }

    #[test]
    fn digital_silence_is_a_flat_floor() {
        assert_eq!(summarize(&[0.0; 10]), vec![MIN_BAR; 10]);
    }
}
