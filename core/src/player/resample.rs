//! Sample-rate conversion to the output's rate with a windowed-sinc (Kaiser) polyphase filter.
//!
//! rodio converts rates by linear interpolation. Measured with `examples/audio_harness.rs` on a
//! 48 kHz output: a 15 kHz tone at 44.1 kHz leaves an image at 18.9 kHz only 12 dB below it and
//! loses 3 dB, and the ultrasonic content of a 96 kHz file folds into the audible band at full
//! level. Here the track reaches rodio already at the output's rate, so rodio passes it through.
//!
//! The time of output frame `k` is `k * down / up` input frames, kept as an exact fraction: no drift,
//! no delay (the filter looks ahead), and the output has the length of the input.

use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, SampleRate, Source};

/// Zero crossings of the sinc on each side of the centre, at the lower of the two rates.
const ZEROS: usize = 48;
/// Cutoff as a fraction of the lower Nyquist frequency: at 44.1 kHz, 20.9 kHz.
const ROLLOFF: f64 = 0.95;
/// Kaiser window shape: about 90 dB of stopband attenuation.
const BETA: f64 = 9.0;
/// Phases kept at most. The common rates need at most 640 (11.025 to 48 kHz); a stranger ratio
/// rounds the phase down to the nearest of these.
const MAX_PHASES: u64 = 1024;
/// Upper bound of the coefficient table, in floats (4 MiB).
const MAX_TABLE: usize = 1 << 20;
/// Longest filter accepted; a more extreme ratio is left to rodio.
const MAX_TAPS: usize = 8192;

/// The filter of one rate ratio, computed once when the track opens.
struct Kernel {
    /// The output's rate over the input's, reduced: `up / down`.
    up: u64,
    down: u64,
    phases: u64,
    /// Taps per phase (`2 * half`): input frames `t - half + 1 ..= t + half` around time `t`.
    taps: usize,
    half: usize,
    /// `phases` rows of `taps` coefficients.
    table: Vec<f32>,
}

impl Kernel {
    fn new(from: u32, to: u32) -> Option<Self> {
        if from == to || from == 0 || to == 0 {
            return None;
        }
        let gcd = gcd(u64::from(from), u64::from(to));
        let (up, down) = (u64::from(to) / gcd, u64::from(from) / gcd);
        // Downsampling lowers the cutoff below the output's Nyquist and widens the kernel to match.
        let scale = (up as f64 / down as f64).min(1.0);
        let cutoff = ROLLOFF * scale;
        let half = (ZEROS as f64 / scale).ceil() as usize;
        let taps = 2 * half;
        if taps > MAX_TAPS {
            return None;
        }
        let phases = up.min(MAX_PHASES).min((MAX_TABLE / taps).max(1) as u64);
        let mut table = Vec::with_capacity(phases as usize * taps);
        let norm = bessel_i0(BETA);
        for phase in 0..phases {
            let fraction = phase as f64 / phases as f64;
            let start = table.len();
            for tap in 0..taps {
                // Distance in input frames between this tap and the output time.
                let distance = tap as f64 - (half as f64 - 1.0) - fraction;
                let x = distance / half as f64;
                let window = if x.abs() < 1.0 { bessel_i0(BETA * (1.0 - x * x).sqrt()) / norm } else { 0.0 };
                table.push((cutoff * sinc(cutoff * distance) * window) as f32);
            }
            // Each phase passes DC at unity gain.
            let row = &mut table[start..];
            let sum: f32 = row.iter().sum();
            if sum.abs() > f32::EPSILON {
                row.iter_mut().for_each(|c| *c /= sum);
            }
        }
        Some(Self { up, down, phases, taps, half, table })
    }

    fn row(&self, fraction: u64) -> &[f32] {
        let phase = if self.phases == self.up { fraction } else { fraction * self.phases / self.up };
        let start = phase as usize * self.taps;
        &self.table[start..start + self.taps]
    }
}

/// `source` converted to the rate `to`. With the same rate it is a pass-through.
pub struct Resampled<S> {
    input: S,
    to: SampleRate,
    channels: usize,
    kernel: Option<Kernel>,
    /// The last `taps` input frames per channel, written twice (at `i` and `i + taps`) so that
    /// the window is always one contiguous slice from `head`.
    history: Vec<f32>,
    head: usize,
    /// Input frame just before the next output's time, and the fraction past it (over `up`).
    position: u64,
    fraction: u64,
    /// Input frames read so far, and their count once the input has ended.
    read: u64,
    ended: Option<u64>,
    primed: bool,
    /// The output frame being handed out, one sample at a time.
    frame: Vec<f32>,
    cursor: usize,
}

impl<S: Source<Item = f32>> Resampled<S> {
    pub fn new(input: S, to: SampleRate) -> Self {
        let channels = usize::from(input.channels().get());
        let kernel = Kernel::new(input.sample_rate().get(), to.get());
        let taps = kernel.as_ref().map_or(0, |k| k.taps);
        Self {
            input,
            to,
            channels,
            kernel,
            history: vec![0.0; channels * 2 * taps],
            head: 0,
            position: 0,
            fraction: 0,
            read: 0,
            ended: None,
            primed: false,
            frame: vec![0.0; channels],
            cursor: channels,
        }
    }

    /// Reads one input frame into the window; zeros once the input has ended.
    fn push_frame(&mut self, taps: usize) {
        let mut real = false;
        for channel in 0..self.channels {
            let sample = if self.ended.is_some() { None } else { self.input.next() };
            if sample.is_some() {
                real = true;
            } else if !real && self.ended.is_none() {
                self.ended = Some(self.read);
            }
            let value = sample.unwrap_or(0.0);
            let base = channel * 2 * taps;
            self.history[base + self.head] = value;
            self.history[base + self.head + taps] = value;
        }
        // A frame cut short by the end still counts; what follows is silence.
        if real {
            self.read += 1;
        }
        self.head = (self.head + 1) % taps;
    }

    /// Fills the window around input frame 0: silence before it, the first frames after it.
    fn prime(&mut self, taps: usize, half: usize) {
        self.history.iter_mut().for_each(|s| *s = 0.0);
        self.head = 0;
        for _ in 0..half - 1 {
            self.push_zero(taps);
        }
        for _ in 0..=half {
            self.push_frame(taps);
        }
        self.primed = true;
    }

    fn push_zero(&mut self, taps: usize) {
        for channel in 0..self.channels {
            let base = channel * 2 * taps;
            self.history[base + self.head] = 0.0;
            self.history[base + self.head + taps] = 0.0;
        }
        self.head = (self.head + 1) % taps;
    }

    /// Computes the next output frame. `false` once the output has reached the input's end.
    fn next_frame(&mut self) -> bool {
        let Some(kernel) = self.kernel.take() else { return false };
        let (taps, half) = (kernel.taps, kernel.half);
        if !self.primed {
            self.prime(taps, half);
        }
        let more = !self.ended.is_some_and(|frames| self.position >= frames);
        if more {
            let row = kernel.row(self.fraction);
            for (channel, out) in self.frame.iter_mut().enumerate() {
                let base = channel * 2 * taps + self.head;
                *out = dot(&self.history[base..base + taps], row);
            }
            self.fraction += kernel.down;
            while self.fraction >= kernel.up {
                self.fraction -= kernel.up;
                self.position += 1;
                self.push_frame(taps);
            }
        }
        self.kernel = Some(kernel);
        more
    }
}

impl<S: Source<Item = f32>> Iterator for Resampled<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.kernel.is_none() {
            return self.input.next();
        }
        if self.cursor >= self.channels {
            if !self.next_frame() {
                return None;
            }
            self.cursor = 0;
        }
        let sample = self.frame[self.cursor];
        self.cursor += 1;
        Some(sample)
    }
}

impl<S: Source<Item = f32>> Source for Resampled<S> {
    fn current_span_len(&self) -> Option<usize> {
        if self.kernel.is_none() { self.input.current_span_len() } else { None }
    }

    fn channels(&self) -> ChannelCount {
        self.input.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        if self.kernel.is_none() { self.input.sample_rate() } else { self.to }
    }

    fn total_duration(&self) -> Option<Duration> {
        self.input.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.input.try_seek(pos)?;
        // The window belongs to the old point: the filter restarts from the new one.
        self.primed = false;
        self.position = 0;
        self.fraction = 0;
        self.read = 0;
        self.ended = None;
        self.cursor = self.channels;
        Ok(())
    }
}

/// Dot product with four accumulators, so the compiler can vectorise it.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0.0f32; 4];
    let ((a4, a_rest), (b4, b_rest)) = (a.as_chunks::<4>(), b.as_chunks::<4>());
    let tail: f32 = a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum();
    for (x, y) in a4.iter().zip(b4) {
        for lane in 0..4 {
            acc[lane] += x[lane] * y[lane];
        }
    }
    acc.iter().sum::<f32>() + tail
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

/// Modified Bessel function of the first kind, order zero (the Kaiser window).
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    let half = x / 2.0;
    while term > sum * 1e-12 {
        term *= (half / k) * (half / k);
        sum += term;
        k += 1.0;
    }
    sum
}

/// Level in dBFS of `freq` in `samples` (one channel at `rate`): a single DFT bin with a
/// Blackman-Harris window, whose sidelobes stay under -92 dB.
#[cfg(test)]
pub(crate) fn level_db(samples: &[f32], rate: u32, freq: f64) -> f64 {
    use std::f64::consts::PI;
    let n = samples.len();
    let (mut re, mut im, mut wsum) = (0.0, 0.0, 0.0);
    for (i, s) in samples.iter().enumerate() {
        let p = 2.0 * PI * i as f64 / (n - 1) as f64;
        let w = 0.35875 - 0.48829 * p.cos() + 0.14128 * (2.0 * p).cos() - 0.01168 * (3.0 * p).cos();
        let phase = 2.0 * PI * freq * i as f64 / f64::from(rate);
        re += f64::from(*s) * w * phase.cos();
        im -= f64::from(*s) * w * phase.sin();
        wsum += w;
    }
    20.0 * ((re * re + im * im).sqrt() * 2.0 / wsum).log10()
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    /// A sine of `freq` Hz on every channel, `seconds` long.
    struct Tone {
        rate: u32,
        channels: u16,
        freq: f64,
        frames: u64,
        at: u64,
        channel: u16,
    }

    fn tone(rate: u32, channels: u16, freq: f64, seconds: f64) -> Tone {
        Tone { rate, channels, freq, frames: (seconds * f64::from(rate)) as u64, at: 0, channel: 0 }
    }

    impl Iterator for Tone {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            if self.at >= self.frames {
                return None;
            }
            let value = (2.0 * PI * self.freq * self.at as f64 / f64::from(self.rate)).sin() * 0.5;
            self.channel += 1;
            if self.channel == self.channels {
                self.channel = 0;
                self.at += 1;
            }
            Some(value as f32)
        }
    }

    impl Source for Tone {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> ChannelCount {
            ChannelCount::new(self.channels).unwrap()
        }
        fn sample_rate(&self) -> SampleRate {
            SampleRate::new(self.rate).unwrap()
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
        fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
            self.at = (pos.as_secs_f64() * f64::from(self.rate)) as u64;
            self.channel = 0;
            Ok(())
        }
    }

    fn rate(hz: u32) -> SampleRate {
        SampleRate::new(hz).unwrap()
    }

    /// Left channel of a converted tone, skipping its first and last 100 ms.
    fn convert(from: u32, to: u32, freq: f64) -> Vec<f32> {
        let out: Vec<f32> = Resampled::new(tone(from, 2, freq, 1.0), rate(to)).step_by(2).collect();
        let edge = to as usize / 10;
        out[edge..out.len() - edge].to_vec()
    }

    #[test]
    fn the_same_rate_passes_through_untouched() {
        let input: Vec<f32> = tone(48_000, 2, 1000.0, 0.1).collect();
        let output: Vec<f32> = Resampled::new(tone(48_000, 2, 1000.0, 0.1), rate(48_000)).collect();
        assert_eq!(input, output);
    }

    #[test]
    fn the_output_lasts_as_long_as_the_input() {
        let frames = Resampled::new(tone(44_100, 2, 1000.0, 1.0), rate(48_000)).count() / 2;
        assert_eq!(frames, 48_000);
        let frames = Resampled::new(tone(96_000, 1, 1000.0, 1.0), rate(48_000)).count();
        assert_eq!(frames, 48_000);
    }

    #[test]
    fn a_high_tone_keeps_its_level_and_leaves_no_image() {
        // The case rodio's linear interpolation gets wrong: -3 dB at 15 kHz, image at 18.9 kHz at -12 dBc.
        let out = convert(44_100, 48_000, 15_000.0);
        let main = level_db(&out, 48_000, 15_000.0);
        let image = level_db(&out, 48_000, 18_900.0);
        assert!((main - 20.0 * 0.5f64.log10()).abs() < 0.1, "15 kHz at {main:.2} dB");
        assert!(image - main < -80.0, "image at {:.1} dBc", image - main);
    }

    #[test]
    fn ultrasonic_content_does_not_fold_into_the_audible_band() {
        // A 30 kHz tone at 96 kHz played at 48 kHz: rodio folds it to 18 kHz at full level.
        let out = convert(96_000, 48_000, 30_000.0);
        let alias = level_db(&out, 48_000, 18_000.0);
        assert!(alias < -80.0, "alias at {alias:.1} dB");
    }

    #[test]
    fn the_passband_is_flat_to_19_khz() {
        for freq in [100.0, 1000.0, 10_000.0, 19_000.0] {
            let level = level_db(&convert(44_100, 48_000, freq), 48_000, freq);
            assert!((level - 20.0 * 0.5f64.log10()).abs() < 0.1, "{freq} Hz at {level:.2} dB");
        }
    }

    #[test]
    fn converted_audio_has_no_jumps() {
        // A 1 kHz tone at 0.5 changes by at most 0.066 between two 48 kHz samples.
        let out = convert(44_100, 48_000, 1000.0);
        let jump = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(jump < 0.07, "largest step {jump}");
    }

    #[test]
    fn seeking_restarts_the_filter_at_the_new_point() {
        let mut source = Resampled::new(tone(44_100, 2, 1000.0, 2.0), rate(48_000));
        source.by_ref().take(10_000).for_each(drop);
        source.try_seek(Duration::from_secs(1)).unwrap();
        assert_eq!(source.count() / 2, 48_000);
    }
}
