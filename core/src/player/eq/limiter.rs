//! Look-ahead peak limiter after the filters: the gain comes down before the peak arrives and returns slowly,
//! the same for every channel, so a boost never clips and the stereo image stays still.
//!
//! The gain of a frame is the average, over the look-ahead, of an envelope that is never above the smallest
//! gain any frame of that window needs: the average therefore is never above what the frame itself needs.

use std::collections::VecDeque;

/// How far ahead the peaks are seen, in seconds.
const LOOKAHEAD_SECS: f64 = 0.005;
/// Time constant of the gain's return, in seconds.
const RELEASE_SECS: f64 = 0.12;

#[derive(Debug)]
pub(super) struct Limiter {
    channels: usize,
    lookahead: usize,
    release: f64,
    /// Frames not yet given out, interleaved.
    audio: VecDeque<f32>,
    /// Sliding minimum of the gain needed: (frame number, gain), gains increasing.
    needed: VecDeque<(u64, f64)>,
    envelope: VecDeque<f64>,
    envelope_sum: f64,
    gain: f64,
    seen: u64,
}

impl Limiter {
    pub fn new(channels: usize, sample_rate: f64) -> Self {
        let lookahead = (sample_rate * LOOKAHEAD_SECS).round().clamp(1.0, 4_000.0) as usize;
        Self {
            channels,
            lookahead,
            release: 1.0 - (-1.0 / (sample_rate * RELEASE_SECS)).exp(),
            audio: VecDeque::with_capacity((lookahead + 2) * channels),
            needed: VecDeque::with_capacity(lookahead + 2),
            envelope: VecDeque::with_capacity(lookahead + 2),
            envelope_sum: 0.0,
            gain: 1.0,
            seen: 0,
        }
    }

    /// Takes a frame and the gain it needs to stay under the ceiling; writes into `out` the frame that came
    /// `lookahead` before, once there is one.
    pub fn push(&mut self, frame: &[f32], need: f64, out: &mut Vec<f32>) {
        self.audio.extend(frame);
        self.advance(need, out);
    }

    /// After the last frame: gives out what is still waiting. `false` when nothing is left.
    pub fn flush(&mut self, out: &mut Vec<f32>) -> bool {
        while !self.audio.is_empty() {
            self.advance(1.0, out);
            if !out.is_empty() {
                return true;
            }
        }
        false
    }

    /// Forgets the frames waiting: they belong to the point before a seek.
    pub fn clear(&mut self) {
        self.audio.clear();
        self.needed.clear();
        self.envelope.clear();
        self.envelope_sum = 0.0;
        self.gain = 1.0;
        self.seen = 0;
    }

    fn advance(&mut self, need: f64, out: &mut Vec<f32>) {
        let now = self.seen;
        self.seen += 1;
        while self.needed.back().is_some_and(|&(_, gain)| gain >= need) {
            self.needed.pop_back();
        }
        self.needed.push_back((now, need));
        while self.needed.front().is_some_and(|&(at, _)| at + (self.lookahead as u64) < now) {
            self.needed.pop_front();
        }
        let floor = self.needed.front().map_or(1.0, |&(_, gain)| gain);
        self.gain = if floor < self.gain { floor } else { self.gain + (floor - self.gain) * self.release };
        self.envelope.push_back(self.gain);
        self.envelope_sum += self.gain;
        if self.envelope.len() > self.lookahead + 1
            && let Some(old) = self.envelope.pop_front()
        {
            self.envelope_sum -= old;
        }
        if now >= self.lookahead as u64 && self.audio.len() >= self.channels {
            let gain = (self.envelope_sum / self.envelope.len() as f64).min(1.0) as f32;
            out.extend(self.audio.drain(..self.channels).map(|s| s * gain));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(input: &[f32], ceiling: f32) -> Vec<f32> {
        let mut limiter = Limiter::new(1, 44_100.0);
        let mut all = Vec::new();
        let mut out = Vec::new();
        for s in input {
            let need = if s.abs() > ceiling { f64::from(ceiling / s.abs()) } else { 1.0 };
            limiter.push(&[*s], need, &mut out);
            all.append(&mut out);
        }
        while limiter.flush(&mut out) {
            all.append(&mut out);
        }
        all
    }

    #[test]
    fn what_fits_passes_untouched_and_whole() {
        let input: Vec<f32> = (0..1000).map(|n| (n as f32 * 0.01).sin() * 0.5).collect();
        assert_eq!(run(&input, 1.0), input);
        assert_eq!(run(&input[..10], 1.0), input[..10], "shorter than the look-ahead");
    }

    #[test]
    fn a_peak_is_held_under_the_ceiling_without_a_step() {
        let mut input = vec![0.5f32; 4000];
        input[2000] = 2.0;
        let out = run(&input, 1.0);
        assert_eq!(out.len(), input.len());
        assert!(out.iter().all(|s| s.abs() <= 1.0001), "{}", out[2000]);
        // The gain glides down before the peak instead of jumping there.
        let largest_step = out[..2000].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(largest_step < 0.01, "{largest_step}");
        assert_eq!(out[100], 0.5, "far from the peak nothing changes");
    }
}
