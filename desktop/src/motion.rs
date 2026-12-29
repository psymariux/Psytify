//! Pixel motion (desktop v2 §3): small eased moves that land on whole APs on every frame and ask for frames
//! only while they run. `Reduce motion` makes every duration 0, so nothing runs and nothing is requested.
//!
//! - [`Tween`]: a value that eases from where it is to a target (`ease_out`, `MOTION_*` durations);
//! - [`follow`]: a tween kept per element id across frames (the selection marker, a seek bar's height);
//! - the hover of every control is a tween in `components::control::wire` (`Visual::hover_t`);
//! - [`Enter`]: a page enter, sections rising with opacity, staggered;
//! - [`Appear`]: a floating thing (menu, toast, dialog) that fades in and lands a few APs from where it starts;
//! - [`steps`] and [`ap_round`]: quantise progress to frames and lengths to whole APs.
//!
//! A running animation calls `Window::request_animation_frame`, which redraws only the view being drawn
//! (and its ancestors, which reuse their cached children).

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, RenderOnce, Styled, Window, div,
};
use psytify_design::tokens::motion::{
    ENTER_RISE_AP, MOTION_ENTER, MOTION_FAST, Motion, STAGGER_MAX_STEPS, STAGGER_MS, ease_out,
};

use crate::md::anim::MotionClock;
use crate::theme::Ap;

/// Motion is reduced (environment, preference or system): every duration is 0.
pub fn reduced(cx: &App) -> bool {
    cx.try_global::<MotionClock>().is_some_and(MotionClock::reduce_motion)
}

/// The duration of `motion` in effect now.
pub fn duration(motion: Motion, cx: &App) -> u32 {
    motion.effective_ms(reduced(cx))
}

/// A value easing from `from` to `to` over `ms` from `start`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    ms: u32,
}

impl Tween {
    /// Resting at `value`.
    pub fn at(value: f32) -> Self {
        Self { from: value, to: value, start: Instant::now(), ms: 0 }
    }

    /// Linear progress 0..=1.
    fn progress(&self, now: Instant) -> f32 {
        if self.ms == 0 {
            return 1.0;
        }
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0;
        (elapsed / self.ms as f32).clamp(0.0, 1.0)
    }

    /// The eased value at `now`.
    pub fn value(&self, now: Instant) -> f32 {
        self.from + (self.to - self.from) * ease_out(self.progress(now))
    }

    pub fn running(&self, now: Instant) -> bool {
        self.progress(now) < 1.0
    }

    /// Moves towards `to` from wherever the value is now; `false` if `to` is already the target.
    pub fn set(&mut self, to: f32, ms: u32, now: Instant) -> bool {
        if (to - self.to).abs() < f32::EPSILON {
            return false;
        }
        self.from = self.value(now);
        self.to = to;
        self.start = now;
        self.ms = ms;
        true
    }
}

/// Progress 0..=1 as `n` stepped frames: 0 at rest, `n` when done (a 3-frame step-in).
pub fn steps(progress: f32, n: u32) -> u32 {
    if !progress.is_finite() || progress <= 0.0 {
        return 0;
    }
    // A handful of frames: the cast is exact.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let frames = (progress.min(1.0) * n as f32).ceil() as u32;
    frames.min(n)
}

/// A length in AP rounded to whole APs (never blurred between two).
pub fn ap_round(value_ap: f32) -> u32 {
    if !value_ap.is_finite() || value_ap <= 0.0 {
        return 0;
    }
    // Small lengths in AP.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = value_ap.round() as u32;
    whole
}

/// Asks for the next frame while something runs (only the view being drawn redraws).
pub fn keep_running(window: &Window, running: bool) {
    if running {
        window.request_animation_frame();
    }
}

/// A value that follows `target` for the element `id`, easing in `motion`: the first frame starts at the
/// target, later changes animate. Asks for frames while it runs.
pub fn follow(
    id: impl Into<ElementId>,
    target: f32,
    motion: Motion,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let ms = duration(motion, cx);
    let state = window.use_keyed_state(id.into(), cx, |_, _: &mut Context<Tween>| Tween::at(target));
    let now = Instant::now();
    let tween = state.update(cx, |tween, _| {
        tween.set(target, ms, now);
        *tween
    });
    keep_running(window, tween.running(now));
    tween.value(now)
}

/// How far down the key `id` is, 0 (at rest) to 1 (pressed). Down at once, because a key answers the finger, and back
/// up in `MOTION_FAST`.
pub fn key_down(id: impl Into<ElementId>, pressed: bool, window: &mut Window, cx: &mut App) -> f32 {
    let ms = if pressed { 0 } else { duration(MOTION_FAST, cx) };
    let state = window.use_keyed_state(id.into(), cx, |_, _: &mut Context<Tween>| Tween::at(0.0));
    let now = Instant::now();
    let tween = state.update(cx, |tween, _| {
        tween.set(if pressed { 1.0 } else { 0.0 }, ms, now);
        *tween
    });
    keep_running(window, tween.running(now));
    tween.value(now)
}

/// 0 to 1 in `motion` from the first frame the element `id` is drawn; 1 at once with reduced motion. The state
/// lives while the element is drawn frame after frame, so the next time it is shown it starts from 0 again.
pub fn appear(id: impl Into<ElementId>, motion: Motion, window: &mut Window, cx: &mut App) -> f32 {
    let ms = duration(motion, cx);
    let state = window.use_keyed_state(id.into(), cx, |_, _: &mut Context<Tween>| {
        let mut tween = Tween::at(0.0);
        tween.set(1.0, ms, Instant::now());
        tween
    });
    let now = Instant::now();
    let tween = *state.read(cx);
    keep_running(window, tween.running(now));
    tween.value(now)
}

/// A floating element that appears: opacity 0 to 1 while it moves `from_ap` APs into place (positive: it
/// falls from above, negative: it rises from below), on whole APs, in `motion`. Leaving is a cut unless the
/// owner keeps the thing for an [`Exit`] (exits are
/// faster than entrances); a surface that is closed leaves through [`Exit`] and [`Appear::exiting`].
#[derive(IntoElement)]
pub struct Appear {
    id: ElementId,
    motion: Motion,
    from_ap: i32,
    cover: bool,
    /// Leaving at this progress (0 just left, 1 gone): the move played backwards.
    exiting: Option<f32>,
    child: AnyElement,
}

impl Appear {
    pub fn new(id: impl Into<ElementId>, motion: Motion, from_ap: i32, child: impl IntoElement) -> Self {
        Self { id: id.into(), motion, from_ap, cover: false, exiting: None, child: child.into_any_element() }
    }

    /// The element is on its way out at `progress` (from [`Exit::progress`]): it fades and goes back to where
    /// it came from.
    pub fn exiting(mut self, progress: f32) -> Self {
        self.exiting = Some(progress.clamp(0.0, 1.0));
        self
    }

    /// Covers its parent (a scrim, a panel's content): absolute, full size, a column its children can fill.
    pub fn cover(mut self) -> Self {
        self.cover = true;
        self
    }
}

impl RenderOnce for Appear {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = match self.exiting {
            Some(progress) => 1.0 - ease_out(progress),
            None => appear(self.id, self.motion, window, cx),
        };
        let ap = Ap::of(window);
        // A few APs: the cast is exact.
        #[allow(clippy::cast_precision_loss)]
        let off = ap_round((1.0 - t) * self.from_ap.unsigned_abs() as f32);
        let mut wrap = if self.cover {
            div().absolute().top_0().left_0().size_full().flex().flex_col()
        } else {
            div().relative()
        };
        if t < 1.0 {
            wrap = wrap.opacity(t);
        }
        if off > 0 {
            wrap = if self.from_ap > 0 { wrap.top(-ap.n(off)) } else { wrap.top(ap.n(off)) };
        }
        wrap.child(self.child)
    }
}

/// What a surface that has just closed is kept as, so it can play its exit: the last value it showed and when
/// it left. Pure state: the owner draws it with [`Appear::exiting`] and asks for frames while it runs.
#[derive(Debug)]
pub struct Exit<T> {
    held: Option<(T, Instant)>,
}

impl<T> Default for Exit<T> {
    fn default() -> Self {
        Self { held: None }
    }
}

impl<T> Exit<T> {
    /// The surface closed now. With reduced motion nothing is kept: it is a cut.
    pub fn start(&mut self, value: T, reduced: bool, now: Instant) {
        self.held = (!reduced).then_some((value, now));
    }

    /// The surface is back (or was replaced): no exit.
    pub fn cancel(&mut self) {
        self.held = None;
    }

    /// How far the exit is, 0 to 1, in `ms`; `None` at rest, and when it ends the value is dropped.
    pub fn progress(&mut self, ms: u32, now: Instant) -> Option<f32> {
        let (_, left) = self.held.as_ref()?;
        let elapsed = now.saturating_duration_since(*left).as_secs_f32() * 1000.0;
        if ms == 0 || elapsed >= ms as f32 {
            self.held = None;
            return None;
        }
        Some(elapsed / ms as f32)
    }

    /// The value that is leaving.
    pub fn value(&self) -> Option<&T> {
        self.held.as_ref().map(|(value, _)| value)
    }
}

/// The last change of a value kept per element: what it was and when it changed.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Change<T> {
    value: T,
    at: Option<Instant>,
}

/// Milliseconds since `value` last changed for the element `id`, while that is under `span_ms`; `None` at
/// rest, on the first frame and with reduced motion. Asks for frames while it returns `Some` (a glyph swap,
/// a like fill: a few stepped frames, then nothing).
pub fn since_change<T: PartialEq + Copy + 'static>(
    id: impl Into<ElementId>,
    value: T,
    span_ms: u32,
    window: &mut Window,
    cx: &mut App,
) -> Option<u32> {
    let reduced = reduced(cx);
    let state =
        window.use_keyed_state(id.into(), cx, |_, _: &mut Context<Change<T>>| Change { value, at: None });
    let now = Instant::now();
    let change = state.update(cx, |change, _| {
        if change.value != value {
            *change = Change { value, at: (!reduced).then_some(now) };
        }
        *change
    });
    let elapsed = change.at.map(|at| now.saturating_duration_since(at).as_millis())?;
    let elapsed = u32::try_from(elapsed).unwrap_or(u32::MAX);
    let running = elapsed < span_ms;
    keep_running(window, running);
    running.then_some(elapsed)
}

/// A page enter: each section rises `ENTER_RISE_AP` with opacity in `MOTION_ENTER`, staggered by `STAGGER_MS`
/// (at most `STAGGER_MAX_STEPS`). Back and forward use the same move without the rise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enter {
    start: Instant,
    rise: bool,
}

impl Enter {
    /// A new enter, or `None` with reduced motion (the page simply appears).
    pub fn begin(rise: bool, cx: &App) -> Option<Self> {
        (!reduced(cx)).then(|| Self { start: Instant::now(), rise })
    }

    /// The rise (in AP) and opacity of section `ix` at `now`.
    pub fn section(&self, ix: usize, now: Instant) -> (u32, f32) {
        let step = u32::try_from(ix).unwrap_or(u32::MAX).min(STAGGER_MAX_STEPS);
        let begin = self.start + Duration::from_millis(u64::from(step * STAGGER_MS));
        let elapsed = now.saturating_duration_since(begin).as_secs_f32() * 1000.0;
        let t = ease_out((elapsed / MOTION_ENTER.ms as f32).clamp(0.0, 1.0));
        let rise = if self.rise { ap_round((1.0 - t) * ENTER_RISE_AP as f32) } else { 0 };
        (rise, t)
    }

    /// Still moving: the last section has not landed.
    pub fn running(&self, now: Instant) -> bool {
        let total = MOTION_ENTER.ms + STAGGER_MAX_STEPS * STAGGER_MS;
        now.saturating_duration_since(self.start) < Duration::from_millis(u64::from(total))
    }

    /// Section `ix` wrapped in its move (nothing changes once it has landed).
    pub fn wrap(&self, element: AnyElement, ix: usize, ap: Ap, now: Instant) -> AnyElement {
        let (rise, opacity) = self.section(ix, now);
        if rise == 0 && opacity >= 1.0 {
            return element;
        }
        div().relative().top(ap.n(rise)).opacity(opacity).child(element).into_any_element()
    }
}

/// How far item `ix` of a staggered group has landed at `now`: the AP it still has to travel (whole APs, from
/// `from_ap` down to 0) and its opacity. The group started at `start`; each item waits `STAGGER_MS` more than
/// the one before (at most `max_steps` steps) and then moves in `motion`. Pure.
pub fn land(
    start: Instant,
    ix: usize,
    now: Instant,
    motion: Motion,
    from_ap: u32,
    max_steps: u32,
) -> (u32, f32) {
    let step = u32::try_from(ix).unwrap_or(u32::MAX).min(max_steps);
    let begin = start + Duration::from_millis(u64::from(step * STAGGER_MS));
    let elapsed = now.saturating_duration_since(begin).as_secs_f32() * 1000.0;
    let t = ease_out((elapsed / motion.ms.max(1) as f32).clamp(0.0, 1.0));
    (ap_round((1.0 - t) * from_ap as f32), t)
}

/// A staggered group of `max_steps` steps and moves of `motion` is still moving at `now`.
pub fn land_running(start: Instant, now: Instant, motion: Motion, max_steps: u32) -> bool {
    let total = motion.ms + max_steps * STAGGER_MS;
    now.saturating_duration_since(start) < Duration::from_millis(u64::from(total))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn a_tween_eases_to_its_target_and_retargets_from_where_it_is() {
        let t0 = Instant::now();
        let mut tween = Tween::at(0.0);
        assert!(!tween.running(t0));
        assert!(tween.set(1.0, 100, t0));
        assert!(!tween.set(1.0, 100, t0), "same target: nothing to do");
        assert!(tween.running(t0 + MS(50)));
        let half = tween.value(t0 + MS(50));
        assert!(half > 0.5 && half < 1.0, "ease-out is past half way at half time: {half}");
        assert_eq!(tween.value(t0 + MS(100)), 1.0);
        // Back to 0 from the middle: starts where it was.
        tween.set(0.0, 100, t0 + MS(50));
        assert!((tween.value(t0 + MS(50)) - half).abs() < 1e-4);
        assert_eq!(tween.value(t0 + MS(200)), 0.0);
        // Zero duration (reduced motion): the target at once, never running.
        let mut cut = Tween::at(0.0);
        cut.set(1.0, 0, t0);
        assert_eq!(cut.value(t0), 1.0);
        assert!(!cut.running(t0));
    }

    #[test]
    fn a_closed_surface_leaves_for_its_duration_and_then_goes() {
        let t0 = Instant::now();
        let mut exit = Exit::default();
        assert_eq!(exit.progress(100, t0), None, "nothing leaving at rest");
        exit.start("menu", false, t0);
        assert_eq!(exit.value(), Some(&"menu"));
        let half = exit.progress(100, t0 + MS(50));
        assert!(half.is_some_and(|p| (p - 0.5).abs() < 0.01), "{half:?}");
        assert_eq!(exit.progress(100, t0 + MS(100)), None, "done: dropped");
        assert_eq!(exit.value(), None);
        // Reduced motion: a cut, nothing is kept.
        exit.start("menu", true, t0);
        assert_eq!(exit.value(), None);
        // Back before it ended: no exit.
        exit.start("menu", false, t0);
        exit.cancel();
        assert_eq!(exit.progress(100, t0 + MS(10)), None);
    }

    #[test]
    fn progress_steps_in_whole_frames_and_lengths_in_whole_aps() {
        assert_eq!(steps(0.0, 3), 0);
        assert_eq!(steps(0.01, 3), 1);
        assert_eq!(steps(0.5, 3), 2);
        assert_eq!(steps(1.0, 3), 3);
        assert_eq!(steps(f32::NAN, 3), 0);
        assert_eq!(ap_round(1.49), 1);
        assert_eq!(ap_round(1.5), 2);
        assert_eq!(ap_round(-2.0), 0);
    }

    #[test]
    fn sections_enter_staggered_and_land_together_after_the_last_step() {
        let start = Instant::now();
        let enter = Enter { start, rise: true };
        assert_eq!(enter.section(0, start), (ENTER_RISE_AP, 0.0));
        let (rise, opacity) = enter.section(1, start + MS(40));
        assert_eq!((rise, opacity), (ENTER_RISE_AP, 0.0), "the second section starts 40 ms later");
        assert_eq!(enter.section(0, start + MS(360)), (0, 1.0));
        // The seventh and later sections share the sixth step.
        assert_eq!(enter.section(9, start + MS(400)), enter.section(6, start + MS(400)));
        assert!(enter.running(start + MS(599)));
        assert!(!enter.running(start + MS(601)));
        let back = Enter { start, rise: false };
        assert_eq!(back.section(0, start).0, 0, "back and forward do not rise");
    }

    #[test]
    fn a_staggered_item_lands_in_whole_aps_after_its_own_delay() {
        use psytify_design::tokens::motion::MOTION_BASE;
        let start = Instant::now();
        assert_eq!(land(start, 0, start, MOTION_BASE, 4, 3), (4, 0.0));
        // The second item waits one stagger step.
        assert_eq!(land(start, 1, start + MS(40), MOTION_BASE, 4, 3), (4, 0.0));
        let (rise, opacity) = land(start, 0, start + MS(80), MOTION_BASE, 4, 3);
        assert!(rise < 4 && opacity > 0.0 && opacity < 1.0, "half way: {rise} {opacity}");
        assert_eq!(land(start, 0, start + MS(160), MOTION_BASE, 4, 3), (0, 1.0));
        // Past the last step every item shares it.
        assert_eq!(
            land(start, 9, start + MS(150), MOTION_BASE, 4, 3),
            land(start, 3, start + MS(150), MOTION_BASE, 4, 3)
        );
        assert!(land_running(start, start + MS(279), MOTION_BASE, 3));
        assert!(!land_running(start, start + MS(280), MOTION_BASE, 3));
    }
}
