//! 10-band graphic equalizer on the sample stream, before the audio output.
//!
//! - [`design`]: peaking filters whose interaction is solved, so the curve is the one the sliders draw.
//! - A preamp that gives back the loudness a curve adds, and a look-ahead limiter: nothing clips and the music
//!   does not get quieter when the equalizer is on.
//! - [`auto`]: «Automatico», a gentle correction measured on each track.
//! - [`presets`]: the styles.
//!
//! The settings sit in an [`EqControl`] shared with the UI: changing them while it plays is immediate and glides
//! in without clicks. With the equalizer off the samples pass through untouched.

mod auto;
mod design;
mod limiter;
mod presets;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, SampleRate, Source};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use auto::{AutoEqAnalyzer, compute_auto_eq_gains};
use design::{Coefficients, State};
use limiter::Limiter;
pub use presets::{PRESETS, preset_index};

/// Centre frequencies of the bands, in Hz (octaves from 31 Hz to 16 kHz).
pub const BAND_FREQUENCIES: [f32; BANDS] =
    [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const BANDS: usize = 10;
/// Maximum gain of a band, in dB, in both directions.
pub const MAX_GAIN_DB: f32 = 12.0;
/// Maximum corrective gain applied by Automatic EQ ("Automatico"), in dB.
pub const AUTO_EQ_MAX_GAIN_DB: f32 = 6.0;
/// Time over which a curve measured by Automatico glides in: slow enough not to be heard as a jump.
pub const AUTO_EQ_RAMP_MS: u32 = 2500;
/// Time over which a change made by the listener glides in.
const RAMP_MS: u32 = 80;
/// Audible audio measured for each track before Automatico decides, in seconds.
pub const AUTO_EQ_ANALYSIS_SECS: f32 = 12.0;
/// Maximum number of per-track Automatic EQ curves kept in memory.
pub const AUTO_EQ_CACHE_CAP: usize = 256;
/// Frames between coefficient updates while gliding: each step is well under half a decibel.
const RAMP_UPDATE_FRAMES: usize = 64;
/// The loudest sample the equalizer lets out, about −0.3 dBFS.
const CEILING: f64 = 0.966;

/// «+4,5», «−6» or «0»: a band's gain in dB, to the half decibel the sliders move by.
pub fn gain_label(gain: f32) -> String {
    let halves = (gain * 2.0).round() as i32;
    if halves == 0 {
        return "0".into();
    }
    let sign = if halves > 0 { "+" } else { "−" };
    let half = if halves % 2 == 0 { "" } else { ",5" };
    format!("{sign}{}{half}", halves.abs() / 2)
}

/// The equalizer settings. They are saved in the configuration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    /// Automatic per-track EQ ("Automatico"): analyzes decoded audio and applies a gentle
    /// corrective curve without modifying the user's manual `gains`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_eq: bool,
    /// Gain of each band in dB, from `-MAX_GAIN_DB` to `MAX_GAIN_DB` (manual curve).
    pub gains: [f32; BANDS],
}

impl Default for Settings {
    fn default() -> Self {
        Self { enabled: false, auto_eq: false, gains: [0.0; BANDS] }
    }
}

impl Settings {
    /// Gains brought into the allowed range: values read from a file are not trusted.
    pub fn clamped(mut self) -> Self {
        for gain in &mut self.gains {
            *gain = clamp_gain(*gain, MAX_GAIN_DB);
        }
        self
    }
}

fn clamp_gain(gain: f32, limit: f32) -> f32 {
    if gain.is_finite() { gain.clamp(-limit, limit) } else { 0.0 }
}

/// Clamps an Automatic EQ curve strictly to `[-AUTO_EQ_MAX_GAIN_DB, AUTO_EQ_MAX_GAIN_DB]`.
pub fn clamp_auto_gains(mut gains: [f32; BANDS]) -> [f32; BANDS] {
    for gain in &mut gains {
        *gain = clamp_gain(*gain, AUTO_EQ_MAX_GAIN_DB);
    }
    gains
}

#[derive(Debug, Default)]
struct EqInner {
    settings: Settings,
    auto_gains: [f32; BANDS],
    auto_track: Option<Uuid>,
    measured_auto: Option<(Uuid, [f32; BANDS])>,
    /// The last change came from Automatico, not from the listener: it glides in.
    gliding: bool,
}

/// Bounded per-track cache of computed Automatic EQ curves.
#[derive(Debug, Clone)]
pub struct AutoEqCache {
    entries: HashMap<Uuid, [f32; BANDS]>,
    order: VecDeque<Uuid>,
    cap: usize,
}

impl Default for AutoEqCache {
    fn default() -> Self {
        Self::new(AUTO_EQ_CACHE_CAP)
    }
}

impl AutoEqCache {
    pub fn new(cap: usize) -> Self {
        Self { entries: HashMap::new(), order: VecDeque::new(), cap }
    }

    pub fn get(&self, track_id: Uuid) -> Option<[f32; BANDS]> {
        self.entries.get(&track_id).copied()
    }

    pub fn insert(&mut self, track_id: Uuid, gains: [f32; BANDS]) {
        if self.cap == 0 {
            return;
        }
        let gains = clamp_auto_gains(gains);
        if let std::collections::hash_map::Entry::Occupied(mut entry) = self.entries.entry(track_id) {
            entry.insert(gains);
            self.order.retain(|id| *id != track_id);
            self.order.push_back(track_id);
            return;
        }
        if self.entries.len() >= self.cap
            && let Some(oldest) = self.order.pop_front()
        {
            self.entries.remove(&oldest);
        }
        self.entries.insert(track_id, gains);
        self.order.push_back(track_id);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Settings shared between the UI (which changes them) and the audio stream (which reads them).
#[derive(Debug, Default)]
pub struct EqControl {
    inner: Mutex<EqInner>,
    /// Grows at each change: the filter compares this number before recomputing.
    version: AtomicU64,
}

impl EqControl {
    pub fn new(settings: Settings) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(EqInner { settings: settings.clamped(), ..EqInner::default() }),
            version: AtomicU64::new(0),
        })
    }

    pub fn get(&self) -> Settings {
        self.lock().settings
    }

    pub fn set(&self, settings: Settings) {
        let mut inner = self.lock();
        inner.settings = settings.clamped();
        inner.gliding = false;
        drop(inner);
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Resets Automatic EQ state for a newly started track, applying `cached` immediately if known
    /// or neutral `[0.0; BANDS]` until measurement finishes.
    pub fn start_track(&self, track_id: Uuid, cached: Option<[f32; BANDS]>) {
        let mut inner = self.lock();
        inner.auto_track = Some(track_id);
        inner.auto_gains = cached.map(clamp_auto_gains).unwrap_or([0.0; BANDS]);
        inner.measured_auto = None;
        inner.gliding = false;
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Applies a cached curve for `track_id` if it is still the active track.
    pub fn set_auto_curve(&self, track_id: Uuid, gains: [f32; BANDS]) {
        let mut inner = self.lock();
        if inner.auto_track == Some(track_id) || inner.auto_track.is_none() {
            let clamped = clamp_auto_gains(gains);
            inner.auto_track = Some(track_id);
            inner.auto_gains = clamped;
            inner.gliding = true;
            self.version.fetch_add(1, Ordering::Release);
        }
    }

    /// Publishes a newly analyzed curve from the audio pipeline for `track_id`.
    pub fn finish_auto_eq(&self, track_id: Uuid, gains: [f32; BANDS]) {
        let mut inner = self.lock();
        if inner.auto_track == Some(track_id) {
            let clamped = clamp_auto_gains(gains);
            inner.auto_gains = clamped;
            inner.measured_auto = Some((track_id, clamped));
            inner.gliding = true;
            self.version.fetch_add(1, Ordering::Release);
        }
    }

    /// Takes a newly finished Automatic EQ curve once so playback can cache it and update the UI.
    pub fn take_measured_auto_eq(&self) -> Option<(Uuid, [f32; BANDS])> {
        self.lock().measured_auto.take()
    }

    /// Current effective gains to apply in DSP (auto gains when `enabled && auto_eq`, else manual gains).
    pub fn effective_gains(&self) -> (Settings, [f32; BANDS]) {
        let (settings, gains, _) = self.current();
        (settings, gains)
    }

    /// The effective gains and whether they should glide in.
    fn current(&self) -> (Settings, [f32; BANDS], bool) {
        let inner = self.lock();
        let gains = if inner.settings.enabled && inner.settings.auto_eq {
            inner.auto_gains
        } else {
            inner.settings.gains
        };
        (inner.settings, gains, inner.gliding)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, EqInner> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Where the filters are going or are: one gain per filter and the preamp, in dB.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    filters: [f64; BANDS],
    preamp_db: f64,
}

impl Shape {
    const FLAT: Self = Self { filters: [0.0; BANDS], preamp_db: 0.0 };

    fn of(curve: &[f32; BANDS], sample_rate: f64) -> Self {
        let filters = design::solve(curve, sample_rate);
        Self { filters, preamp_db: design::preamp_db(&design::filters(&filters, sample_rate), sample_rate) }
    }

    fn towards(&self, to: &Self, t: f64) -> Self {
        if t >= 1.0 {
            return *to;
        }
        Self {
            filters: std::array::from_fn(|b| self.filters[b] + (to.filters[b] - self.filters[b]) * t),
            preamp_db: self.preamp_db + (to.preamp_db - self.preamp_db) * t,
        }
    }
}

/// Source with the equalizer applied. The sample type is `f32`: whoever reads from rodio
/// converts first with `convert_samples`.
pub struct Equalized<S> {
    input: S,
    control: Arc<EqControl>,
    /// Version of the settings used for the current curve.
    version: u64,
    enabled: bool,
    auto_eq: bool,
    sample_rate: f64,
    channels: usize,
    /// The slider curve asked for: all zeros when the equalizer is off.
    curve: [f32; BANDS],
    shape: Shape,
    ramp_from: Shape,
    ramp_to: Shape,
    ramp_elapsed: usize,
    ramp_frames: usize,
    coefficients: [Coefficients; BANDS],
    /// Linear gain before the filters, at most 1.
    preamp: f64,
    /// Some filter is at work: otherwise the samples are not touched.
    active: bool,
    /// Memory per channel and per band.
    states: Vec<[State; BANDS]>,
    limiter: Limiter,
    /// The frame being read from the input.
    frame: Vec<f32>,
    /// Samples ready to go out and the position in them.
    ready: Vec<f32>,
    cursor: usize,
    input_done: bool,
    frames_read: usize,
    track_id: Option<Uuid>,
    analyzer: AutoEqAnalyzer,
    analyzer_done: bool,
}

impl<S: Source<Item = f32>> Equalized<S> {
    pub fn new(input: S, control: Arc<EqControl>) -> Self {
        Self::with_track(input, control, None, false)
    }

    pub fn with_track(
        input: S,
        control: Arc<EqControl>,
        track_id: Option<Uuid>,
        already_cached: bool,
    ) -> Self {
        let channels = usize::from(input.channels().get()).max(1);
        let sample_rate = f64::from(input.sample_rate().get());
        let mut equalized = Self {
            input,
            control,
            // An impossible value: at the first read the settings are read.
            version: u64::MAX,
            enabled: false,
            auto_eq: false,
            sample_rate,
            channels,
            curve: [0.0; BANDS],
            shape: Shape::FLAT,
            ramp_from: Shape::FLAT,
            ramp_to: Shape::FLAT,
            ramp_elapsed: 0,
            ramp_frames: 0,
            coefficients: [Coefficients::IDENTITY; BANDS],
            preamp: 1.0,
            active: false,
            states: vec![[State::default(); BANDS]; channels],
            limiter: Limiter::new(channels, sample_rate),
            frame: Vec::with_capacity(channels),
            ready: Vec::with_capacity(channels),
            cursor: 0,
            input_done: false,
            frames_read: 0,
            track_id,
            analyzer: AutoEqAnalyzer::new(sample_rate as f32),
            analyzer_done: already_cached,
        };
        equalized.refresh();
        equalized
    }

    fn apply(&mut self, shape: Shape) {
        self.shape = shape;
        self.coefficients = design::filters(&shape.filters, self.sample_rate);
        self.preamp = 10f64.powf(shape.preamp_db / 20.0);
        let active = shape.preamp_db != 0.0 || self.coefficients.iter().any(|c| *c != Coefficients::IDENTITY);
        if active && !self.active {
            // Memory left from before the bypass belongs to another point of the track.
            self.states.fill([State::default(); BANDS]);
        }
        self.active = active;
    }

    /// Reads the settings only if they have changed since the last time.
    fn refresh(&mut self) {
        let version = self.control.version.load(Ordering::Acquire);
        if version == self.version {
            return;
        }
        let (settings, gains, gliding) = self.control.current();
        self.version = version;
        self.enabled = settings.enabled;
        self.auto_eq = settings.auto_eq;
        let curve = if settings.enabled { gains } else { [0.0; BANDS] };
        if curve == self.curve {
            return;
        }
        self.curve = curve;
        self.ramp_to = Shape::of(&curve, self.sample_rate);
        if self.frames_read == 0 {
            // Nothing has played yet: the track starts already equalized.
            self.ramp_frames = 0;
            self.apply(self.ramp_to);
        } else {
            let millis = if gliding { AUTO_EQ_RAMP_MS } else { RAMP_MS };
            self.ramp_from = self.shape;
            self.ramp_elapsed = 0;
            self.ramp_frames = (self.sample_rate * f64::from(millis) / 1000.0).round().max(1.0) as usize;
        }
    }

    fn step_ramp(&mut self) {
        if self.ramp_elapsed >= self.ramp_frames {
            return;
        }
        self.ramp_elapsed += 1;
        if self.ramp_elapsed == self.ramp_frames || self.ramp_elapsed.is_multiple_of(RAMP_UPDATE_FRAMES) {
            let t = self.ramp_elapsed as f64 / self.ramp_frames as f64;
            self.apply(self.ramp_from.towards(&self.ramp_to, t));
        }
    }

    fn tap(&mut self) {
        if !(self.enabled && self.auto_eq) || self.analyzer_done {
            return;
        }
        let Some(track_id) = self.track_id else {
            return;
        };
        let mono = self.frame.iter().sum::<f32>() / self.channels as f32;
        let publish = self.analyzer.push_frame(mono);
        if publish || self.analyzer.is_finished() {
            self.analyzer_done = true;
        }
        if publish {
            let curve = self.analyzer.finish();
            self.control.finish_auto_eq(track_id, curve);
        }
    }

    /// Takes one frame from the input through the filters into the limiter. `false` when the input has ended.
    fn read_frame(&mut self) -> bool {
        self.frame.clear();
        while self.frame.len() < self.channels {
            let Some(sample) = self.input.next() else { break };
            self.frame.push(sample);
        }
        if self.frame.is_empty() {
            return false;
        }
        self.frame.resize(self.channels, 0.0);
        self.refresh();
        self.step_ramp();
        self.frames_read += 1;
        self.tap();
        let mut peak = 0.0f64;
        if self.active {
            for (sample, states) in self.frame.iter_mut().zip(&mut self.states) {
                let mut x = f64::from(*sample) * self.preamp;
                for (state, coefficients) in states.iter_mut().zip(&self.coefficients) {
                    x = state.apply(coefficients, x);
                }
                peak = peak.max(x.abs());
                *sample = x as f32;
            }
        }
        let need = if peak > CEILING { CEILING / peak } else { 1.0 };
        self.limiter.push(&self.frame, need, &mut self.ready);
        true
    }

    /// The input has ended: a track shorter than the analysis window still gets its curve.
    fn finish_input(&mut self) {
        self.input_done = true;
        if self.enabled
            && self.auto_eq
            && !self.analyzer_done
            && self.analyzer.has_enough_audio()
            && let Some(track_id) = self.track_id
        {
            self.analyzer_done = true;
            let curve = self.analyzer.finish();
            self.control.finish_auto_eq(track_id, curve);
        }
    }
}

impl<S: Source<Item = f32>> Iterator for Equalized<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        loop {
            if let Some(&sample) = self.ready.get(self.cursor) {
                self.cursor += 1;
                return Some(sample);
            }
            self.ready.clear();
            self.cursor = 0;
            if !self.input_done {
                if !self.read_frame() {
                    self.finish_input();
                }
            } else if !self.limiter.flush(&mut self.ready) {
                return None;
            }
        }
    }
}

impl<S: Source<Item = f32>> Source for Equalized<S> {
    fn current_span_len(&self) -> Option<usize> {
        // The limiter holds a few frames back, so the input's spans are not these.
        None
    }

    fn channels(&self) -> ChannelCount {
        self.input.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.input.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.input.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.input.try_seek(pos)?;
        // The filters' memory and the frames waiting belong to the previous point. A frame half given out is
        // finished, so the channels do not swap.
        self.states.fill([State::default(); BANDS]);
        self.limiter.clear();
        self.input_done = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;

    /// Constant signal, in a single output, for the gain tests.
    struct Dc {
        left: usize,
    }

    impl Iterator for Dc {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            (self.left > 0).then(|| {
                self.left -= 1;
                0.5
            })
        }
    }

    impl Source for Dc {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> ChannelCount {
            ChannelCount::MIN
        }
        fn sample_rate(&self) -> SampleRate {
            SampleRate::new(44_100).expect("a non-zero rate")
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
    }

    fn rms_of(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn flat_settings_pass_the_signal_unchanged() {
        let control = EqControl::new(Settings { enabled: true, auto_eq: false, gains: [0.0; BANDS] });
        let out: Vec<f32> = Equalized::new(Dc { left: 2000 }, control).collect();
        assert!(out.iter().all(|s| (s - 0.5).abs() < 1e-6));
    }

    #[test]
    fn disabled_equalizer_is_a_bypass() {
        let control = EqControl::new(Settings { enabled: false, auto_eq: false, gains: [12.0; BANDS] });
        let out: Vec<f32> = Equalized::new(Dc { left: 500 }, control).collect();
        assert!(out.iter().all(|s| (s - 0.5).abs() < 1e-6));
    }

    /// Samples at 44.1 kHz in a single channel.
    struct Samples(std::vec::IntoIter<f32>);

    impl Iterator for Samples {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            self.0.next()
        }
    }

    impl Source for Samples {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> ChannelCount {
            ChannelCount::MIN
        }
        fn sample_rate(&self) -> SampleRate {
            SampleRate::new(44_100).expect("a non-zero rate")
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
    }

    /// A tone of `frequency` and `amplitude` through the equalizer, without the filters' start.
    fn equalize(gains: [f32; BANDS], frequency: f32, amplitude: f32) -> Vec<f32> {
        let tone = |n: usize| (2.0 * PI * frequency * n as f32 / 44_100.0).sin() * amplitude;
        let samples: Vec<f32> = (0..16_384).map(tone).collect();
        let control = EqControl::new(Settings { enabled: true, auto_eq: false, gains });
        let out: Vec<f32> = Equalized::new(Samples(samples.into_iter()), control).collect();
        out[8192..].to_vec()
    }

    fn peak_of(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs()))
    }

    #[test]
    fn gains_are_written_to_the_half_decibel() {
        let written: Vec<String> = [0.0, 0.2, -0.5, 0.5, 3.0, -6.0, 4.5, -5.5, 12.0].map(gain_label).into();
        assert_eq!(written, ["0", "0", "−0,5", "+0,5", "+3", "−6", "+4,5", "−5,5", "+12"]);
    }

    #[test]
    fn a_boosted_band_rises_against_the_others() {
        // +12 dB at 1 kHz: a 1 kHz tone ends up about four times a 125 Hz one.
        let mut gains = [0.0; BANDS];
        gains[5] = 12.0;
        let (boosted, other) = (rms_of(&equalize(gains, 1000.0, 0.1)), rms_of(&equalize(gains, 125.0, 0.1)));
        assert!(boosted > other * 3.5, "boosted {boosted} should be about 4x the rest {other}");
    }

    #[test]
    fn a_boost_does_not_push_a_full_scale_signal_past_full_scale() {
        // Without headroom a +12 dB band turns a tone at 0.99 into one at 3.9, which the sound card clips.
        let mut gains = [0.0; BANDS];
        gains[5] = 12.0;
        let peak = peak_of(&equalize(gains, 1000.0, 0.99));
        assert!(peak <= 1.0, "peak {peak}");
        for (name, gains) in PRESETS {
            for frequency in [31.0, 62.0, 125.0, 1000.0, 3000.0, 8000.0, 14_000.0] {
                let peak = peak_of(&equalize(gains, frequency, 0.99));
                assert!(peak <= 1.0, "{name}: {frequency} Hz peaks at {peak}");
            }
        }
    }

    #[test]
    fn cuts_need_no_headroom() {
        let gains = [-6.0; BANDS];
        let control = EqControl::new(Settings { enabled: true, auto_eq: false, gains });
        let eq = Equalized::new(Dc { left: 1 }, control);
        assert_eq!(eq.preamp, 1.0);
    }

    #[test]
    fn every_sample_comes_out_once_whatever_the_curve() {
        for gains in [[0.0; BANDS], [6.0; BANDS]] {
            for length in [1, 5, 221, 222, 4000] {
                let control = EqControl::new(Settings { enabled: true, auto_eq: false, gains });
                assert_eq!(Equalized::new(Dc { left: length }, control).count(), length);
            }
        }
    }

    #[test]
    fn turning_it_off_mid_track_ends_on_the_original_samples() {
        let gains = [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let control = EqControl::new(Settings { enabled: true, auto_eq: false, gains });
        let tone: Vec<f32> =
            (0..44_100).map(|n| (2.0 * PI * 62.0 * n as f32 / 44_100.0).sin() * 0.4).collect();
        let mut eq = Equalized::new(Samples(tone.clone().into_iter()), Arc::clone(&control));
        let mut out: Vec<f32> = eq.by_ref().take(8_000).collect();
        control.set(Settings { enabled: false, auto_eq: false, gains });
        out.extend(eq);
        assert_eq!(out.len(), tone.len());
        let step = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(step < 0.03, "no click: {step}");
        assert_eq!(out[30_000..], tone[30_000..], "back to bit for bit");
    }

    #[test]
    fn changes_apply_while_playing() {
        let control = EqControl::new(Settings { enabled: true, auto_eq: false, gains: [0.0; BANDS] });
        let mut eq = Equalized::new(Dc { left: 10_000 }, Arc::clone(&control));
        let before: Vec<f32> = eq.by_ref().take(100).collect();
        assert!(before.iter().all(|s| (s - 0.5).abs() < 1e-6));
        control.set(Settings { enabled: false, auto_eq: false, gains: [0.0; BANDS] });
        // The change applies from the next sample, without recreating the source.
        assert!(eq.next().is_some());
        assert!(!eq.enabled);
    }

    #[test]
    fn gains_outside_the_range_are_clamped() {
        let s = Settings {
            enabled: true,
            auto_eq: false,
            gains: [40.0, -40.0, f32::NAN, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        }
        .clamped();
        assert_eq!(s.gains[0], MAX_GAIN_DB);
        assert_eq!(s.gains[1], -MAX_GAIN_DB);
        assert_eq!(s.gains[2], 0.0);
        assert_eq!(s.gains[3], 3.0);
    }

    #[test]
    fn auto_eq_ramps_smoothly_without_clicks_and_preserves_manual_gains() {
        let manual = [5.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -3.0, -4.0];
        let control = EqControl::new(Settings { enabled: true, auto_eq: true, gains: manual });
        let track_id = Uuid::from_u128(777);
        control.start_track(track_id, None);

        // Thirteen seconds of a bright tone over a low one at 44.1 kHz.
        let frames = 44_100 * 13;
        let samples: Vec<f32> = (0..frames)
            .map(|n| {
                let t = n as f32 / 44_100.0;
                (2.0 * PI * 8000.0 * t).sin() * 0.4 + (2.0 * PI * 250.0 * t).sin() * 0.1
            })
            .collect();
        let out: Vec<f32> =
            Equalized::with_track(Samples(samples.into_iter()), Arc::clone(&control), Some(track_id), false)
                .collect();
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.2));

        let measured = control.take_measured_auto_eq().expect("auto curve computed inline");
        assert_eq!(measured.0, track_id);
        assert!(measured.1.iter().all(|g| g.abs() <= AUTO_EQ_MAX_GAIN_DB));
        // Manual gains in Settings were never overwritten.
        assert_eq!(control.get().gains, manual);

        // Check mid-track ramp smoothness on a continuous 500 Hz sine when target changes.
        let ramp_control = EqControl::new(Settings { enabled: true, auto_eq: false, gains: [0.0; BANDS] });
        let sine: Vec<f32> =
            (0..30_000).map(|n| (2.0 * PI * 500.0 * n as f32 / 44_100.0).sin() * 0.5).collect();
        let mut eq = Equalized::new(Samples(sine.into_iter()), Arc::clone(&ramp_control));
        let _: Vec<f32> = eq.by_ref().take(1_000).collect();
        ramp_control.set(Settings {
            enabled: true,
            auto_eq: false,
            gains: [0.0, 0.0, 0.0, 0.0, -6.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        });
        let during_ramp: Vec<f32> = eq.collect();
        let max_step = during_ramp.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        // Continuous 500 Hz sine at 44.1 kHz has max delta ~0.036 per sample; no click spike!
        assert!(max_step < 0.06, "max sample-to-sample jump during ramp: {max_step}");
    }

    #[test]
    fn a_silent_track_leaves_the_cache_empty() {
        let control = EqControl::new(Settings { enabled: true, auto_eq: true, gains: [0.0; BANDS] });
        let track_id = Uuid::from_u128(4242);
        control.start_track(track_id, None);
        let samples = vec![0.0f32; 44_100 * 31];
        let out: Vec<f32> =
            Equalized::with_track(Samples(samples.into_iter()), Arc::clone(&control), Some(track_id), false)
                .collect();
        assert_eq!(out.len(), 44_100 * 31);
        assert!(control.take_measured_auto_eq().is_none());
    }

    #[test]
    fn auto_eq_cache_stores_and_evicts_per_track() {
        let mut cache = AutoEqCache::new(2);
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let c = Uuid::from_u128(3);
        cache.insert(a, [1.0; BANDS]);
        cache.insert(b, [2.0; BANDS]);
        assert_eq!(cache.get(a), Some([1.0; BANDS]));
        // Touching `c` evicts oldest `a`.
        cache.insert(c, [9.0; BANDS]); // also clamped to ±6 dB
        assert_eq!(cache.get(a), None);
        assert_eq!(cache.get(b), Some([2.0; BANDS]));
        assert_eq!(cache.get(c), Some([AUTO_EQ_MAX_GAIN_DB; BANDS]));
    }
}
