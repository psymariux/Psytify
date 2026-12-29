//! The opening animation's timelines (D-025). One signature sequence around the Kaki mark, in two timings: the
//! desktop's (a large window, a wordmark, the mark gliding to the title bar) and the phone's (a tall screen, the
//! mark gliding to the top bar, shorter, starting from the whole mark of the system splash). Plain milliseconds: each frontend draws its own
//! version; neither waits for the network, and both start the hand-off as soon as the core has published.
//!
//! Draw phase: three layers of the mark appear in turn (the headphones, the fruit, its crown); the wordmark
//! follows on the desktop. Hold: nothing moves until `hold_ms` and, if the core has not published yet, until it
//! does, at most `wait_ms`. Hand-off: the mark glides to its place in the interface while the veil over the
//! interface lifts and the interface settles in; it lasts `handoff_ms`.

/// A stretch of time, `from` to `to` ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub from: u32,
    pub to: u32,
}

impl Span {
    const fn new(from: u32, to: u32) -> Self {
        Self { from, to }
    }

    pub const fn is_empty(self) -> bool {
        self.to <= self.from
    }

    pub const fn len(self) -> u32 {
        self.to.saturating_sub(self.from)
    }

    /// Linear progress of `t` through the span, 0 to 1 (1 for an empty span once `t` has reached it).
    pub fn progress(self, t: u32) -> f32 {
        if t >= self.to {
            1.0
        } else if t <= self.from {
            0.0
        } else {
            (t - self.from) as f32 / (self.to - self.from) as f32
        }
    }
}

/// One platform's timeline, from the start of the process's window (ms).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeline {
    pub name: &'static str,
    /// The headphone band draws in (the layer that carries the cups).
    pub band: Span,
    /// The fruit sweeps in (the middle layer; the field keeps the name of the mark before Kaki).
    pub fringe: Span,
    /// The crown lands on the fruit (the last layer; the field keeps the name of the mark before Kaki).
    pub eye: Span,
    /// The wordmark wipes in.
    pub word: Span,
    /// The earliest start of the hand-off.
    pub hold_ms: u32,
    /// The latest start of the hand-off while the core has said nothing.
    pub wait_ms: u32,
    /// The mark's glide, from its place on the splash to its place in the interface.
    pub glide: Span,
    /// The veil over the interface lifts and the interface settles in (from the start of the hand-off).
    pub veil: Span,
    /// A hand-off cut short by a click, a key or a tap.
    pub quick_ms: u32,
    /// Reduced motion: the whole mark shown at once, no travel, for at least `reduced_hold_ms`, then one fade.
    pub reduced_hold_ms: u32,
    pub reduced_wait_ms: u32,
    pub reduced_fade_ms: u32,
}

impl Timeline {
    /// The end of the hand-off, from its start.
    pub const fn handoff_ms(&self) -> u32 {
        let (glide, veil) = (self.glide.to, self.veil.to);
        if glide > veil { glide } else { veil }
    }

    /// The whole sequence when the core is already ready: the hold, then the hand-off.
    pub const fn total_ms(&self) -> u32 {
        self.hold_ms + self.handoff_ms()
    }

    /// The end of the draw phase.
    pub fn drawn_ms(&self) -> u32 {
        self.band.to.max(self.fringe.to).max(self.eye.to).max(self.word.to)
    }
}

/// Large windows: about 1.6 s.
pub const DESKTOP: Timeline = Timeline {
    name: "desktop",
    band: Span::new(160, 640),
    fringe: Span::new(340, 800),
    eye: Span::new(740, 980),
    word: Span::new(700, 1080),
    hold_ms: 1080,
    wait_ms: 2000,
    glide: Span::new(0, 500),
    veil: Span::new(80, 560),
    quick_ms: 200,
    reduced_hold_ms: 120,
    reduced_wait_ms: 600,
    reduced_fade_ms: 160,
};

/// Phones: about 1 s. The system splash already shows the whole mark on the near-black window, so the sequence
/// starts from it (no layers to draw): the mark lifts as the wordmark wipes in under it, then the hand-off.
pub const PHONE: Timeline = Timeline {
    name: "phone",
    band: Span::new(0, 0),
    fringe: Span::new(0, 0),
    eye: Span::new(0, 0),
    word: Span::new(80, 400),
    hold_ms: 520,
    wait_ms: 1400,
    glide: Span::new(0, 380),
    veil: Span::new(60, 400),
    quick_ms: 160,
    reduced_hold_ms: 120,
    reduced_wait_ms: 500,
    reduced_fade_ms: 160,
};

pub const ALL: [Timeline; 2] = [DESKTOP, PHONE];

#[cfg(test)]
#[allow(clippy::assertions_on_constants)] // the tokens are constants: these tests are their consistency checks
mod tests {
    use super::*;

    #[test]
    fn the_sequences_last_what_the_brief_asks() {
        assert!((1200..=1800).contains(&DESKTOP.total_ms()), "{}", DESKTOP.total_ms());
        assert!((900..=1300).contains(&PHONE.total_ms()), "{}", PHONE.total_ms());
    }

    #[test]
    fn the_drawing_is_over_before_the_hold_ends_and_the_layers_follow_one_another() {
        for t in ALL {
            assert!(t.drawn_ms() <= t.hold_ms, "{}", t.name);
            assert!(t.hold_ms <= t.wait_ms, "{}", t.name);
            assert!(!t.word.is_empty(), "{}", t.name);
        }
        assert!(DESKTOP.band.from <= DESKTOP.fringe.from && DESKTOP.fringe.from <= DESKTOP.eye.from);
        assert!(DESKTOP.band.to <= DESKTOP.fringe.to && DESKTOP.fringe.to <= DESKTOP.eye.to);
        assert!(!DESKTOP.band.is_empty() && !DESKTOP.fringe.is_empty() && !DESKTOP.eye.is_empty());
        // The phone starts from the whole mark (the system splash shows it): nothing to draw.
        assert!(PHONE.band.is_empty() && PHONE.fringe.is_empty() && PHONE.eye.is_empty());
    }

    #[test]
    fn reduced_motion_is_a_short_fade_and_a_skip_is_quicker_than_the_hand_off() {
        for t in ALL {
            assert!(t.reduced_fade_ms <= 200, "{}", t.name);
            assert!(t.reduced_hold_ms <= t.reduced_wait_ms, "{}", t.name);
            assert!(t.quick_ms < t.handoff_ms(), "{}", t.name);
        }
    }

    #[test]
    fn the_wordmark_is_still_coming_in_when_the_eye_closes() {
        // The desktop sequence overlaps, it does not queue.
        assert!(DESKTOP.word.from < DESKTOP.eye.to);
    }

    #[test]
    fn a_span_runs_from_nothing_to_all() {
        let s = Span::new(100, 300);
        assert_eq!(
            (s.progress(0), s.progress(100), s.progress(200), s.progress(300), s.progress(900)),
            (0.0, 0.0, 0.5, 1.0, 1.0)
        );
        assert_eq!(Span::new(0, 0).progress(0), 1.0);
        assert_eq!(s.len(), 200);
    }

    #[test]
    fn the_phone_is_quicker_than_the_desktop() {
        assert!(PHONE.total_ms() < DESKTOP.total_ms());
        assert!(PHONE.wait_ms < DESKTOP.wait_ms);
    }
}
