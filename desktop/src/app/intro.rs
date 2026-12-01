//! The opening animation of the real app (not the gallery, not the fixtures): about 1.1 seconds on the black canvas.
//!
//! 1. Nastro comes in through an ordered-dither dissolve (four frames of 80 ms, like the stage's cover), rising
//!    from 4 AP below;
//! 2. the wordmark is typed one pixel letter at a time (55 ms each) behind a block caret;
//! 3. it holds until at least `HOLD_MS`, and longer (at most `WAIT_MS`) while the core has not published its first
//!    snapshot: the core starts in parallel and is never waited for by anything else;
//! 4. the shell dissolves in (four dither frames of 55 ms) while the sidebar slides in from the left 4 to 0 AP
//!    and the Home enters staggered, like a page.
//!
//! Any click or key skips it. Reduced motion: no intro at all, the window opens on the shell (a cut). The
//! timeline is a pure function of the elapsed time; the view asks for a frame only at each boundary
//! (`next_change_ms`), so a hold costs no frames.

use std::time::Instant;

use gpui::{App, Div, InteractiveElement, ParentElement, Styled, div};
use psytify_design::sprite;
use psytify_design::tokens::color::{SURFACE_CANVAS, TEXT_PRIMARY};
use psytify_design::tokens::space::SPACE_5;
use psytify_design::tokens::type_::TYPE_DISPLAY;

use crate::components::now_playing::veil;
use crate::pixel::PixelSprite;
use crate::theme::{Ap, TypeStyle, col, dp, fade};

/// The word typed under the mascot.
pub const WORD: &str = "Psytify";
/// Nothing at all, then the mascot's dissolve: four frames.
const BLANK_MS: u32 = 80;
const REVEAL_STEP_MS: u32 = 80;
const REVEAL_FRAMES: u32 = 4;
/// One letter of the wordmark.
const LETTER_MS: u32 = 55;
/// The earliest the shell starts to come in, and the latest while the core has said nothing.
pub const HOLD_MS: u32 = 900;
pub const WAIT_MS: u32 = 2000;
/// The shell's dissolve: four frames.
const EXIT_FRAME_MS: u32 = 55;
const EXIT_FRAMES: u32 = 4;

/// What the intro shows at one instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// The canvas with the mascot (dither `covered` quarters still hiding it, rising `rise_ap` AP) and `typed`
    /// letters of the wordmark.
    Logo { covered: u8, rise_ap: u32, typed: usize },
    /// The shell coming in: `covered` quarters of the canvas still lie over it (4 down to 1); the sidebar is
    /// `covered` AP out of place.
    Exit { covered: u8 },
    /// Over: the shell as it is.
    Done,
}

/// The ms at which the shell starts to come in: after `HOLD_MS`, once the core has published (`ready_ms`), and at
/// the latest at `WAIT_MS`.
pub fn exit_at(ready_ms: Option<u32>) -> u32 {
    HOLD_MS.max(ready_ms.unwrap_or(WAIT_MS)).min(WAIT_MS)
}

/// The frame at `elapsed` ms. Pure.
pub fn frame_at(elapsed: u32, ready_ms: Option<u32>) -> Frame {
    let exit = exit_at(ready_ms);
    if elapsed >= exit + EXIT_FRAMES * EXIT_FRAME_MS {
        return Frame::Done;
    }
    if elapsed >= exit {
        let step = (elapsed - exit) / EXIT_FRAME_MS;
        return Frame::Exit { covered: u8::try_from(EXIT_FRAMES - step).unwrap_or(1) };
    }
    let revealed = elapsed.saturating_sub(BLANK_MS) / REVEAL_STEP_MS;
    let covered = EXIT_FRAMES.saturating_sub(revealed);
    let typing_from = BLANK_MS + REVEAL_FRAMES * REVEAL_STEP_MS;
    let typed = if elapsed < typing_from {
        0
    } else {
        usize::try_from((elapsed - typing_from) / LETTER_MS + 1).unwrap_or(usize::MAX).min(WORD.len())
    };
    Frame::Logo { covered: u8::try_from(covered).unwrap_or(4), rise_ap: covered, typed }
}

/// ms from `elapsed` to the next instant the frame changes (`None` once it is over). Pure: scans the boundaries.
pub fn next_change_ms(elapsed: u32, ready_ms: Option<u32>) -> Option<u32> {
    let exit = exit_at(ready_ms);
    let typing_from = BLANK_MS + REVEAL_FRAMES * REVEAL_STEP_MS;
    let mut bounds = Vec::new();
    bounds.extend((1..=REVEAL_FRAMES).map(|i| BLANK_MS + i * REVEAL_STEP_MS));
    bounds.extend((1..=WORD.len() as u32).map(|i| typing_from + (i - 1) * LETTER_MS));
    bounds.extend((0..=EXIT_FRAMES).map(|i| exit + i * EXIT_FRAME_MS));
    bounds.into_iter().filter(|&at| at > elapsed).min().map(|at| at - elapsed)
}

/// The intro in progress.
#[derive(Clone, Copy, Debug)]
pub struct Intro {
    start: Instant,
    ready_ms: Option<u32>,
    /// The Home has been told to enter (once, when the shell starts to come in).
    pub entered: bool,
}

impl Intro {
    /// A new intro, or `None` with reduced motion.
    pub fn begin(cx: &App) -> Option<Self> {
        (!crate::motion::reduced(cx)).then(|| Self { start: Instant::now(), ready_ms: None, entered: false })
    }

    fn elapsed_ms(&self, now: Instant) -> u32 {
        u32::try_from(now.saturating_duration_since(self.start).as_millis()).unwrap_or(u32::MAX)
    }

    /// The core has published its first snapshot (or failed to start): there is nothing left to wait for.
    pub fn ready(&mut self, now: Instant) {
        if self.ready_ms.is_none() {
            self.ready_ms = Some(self.elapsed_ms(now));
        }
    }

    pub fn frame(&self, now: Instant) -> Frame {
        frame_at(self.elapsed_ms(now), self.ready_ms)
    }

    pub fn next_change_ms(&self, now: Instant) -> Option<u32> {
        next_change_ms(self.elapsed_ms(now), self.ready_ms)
    }
}

/// How far the sidebar is out of place (AP, to the left) in a frame.
pub fn sidebar_nudge_ap(frame: Frame) -> u32 {
    match frame {
        Frame::Logo { .. } => 0,
        Frame::Exit { covered } => u32::from(covered),
        Frame::Done => 0,
    }
}

/// The mascot over its dither and the wordmark under it, centred in the window.
fn logo(ap: Ap, covered: u8, rise_ap: u32, typed: usize) -> Div {
    let mascot = div()
        .relative()
        .top(ap.n(rise_ap))
        .child(PixelSprite::new(sprite::NASTRO_IDLE).animated(false))
        .child(veil(covered));
    // Every letter keeps its place (the pixel face is monospaced): the ones not typed yet are transparent, and
    // the next one is the block caret.
    let word = div().flex().type_role(TYPE_DISPLAY).text_color(col(TEXT_PRIMARY)).children(
        WORD.chars().enumerate().map(move |(ix, letter)| {
            let cell = div().child(letter.to_string());
            if ix < typed {
                cell
            } else if ix == typed && covered == 0 {
                cell.bg(col(TEXT_PRIMARY)).text_color(fade(TEXT_PRIMARY, 0.0))
            } else {
                cell.text_color(fade(TEXT_PRIMARY, 0.0))
            }
        }),
    );
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(dp(SPACE_5))
        .child(mascot)
        .child(word)
}

/// The overlay for `frame`: it covers the window and takes the clicks (they skip the intro).
pub fn overlay(frame: Frame, ap: Ap) -> Div {
    let base = div().absolute().top_0().left_0().size_full().occlude();
    match frame {
        Frame::Logo { covered, rise_ap, typed } => {
            base.bg(col(SURFACE_CANVAS)).child(logo(ap, covered, rise_ap, typed))
        }
        // The mascot stays on top of the dissolving canvas for the first frames, then it is gone.
        Frame::Exit { covered } if covered >= 2 => {
            base.child(veil(covered)).child(logo(ap, 0, 0, WORD.len()))
        }
        Frame::Exit { covered } => base.child(veil(covered)),
        Frame::Done => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All the frames the intro goes through, walking its own boundaries.
    fn walk(ready_ms: Option<u32>) -> (Vec<(u32, Frame)>, u32) {
        let (mut at, mut seen) = (0, vec![(0, frame_at(0, ready_ms))]);
        while let Some(wait) = next_change_ms(at, ready_ms) {
            at += wait;
            let frame = frame_at(at, ready_ms);
            assert_ne!(Some(&frame), seen.last().map(|(_, f)| f), "a boundary at {at} ms changes nothing");
            seen.push((at, frame));
        }
        (seen, at)
    }

    #[test]
    fn the_mascot_dissolves_in_four_frames_then_the_word_is_typed() {
        assert_eq!(frame_at(0, Some(0)), Frame::Logo { covered: 4, rise_ap: 4, typed: 0 });
        assert_eq!(frame_at(80, Some(0)), Frame::Logo { covered: 4, rise_ap: 4, typed: 0 });
        assert_eq!(frame_at(160, Some(0)), Frame::Logo { covered: 3, rise_ap: 3, typed: 0 });
        assert_eq!(frame_at(320, Some(0)), Frame::Logo { covered: 1, rise_ap: 1, typed: 0 });
        assert_eq!(frame_at(400, Some(0)), Frame::Logo { covered: 0, rise_ap: 0, typed: 1 });
        assert_eq!(frame_at(455, Some(0)), Frame::Logo { covered: 0, rise_ap: 0, typed: 2 });
        // The last letter lands before the hold ends.
        assert_eq!(frame_at(730, Some(0)), Frame::Logo { covered: 0, rise_ap: 0, typed: WORD.len() });
        assert_eq!(frame_at(HOLD_MS - 1, Some(0)), Frame::Logo { covered: 0, rise_ap: 0, typed: WORD.len() });
    }

    #[test]
    fn it_lasts_about_a_second_when_the_core_is_ready() {
        let (frames, end) = walk(Some(0));
        assert_eq!(frames.last().map(|(_, f)| *f), Some(Frame::Done));
        assert_eq!(end, HOLD_MS + EXIT_FRAMES * EXIT_FRAME_MS);
        assert!((900..=1200).contains(&end), "{end} ms");
        // Four exit frames, covering 4, 3, 2, 1 quarters.
        let covered: Vec<u8> = frames
            .iter()
            .filter_map(|(_, frame)| match frame {
                Frame::Exit { covered } => Some(*covered),
                _ => None,
            })
            .collect();
        assert_eq!(covered, vec![4, 3, 2, 1]);
        // A bounded number of redraws: no frame per vsync.
        assert!(frames.len() < 32, "{} frames", frames.len());
    }

    #[test]
    fn it_holds_for_the_core_but_never_longer_than_two_seconds() {
        // Not ready yet: holds on the last logo frame until WAIT_MS.
        let held = Frame::Logo { covered: 0, rise_ap: 0, typed: WORD.len() };
        assert_eq!(frame_at(1500, None), held);
        assert_eq!(frame_at(WAIT_MS - 1, None), held);
        assert_eq!(frame_at(WAIT_MS, None), Frame::Exit { covered: 4 });
        // Ready at 1.4 s: the shell comes in then.
        assert_eq!(frame_at(1399, Some(1400)), held);
        assert_eq!(frame_at(1400, Some(1400)), Frame::Exit { covered: 4 });
        // Ready early or late never moves the exit outside [HOLD_MS, WAIT_MS].
        assert_eq!(exit_at(Some(0)), HOLD_MS);
        assert_eq!(exit_at(Some(5000)), WAIT_MS);
        assert_eq!(exit_at(None), WAIT_MS);
        assert_eq!(walk(None).1, WAIT_MS + EXIT_FRAMES * EXIT_FRAME_MS);
    }

    #[test]
    fn the_sidebar_slides_in_with_the_dissolve() {
        let nudges: Vec<u32> =
            [4u8, 3, 2, 1].iter().map(|&covered| sidebar_nudge_ap(Frame::Exit { covered })).collect();
        assert_eq!(nudges, vec![4, 3, 2, 1]);
        assert_eq!(sidebar_nudge_ap(Frame::Done), 0);
    }

    #[test]
    fn the_core_saying_it_is_ready_counts_once() {
        let start = Instant::now();
        let mut intro = Intro { start, ready_ms: None, entered: false };
        intro.ready(start + std::time::Duration::from_millis(300));
        intro.ready(start + std::time::Duration::from_millis(1700));
        assert_eq!(intro.ready_ms, Some(300));
        assert_eq!(intro.frame(start + std::time::Duration::from_millis(950)), Frame::Exit { covered: 4 });
        assert_eq!(intro.next_change_ms(start + std::time::Duration::from_millis(2000)), None);
    }
}
