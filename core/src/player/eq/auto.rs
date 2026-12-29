//! «Automatico»: compares the spectrum of the track with the average spectrum of commercial recordings and
//! corrects only what stands clearly outside it. A well-made master is left as it is.
//!
//! The reference is the long-term average of commercial recordings measured by Pestana, Ma and Reiss
//! («Spectral characteristics of popular commercial recordings 1950-2010», AES Convention 135, 2013): it falls by
//! about 5 dB an octave from 100 Hz to 4 kHz, faster above, and drops sharply under 60 Hz. It is far from flat:
//! a flat or pink target makes every track brighter and boomier than it was made.

use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

use super::design::{Coefficients, State};
use super::{AUTO_EQ_ANALYSIS_SECS, AUTO_EQ_MAX_GAIN_DB, BAND_FREQUENCIES, BANDS};

/// Power density of the average commercial recording, (Hz, dB). Above the last point it falls 12 dB an octave.
const REFERENCE: [(f64, f64); 27] = [
    (20.0, -59.0),
    (30.0, -55.0),
    (40.0, -47.0),
    (50.0, -40.0),
    (60.0, -37.0),
    (70.0, -33.0),
    (80.0, -33.0),
    (90.0, -33.0),
    (100.0, -34.0),
    (200.0, -39.0),
    (300.0, -42.0),
    (400.0, -43.0),
    (500.0, -44.0),
    (600.0, -45.0),
    (700.0, -46.0),
    (800.0, -47.0),
    (900.0, -48.0),
    (1000.0, -49.0),
    (2000.0, -55.0),
    (3000.0, -58.0),
    (4000.0, -62.0),
    (5000.0, -65.0),
    (6000.0, -67.0),
    (7000.0, -69.0),
    (8000.0, -71.0),
    (9000.0, -73.0),
    (10000.0, -75.0),
];
/// How far a band may stand from the reference before it is touched: recordings differ most at the two ends.
const TOLERANCE_DB: [f32; BANDS] = [9.0, 6.0, 4.0, 3.0, 3.0, 3.0, 3.0, 4.0, 6.0, 10.0];
/// Share of the excess that is corrected.
const DAMPING: f32 = 0.5;
/// The two outermost bands are only ever lowered: a missing sub or top is how the file was made, and lifting it
/// costs headroom for nothing.
/// A band this far under the reference is empty (a cut by the file's encoding, a solo instrument): raising it
/// would only raise noise.
const EMPTY_DB: f32 = 18.0;
/// The mid bands that say how loud the track is, against which the others are read.
const MIDS: std::ops::RangeInclusive<usize> = 3..=6;
/// Each band is measured through an octave filter: a fourth-order Butterworth high-pass at its lower edge and a
/// low-pass at its upper one. With shallower skirts the high bands, on a spectrum falling as steeply as music
/// does, would mostly hear the middle.
const BUTTERWORTH_Q: [f64; 2] = [0.541_196_1, 1.306_563];
const SECTIONS: usize = 4;
type OctaveFilter = [Coefficients; SECTIONS];

fn octave_filter(centre: f64, sample_rate: f64) -> Option<OctaveFilter> {
    if centre >= sample_rate * 0.45 {
        return None;
    }
    let (low, high) = (centre * FRAC_1_SQRT_2, centre * SQRT_2);
    Some([
        Coefficients::pass(low, BUTTERWORTH_Q[0], true, sample_rate),
        Coefficients::pass(low, BUTTERWORTH_Q[1], true, sample_rate),
        Coefficients::pass(high, BUTTERWORTH_Q[0], false, sample_rate),
        Coefficients::pass(high, BUTTERWORTH_Q[1], false, sample_rate),
    ])
}

/// RMS² gate (about −70 dBFS) below which silence is skipped.
const SILENCE_GATE_POWER: f64 = 1e-7;
/// Frames between gate evaluations.
const GATE_BLOCK_FRAMES: usize = 256;
/// Longest wait for enough audio, in seconds.
const MAX_WINDOW_SECS: f32 = 30.0;
/// Least audio needed to judge a track that ends before the window is full.
const MIN_EOF_ANALYSIS_SECS: f32 = 3.0;

fn reference_db(frequency: f64) -> f64 {
    let (first, last) = (REFERENCE[0], REFERENCE[REFERENCE.len() - 1]);
    if frequency <= first.0 {
        return first.1;
    }
    if frequency >= last.0 {
        return last.1 - 12.0 * (frequency / last.0).log2();
    }
    let at = REFERENCE.partition_point(|&(f, _)| f <= frequency);
    let ((f0, d0), (f1, d1)) = (REFERENCE[at - 1], REFERENCE[at]);
    d0 + (d1 - d0) * (frequency / f0).log2() / (f1 / f0).log2()
}

/// The power the reference would leave behind `filter`, on a logarithmic grid: what the same filter is expected
/// to measure on an average recording, leaks from the neighbouring bands included.
fn expected_power(filter: &OctaveFilter, sample_rate: f64) -> f64 {
    let step = 2f64.powf(1.0 / 24.0);
    let mut frequency = 20.0;
    let mut sum = 0.0;
    while frequency < sample_rate * 0.48 {
        let magnitude: f64 = filter.iter().map(|c| c.magnitude(frequency, sample_rate)).product();
        sum += magnitude * magnitude * 10f64.powf(reference_db(frequency) / 10.0) * frequency;
        frequency *= step;
    }
    sum.max(1e-30)
}

/// Ten-band energy measure fed with the decoded frames as they play, without allocations.
#[derive(Debug, Clone)]
pub struct AutoEqAnalyzer {
    filters: [Option<OctaveFilter>; BANDS],
    expected: [f64; BANDS],
    states: [[State; SECTIONS]; BANDS],
    energy: [f64; BANDS],
    block_energy: [f64; BANDS],
    block_sq_sum: f64,
    block_frames: usize,
    active_frames: usize,
    total_frames: usize,
    target_frames: usize,
    min_eof_frames: usize,
    max_frames: usize,
    finished: bool,
}

impl AutoEqAnalyzer {
    pub fn new(sample_rate: f32) -> Self {
        let rate = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 44_100.0 };
        let filters = BAND_FREQUENCIES.map(|frequency| octave_filter(f64::from(frequency), f64::from(rate)));
        let expected = filters.map(|f| f.map_or(1.0, |f| expected_power(&f, f64::from(rate))));
        let frames = |secs: f32| (rate * secs).round().clamp(1.0, 8_000_000.0) as usize;
        Self {
            filters,
            expected,
            states: [[State::default(); SECTIONS]; BANDS],
            energy: [0.0; BANDS],
            block_energy: [0.0; BANDS],
            block_sq_sum: 0.0,
            block_frames: 0,
            active_frames: 0,
            total_frames: 0,
            target_frames: frames(AUTO_EQ_ANALYSIS_SECS),
            min_eof_frames: frames(MIN_EOF_ANALYSIS_SECS),
            max_frames: frames(MAX_WINDOW_SECS),
            finished: false,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    pub fn has_enough_audio(&self) -> bool {
        self.active_frames >= self.min_eof_frames
    }

    /// Feeds one mono-mixed frame. `true` on the frame that completes the window with enough audio to trust a
    /// curve. When the window reaches its longest with too little audio (a silent file) the analyzer finishes
    /// and gives `false`: nothing is published.
    pub fn push_frame(&mut self, mono: f32) -> bool {
        if self.finished {
            return false;
        }
        let sample = if mono.is_finite() { f64::from(mono.clamp(-4.0, 4.0)) } else { 0.0 };
        self.total_frames += 1;
        self.block_sq_sum += sample * sample;
        for (ix, filter) in self.filters.iter().enumerate() {
            if let Some(filter) = filter {
                let y = self.states[ix]
                    .iter_mut()
                    .zip(filter)
                    .fold(sample, |x, (state, section)| state.apply(section, x));
                self.block_energy[ix] += y * y;
            }
        }
        self.block_frames += 1;
        if self.block_frames >= GATE_BLOCK_FRAMES {
            self.flush_block();
        }
        if self.active_frames >= self.target_frames || self.total_frames >= self.max_frames {
            self.flush_block();
            self.finished = true;
            return self.has_enough_audio();
        }
        false
    }

    fn flush_block(&mut self) {
        if self.block_frames == 0 {
            return;
        }
        if self.block_sq_sum / self.block_frames as f64 >= SILENCE_GATE_POWER {
            for (total, block) in self.energy.iter_mut().zip(&self.block_energy) {
                *total += block;
            }
            self.active_frames += self.block_frames;
        }
        self.block_energy = [0.0; BANDS];
        self.block_sq_sum = 0.0;
        self.block_frames = 0;
    }

    /// The corrective gains, within `±AUTO_EQ_MAX_GAIN_DB`.
    pub fn finish(&mut self) -> [f32; BANDS] {
        self.flush_block();
        self.finished = true;
        if self.active_frames == 0 {
            return [0.0; BANDS];
        }
        let deviation: [Option<f32>; BANDS] = std::array::from_fn(|ix| {
            self.filters[ix].map(|_| {
                let measured = self.energy[ix] / self.active_frames as f64;
                (10.0 * (measured / self.expected[ix]).max(1e-18).log10()) as f32
            })
        });
        compute_auto_eq_gains(&deviation)
    }
}

/// The correction for a track that stands `deviation` dB from the reference in each band, at any overall level:
/// nothing inside the tolerance, half of the excess outside it, smoothed between neighbours. A band that could not
/// be measured is `None`.
pub fn compute_auto_eq_gains(deviation: &[Option<f32>; BANDS]) -> [f32; BANDS] {
    let finite = |ix: usize| deviation[ix].filter(|d| d.is_finite());
    let (count, sum) = MIDS.filter_map(finite).fold((0u8, 0.0), |(n, sum), d| (n + 1, sum + d));
    if count < 2 {
        return [0.0; BANDS];
    }
    let level = sum / f32::from(count);
    let raw: [f32; BANDS] = std::array::from_fn(|ix| {
        let Some(distance) = finite(ix).map(|d| d - level) else { return 0.0 };
        let excess = (distance.abs() - TOLERANCE_DB[ix]).max(0.0) * DAMPING;
        if distance > 0.0 {
            -excess
        } else if distance < -EMPTY_DB || ix == 0 || ix + 1 == BANDS {
            0.0
        } else {
            excess
        }
    });
    std::array::from_fn(|ix| {
        let smoothed = 0.25 * raw[ix.saturating_sub(1)] + 0.5 * raw[ix] + 0.25 * raw[(ix + 1).min(BANDS - 1)];
        ((smoothed * 10.0).round() / 10.0).clamp(-AUTO_EQ_MAX_GAIN_DB, AUTO_EQ_MAX_GAIN_DB)
    })
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;

    const RATE: f32 = 44_100.0;

    /// Tones spread a twelfth of an octave apart whose levels follow the reference spectrum, tilted by
    /// `change` dB where it says so.
    fn music(change: impl Fn(f64) -> f64) -> Vec<f32> {
        let mut tones = Vec::new();
        let mut frequency = 22.0f64;
        while frequency < 19_000.0 {
            // The power of a tone stands for the density times the width it covers.
            let power = 10f64.powf((reference_db(frequency) + change(frequency)) / 10.0) * frequency;
            tones.push((frequency as f32, power.sqrt() as f32, tones.len() as f32 * 2.399));
            frequency *= 2f64.powf(1.0 / 12.0);
        }
        let scale = 0.3 / tones.iter().map(|t| t.1 * t.1).sum::<f32>().sqrt();
        (0..(RATE * 4.0) as usize)
            .map(|n| {
                let t = n as f32 / RATE;
                tones.iter().map(|(f, a, p)| a * scale * (2.0 * PI * f * t + p).sin()).sum()
            })
            .collect()
    }

    fn curve(samples: &[f32]) -> [f32; BANDS] {
        let mut analyzer = AutoEqAnalyzer::new(RATE);
        for s in samples {
            analyzer.push_frame(*s);
        }
        analyzer.finish()
    }

    #[test]
    fn an_average_master_is_left_alone() {
        let gains = curve(&music(|_| 0.0));
        assert!(gains.iter().all(|g| g.abs() <= 0.5), "{gains:?}");
        // A brighter modern master stays within the tolerance.
        let gains = curve(&music(|f| if f > 3000.0 { 3.0 } else { 0.0 }));
        assert!(gains.iter().all(|g| g.abs() <= 0.5), "{gains:?}");
    }

    #[test]
    fn a_boomy_track_loses_bass_and_a_harsh_one_loses_treble() {
        let boomy = curve(&music(|f| if f < 200.0 { 12.0 } else { 0.0 }));
        assert!(boomy[1] < -1.5 && boomy[2] < -1.5, "{boomy:?}");
        assert!(boomy[5..].iter().all(|g| g.abs() <= 0.5), "the rest is not touched: {boomy:?}");
        let harsh = curve(&music(|f| if f > 3000.0 { 14.0 } else { 0.0 }));
        assert!(harsh[7] < -1.5 && harsh[8] < -1.5, "{harsh:?}");
        assert!(harsh[..4].iter().all(|g| g.abs() <= 0.5), "{harsh:?}");
    }

    #[test]
    fn a_dull_track_is_opened_and_a_missing_top_is_not_invented() {
        let dull = curve(&music(|f| if f > 3000.0 { -10.0 } else { 0.0 }));
        assert!(dull[7] > 0.2 && dull[8] > 0.5, "{dull:?}");
        assert!(dull.iter().all(|g| *g <= AUTO_EQ_MAX_GAIN_DB), "{dull:?}");
        // A lossy file with nothing above 11 kHz: no lift into the void.
        let cut = curve(&music(|f| if f > 11_000.0 { -60.0 } else { 0.0 }));
        assert!(cut[9] <= 0.0, "{cut:?}");
        let thin = curve(&music(|f| if f < 45.0 { -20.0 } else { 0.0 }));
        assert!(thin[0] <= 0.0, "{thin:?}");
    }

    #[test]
    fn extreme_or_broken_measures_stay_bounded() {
        let extreme = [
            Some(40.0),
            Some(-80.0),
            Some(f32::NAN),
            Some(-10.0),
            Some(30.0),
            Some(-50.0),
            Some(-10.0),
            Some(-10.0),
            Some(-10.0),
            None,
        ];
        for g in compute_auto_eq_gains(&extreme) {
            assert!(g.is_finite() && g.abs() <= AUTO_EQ_MAX_GAIN_DB, "{g}");
        }
        assert_eq!(compute_auto_eq_gains(&[None; BANDS]), [0.0; BANDS]);
    }

    #[test]
    fn silence_or_a_near_silent_file_publishes_nothing() {
        let window = (RATE * MAX_WINDOW_SECS) as usize + 10;
        let mut silent = AutoEqAnalyzer::new(RATE);
        assert!(!(0..window).any(|_| silent.push_frame(0.0)));
        assert!(silent.is_finished() && !silent.has_enough_audio());
        let mut brief = AutoEqAnalyzer::new(RATE);
        assert!(!(0..window).any(|n| brief.push_frame(if n < 512 { 0.5 } else { 0.0 })));
        assert!(brief.is_finished());
    }
}
