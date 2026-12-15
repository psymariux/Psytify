//! 10-band graphic equalizer: a cascade of "peaking" filters (RBJ Audio EQ Cookbook) on the
//! sample stream, before the audio output.
//!
//! The settings sit in an [`EqControl`] shared with the UI: changing them while it plays is
//! immediate, because the filter checks the version on every sample and recomputes the coefficients
//! only when it changes. With the equalizer off the signal passes through untouched.
//!
//! Boosts get headroom: the input is lowered by the peak of the whole curve, so a band at +6 dB does
//! not push a master already at 0 dBFS to +4.5 dBFS (measured with `examples/audio_harness.rs` on
//! the «Bassi» preset), where the sound card clips it.

use std::collections::{HashMap, VecDeque};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, SampleRate, Source};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Centre frequencies of the bands, in Hz (octaves from 31 Hz to 16 kHz).
pub const BAND_FREQUENCIES: [f32; BANDS] =
    [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const BANDS: usize = 10;
/// Maximum gain of a band, in dB, in both directions.
pub const MAX_GAIN_DB: f32 = 12.0;
/// Maximum corrective gain applied by Automatic EQ ("Automatico"), in dB.
pub const AUTO_EQ_MAX_GAIN_DB: f32 = 6.0;
/// Smooth transition duration when EQ gains change during playback.
pub const AUTO_EQ_RAMP_MS: u32 = 300;
/// Active audio window analyzed per track for Automatic EQ, in seconds.
pub const AUTO_EQ_ANALYSIS_SECS: f32 = 5.0;
/// Maximum number of per-track Automatic EQ curves kept in memory.
pub const AUTO_EQ_CACHE_CAP: usize = 256;
/// Bandwidth: about one and a half octaves, like a studio graphic equalizer.
const Q: f32 = 1.41;
/// Gentle warm psychoacoustic target curve relative to 1 kHz (pink-noise octave reference, in dB).
const AUTO_EQ_TARGET_DB: [f32; BANDS] = [1.5, 1.5, 1.0, 0.5, 0.0, 0.0, -0.5, -1.0, -1.5, -2.0];
/// Damping factor applied to raw spectral deviations so corrections stay musical.
const AUTO_EQ_DAMPING: f32 = 0.55;
/// RMS^2 gate threshold (~ -70 dBFS) below which silence is skipped during Auto EQ analysis.
const SILENCE_GATE_POWER: f64 = 1e-7;
/// Frames between silence-gate evaluations.
const GATE_BLOCK_FRAMES: usize = 256;
/// Frames between coefficient updates during the 300 ms gain ramp (~5.8 ms at 44.1 kHz). Each update
/// recomputes the ten biquads and the preamp on the audio thread, so it is kept sparse: with at
/// most 12 dB to cross in about 13 000 frames, a step stays below ~0.25 dB per band.
const RAMP_UPDATE_FRAMES: usize = 256;
/// Minimum active audio needed to finalize Auto EQ on a short track (< 5s) at EOF.
const MIN_EOF_ANALYSIS_SECS: f32 = 0.5;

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

/// Factory presets, with the name shown in the UI.
pub const PRESETS: [(&str, [f32; BANDS]); 5] = [
    ("Piatto", [0.0; BANDS]),
    ("Bassi", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Voce", [-2.0, -2.0, -1.0, 0.0, 2.0, 3.0, 3.0, 2.0, 1.0, 0.0]),
    ("Rock", [4.0, 3.0, 2.0, 0.0, -1.0, -1.0, 0.0, 2.0, 3.0, 3.0]),
    ("Acustico", [2.0, 2.0, 1.0, 0.0, 1.0, 1.0, 2.0, 3.0, 3.0, 2.0]),
];

#[derive(Debug, Default)]
struct EqInner {
    settings: Settings,
    auto_gains: [f32; BANDS],
    auto_track: Option<Uuid>,
    measured_auto: Option<(Uuid, [f32; BANDS])>,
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
        self.lock().settings = settings.clamped();
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Resets Automatic EQ state for a newly started track, applying `cached` immediately if known
    /// or neutral `[0.0; BANDS]` until measurement finishes.
    pub fn start_track(&self, track_id: Uuid, cached: Option<[f32; BANDS]>) {
        let mut inner = self.lock();
        inner.auto_track = Some(track_id);
        inner.auto_gains = cached.map(clamp_auto_gains).unwrap_or([0.0; BANDS]);
        inner.measured_auto = None;
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Applies a cached curve for `track_id` if it is still the active track.
    pub fn set_auto_curve(&self, track_id: Uuid, gains: [f32; BANDS]) {
        let mut inner = self.lock();
        if inner.auto_track == Some(track_id) || inner.auto_track.is_none() {
            let clamped = clamp_auto_gains(gains);
            inner.auto_track = Some(track_id);
            inner.auto_gains = clamped;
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
            self.version.fetch_add(1, Ordering::Release);
        }
    }

    /// Takes a newly finished Automatic EQ curve once so playback can cache it and update the UI.
    pub fn take_measured_auto_eq(&self) -> Option<(Uuid, [f32; BANDS])> {
        self.lock().measured_auto.take()
    }

    /// Current effective gains to apply in DSP (auto gains when `enabled && auto_eq`, else manual gains).
    pub fn effective_gains(&self) -> (Settings, [f32; BANDS]) {
        let inner = self.lock();
        let gains = if inner.settings.enabled && inner.settings.auto_eq {
            inner.auto_gains
        } else {
            inner.settings.gains
        };
        (inner.settings, gains)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, EqInner> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Coefficients of a biquad filter, already normalised (a0 = 1).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Coefficients {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Coefficients {
    /// A filter that does not change the signal.
    const IDENTITY: Self = Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    /// Magnitude of the response at `omega` radians per sample.
    fn magnitude(&self, omega: f64) -> f64 {
        let (c1, s1) = (omega.cos(), omega.sin());
        let (c2, s2) = ((2.0 * omega).cos(), (2.0 * omega).sin());
        let [b0, b1, b2, a1, a2] = [self.b0, self.b1, self.b2, self.a1, self.a2].map(f64::from);
        let num = (b0 + b1 * c1 + b2 * c2).hypot(b1 * s1 + b2 * s2);
        let den = (1.0 + a1 * c1 + a2 * c2).hypot(a1 * s1 + a2 * s2);
        num / den
    }

    /// Gain bell `gain_db` around `frequency`. Above the Nyquist frequency, or at
    /// zero gain, the filter is neutral.
    fn peaking(frequency: f32, gain_db: f32, sample_rate: f32) -> Self {
        if frequency >= sample_rate / 2.0 || gain_db.abs() < 1e-3 {
            return Self::IDENTITY;
        }
        let amplitude = 10f32.powf(gain_db / 40.0);
        let omega = 2.0 * PI * frequency / sample_rate;
        let (sin, cos) = omega.sin_cos();
        let alpha = sin / (2.0 * Q);
        let a0 = 1.0 + alpha / amplitude;
        Self {
            b0: (1.0 + alpha * amplitude) / a0,
            b1: -2.0 * cos / a0,
            b2: (1.0 - alpha * amplitude) / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha / amplitude) / a0,
        }
    }

    /// Constant 0 dB peak bandpass filter around `frequency`, for octave-band energy analysis.
    fn bandpass(frequency: f32, sample_rate: f32) -> Option<Self> {
        if !sample_rate.is_finite() || sample_rate <= 0.0 || frequency >= sample_rate * 0.45 {
            return None;
        }
        let omega = 2.0 * PI * frequency / sample_rate;
        let (sin, cos) = omega.sin_cos();
        let alpha = sin / (2.0 * Q);
        let a0 = 1.0 + alpha;
        if !a0.is_finite() || a0 <= 0.0 {
            return None;
        }
        Some(Self { b0: alpha / a0, b1: 0.0, b2: -alpha / a0, a1: -2.0 * cos / a0, a2: (1.0 - alpha) / a0 })
    }
}

/// Pink-noise (`1/f`) power normalization of a bandpass filter, integrating `|H(f)|^2` on a log-frequency grid.
fn pink_ref_power(coeff: &Coefficients, sample_rate: f32) -> f64 {
    let nyquist = f64::from(sample_rate) / 2.0;
    let mut sum = 0.0;
    let mut freq = 15.0;
    let step = 2f64.powf(1.0 / 24.0);
    while freq < nyquist * 0.96 {
        let omega = 2.0 * std::f64::consts::PI * freq / f64::from(sample_rate);
        let mag = coeff.magnitude(omega);
        sum += mag * mag;
        freq *= step;
    }
    sum.max(1e-12)
}

/// Lightweight 10-band constant-Q octave energy analyzer matching the 10 graphic EQ bands.
/// Runs inline on decoded PCM frames without extra allocations or a second decode pass.
#[derive(Debug, Clone)]
pub struct AutoEqAnalyzer {
    filters: [Option<Coefficients>; BANDS],
    ref_power: [f64; BANDS],
    states: [State; BANDS],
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
        let mut filters = [None; BANDS];
        let mut ref_power = [1.0; BANDS];
        for (ix, &freq) in BAND_FREQUENCIES.iter().enumerate() {
            if let Some(coeff) = Coefficients::bandpass(freq, rate) {
                ref_power[ix] = pink_ref_power(&coeff, rate);
                filters[ix] = Some(coeff);
            }
        }
        let target_frames = (rate * AUTO_EQ_ANALYSIS_SECS).round().clamp(1.0, 2_000_000.0) as usize;
        let min_eof_frames = (rate * MIN_EOF_ANALYSIS_SECS).round().clamp(1.0, 2_000_000.0) as usize;
        let max_frames = (rate * 12.0).round().clamp(1.0, 4_000_000.0) as usize;
        Self {
            filters,
            ref_power,
            states: [State::default(); BANDS],
            energy: [0.0; BANDS],
            block_energy: [0.0; BANDS],
            block_sq_sum: 0.0,
            block_frames: 0,
            active_frames: 0,
            total_frames: 0,
            target_frames,
            min_eof_frames,
            max_frames,
            finished: false,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    pub fn has_enough_audio(&self) -> bool {
        self.active_frames >= self.min_eof_frames
    }

    /// Feeds one mono-mixed PCM frame. Returns `true` on the frame the analysis window completes
    /// with enough active audio to trust a curve. When the window ends (the 12 s cap) with too little
    /// audio, e.g. a silent or near-silent intro, the analyzer is marked finished and `false` is returned,
    /// so nothing is published.
    pub fn push_frame(&mut self, mono: f32) -> bool {
        if self.finished {
            return false;
        }
        let sample = if mono.is_finite() { mono.clamp(-4.0, 4.0) } else { 0.0 };
        self.total_frames += 1;
        self.block_sq_sum += f64::from(sample) * f64::from(sample);
        for (ix, coeff) in self.filters.iter().enumerate() {
            if let Some(c) = coeff {
                let y = f64::from(self.states[ix].apply(c, sample));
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
        let mean_sq = self.block_sq_sum / self.block_frames as f64;
        if mean_sq >= SILENCE_GATE_POWER {
            for (acc, &blk) in self.energy.iter_mut().zip(&self.block_energy) {
                *acc += blk;
            }
            self.active_frames += self.block_frames;
        }
        self.block_energy = [0.0; BANDS];
        self.block_sq_sum = 0.0;
        self.block_frames = 0;
    }

    /// Computes the smoothed, damped corrective 10-band gains in `[-6.0, +6.0]` dB.
    pub fn finish(&mut self) -> [f32; BANDS] {
        self.flush_block();
        self.finished = true;
        if self.active_frames == 0 {
            return [0.0; BANDS];
        }
        let mut band_db = [None; BANDS];
        for (ix, coeff) in self.filters.iter().enumerate() {
            if coeff.is_some() {
                let mean_power =
                    (self.energy[ix] / (self.active_frames as f64 * self.ref_power[ix])).max(1e-18);
                let db = 10.0 * mean_power.log10() as f32;
                if db.is_finite() {
                    band_db[ix] = Some(db);
                }
            }
        }
        compute_auto_eq_gains(&band_db)
    }
}

/// Computes target-matched, damped, adjacent-smoothed corrective gains clamped strictly to `[-6.0, +6.0]` dB.
pub fn compute_auto_eq_gains(band_db: &[Option<f32>; BANDS]) -> [f32; BANDS] {
    let mut active_count = 0usize;
    let mut sum_db = 0.0f32;
    let mut peak_db = f32::NEG_INFINITY;
    for db in band_db.iter().flatten() {
        if db.is_finite() {
            active_count += 1;
            sum_db += *db;
            peak_db = peak_db.max(*db);
        }
    }
    if active_count < 2 || !peak_db.is_finite() {
        return [0.0; BANDS];
    }
    let mean_db = sum_db / active_count as f32;
    let mut raw = [0.0f32; BANDS];
    for (ix, slot) in band_db.iter().enumerate() {
        if let Some(db) = slot
            && db.is_finite()
        {
            let measured_rel = *db - mean_db;
            let diff = AUTO_EQ_TARGET_DB[ix] - measured_rel;
            let below_peak = (peak_db - *db).max(0.0);
            // Never aggressively boost bands sitting near the noise floor.
            let weight = if diff > 0.0 && below_peak > 18.0 {
                let t = ((below_peak - 18.0) / 18.0).clamp(0.0, 1.0);
                1.0 - 0.85 * t
            } else {
                1.0
            };
            raw[ix] = diff * weight * AUTO_EQ_DAMPING;
        }
    }
    // Extrapolate any band above Nyquist gently from its lower neighbor so there is no sharp drop.
    for ix in 1..BANDS {
        if band_db[ix].is_none() {
            raw[ix] = raw[ix - 1] * 0.5;
        }
    }
    // Smooth adjacent bands with a [0.2, 0.6, 0.2] kernel.
    let mut smoothed = [0.0f32; BANDS];
    for (ix, slot) in smoothed.iter_mut().enumerate() {
        *slot = match ix {
            0 => 0.75 * raw[0] + 0.25 * raw[1],
            i if i + 1 == BANDS => 0.25 * raw[i - 1] + 0.75 * raw[i],
            i => 0.2 * raw[i - 1] + 0.6 * raw[i] + 0.2 * raw[i + 1],
        };
    }
    // Center around zero over active bands to keep perceived loudness balanced, then clamp strictly.
    let mut active_smooth_sum = 0.0f32;
    for (ix, slot) in band_db.iter().enumerate() {
        if slot.is_some() {
            active_smooth_sum += smoothed[ix];
        }
    }
    let offset = active_smooth_sum / active_count as f32;
    let mut out = [0.0f32; BANDS];
    for (dst, &val) in out.iter_mut().zip(&smoothed) {
        let centered = val - offset;
        let rounded = (centered * 10.0).round() / 10.0;
        *dst = clamp_gain(rounded, AUTO_EQ_MAX_GAIN_DB);
    }
    out
}

/// Largest gain of the cascade, read on a twelfth-of-an-octave grid from 20 Hz to Nyquist (only
/// when the settings change: about a hundred points).
fn peak_gain(filters: &[Coefficients], sample_rate: f32) -> f64 {
    let nyquist = f64::from(sample_rate) / 2.0;
    let mut peak: f64 = 1.0;
    let mut frequency = 20.0;
    while frequency < nyquist.min(20_000.0) {
        let omega = 2.0 * std::f64::consts::PI * frequency / f64::from(sample_rate);
        let gain: f64 = filters.iter().map(|c| c.magnitude(omega)).product();
        peak = peak.max(gain);
        frequency *= 2f64.powf(1.0 / 12.0);
    }
    peak
}

/// Memory of a filter: the last two input and output samples of a channel.
#[derive(Debug, Clone, Copy, Default)]
struct State {
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl State {
    fn apply(&mut self, c: &Coefficients, x: f32) -> f32 {
        let y = c.b0 * x + c.b1 * self.x1 + c.b2 * self.x2 - c.a1 * self.y1 - c.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Source with the equalizer applied. The sample type is `f32`: whoever reads from rodio
/// converts first with `convert_samples`.
pub struct Equalized<S> {
    input: S,
    control: Arc<EqControl>,
    /// Version of the settings used for the current coefficients.
    version: u64,
    enabled: bool,
    auto_eq: bool,
    sample_rate: f32,
    channels: usize,
    coefficients: [Coefficients; BANDS],
    /// Gain applied before the filters, at most 1: the inverse of the curve's peak.
    preamp: f32,
    /// Gains currently loaded into `coefficients`.
    current_gains: [f32; BANDS],
    /// Gains at the start of the active ramp.
    ramp_start_gains: [f32; BANDS],
    /// Target gains to reach at the end of the active ramp.
    target_gains: [f32; BANDS],
    ramp_elapsed_frames: usize,
    ramp_total_frames: usize,
    frames_processed: usize,
    /// Memory per channel and per band.
    states: Vec<[State; BANDS]>,
    /// Channel of the next sample (the samples are interleaved).
    channel: usize,
    /// Mono accumulator for tapping decoded frames into `analyzer`.
    frame_sum: f32,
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
        let sample_rate = input.sample_rate().get() as f32;
        let ramp_total_frames =
            ((sample_rate * AUTO_EQ_RAMP_MS as f32) / 1000.0).round().clamp(1.0, 200_000.0) as usize;
        let mut equalized = Self {
            input,
            control,
            // An impossible value: at the first read the coefficients are recomputed.
            version: u64::MAX,
            enabled: false,
            auto_eq: false,
            sample_rate,
            channels,
            coefficients: [Coefficients::IDENTITY; BANDS],
            preamp: 1.0,
            current_gains: [0.0; BANDS],
            ramp_start_gains: [0.0; BANDS],
            target_gains: [0.0; BANDS],
            ramp_elapsed_frames: ramp_total_frames,
            ramp_total_frames,
            frames_processed: 0,
            states: vec![[State::default(); BANDS]; channels],
            channel: 0,
            frame_sum: 0.0,
            track_id,
            analyzer: AutoEqAnalyzer::new(sample_rate),
            analyzer_done: already_cached,
        };
        equalized.refresh();
        equalized
    }

    fn apply_gains(&mut self, gains: [f32; BANDS]) {
        self.current_gains = gains;
        for (band, coefficients) in self.coefficients.iter_mut().enumerate() {
            *coefficients = Coefficients::peaking(BAND_FREQUENCIES[band], gains[band], self.sample_rate);
        }
        self.preamp = (1.0 / peak_gain(&self.coefficients, self.sample_rate)).min(1.0) as f32;
    }

    /// Reads the settings only if they have changed since the last time.
    fn refresh(&mut self) {
        let version = self.control.version.load(Ordering::Acquire);
        if version == self.version {
            return;
        }
        let (settings, gains) = self.control.effective_gains();
        self.version = version;
        self.enabled = settings.enabled;
        self.auto_eq = settings.auto_eq;
        if self.frames_processed == 0 {
            self.target_gains = gains;
            self.ramp_start_gains = gains;
            self.ramp_elapsed_frames = self.ramp_total_frames;
            self.apply_gains(gains);
        } else if gains != self.target_gains {
            self.ramp_start_gains = self.current_gains;
            self.target_gains = gains;
            self.ramp_elapsed_frames = 0;
        }
    }

    fn step_ramp(&mut self) {
        if self.ramp_elapsed_frames >= self.ramp_total_frames {
            return;
        }
        self.ramp_elapsed_frames += 1;
        if self.ramp_elapsed_frames < self.ramp_total_frames
            && !self.ramp_elapsed_frames.is_multiple_of(RAMP_UPDATE_FRAMES)
        {
            return;
        }
        let t = (self.ramp_elapsed_frames as f32 / self.ramp_total_frames as f32).clamp(0.0, 1.0);
        let mut next = [0.0f32; BANDS];
        for (ix, slot) in next.iter_mut().enumerate() {
            *slot = self.ramp_start_gains[ix] + (self.target_gains[ix] - self.ramp_start_gains[ix]) * t;
        }
        self.apply_gains(next);
    }

    fn tap_sample(&mut self, sample: f32) {
        if !(self.enabled && self.auto_eq) || self.analyzer_done {
            return;
        }
        let Some(track_id) = self.track_id else {
            return;
        };
        self.frame_sum += sample;
        if self.channel + 1 == self.channels {
            let mono = self.frame_sum / self.channels as f32;
            self.frame_sum = 0.0;
            let publish = self.analyzer.push_frame(mono);
            if publish || self.analyzer.is_finished() {
                self.analyzer_done = true;
            }
            if publish {
                let curve = self.analyzer.finish();
                self.control.finish_auto_eq(track_id, curve);
            }
        }
    }
}

impl<S: Source<Item = f32>> Iterator for Equalized<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let Some(sample) = self.input.next() else {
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
            return None;
        };
        self.refresh();
        let channel = self.channel;
        if channel == 0 {
            self.frames_processed += 1;
            self.step_ramp();
        }
        self.tap_sample(sample);
        self.channel = (self.channel + 1) % self.channels;
        if !self.enabled {
            return Some(sample);
        }
        let states = &mut self.states[channel];
        let mut out = sample * self.preamp;
        for (state, coefficients) in states.iter_mut().zip(&self.coefficients) {
            out = state.apply(coefficients, out);
        }
        Some(out)
    }
}

impl<S: Source<Item = f32>> Source for Equalized<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.input.current_span_len()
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
        // The filters' memory belongs to the previous point: it is zeroed.
        for states in &mut self.states {
            *states = [State::default(); BANDS];
        }
        self.channel = 0;
        self.frame_sum = 0.0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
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
    fn bands_above_nyquist_are_neutral() {
        assert_eq!(Coefficients::peaking(16_000.0, 6.0, 22_050.0), Coefficients::IDENTITY);
    }

    /// Generates pink-ish octave-balanced noise using summed octave-spaced sines with random-like phases.
    fn pink_ish(frames: usize, rate: f32) -> Vec<f32> {
        let mut out = vec![0.0f32; frames];
        for (n, sample) in out.iter_mut().enumerate() {
            let t = n as f32 / rate;
            let mut sum = 0.0f32;
            for (ix, &freq) in BAND_FREQUENCIES.iter().enumerate() {
                if freq < rate * 0.45 {
                    let phase = ix as f32 * 1.37;
                    sum += (2.0 * PI * freq * t + phase).sin() * 0.08;
                }
            }
            *sample = sum;
        }
        out
    }

    #[test]
    fn auto_eq_tames_bass_heavy_and_bright_signals_and_keeps_flat_gentle() {
        let rate = 44_100.0;
        let frames = (rate * 5.2) as usize;

        // 1. Flat / octave-balanced signal -> gentle corrections well within [-6, +6].
        let flat = pink_ish(frames, rate);
        let mut flat_analyzer = AutoEqAnalyzer::new(rate);
        for s in &flat {
            flat_analyzer.push_frame(*s);
        }
        assert!(flat_analyzer.is_finished());
        let flat_gains = flat_analyzer.finish();
        assert!(flat_gains.iter().all(|g| g.is_finite() && g.abs() <= 2.5), "{flat_gains:?}");

        // 2. Bass-heavy signal -> cuts low bands, lifts upper bands, strictly within ±6 dB.
        let mut bass_heavy = flat.clone();
        for (n, s) in bass_heavy.iter_mut().enumerate() {
            let t = n as f32 / rate;
            *s += (2.0 * PI * 62.0 * t).sin() * 0.65 + (2.0 * PI * 125.0 * t).sin() * 0.45;
        }
        let mut bass_analyzer = AutoEqAnalyzer::new(rate);
        for s in &bass_heavy {
            bass_analyzer.push_frame(*s);
        }
        let bass_gains = bass_analyzer.finish();
        assert!(bass_gains[1] < -1.5, "62 Hz should be cut: {bass_gains:?}");
        assert!(bass_gains[2] < -1.0, "125 Hz should be cut: {bass_gains:?}");
        assert!(bass_gains.iter().all(|g| g.is_finite() && g.abs() <= AUTO_EQ_MAX_GAIN_DB));

        // 3. Bright / treble-heavy signal -> cuts high bands, strictly within ±6 dB.
        let mut bright = flat;
        for (n, s) in bright.iter_mut().enumerate() {
            let t = n as f32 / rate;
            *s += (2.0 * PI * 4000.0 * t).sin() * 0.55 + (2.0 * PI * 8000.0 * t).sin() * 0.65;
        }
        let mut bright_analyzer = AutoEqAnalyzer::new(rate);
        for s in &bright {
            bright_analyzer.push_frame(*s);
        }
        let bright_gains = bright_analyzer.finish();
        assert!(bright_gains[7] < -1.5, "4 kHz should be cut: {bright_gains:?}");
        assert!(bright_gains[8] < -1.5, "8 kHz should be cut: {bright_gains:?}");
        assert!(bright_gains.iter().all(|g| g.is_finite() && g.abs() <= AUTO_EQ_MAX_GAIN_DB));
    }

    #[test]
    fn auto_eq_clamps_strictly_and_handles_non_finite_or_extreme_spectra() {
        let extreme = [
            Some(40.0),
            Some(-80.0),
            Some(f32::NAN),
            Some(-10.0),
            Some(-10.0),
            Some(-10.0),
            Some(-10.0),
            Some(-10.0),
            Some(-10.0),
            None,
        ];
        let gains = compute_auto_eq_gains(&extreme);
        for g in gains {
            assert!(g.is_finite() && (-AUTO_EQ_MAX_GAIN_DB..=AUTO_EQ_MAX_GAIN_DB).contains(&g), "{g}");
        }
        let clamped =
            clamp_auto_gains([12.0, -12.0, f32::INFINITY, f32::NEG_INFINITY, 0.0, 1.0, -2.0, 7.0, -7.0, 6.0]);
        assert_eq!(clamped[0], 6.0);
        assert_eq!(clamped[1], -6.0);
        assert_eq!(clamped[2], 0.0);
        assert_eq!(clamped[3], 0.0);
    }

    #[test]
    fn auto_eq_ramps_smoothly_without_clicks_and_preserves_manual_gains() {
        let manual = [5.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -3.0, -4.0];
        let control = EqControl::new(Settings { enabled: true, auto_eq: true, gains: manual });
        let track_id = Uuid::from_u128(777);
        control.start_track(track_id, None);

        // 5.5 seconds of bright tone + pink bed at 44.1 kHz.
        let frames = (44_100.0 * 5.6) as usize;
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
    fn auto_eq_does_not_publish_a_curve_from_silence_or_a_near_silent_intro() {
        let rate = 44_100.0;
        let window = (rate * 12.0) as usize + 10;

        // Fully silent: the window ends at the cap, nothing is published.
        let mut silent = AutoEqAnalyzer::new(rate);
        let completed = (0..window).any(|_| silent.push_frame(0.0));
        assert!(!completed, "a silent window must not complete with a curve");
        assert!(silent.is_finished());
        assert!(!silent.has_enough_audio());

        // A few hundred loud frames, then silence until the cap: still too little audio.
        let mut brief = AutoEqAnalyzer::new(rate);
        let completed = (0..window).any(|n| brief.push_frame(if n < 512 { 0.5 } else { 0.0 }));
        assert!(!completed);
        assert!(brief.is_finished());

        // Enough audio at the cap still publishes.
        let mut quiet_then_music = AutoEqAnalyzer::new(rate);
        let completed = (0..window).any(|n| {
            quiet_then_music.push_frame(if n < (rate * 11.0) as usize {
                0.0
            } else {
                (n as f32 * 0.05).sin() * 0.4
            })
        });
        assert!(completed);

        // Through the filter: the cache stays empty and the analysis is not retried per sample.
        let control = EqControl::new(Settings { enabled: true, auto_eq: true, gains: [0.0; BANDS] });
        let track_id = Uuid::from_u128(4242);
        control.start_track(track_id, None);
        let samples = vec![0.0f32; window];
        let out: Vec<f32> =
            Equalized::with_track(Samples(samples.into_iter()), Arc::clone(&control), Some(track_id), false)
                .collect();
        assert_eq!(out.len(), window);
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
