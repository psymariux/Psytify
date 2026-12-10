//! Timing tokens (design constitution, section 6). Precise, smooth, responsive, controlled, never playful.
//! Each token is a documented range with one default inside it, so a screen can tune within the range
//! without inventing a new duration.

use core::ops::RangeInclusive;

/// A named duration: a range in milliseconds and the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    pub name: &'static str,
    pub min_ms: u32,
    pub max_ms: u32,
    pub default_ms: u32,
}

impl Timing {
    const fn new(name: &'static str, min_ms: u32, max_ms: u32, default_ms: u32) -> Self {
        Self { name, min_ms, max_ms, default_ms }
    }

    pub const fn range(self) -> RangeInclusive<u32> {
        self.min_ms..=self.max_ms
    }

    /// The duration to use: zero when the user asked for reduced motion (the state still changes, without
    /// travelling), otherwise `ms` clamped into the token's range.
    pub fn resolve(self, ms: u32, reduced_motion: bool) -> u32 {
        if reduced_motion { 0 } else { ms.clamp(self.min_ms, self.max_ms) }
    }

    /// The default duration, honouring reduced motion.
    pub fn default_for(self, reduced_motion: bool) -> u32 {
        self.resolve(self.default_ms, reduced_motion)
    }
}

pub const MICRO: Timing = Timing::new("micro", 100, 140, 120);
pub const HOVER: Timing = Timing::new("hover", 140, 180, 160);
pub const COMPONENT: Timing = Timing::new("component", 180, 240, 210);
pub const PANEL: Timing = Timing::new("panel", 240, 320, 280);
pub const PAGE: Timing = Timing::new("page", 280, 380, 330);
pub const ARTWORK: Timing = Timing::new("artwork", 350, 500, 420);

/// How far a Balanced page section rises when it enters, dp (Quiet pages fade only).
pub const ENTER_RISE: f32 = 6.0;
/// Delay between two staggered sections, ms.
pub const STAGGER_MS: u32 = 40;
/// The one easing curve, `FAST_OUT_SLOW_IN` as a cubic bezier `(x1, y1, x2, y2)`. No springs, no bounce.
pub const FAST_OUT_SLOW_IN: [f32; 4] = [0.4, 0.0, 0.2, 1.0];

pub const ALL: [Timing; 6] = [MICRO, HOVER, COMPONENT, PANEL, PAGE, ARTWORK];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_sit_inside_their_range_and_tokens_grow() {
        for t in ALL {
            assert!(t.range().contains(&t.default_ms), "{}", t.name);
        }
        for pair in ALL.windows(2) {
            assert!(pair[0].default_ms < pair[1].default_ms, "{} < {}", pair[0].name, pair[1].name);
        }
    }

    #[test]
    fn reduced_motion_removes_travel_and_values_are_clamped() {
        assert_eq!(PAGE.default_for(true), 0);
        assert_eq!(PAGE.default_for(false), 330);
        assert_eq!(MICRO.resolve(900, false), 140);
        assert_eq!(MICRO.resolve(1, false), 100);
    }
}
