//! What is being heard, for the interface to move to: real samples, never an invented loop.
//!
//! The sound card's callback feeds [`Meter`], which splits the sound into low, middle and high and says how strong
//! each is against its own loudest of the last seconds; [`levels`] reads them from any thread. The callback side
//! allocates nothing and takes no lock.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

static LEVELS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
/// When the last buffer was measured, in ms since [`epoch`] plus one; 0 is never.
static FED: AtomicU64 = AtomicU64::new(0);

/// Older than this, the meter is not what is being heard (another device plays, or a clip's own sound).
const STALE_MS: u64 = 400;
/// Below this a band is silence.
const FLOOR: f32 = 1e-4;
/// The corners between low and middle, and middle and high, in Hz.
const CORNERS: [f32; 2] = [180.0, 2200.0];
/// How fast a level falls, and how fast the loudest is forgotten, in seconds.
const FALL: f32 = 0.16;
const FORGET: f32 = 4.0;

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

fn now_ms() -> u64 {
    u64::try_from(epoch().elapsed().as_millis()).unwrap_or(u64::MAX - 1) + 1
}

/// Low, middle and high, 0 to 1 each; `None` when nothing is being measured.
pub fn levels() -> Option<[f32; 3]> {
    let fed = FED.load(Ordering::Relaxed);
    (fed != 0 && now_ms().saturating_sub(fed) < STALE_MS)
        .then(|| [0, 1, 2].map(|ix| f32::from_bits(LEVELS[ix].load(Ordering::Relaxed))))
}

/// The follower of one output stream.
pub(super) struct Meter {
    channels: usize,
    rate: f32,
    /// The filters' steps per frame and their states.
    k: [f32; 2],
    pass: [f32; 2],
    frame: f32,
    filled: usize,
    sums: [f32; 3],
    frames: usize,
    loudest: [f32; 3],
    shown: [f32; 3],
}

impl Meter {
    pub(super) fn new(channels: usize, rate: u32) -> Self {
        let _ = epoch();
        let rate = rate.max(1) as f32;
        Self {
            channels: channels.max(1),
            rate,
            k: CORNERS.map(|hz| 1.0 - (-std::f32::consts::TAU * hz / rate).exp()),
            pass: [0.0; 2],
            frame: 0.0,
            filled: 0,
            sums: [0.0; 3],
            frames: 0,
            loudest: [0.0; 3],
            shown: [0.0; 3],
        }
    }

    /// One interleaved sample.
    #[inline]
    pub(super) fn feed(&mut self, sample: f32) {
        self.frame += sample;
        self.filled += 1;
        if self.filled < self.channels {
            return;
        }
        let mono = self.frame / self.channels as f32;
        (self.frame, self.filled) = (0.0, 0);
        self.pass[0] += self.k[0] * (mono - self.pass[0]);
        self.pass[1] += self.k[1] * (mono - self.pass[1]);
        let bands = [self.pass[0], self.pass[1] - self.pass[0], mono - self.pass[1]];
        for (sum, band) in self.sums.iter_mut().zip(bands) {
            *sum += band * band;
        }
        self.frames += 1;
    }

    /// The buffer is over: publishes the levels.
    pub(super) fn publish(&mut self) {
        for (slot, level) in LEVELS.iter().zip(self.close()) {
            slot.store(level.to_bits(), Ordering::Relaxed);
        }
        FED.store(now_ms(), Ordering::Relaxed);
    }

    fn close(&mut self) -> [f32; 3] {
        if self.frames == 0 {
            return self.shown;
        }
        let frames = self.frames as f32;
        let seconds = frames / self.rate;
        let (fall, forget) = ((-seconds / FALL).exp(), (-seconds / FORGET).exp());
        for ix in 0..3 {
            let strength = (self.sums[ix] / frames).sqrt();
            let level = if strength < FLOOR {
                0.0
            } else {
                self.loudest[ix] = strength.max(self.loudest[ix] * forget);
                strength / self.loudest[ix]
            };
            self.shown[ix] = level.max(self.shown[ix] * fall);
            if self.shown[ix] < 1e-3 {
                self.shown[ix] = 0.0;
            }
        }
        if self.pass.iter().all(|pass| pass.abs() < FLOOR) {
            // Filters left to decay reach denormal numbers, slow to compute, for the whole pause.
            self.pass = [0.0; 2];
        }
        (self.sums, self.frames) = ([0.0; 3], 0);
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 50 ms of a stereo tone.
    fn tone(meter: &mut Meter, hz: f32, gain: f32) -> [f32; 3] {
        for n in 0..2400 {
            let s = (std::f32::consts::TAU * hz * n as f32 / 48_000.0).sin() * gain;
            meter.feed(s);
            meter.feed(s);
        }
        meter.close()
    }

    #[test]
    fn a_quiet_passage_sits_under_the_loudest_and_silence_falls_to_nothing() {
        let mut meter = Meter::new(2, 48_000);
        assert_eq!(tone(&mut meter, 60.0, 0.0), [0.0; 3]);
        assert!(tone(&mut meter, 60.0, 0.6)[0] > 0.99);
        let mut low = 1.0;
        for _ in 0..12 {
            low = tone(&mut meter, 60.0, 0.12)[0];
        }
        assert!((0.1..0.5).contains(&low), "{low}");
        for _ in 0..40 {
            tone(&mut meter, 60.0, 0.0);
        }
        assert_eq!(tone(&mut meter, 60.0, 0.0), [0.0; 3]);
    }

    #[test]
    fn each_band_hears_its_own_range() {
        let mut meter = Meter::new(2, 48_000);
        for hz in [60.0, 800.0, 9000.0] {
            for _ in 0..4 {
                tone(&mut meter, hz, 0.5);
            }
        }
        for _ in 0..20 {
            tone(&mut meter, 60.0, 0.5);
        }
        let [low, mid, high] = tone(&mut meter, 60.0, 0.5);
        assert!(low > 0.9 && mid < 0.6 && high < 0.2, "{low} {mid} {high}");
    }

    #[test]
    fn the_volume_does_not_change_the_levels() {
        let run = |volume: f32| {
            let mut meter = Meter::new(2, 48_000);
            for _ in 0..10 {
                tone(&mut meter, 60.0, 0.5 * volume);
            }
            for _ in 0..10 {
                tone(&mut meter, 60.0, 0.2 * volume);
            }
            meter.shown[0]
        };
        assert!((run(1.0) - run(0.1)).abs() < 0.02);
    }
}
