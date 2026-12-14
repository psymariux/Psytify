//! The output gain of a track: its headroom and short ramps on pause, resume and stop; and the
//! position of what has been played.
//!
//! rodio pauses and stops by cutting the signal on the next sample: a cut mid-waveform is a click.
//! Here the gain moves to its target in [`FADE`]; paused at zero gain the source hands out silence
//! without reading the track, and stopping ends it once silent. rodio's own position would keep
//! counting that silence, so the position comes from the frames actually read.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, SampleRate, Source};

/// Gain of every track: -1.5 dB. Rebuilding the waveform between the samples (our rate converter, or
/// the DAC's own filter at the card's rate) brings back peaks that a loud master clipped away: +1.29
/// dBFS on a -4.8 LUFS master, 2,392 samples over full scale in 10 s, which the card clips. -1 dB still
/// left 14 over, -1.5 dB none. A gain adds no distortion, unlike a soft clip above -0.5 dBFS, which on
/// the same master changed 0.87% of the samples.
pub const HEADROOM: f32 = 0.841_395;

/// Length of a fade: short enough to feel immediate, long enough not to click.
pub const FADE: Duration = Duration::from_millis(8);
/// Music volume multiplier while the DJ voice channel is speaking (~22%).
pub const DUCK_TARGET: f32 = 0.22;
/// Duration of the smooth duck / restore ramp.
pub const DUCK_FADE: Duration = Duration::from_millis(160);

const PLAYING: u8 = 0;
const PAUSED: u8 = 1;
const STOPPING: u8 = 2;

/// Shared between the output (which asks) and the audio thread (which ramps).
#[derive(Debug)]
pub struct FadeControl {
    target: AtomicU8,
    /// Position of the last frame read, in nanoseconds.
    position: AtomicU64,
    /// Whether the DJ voice channel is currently speaking (ducks music to [`DUCK_TARGET`]).
    ducked: Arc<AtomicBool>,
    /// Current duck multiplier as `f32::to_bits`, updated on each audio frame.
    duck_gain_bits: AtomicU32,
}

impl Default for FadeControl {
    fn default() -> Self {
        Self::with_duck(Arc::new(AtomicBool::new(false)))
    }
}

impl FadeControl {
    pub fn with_duck(ducked: Arc<AtomicBool>) -> Self {
        let initial = if ducked.load(Ordering::Acquire) { DUCK_TARGET } else { 1.0 };
        Self {
            target: AtomicU8::new(PLAYING),
            position: AtomicU64::new(0),
            ducked,
            duck_gain_bits: AtomicU32::new(initial.to_bits()),
        }
    }

    pub fn duck_factor(&self) -> f32 {
        f32::from_bits(self.duck_gain_bits.load(Ordering::Relaxed))
    }
    pub fn pause(&self) {
        self.target.store(PAUSED, Ordering::Release);
    }

    pub fn resume(&self) {
        self.target.store(PLAYING, Ordering::Release);
    }

    /// Fades out and then ends the source.
    pub fn stop(&self) {
        self.target.store(STOPPING, Ordering::Release);
    }

    pub fn position(&self) -> Duration {
        Duration::from_nanos(self.position.load(Ordering::Acquire))
    }
}

pub struct Faded<S> {
    input: S,
    control: Arc<FadeControl>,
    channels: u16,
    rate: u64,
    gain: f32,
    step: f32,
    duck_gain: f32,
    duck_step: f32,
    /// Channel of the next sample, and whether the current frame is silence not read from the input.
    channel: u16,
    silent: bool,
    /// Where the last seek landed, and the frames read since.
    base: Duration,
    frames: u64,
}

impl<S: Source<Item = f32>> Faded<S> {
    pub fn new(input: S, control: Arc<FadeControl>) -> Self {
        let channels = input.channels().get();
        let rate = u64::from(input.sample_rate().get());
        let step = 1.0 / (FADE.as_secs_f32() * rate as f32).max(1.0);
        let duck_step = (1.0 - DUCK_TARGET) / (DUCK_FADE.as_secs_f32() * rate as f32).max(1.0);
        let duck_gain = if control.ducked.load(Ordering::Acquire) { DUCK_TARGET } else { 1.0 };
        control.position.store(0, Ordering::Release);
        control.duck_gain_bits.store(duck_gain.to_bits(), Ordering::Relaxed);
        Self {
            input,
            control,
            channels,
            rate,
            gain: 1.0,
            step,
            duck_gain,
            duck_step,
            channel: 0,
            silent: false,
            base: Duration::ZERO,
            frames: 0,
        }
    }

    fn publish(&self) {
        let nanos = self.base.as_nanos() as u64 + self.frames * 1_000_000_000 / self.rate.max(1);
        self.control.position.store(nanos, Ordering::Release);
    }
}

impl<S: Source<Item = f32>> Iterator for Faded<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.channel == 0 {
            let target = self.control.target.load(Ordering::Acquire);
            self.gain = if target == PLAYING {
                (self.gain + self.step).min(1.0)
            } else {
                (self.gain - self.step).max(0.0)
            };
            self.silent = self.gain == 0.0 && target != PLAYING;
            if self.silent && target == STOPPING {
                return None;
            }
            if !self.silent {
                self.frames += 1;
                self.publish();
            }
            let want_duck = self.control.ducked.load(Ordering::Acquire);
            self.duck_gain = if want_duck {
                (self.duck_gain - self.duck_step).max(DUCK_TARGET)
            } else {
                (self.duck_gain + self.duck_step).min(1.0)
            };
            self.control.duck_gain_bits.store(self.duck_gain.to_bits(), Ordering::Relaxed);
        }
        self.channel = (self.channel + 1) % self.channels.max(1);
        if self.silent {
            return Some(0.0);
        }
        Some(self.input.next()? * self.gain * self.duck_gain * HEADROOM)
    }
}

impl<S: Source<Item = f32>> Source for Faded<S> {
    fn current_span_len(&self) -> Option<usize> {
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
        self.base = pos;
        self.frames = 0;
        self.channel = 0;
        self.publish();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A constant 0.5 on two channels at 48 kHz, `frames` long.
    struct Level {
        left: usize,
    }

    impl Iterator for Level {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            (self.left > 0).then(|| {
                self.left -= 1;
                0.5
            })
        }
    }

    impl Source for Level {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> ChannelCount {
            ChannelCount::new(2).unwrap()
        }
        fn sample_rate(&self) -> SampleRate {
            SampleRate::new(48_000).unwrap()
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
        fn try_seek(&mut self, _: Duration) -> Result<(), SeekError> {
            Ok(())
        }
    }

    /// Largest change between two samples of the same channel.
    fn largest_step(samples: &[f32]) -> f32 {
        samples.windows(3).map(|w| (w[2] - w[0]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn pausing_and_resuming_ramp_instead_of_cutting() {
        let control = Arc::new(FadeControl::default());
        let mut faded = Faded::new(Level { left: 2 * 48_000 }, Arc::clone(&control));
        let mut out: Vec<f32> = faded.by_ref().take(2 * 4800).collect();
        control.pause();
        out.extend(faded.by_ref().take(2 * 4800));
        assert_eq!(out.last(), Some(&0.0), "paused, silent");
        control.resume();
        out.extend(faded.by_ref().take(2 * 4800));
        assert_eq!(out.last(), Some(&(0.5 * HEADROOM)), "playing again at full level, less the headroom");
        // A cut would be a step of 0.5; an 8 ms ramp moves 0.5 / 384 per frame.
        assert!(largest_step(&out) < 0.002, "step {}", largest_step(&out));
    }

    #[test]
    fn a_paused_source_does_not_read_the_track_nor_move_the_position() {
        let control = Arc::new(FadeControl::default());
        let mut faded = Faded::new(Level { left: 2 * 48_000 }, Arc::clone(&control));
        faded.by_ref().take(2 * 4800).for_each(drop);
        control.pause();
        faded.by_ref().take(2 * 48_000).for_each(drop);
        // 100 ms played, plus the 8 ms of the fade.
        let at = control.position();
        assert!(at >= Duration::from_millis(100) && at <= Duration::from_millis(110), "{at:?}");
        control.resume();
        // What the fade-out read (384 frames, give or take one) is gone; the rest is still there.
        let rest = faded.count() / 2;
        assert!((48_000 - 4800 - 386..=48_000 - 4800 - 382).contains(&rest), "{rest} frames left");
    }

    #[test]
    fn stopping_fades_out_then_ends() {
        let control = Arc::new(FadeControl::default());
        let mut faded = Faded::new(Level { left: 2 * 48_000 }, Arc::clone(&control));
        faded.by_ref().take(2 * 480).for_each(drop);
        control.stop();
        let tail: Vec<f32> = faded.collect();
        assert!(tail.len() <= 2 * 400, "ends within the fade, {} samples", tail.len());
        assert!(largest_step(&tail) < 0.002);
    }

    #[test]
    fn seeking_moves_the_position() {
        let control = Arc::new(FadeControl::default());
        let mut faded = Faded::new(Level { left: 2 * 48_000 }, Arc::clone(&control));
        faded.try_seek(Duration::from_secs(30)).unwrap();
        faded.by_ref().take(2 * 4800).for_each(drop);
        assert_eq!(control.position(), Duration::from_millis(30_100));
    }
}
