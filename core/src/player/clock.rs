//! The playback clock: the point where the track was at a given instant and whether it is
//! running. The core re-anchors it at each transition (start, pause, seek, end) and when its
//! tick senses that the real position has drifted more than [`DRIFT`]; between one anchor and
//! the next the position is not published: each frontend computes it itself with [`Clock::at`], as the
//! progress bar and the synced lyrics do at each Tick.

use std::time::{Duration, Instant};

/// How far the real position may drift from the computed one before the core re-anchors
/// the clock and publishes it.
pub const DRIFT: Duration = Duration::from_millis(250);

/// Where the track was at `at`, and whether it has been running since then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub position: Duration,
    pub at: Instant,
    pub playing: bool,
}

impl Clock {
    /// A clock stopped at `position`.
    pub fn paused(position: Duration, at: Instant) -> Self {
        Self { position, at, playing: false }
    }

    /// A clock running from `position` starting at `at`.
    pub fn running(position: Duration, at: Instant) -> Self {
        Self { position, at, playing: true }
    }

    /// The position at `now`: the anchored one, plus the time passed if it is running.
    pub fn at(&self, now: Instant) -> Duration {
        if self.playing {
            self.position.saturating_add(now.saturating_duration_since(self.at))
        } else {
            self.position
        }
    }

    /// `true` if the real position `real` is beyond [`DRIFT`] from the one computed at `now`.
    pub fn drifted(&self, real: Duration, now: Instant) -> bool {
        real.abs_diff(self.at(now)) > DRIFT
    }
}

/// The most the shown position may run faster or slower than real time to close a small error.
const SLEW: f64 = 0.5;
/// How fast an error is closed: the rate changes by one `SLEW` for each `SLEW_SPAN` of error.
const SLEW_SPAN: f64 = 0.5;
/// A gap between two frames longer than this (the window was hidden or the app stalled) is not slewed over.
pub const SMOOTH_MAX_FRAME: Duration = Duration::from_millis(250);
/// An error larger than this is a seek, a new track or a lost clock: the position snaps, it never slides.
pub const SMOOTH_SNAP: Duration = Duration::from_millis(750);

/// The position to draw on this frame (the progress line, its times and its wave): `shown` is what the last frame
/// drew, `target` is [`Clock::at`] for this frame and `frame` the time between the two draws.
///
/// The core re-anchors the clock when the audio drifts from it (see [`DRIFT`]); drawing `target` as it comes would
/// make the line jump by the drift at that moment. So a small error is closed by running a little faster or slower
/// than real time (at most `SLEW` either way, so the line never stands still or runs back) and a big one
/// (`SMOOTH_SNAP`) or a paused clock lands at once. Pure, so every frontend draws the same thing.
#[must_use]
pub fn smooth_position(shown: Duration, target: Duration, frame: Duration, playing: bool) -> Duration {
    if !playing || frame > SMOOTH_MAX_FRAME || shown.abs_diff(target) > SMOOTH_SNAP {
        return target;
    }
    // Where the line would be after a frame at real time, against where the clock is: the error to close.
    let error = target.as_secs_f64() - (shown.as_secs_f64() + frame.as_secs_f64());
    let rate = 1.0 + (error / SLEW_SPAN).clamp(-SLEW, SLEW);
    let next = shown.as_secs_f64() + frame.as_secs_f64() * rate;
    // Never past the target: a catch-up ends on it, and a slow-down on it as well.
    let next = if error >= 0.0 { next.min(target.as_secs_f64()) } else { next.max(target.as_secs_f64()) };
    Duration::from_secs_f64(next.max(0.0))
}

impl Default for Clock {
    /// Stopped at the start. The instant does not count until the clock runs.
    fn default() -> Self {
        Self::paused(Duration::ZERO, Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_clock_advances_and_a_paused_one_does_not() {
        let start = Instant::now();
        let running = Clock::running(Duration::from_secs(10), start);
        assert_eq!(running.at(start + Duration::from_secs(3)), Duration::from_secs(13));
        let paused = Clock::paused(Duration::from_secs(10), start);
        assert_eq!(paused.at(start + Duration::from_secs(3)), Duration::from_secs(10));
    }

    #[test]
    fn an_instant_before_the_anchor_never_runs_backwards() {
        let start = Instant::now();
        let clock = Clock::running(Duration::from_secs(10), start + Duration::from_secs(5));
        assert_eq!(clock.at(start), Duration::from_secs(10));
    }

    #[test]
    fn drift_is_measured_against_the_extrapolated_position() {
        let start = Instant::now();
        let clock = Clock::running(Duration::ZERO, start);
        let later = start + Duration::from_secs(2);
        assert!(!clock.drifted(Duration::from_millis(2_200), later), "220 ms: still fine");
        assert!(clock.drifted(Duration::from_millis(2_300), later), "300 ms: re-anchor");
        assert!(clock.drifted(Duration::from_millis(1_700), later), "late as well as early");
    }

    /// Runs `frames` frames of 16 ms from `shown` against a target that moves at real time from `target`.
    fn run(mut shown: Duration, mut target: Duration, frames: u32) -> (Duration, Duration, Vec<Duration>) {
        let frame = Duration::from_millis(16);
        let mut seen = Vec::new();
        for _ in 0..frames {
            target += frame;
            shown = smooth_position(shown, target, frame, true);
            seen.push(shown);
        }
        (shown, target, seen)
    }

    #[test]
    fn a_position_that_is_on_time_just_follows_real_time() {
        let (shown, target, _) = run(Duration::from_secs(10), Duration::from_secs(10), 120);
        assert_eq!(shown, target);
    }

    #[test]
    fn a_small_drift_is_absorbed_without_a_jump_or_a_step_back() {
        // The core re-anchored 300 ms ahead of what was drawn: the line catches up over a second or so.
        let (shown, target, seen) = run(Duration::from_secs(10), Duration::from_millis(10_300), 200);
        let mut last = Duration::from_secs(10);
        for (n, position) in seen.iter().enumerate() {
            let step = *position - last;
            assert!(
                step >= Duration::from_millis(16) / 2,
                "frame {n}: never slower than half speed: {step:?}"
            );
            assert!(step <= Duration::from_millis(16) * 3 / 2, "frame {n}: never faster than 1.5x: {step:?}");
            last = *position;
        }
        assert!(target - shown < Duration::from_millis(10), "caught up: {shown:?} against {target:?}");
        // And behind: the core re-anchored 300 ms behind what was drawn. The line never goes back.
        let (shown, target, seen) = run(Duration::from_millis(10_300), Duration::from_secs(10), 200);
        assert!(seen.windows(2).all(|pair| pair[1] > pair[0]), "monotonic");
        assert!(shown - target < Duration::from_millis(10), "settled: {shown:?} against {target:?}");
    }

    #[test]
    fn a_seek_a_pause_or_a_stall_land_at_once() {
        let frame = Duration::from_millis(16);
        let (from, to) = (Duration::from_secs(10), Duration::from_secs(95));
        assert_eq!(smooth_position(from, to, frame, true), to, "a seek");
        assert_eq!(smooth_position(to, from, frame, true), from, "a seek back");
        assert_eq!(
            smooth_position(from, from + Duration::from_millis(200), frame, false),
            from + Duration::from_millis(200),
            "paused"
        );
        assert_eq!(
            smooth_position(from, from + Duration::from_millis(100), Duration::from_secs(3), true),
            from + Duration::from_millis(100),
            "a long gap"
        );
    }
}
