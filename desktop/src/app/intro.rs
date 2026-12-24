//! The opening animation of the real app (not the gallery, not the fixtures), D-025: one signature sequence around
//! the Kiku mark on the near-black window, about 1.6 s.
//!
//! 1. **Draw**: the mark appears in three layers, each a soft wipe: the headphone band from left to right, the
//!    fringe from right to left ending in its swallowtail, then the closed eye from the top down (the lid closes,
//!    the lashes fall). The whole mark settles a few pixels as it draws. The wordmark follows under it, wiped
//!    in from the left.
//! 2. **Hold**: nothing moves until `hold_ms` and, if the core has not published its first snapshot, until it does
//!    (at most `wait_ms`): the core starts in parallel and nothing else waits for it.
//! 3. **Hand-off**: the mark glides and shrinks to its place in the title bar (the very pixels of the real mark,
//!    which stays hidden under a patch of the window colour until the overlay is gone) while the wordmark fades out
//!    and a veil over the interface lifts in a soft sweep from the left, so the title bar, the sidebar, the page and
//!    the player come in one after the other; the sidebar settles a few dp as it does and the Home enters staggered.
//!
//! Any click or key during the drawing or the hold shortens it into the hand-off (`quick_ms`); during the hand-off
//! the interface is already usable (the overlay no longer takes the mouse). Reduced motion: the whole mark and the
//! wordmark at once, then one short fade of everything, no movement. The timeline is a pure function of the elapsed
//! time (`Plan::frame_at`); the view asks for a new frame at every vsync while something moves and for one wake-up
//! at the end of a hold, so a hold costs no frames. Timings: `identity::intro::DESKTOP`.

use std::time::Instant;

use gpui::{
    App, Bounds, ContentMask, Div, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Styled,
    Window, canvas, div, img, linear_color_stop, linear_gradient, point, px, size,
};
use psytify_design::identity::intro::{DESKTOP as T, Span};
use psytify_design::identity::motion::FAST_OUT_SLOW_IN;
use psytify_design::tokens::motion::ease_out;

use crate::md::brand;
use crate::md::icons::{self, Glyph};
use crate::theme::{Ap, dp};

/// How far the sidebar is out of place at the start of the hand-off, dp.
const NUDGE_DP: f32 = 10.0;
/// How far the wordmark rises into place, as a share of the mark's side.
const WORD_RISE: f32 = 0.05;
/// How far the whole mark settles while it draws, as a share of its side.
const SETTLE: f32 = 0.05;
/// The wordmark fades out over this many ms at the start of the hand-off.
const WORD_OUT_MS: u32 = 220;
/// The soft edge of a wipe, as a share of what it crosses.
const FEATHER: f32 = 0.32;
/// The soft edge of the veil's sweep, as a share of the window's width.
const SWEEP_FEATHER: f32 = 0.6;
/// Slices of a wipe: narrow enough for a soft edge, few enough to paint cheaply.
const SLICES: usize = 32;

/// What the intro shows at one instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// The splash, `t` ms into the drawing (it stays at the end of the drawing while it holds).
    Draw { t: u32 },
    /// The hand-off, `t` ms into it on the full timeline (a skipped one runs it faster, with `quick`).
    Exit { t: u32, quick: bool },
    /// Reduced motion: the splash, whole, fading out; `t` ms into the fade.
    Fade { t: u32 },
    /// Over: the interface as it is.
    Done,
}

/// What the view does after drawing a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Something moves: a frame at every vsync.
    Animate,
    /// Nothing moves for this many ms (a hold).
    After(u32),
    /// Nothing more to draw.
    Over,
}

/// The circumstances that decide the timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Plan {
    reduced: bool,
    /// When the core published its first snapshot.
    ready_ms: Option<u32>,
    /// When a click or key cut the intro short.
    skip_ms: Option<u32>,
}

impl Plan {
    /// When the hand-off (or the fade) starts.
    fn exit_at(self) -> u32 {
        let (hold, wait) =
            if self.reduced { (T.reduced_hold_ms, T.reduced_wait_ms) } else { (T.hold_ms, T.wait_ms) };
        let regular = hold.max(self.ready_ms.unwrap_or(wait)).min(wait);
        self.skip_ms.map_or(regular, |skip| skip.min(regular))
    }

    /// How long the hand-off lasts in real time.
    fn exit_len(self) -> u32 {
        if self.reduced {
            T.reduced_fade_ms
        } else if self.skip_ms.is_some() {
            T.quick_ms
        } else {
            T.handoff_ms()
        }
    }

    fn end(self) -> u32 {
        self.exit_at() + self.exit_len()
    }

    /// The frame at `elapsed` ms. Pure.
    fn frame_at(self, elapsed: u32) -> Frame {
        let exit = self.exit_at();
        if elapsed >= self.end() {
            return Frame::Done;
        }
        if elapsed >= exit {
            let t = elapsed - exit;
            return if self.reduced {
                Frame::Fade { t }
            } else {
                let quick = self.skip_ms.is_some();
                // A quick hand-off plays the full timeline faster.
                let t = if quick { t * T.handoff_ms() / T.quick_ms } else { t };
                Frame::Exit { t, quick }
            };
        }
        // Reduced motion shows the splash whole from the first frame.
        Frame::Draw { t: if self.reduced { T.drawn_ms() } else { elapsed.min(T.drawn_ms()) } }
    }

    /// What follows the frame at `elapsed`. Pure.
    fn next(self, elapsed: u32) -> Next {
        match self.frame_at(elapsed) {
            Frame::Done => Next::Over,
            Frame::Exit { .. } | Frame::Fade { .. } => Next::Animate,
            Frame::Draw { .. } if !self.reduced && elapsed < T.drawn_ms() => Next::Animate,
            Frame::Draw { .. } => Next::After(self.exit_at().saturating_sub(elapsed).max(1)),
        }
    }
}

/// The intro in progress.
#[derive(Clone, Copy, Debug)]
pub struct Intro {
    /// The first frame drawn: the clock starts when the splash is first on screen, not when the shell is built
    /// (the window's first paint can come a second later while fonts and shaders load).
    start: Option<Instant>,
    plan: Plan,
    /// The Home has been told to enter (once, when the shell starts to come in).
    pub entered: bool,
}

impl Intro {
    /// A new intro; with reduced motion a short fade instead of the sequence.
    pub fn begin(cx: &App) -> Self {
        Self {
            start: None,
            plan: Plan { reduced: crate::motion::reduced(cx), ready_ms: None, skip_ms: None },
            entered: false,
        }
    }

    fn elapsed_ms(&self, now: Instant) -> u32 {
        self.start.map_or(0, |start| {
            u32::try_from(now.saturating_duration_since(start).as_millis()).unwrap_or(u32::MAX)
        })
    }

    /// The core has published its first snapshot (or failed to start): there is nothing left to wait for.
    pub fn ready(&mut self, now: Instant) {
        if self.plan.ready_ms.is_none() {
            self.plan.ready_ms = Some(self.elapsed_ms(now));
        }
    }

    /// A click or a key: the hand-off starts now, quickly. `false` once it has started (the interface is usable
    /// and keeps the input).
    pub fn skip(&mut self, now: Instant) -> bool {
        let elapsed = self.elapsed_ms(now);
        if elapsed >= self.plan.exit_at() {
            return false;
        }
        self.plan.skip_ms = Some(elapsed);
        true
    }

    pub fn frame(&mut self, now: Instant) -> Frame {
        self.start.get_or_insert(now);
        self.plan.frame_at(self.elapsed_ms(now))
    }

    /// Asks the window for the next frame: at every vsync while something moves, once at the end of a hold.
    pub fn keep_going(&self, now: Instant, window: &Window, cx: &mut App) {
        match self.plan.next(self.elapsed_ms(now)) {
            Next::Animate => window.request_animation_frame(),
            Next::After(ms) => crate::md::anim::request_refresh(window, cx, u64::from(ms)),
            Next::Over => {}
        }
    }
}

/// The curve of every move of the hand-off: the identity's `FAST_OUT_SLOW_IN`.
fn fast_out_slow_in(t: f32) -> f32 {
    bezier(FAST_OUT_SLOW_IN, t)
}

/// A cubic bezier easing `(x1, y1, x2, y2)` at `t`: solves x for the curve's parameter by bisection.
fn bezier([x1, y1, x2, y2]: [f32; 4], t: f32) -> f32 {
    if t <= 0.0 || !t.is_finite() {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let at = |a: f32, b: f32, s: f32| {
        let u = 1.0 - s;
        3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    };
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

/// How far each part of the splash has drawn at `t` ms of the drawing, 0 to 1. Pure.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drawn {
    band: f32,
    fringe: f32,
    eye: f32,
    word: f32,
    /// 0 at the start to 1 once the mark has settled.
    settle: f32,
}

fn drawn(t: u32) -> Drawn {
    Drawn {
        band: ease_out(T.band.progress(t)),
        fringe: ease_out(T.fringe.progress(t)),
        eye: ease_out(T.eye.progress(t)),
        word: ease_out(T.word.progress(t)),
        settle: ease_out(Span { from: T.band.from, to: T.drawn_ms() }.progress(t)),
    }
}

/// One slice of a wipe: slice `index` of `count`, at `progress` (0 to 1), as its opacity. The edge is soft: it spans
/// `FEATHER` of the way. Pure.
fn slice_alpha(index: usize, count: usize, progress: f32) -> f32 {
    let u = (index as f32 + 0.5) / count as f32;
    let t = ((progress * (1.0 + FEATHER) - u) / FEATHER).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where the splash's parts sit in a window, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stack {
    /// The mark's side and the centre of its box.
    side: f32,
    cx: f32,
    cy: f32,
    /// The wordmark's box: left, top, width, height.
    word: (f32, f32, f32, f32),
}

/// The splash for a window `w` by `h`: the mark and, a short breath under it, the wordmark, the pair a little above
/// the middle (where the eye rests). Pure.
fn stack(w: f32, h: f32) -> Stack {
    let side = (w.min(h) * 0.16).clamp(88.0, 160.0);
    let word_w = side * 1.5;
    let word_h = word_w / brand::WORD_RATIO;
    let gap = side * 0.12;
    let top = h * 0.5 - (side + gap + word_h) * 0.5 - h * 0.02;
    Stack {
        side,
        cx: w * 0.5,
        cy: top + side * 0.5,
        word: ((w - word_w) * 0.5, top + side + gap, word_w, word_h),
    }
}

/// The mark in flight: its centre and side after `t` ms of the hand-off, from `from` (the splash) to `to` (the title
/// bar), by the glide span. Pure.
fn flight(from: (f32, f32, f32), to: (f32, f32, f32), t: u32) -> (f32, f32, f32) {
    let e = fast_out_slow_in(T.glide.progress(t));
    // The side moves geometrically, so the mark shrinks at an even pace to the eye; the centre moves linearly.
    let side = from.2 * (to.2 / from.2).powf(e);
    (from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e, side)
}

/// The sidebar's offset to the left, dp, at a frame: it settles into place as the veil lifts.
fn nudge_dp(frame: Frame) -> f32 {
    match frame {
        Frame::Exit { t, .. } => NUDGE_DP * (1.0 - fast_out_slow_in(T.veil.progress(t))),
        _ => 0.0,
    }
}

/// How far the sidebar is out of place (to the left), rounded to whole device pixels so its text stays crisp.
pub fn sidebar_nudge(frame: Frame, ap: Ap) -> Pixels {
    let device = ap.scale.max(1.0);
    px((f32::from(dp(nudge_dp(frame))) * device).round() / device)
}

/// The mark's colour: the scheme's text colour, like the one in the title bar.
fn mark_colour() -> Hsla {
    crate::theme::md::c(crate::theme::md::scheme().on_surface)
}

/// A glyph painted whole into `bounds`, the colour faded by `alpha`.
fn paint_whole(glyph: Glyph, bounds: Bounds<Pixels>, alpha: f32, window: &mut Window, cx: &App) {
    icons::paint(glyph, bounds, mark_colour().opacity(alpha), window, cx);
}

/// Where a wipe starts: `Left` (towards the right), `Right` (towards the left) or `Top` (downwards).
#[derive(Clone, Copy)]
enum Wipe {
    Left,
    Right,
    Top,
}

/// A layer painted in `SLICES` slices, each as opaque as the wipe `progress` has reached it.
fn paint_wipe(
    glyph: Glyph,
    bounds: Bounds<Pixels>,
    progress: f32,
    wipe: Wipe,
    window: &mut Window,
    cx: &App,
) {
    if progress <= 0.0 {
        return;
    }
    let colour = mark_colour();
    let (w, h) = (bounds.size.width, bounds.size.height);
    for i in 0..SLICES {
        let along = match wipe {
            Wipe::Right => SLICES - 1 - i,
            _ => i,
        };
        let alpha = slice_alpha(along, SLICES, progress);
        if alpha <= 0.0 {
            continue;
        }
        let (from, to) = (i as f32 / SLICES as f32, (i + 1) as f32 / SLICES as f32);
        let mask = match wipe {
            Wipe::Left | Wipe::Right => {
                Bounds::new(point(bounds.origin.x + w * from, bounds.origin.y), size(w * (to - from), h))
            }
            Wipe::Top => {
                Bounds::new(point(bounds.origin.x, bounds.origin.y + h * from), size(w, h * (to - from)))
            }
        };
        window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            icons::paint(glyph, bounds, colour.opacity(alpha), window, cx);
        });
    }
}

/// The title bar's mark: its centre and side in the window, logical pixels.
fn dock() -> (f32, f32, f32) {
    let side = f32::from(dp(crate::titlebar::MARK_SIDE));
    (
        f32::from(dp(crate::titlebar::MARK_LEFT)) + side * 0.5,
        f32::from(dp(crate::titlebar::TITLE_H)) * 0.5,
        side,
    )
}

/// The mark, in one canvas: the layers while it draws, the whole mark once drawn, the flight in the hand-off.
fn mark_canvas(frame: Frame, w: f32, h: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |window_bounds, (), window, cx| {
            let origin = window_bounds.origin;
            let at = |x: f32, y: f32, side: f32| {
                Bounds::new(
                    point(origin.x + px(x - side * 0.5), origin.y + px(y - side * 0.5)),
                    size(px(side), px(side)),
                )
            };
            let s = stack(w, h);
            match frame {
                Frame::Draw { t } => {
                    let d = drawn(t);
                    let bounds = at(s.cx, s.cy - s.side * SETTLE * (1.0 - d.settle), s.side);
                    if t >= T.drawn_ms() {
                        paint_whole(brand::glyph(false), bounds, 1.0, window, cx);
                    } else {
                        let [band, fringe, eye] = brand::mark_layers();
                        paint_wipe(band, bounds, d.band, Wipe::Left, window, cx);
                        paint_wipe(fringe, bounds, d.fringe, Wipe::Right, window, cx);
                        paint_wipe(eye, bounds, d.eye, Wipe::Top, window, cx);
                    }
                }
                Frame::Fade { t } => {
                    let alpha = 1.0 - Span { from: 0, to: T.reduced_fade_ms }.progress(t);
                    paint_whole(brand::glyph(false), at(s.cx, s.cy, s.side), alpha, window, cx);
                }
                Frame::Exit { t, .. } => {
                    let (x, y, side) = flight((s.cx, s.cy, s.side), dock(), t);
                    // The small drawing from where the title bar uses it (below 32 dp).
                    let small = side < 32.0 * f32::from(dp(1.0));
                    paint_whole(brand::glyph(small), at(x, y, side), 1.0, window, cx);
                }
                Frame::Done => {}
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The wordmark: the letters wiped in from the left, rising a little, then fading away in the hand-off.
fn word(frame: Frame, w: f32, h: f32, window_colour: Hsla) -> Option<Div> {
    let s = stack(w, h);
    let (x, y, ww, wh) = s.word;
    let (progress, alpha, lift) = match frame {
        Frame::Draw { t } => {
            let p = drawn(t).word;
            (p, p.min(1.0), (1.0 - p) * s.side * WORD_RISE)
        }
        Frame::Fade { t } => (1.0, 1.0 - Span { from: 0, to: T.reduced_fade_ms }.progress(t), 0.0),
        Frame::Exit { t, .. } => {
            let out = fast_out_slow_in(Span { from: 0, to: WORD_OUT_MS }.progress(t));
            (1.0, 1.0 - out, 0.0)
        }
        Frame::Done => return None,
    };
    if alpha <= 0.0 {
        return None;
    }
    // The wipe: the letters lie under the window colour, which gives way from the left in a soft edge.
    let (a, b) = (progress * (1.0 + FEATHER) - FEATHER, progress * (1.0 + FEATHER));
    let cover = div().absolute().top_0().left_0().size_full().bg(linear_gradient(
        90.0,
        linear_color_stop(window_colour.opacity(0.0), a),
        linear_color_stop(window_colour, b),
    ));
    Some(
        div()
            .absolute()
            .left(px(x))
            .top(px(y + lift))
            .w(px(ww))
            .h(px(wh))
            .opacity(alpha)
            .child(img(brand::word(false)).size_full())
            .child(cover),
    )
}

/// The veil over the interface: the window colour, whole while it draws and lifting from the left in a soft sweep
/// in the hand-off.
fn veil(frame: Frame, window_colour: Hsla) -> Div {
    let base = div().absolute().top_0().left_0().size_full();
    match frame {
        Frame::Draw { .. } => base.bg(window_colour),
        Frame::Fade { t } => {
            base.bg(window_colour.opacity(1.0 - Span { from: 0, to: T.reduced_fade_ms }.progress(t)))
        }
        Frame::Exit { t, .. } => {
            let p = ease_out(T.veil.progress(t));
            let (a, b) = (p * (1.0 + SWEEP_FEATHER) - SWEEP_FEATHER, p * (1.0 + SWEEP_FEATHER));
            base.bg(linear_gradient(
                90.0,
                linear_color_stop(window_colour.opacity(0.0), a),
                linear_color_stop(window_colour, b),
            ))
        }
        Frame::Done => base,
    }
}

/// The overlay for `frame`: it covers the window. Until the hand-off it takes the clicks (they skip the intro);
/// in the hand-off the interface under it already answers.
pub fn overlay(frame: Frame, window: &Window) -> Div {
    let view = window.viewport_size();
    let (w, h) = (f32::from(view.width), f32::from(view.height));
    let window_colour = crate::theme::md::room();
    let mut base = div().absolute().top_0().left_0().size_full();
    if matches!(frame, Frame::Draw { .. } | Frame::Fade { .. }) {
        base = base.occlude();
    }
    base = base.child(veil(frame, window_colour));
    if let Frame::Exit { .. } = frame {
        // The real mark stays hidden until this overlay is gone and the same pixels are there.
        let (x, y, side) = dock();
        let pad = f32::from(dp(2.0));
        base = base.child(
            div()
                .absolute()
                .left(px(x - side * 0.5 - pad))
                .top(px(y - side * 0.5 - pad))
                .size(px(side + 2.0 * pad))
                .bg(window_colour),
        );
    }
    base.children(word(frame, w, h, window_colour)).child(mark_canvas(frame, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    const READY: Plan = Plan { reduced: false, ready_ms: Some(0), skip_ms: None };
    const SLOW: Plan = Plan { reduced: false, ready_ms: None, skip_ms: None };
    const REDUCED: Plan = Plan { reduced: true, ready_ms: Some(0), skip_ms: None };

    #[test]
    fn it_lasts_about_a_second_and_a_half_when_the_core_is_ready() {
        assert_eq!(READY.end(), T.total_ms());
        assert!((1200..=1800).contains(&READY.end()), "{} ms", READY.end());
        assert_eq!(READY.frame_at(READY.end()), Frame::Done);
        assert_eq!(READY.next(READY.end()), Next::Over);
    }

    #[test]
    fn the_drawing_runs_then_it_holds_with_one_wake_up_and_the_hand_off_runs() {
        assert_eq!(READY.frame_at(0), Frame::Draw { t: 0 });
        assert_eq!(READY.next(0), Next::Animate);
        assert_eq!(READY.next(T.drawn_ms() - 1), Next::Animate);
        // The drawing is over while the core is not ready: the hold costs no frames, only one wake-up at its end.
        let waiting = Plan { ready_ms: Some(1500), ..SLOW };
        assert_eq!(waiting.frame_at(T.drawn_ms()), Frame::Draw { t: T.drawn_ms() });
        assert_eq!(waiting.next(T.drawn_ms()), Next::After(1500 - T.drawn_ms()));
        assert_eq!(READY.frame_at(T.hold_ms), Frame::Exit { t: 0, quick: false });
        assert_eq!(READY.next(T.hold_ms), Next::Animate);
        assert_eq!(READY.frame_at(T.hold_ms + 100), Frame::Exit { t: 100, quick: false });
    }

    #[test]
    fn it_holds_for_the_core_but_never_longer_than_the_wait() {
        let held = Frame::Draw { t: T.drawn_ms() };
        assert_eq!(SLOW.frame_at(T.hold_ms + 400), held);
        assert_eq!(SLOW.frame_at(T.wait_ms - 1), held);
        assert_eq!(SLOW.frame_at(T.wait_ms), Frame::Exit { t: 0, quick: false });
        // Ready at 1.4 s: the hand-off starts then.
        assert_eq!(Plan { ready_ms: Some(1400), ..SLOW }.exit_at(), 1400);
        // Ready before the hold ends, or far too late: the start stays inside [hold, wait].
        assert_eq!(Plan { ready_ms: Some(10), ..SLOW }.exit_at(), T.hold_ms);
        assert_eq!(Plan { ready_ms: Some(9000), ..SLOW }.exit_at(), T.wait_ms);
        assert_eq!(SLOW.end(), T.wait_ms + T.handoff_ms());
    }

    #[test]
    fn a_skip_starts_a_quicker_hand_off_at_once_and_only_once() {
        let skipped = Plan { skip_ms: Some(300), ..SLOW };
        assert_eq!(skipped.exit_at(), 300);
        assert_eq!(skipped.end(), 300 + T.quick_ms);
        // The hand-off's own clock runs faster, from its beginning to its end.
        assert_eq!(skipped.frame_at(300), Frame::Exit { t: 0, quick: true });
        let Frame::Exit { t, quick } = skipped.frame_at(300 + T.quick_ms - 1) else {
            panic!("not in the hand-off")
        };
        assert!(quick && t < T.handoff_ms() && t + 10 * T.handoff_ms() / T.quick_ms > T.handoff_ms());
        assert_eq!(skipped.frame_at(300 + T.quick_ms), Frame::Done);
        // A skip never delays the regular start, and a second one after the start does not count.
        assert_eq!(Plan { skip_ms: Some(5000), ..READY }.exit_at(), T.hold_ms);
        let start = Instant::now();
        let mut intro = Intro { start: Some(start), plan: SLOW, entered: false };
        assert!(intro.skip(start + std::time::Duration::from_millis(200)));
        assert!(!intro.skip(start + std::time::Duration::from_millis(250)), "the hand-off has started");
    }

    #[test]
    fn reduced_motion_is_a_short_fade_with_nothing_moving() {
        assert_eq!(
            REDUCED.frame_at(0),
            Frame::Draw { t: T.drawn_ms() },
            "the whole splash from the first frame"
        );
        assert_eq!(REDUCED.next(0), Next::After(T.reduced_hold_ms));
        assert_eq!(REDUCED.frame_at(T.reduced_hold_ms), Frame::Fade { t: 0 });
        assert_eq!(REDUCED.end(), T.reduced_hold_ms + T.reduced_fade_ms);
        // The sidebar does not move in a fade.
        assert_eq!(nudge_dp(Frame::Fade { t: 50 }), 0.0);
    }

    #[test]
    fn the_layers_draw_one_after_the_other_and_end_whole() {
        let early = drawn(T.band.from + 100);
        assert!(early.band > 0.0 && early.fringe == 0.0 && early.eye == 0.0 && early.word == 0.0);
        let mid = drawn(T.eye.from);
        assert!(mid.band > 0.9 && mid.fringe > 0.3 && mid.fringe < 1.0 && mid.eye == 0.0);
        let end = drawn(T.drawn_ms());
        assert_eq!((end.band, end.fringe, end.eye, end.word, end.settle), (1.0, 1.0, 1.0, 1.0, 1.0));
    }

    #[test]
    fn a_wipe_goes_from_one_end_to_the_other_with_a_soft_edge() {
        let alphas = |p: f32| (0..SLICES).map(|i| slice_alpha(i, SLICES, p)).collect::<Vec<_>>();
        assert!(alphas(0.0).iter().all(|a| *a == 0.0));
        assert!(alphas(1.0).iter().all(|a| (*a - 1.0).abs() < 1e-6));
        let half = alphas(0.5);
        assert!(half[0] > 0.99 && half[SLICES - 1] < 0.01);
        assert!(half.windows(2).all(|pair| pair[0] >= pair[1]), "never brighter ahead of the edge: {half:?}");
        let soft = half.iter().filter(|a| **a > 0.02 && **a < 0.98).count();
        assert!((4..=SLICES / 2).contains(&soft), "{soft} slices on the edge");
    }

    #[test]
    fn the_mark_glides_from_the_splash_to_the_title_bar_and_lands_exactly() {
        let s = stack(1440.0, 900.0);
        let to = (28.0, 18.0, 16.0);
        let from = (s.cx, s.cy, s.side);
        assert_eq!(flight(from, to, 0), from);
        let landed = flight(from, to, T.glide.to);
        assert!(
            (landed.0 - to.0).abs() < 1e-3
                && (landed.1 - to.1).abs() < 1e-3
                && (landed.2 - to.2).abs() < 1e-3
        );
        // Always getting closer and smaller, never overshooting.
        let path: Vec<_> = (0..=T.glide.to).step_by(20).map(|t| flight(from, to, t)).collect();
        assert!(path.windows(2).all(|p| p[1].0 <= p[0].0 && p[1].1 <= p[0].1 && p[1].2 <= p[0].2));
        // It stays where it landed while the veil finishes.
        assert_eq!(flight(from, to, T.handoff_ms()), landed);
    }

    #[test]
    fn the_splash_sits_a_little_above_the_middle_and_scales_with_the_window() {
        for (w, h) in [(1440.0, 900.0), (3440.0, 1440.0), (1000.0, 700.0), (640.0, 480.0)] {
            let s = stack(w, h);
            assert!((88.0..=160.0).contains(&s.side));
            let (wx, wy, ww, wh) = s.word;
            assert!(wy > s.cy + s.side * 0.5, "the word is under the mark");
            assert!(wy + wh < h && wx > 0.0 && wx + ww < w, "everything is inside the window");
            let middle = (s.cy - s.side * 0.5 + wy + wh) * 0.5;
            assert!(middle < h * 0.5 && middle > h * 0.4, "{w}x{h}: {middle}");
        }
    }

    #[test]
    fn the_sidebar_settles_as_the_veil_lifts() {
        assert_eq!(nudge_dp(Frame::Draw { t: 500 }), 0.0);
        assert_eq!(nudge_dp(Frame::Exit { t: 0, quick: false }), NUDGE_DP);
        assert_eq!(nudge_dp(Frame::Exit { t: T.veil.to, quick: false }), 0.0);
        let steps: Vec<f32> =
            (0..=T.veil.to).step_by(40).map(|t| nudge_dp(Frame::Exit { t, quick: false })).collect();
        assert!(steps.windows(2).all(|pair| pair[1] <= pair[0]));
    }

    #[test]
    fn the_easing_is_the_identity_curve() {
        assert_eq!(fast_out_slow_in(0.0), 0.0);
        assert_eq!(fast_out_slow_in(1.0), 1.0);
        // Slow start, fast middle, slow end: below the diagonal early, above it late.
        assert!(fast_out_slow_in(0.2) < 0.3 && fast_out_slow_in(0.8) > 0.8);
        let ys: Vec<f32> = (0..=20).map(|i| fast_out_slow_in(i as f32 / 20.0)).collect();
        assert!(ys.windows(2).all(|pair| pair[1] >= pair[0]));
    }

    #[test]
    fn the_core_saying_it_is_ready_counts_once() {
        let start = Instant::now();
        let mut intro = Intro { start: Some(start), plan: SLOW, entered: false };
        intro.ready(start + std::time::Duration::from_millis(300));
        intro.ready(start + std::time::Duration::from_millis(1700));
        assert_eq!(intro.plan.ready_ms, Some(300));
        let hold = start + std::time::Duration::from_millis(u64::from(T.hold_ms));
        assert_eq!(intro.frame(hold), Frame::Exit { t: 0, quick: false });
    }

    #[test]
    fn the_clock_starts_at_the_first_frame_drawn() {
        let built = Instant::now();
        let mut intro = Intro { start: None, plan: READY, entered: false };
        // A slow first paint, two seconds after the shell was built: the splash still starts from its beginning.
        let first = built + std::time::Duration::from_millis(2000);
        assert_eq!(intro.frame(first), Frame::Draw { t: 0 });
        assert_eq!(intro.frame(first + std::time::Duration::from_millis(100)), Frame::Draw { t: 100 });
    }
}
