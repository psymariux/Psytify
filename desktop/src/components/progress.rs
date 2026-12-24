//! ProgressBar (seek) and Slider (volume): the same anatomy, a 24 dp hit area around a track that grows
//! from 1 to 2 AP on hover and shows a 2 x 4 AP thumb. Segmenti da sinistra: trascorso `WARM_WHITE`, bufferizzato `IRON`, resto a
//! dither 50 % `CHARCOAL`/`GRAPHITE`. Draggable with the mouse (also outside the track), ←/→ and
//! the wheel for the steps.
//!
//! The value is always 0..=1 and comes from the caller; while dragging, the local value is shown.
//! `on_change` fires at every movement (slider) or only on release (seek, which must not ask the
//! player for a seek at every pixel).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use psytify_core::command::PlaybackCmd;
use psytify_core::player::level::levels;
use psytify_core::player::solco::Solco;
use psytify_core::player::{Clock, smooth_position};

use gpui::{
    App, Bounds, Context, CursorStyle, ElementId, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    RenderOnce, StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, px, size,
};
use psytify_design::tokens::color::{PURE_WHITE, SURFACE_RAISED, WARM_WHITE};
use psytify_design::tokens::motion::MOTION_HOVER;
use psytify_design::tokens::size::{SEEK_HIT_H, VOLUME_W};

use super::control::Preview;
use super::groove::{GroovePaint, paint_groove};
use super::tooltip::TooltipBox;
use crate::core_model::CoreModel;
use crate::motion::{ap_round, follow, reduced};
use crate::theme::md;
use crate::theme::{Ap, dp, to_dp};

/// Callback with the new value (0..=1).
pub type OnValue = Rc<dyn Fn(f32, &mut Window, &mut App)>;
/// Preview text (target time, percentage) for a value 0..=1.
pub type Label = Rc<dyn Fn(f32) -> String>;

/// What a seek asked for, set by the seek line's `on_change`: the track shows it at once, without waiting for
/// the core to answer (see [`PositionTrack`]).
pub type SeekAsked = Rc<Cell<Option<Duration>>>;

/// How long a seek's target is shown on its own if the core never answers.
const SEEK_HOLD: Duration = Duration::from_millis(1500);

/// The position a view draws, frame after frame: the core's clock extrapolated to this frame
/// (`Clock::at`), eased by `smooth_position` when the core re-anchors it, and held on the target of a seek
/// until the core answers, so the line neither jumps back after the release nor skips ahead on a re-anchor.
/// Each view that draws a progress line keeps one and asks for a frame at every draw while the track plays.
#[derive(Default)]
pub struct PositionTrack {
    /// What the last frame drew, and when.
    shown: Option<(Duration, Instant)>,
    asked: SeekAsked,
    /// A seek waiting for the core: the target, the clock it was asked against and when.
    held: Option<(Duration, Clock, Instant)>,
    /// True while a seek hold or clock smoothing needs frame-rate updates.
    smoothing: bool,
}

impl PositionTrack {
    /// The handle the seek line's `on_change` fills with the position it asks for.
    pub fn asked(&self) -> SeekAsked {
        Rc::clone(&self.asked)
    }

    /// True while a recent seek or re-anchor is actively easing toward the target position.
    pub fn is_smoothing(&self) -> bool {
        self.smoothing
    }

    /// Last drawn position (or zero before the first frame).
    pub fn last(&self) -> Duration {
        self.shown.map_or(Duration::ZERO, |(pos, _)| pos)
    }

    /// The position to draw at `now`; `active` is a track playing or paused, `duration` caps it (zero: unknown).
    pub fn at(&mut self, clock: &Clock, active: bool, duration: Duration, now: Instant) -> Duration {
        if let Some(target) = self.asked.take() {
            self.held = Some((target, *clock, now));
        }
        let cap = |position: Duration| if duration.is_zero() { position } else { position.min(duration) };
        if !active {
            self.shown = Some((Duration::ZERO, now));
            self.held = None;
            self.smoothing = false;
            return Duration::ZERO;
        }
        if let Some((target, anchored, since)) = self.held {
            if *clock == anchored && now.saturating_duration_since(since) < SEEK_HOLD {
                let moved = if clock.playing { now.saturating_duration_since(since) } else { Duration::ZERO };
                let position = cap(target + moved);
                self.shown = Some((position, now));
                self.smoothing = true;
                return position;
            }
            self.held = None;
        }
        let target = cap(clock.at(now));
        let position = match self.shown {
            Some((shown, at)) => {
                smooth_position(shown, target, now.saturating_duration_since(at), clock.playing)
            }
            None => target,
        };
        let position = cap(position);
        self.smoothing = position.abs_diff(target) > Duration::from_millis(20);
        self.shown = Some((position, now));
        position
    }
}

/// Steady-state refresh delay during playback: aligned to the next second boundary and capped at
/// 200 ms (5 Hz) so the seekbar moves cleanly and elapsed clocks flip on time without 60+ Hz wakeups.
pub fn playback_step_ms(position: Duration) -> u64 {
    let rem = 1000 - u64::try_from(position.as_millis() % 1000).unwrap_or(0);
    rem.clamp(16, 200)
}

/// The seek line's `on_change` for a track `duration` long: the core is asked to seek and the view's
/// [`PositionTrack`] is told what was asked, so the line stays on the target until the core answers.
pub fn seeker(
    core: Entity<CoreModel>,
    asked: SeekAsked,
    duration: Duration,
) -> impl Fn(f32, &mut Window, &mut App) + 'static {
    move |fraction, _, cx| {
        asked.set(Some(duration.mul_f32(fraction.clamp(0.0, 1.0))));
        core.read(cx).playback(PlaybackCmd::SeekFraction(fraction));
    }
}

/// The played share of a track (0..=1) at `position`.
pub fn fraction_of(position: Duration, duration: Duration) -> f32 {
    if duration.is_zero() { 0.0 } else { (position.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0) }
}

struct TrackState {
    bounds: Bounds<Pixels>,
    drag: Option<f32>,
    hover: Option<f32>,
    focus: FocusHandle,
}

fn frac_at(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    let w = f32::from(bounds.size.width);
    if w <= 0.0 { 0.0 } else { ((f32::from(x - bounds.origin.x)) / w).clamp(0.0, 1.0) }
}

#[derive(IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    value: f32,
    buffered: Option<f32>,
    width: Option<f32>,
    step: f32,
    disabled: bool,
    commit_on_release: bool,
    label: Option<Label>,
    preview: Preview,
    on_change: Option<OnValue>,
    on_commit: Option<OnValue>,
    thumb: bool,
    /// The identity line (D-013): see [`ProgressBar::line`].
    line: bool,
    /// The line's fill in `text-secondary` instead of the accent ([`ProgressBar::neutral`]).
    neutral: bool,
    /// The line's fill in `text-primary` ([`ProgressBar::bright`]).
    bright: bool,
    /// The classic seek line ([`ProgressBar::classic`]).
    classic: bool,
    /// The song's own shape as the line ([`ProgressBar::solco`]): the groove, if any, and whether it plays.
    solco: Option<(Option<Arc<Solco>>, bool)>,
}

impl ProgressBar {
    /// Progress bar: as wide as its container, commits on release, step 2 %.
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Self {
            id: id.into(),
            value: value.clamp(0.0, 1.0),
            buffered: None,
            width: None,
            step: 0.02,
            disabled: false,
            commit_on_release: true,
            label: None,
            preview: Preview::Live,
            on_change: None,
            on_commit: None,
            thumb: false,
            line: false,
            neutral: false,
            bright: false,
            classic: false,
            solco: None,
        }
    }

    /// A fixed width in dp.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// The round thumb always shown, not only under the mouse.
    pub fn thumb(mut self) -> Self {
        self.thumb = true;
        self
    }

    /// The identity line (D-013, player strip and Now panel): a 2 dp line, `border` track and `accent` fill,
    /// that does not grow; a 10 dp round `text-primary` thumb under the mouse, while dragging or with
    /// [`ProgressBar::thumb`]; the keyboard focus draws the outset 2 dp ring around the hit area.
    pub fn line(mut self) -> Self {
        self.line = true;
        self
    }

    /// The identity line with a `text-primary` fill (D-020: the capsule's position line on its bottom edge).
    pub fn bright(mut self) -> Self {
        self.line = true;
        self.bright = true;
        self
    }

    /// The identity line with a `text-secondary` fill (the volume): the accent stays for the playback position.
    pub fn neutral(mut self) -> Self {
        self.line = true;
        self.neutral = true;
        self
    }

    /// The classic seek line (D-031): a straight, fully rounded 4 dp track, the played part `text-primary`
    /// over a faint rest with the buffered part a little lighter, and a round `text-primary` thumb always
    /// shown. Under the mouse or while dragging the track grows to 6 dp and the thumb gets a state disc.
    pub fn classic(mut self) -> Self {
        self.line = true;
        self.thumb = true;
        self.classic = true;
        self
    }

    /// The song's own shape as the seek line (D-055), [`SOLCO_H`] high: the played part in the accent, the bar
    /// under the playhead moving with the sound while `playing`; a white line and the time under the mouse.
    pub fn solco(mut self, groove: Option<Arc<Solco>>, playing: bool) -> Self {
        self.line = true;
        self.solco = Some((groove, playing));
        self
    }

    /// Slider (volume): `VOLUME_W` wide, commits at every movement, step 5 %.
    pub fn slider(id: impl Into<ElementId>, value: f32) -> Self {
        let mut s = Self::new(id, value);
        s.width = Some(VOLUME_W);
        s.step = 0.05;
        s.commit_on_release = false;
        s
    }

    pub fn buffered(mut self, buffered: f32) -> Self {
        self.buffered = Some(buffered.clamp(0.0, 1.0));
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn label(mut self, label: impl Fn(f32) -> String + 'static) -> Self {
        self.label = Some(Rc::new(label));
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// Fires on mouse release, after the last `on_change`: the volume slider sends the volume at
    /// every movement and saves it only here.
    pub fn on_commit(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_commit = Some(Rc::new(handler));
        self
    }
}

/// Paints the Material track: rounded, `onSurface` played part over a translucent rest, the buffered part
/// a little lighter, and a round thumb on hover (the reference design's seek bars: 2 dp at rest, 4 dp under the mouse).
#[allow(clippy::too_many_arguments)]
fn paint_track(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    _ap: Ap,
    value: f32,
    buffered: Option<f32>,
    _head: psytify_design::tokens::color::Rgba,
    track_ap: u32,
    show_thumb: bool,
    disabled: bool,
) {
    let scheme = md::scheme();
    let track_h = if track_ap > 1 { dp(4.0) } else { dp(2.0) };
    let w = bounds.size.width;
    let y = bounds.origin.y + (bounds.size.height - track_h) / 2.0;
    let x0 = bounds.origin.x;
    let radius = track_h / 2.0;
    let bar = |window: &mut Window, from: f32, to: f32, color: gpui::Hsla| {
        if to > from {
            let b = Bounds::new(point(x0 + w * from, y), size(w * (to - from), track_h));
            window.paint_quad(fill(b, color).corner_radii(radius));
        }
    };
    let value = value.clamp(0.0, 1.0);
    bar(window, 0.0, 1.0, md::alpha(scheme.on_surface, 0.24));
    if let Some(buffered) = buffered {
        bar(window, 0.0, buffered.clamp(0.0, 1.0), md::alpha(scheme.on_surface, 0.4));
    }
    let active = if disabled { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.on_surface) };
    bar(window, 0.0, value, active);
    if show_thumb && !disabled {
        let side = dp(12.0);
        let center = point(x0 + w * value, y + track_h / 2.0);
        let b = Bounds::centered_at(center, size(side, side));
        window.paint_quad(fill(b, md::c(scheme.on_surface)).corner_radii(side / 2.0));
    }
}

/// Paints the identity line ([`ProgressBar::line`]).
/// The played part's colour of the identity line.
#[derive(Clone, Copy)]
enum LineFill {
    Accent,
    Neutral,
    Bright,
}

fn paint_line(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    value: f32,
    show_thumb: bool,
    disabled: bool,
    fill_with: LineFill,
) {
    let scheme = md::scheme();
    let track_h = dp(2.0);
    let w = bounds.size.width;
    let y = bounds.origin.y + (bounds.size.height - track_h) / 2.0;
    let x0 = bounds.origin.x;
    let value = value.clamp(0.0, 1.0);
    window.paint_quad(fill(Bounds::new(point(x0, y), size(w, track_h)), md::c(scheme.outline_variant)));
    let played = if disabled {
        md::alpha(scheme.on_surface, 0.38)
    } else {
        match fill_with {
            LineFill::Neutral => md::c(scheme.on_surface_variant),
            LineFill::Bright => md::c(scheme.on_surface),
            LineFill::Accent => md::c(scheme.primary),
        }
    };
    if value > 0.0 {
        window.paint_quad(fill(Bounds::new(point(x0, y), size(w * value, track_h)), played));
    }
    if show_thumb && !disabled {
        let side = dp(10.0);
        let center = point(x0 + w * value, y + track_h / 2.0);
        let b = Bounds::centered_at(center, size(side, side));
        window.paint_quad(fill(b, md::c(scheme.on_surface)).corner_radii(side / 2.0));
    }
}

/// Paints the classic seek line ([`ProgressBar::classic`]).
fn paint_classic(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    value: f32,
    buffered: Option<f32>,
    disabled: bool,
    hovered: bool,
) {
    let scheme = md::scheme();
    let track_h = dp(if hovered { CLASSIC_TRACK_HOVER } else { CLASSIC_TRACK });
    let w = bounds.size.width;
    let x0 = bounds.origin.x;
    let cy = bounds.origin.y + bounds.size.height / 2.0;
    let y = cy - track_h / 2.0;
    let radius = track_h / 2.0;
    let bar = |window: &mut Window, from: f32, to: f32, color: gpui::Hsla| {
        if to > from {
            let b = Bounds::new(point(x0 + w * from, y), size(w * (to - from), track_h));
            window.paint_quad(fill(b, color).corner_radii(radius));
        }
    };
    let value = value.clamp(0.0, 1.0);
    bar(window, 0.0, 1.0, md::alpha(scheme.on_surface, 0.16));
    if let Some(buffered) = buffered {
        bar(window, 0.0, buffered.clamp(0.0, 1.0), md::alpha(scheme.on_surface, 0.3));
    }
    let played = if disabled { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.on_surface) };
    bar(window, 0.0, value, played);
    if disabled {
        return;
    }
    let center = point(x0 + w * value, cy);
    let side = dp(if hovered { CLASSIC_THUMB_HOVER } else { CLASSIC_THUMB });
    if hovered {
        // The hover state layer: a plain translucent disc, no blur.
        let ring = side + dp(10.0);
        let b = Bounds::centered_at(center, size(ring, ring));
        window.paint_quad(fill(b, md::alpha(scheme.on_surface, 0.12)).corner_radii(ring / 2.0));
    }
    let b = Bounds::centered_at(center, size(side, side));
    window.paint_quad(fill(b, md::c(scheme.on_surface)).corner_radii(side / 2.0));
}

/// The height of the song's shape as a seek line, and of its bars (least and most), in dp.
pub const SOLCO_H: f32 = 32.0;
const SOLCO_BARS: (f32, f32) = (3.0, 22.0);
const SOLCO_HANDLE: f32 = 3.0;

/// The classic line's track and thumb, at rest and under the mouse, in dp.
const CLASSIC_TRACK: f32 = 4.0;
const CLASSIC_TRACK_HOVER: f32 = 6.0;
const CLASSIC_THUMB: f32 = 12.0;
const CLASSIC_THUMB_HOVER: f32 = 14.0;

impl RenderOnce for ProgressBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let _ap = Ap::of(window);
        let state: Entity<TrackState> =
            window.use_keyed_state(self.id.clone(), cx, |_, cx: &mut Context<TrackState>| TrackState {
                bounds: Bounds::default(),
                drag: None,
                hover: None,
                // GPUI's Tab reads the stop on the handle: `.tab_stop` on the element alone is ignored with
                // `track_focus`, and Tab would never reach the control.
                focus: cx.focus_handle().tab_stop(true),
            });
        let (drag, hover, focus) = {
            let s = state.read(cx);
            (s.drag, s.hover, s.focus.clone())
        };
        let (hovered, dragging) = match self.preview {
            Preview::Live => (hover.is_some(), drag.is_some()),
            Preview::Rest | Preview::Focused => (false, false),
            Preview::Hover => (true, false),
            Preview::Pressed => (true, true),
        };
        let shown = drag.unwrap_or(self.value);
        // The track grows from 1 to 2 AP on hover (and while dragging), with the thumb once it is 2 AP.
        let grow_id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "grow".into());
        let grow = follow(grow_id, if hovered || dragging { 1.0 } else { 0.0 }, MOTION_HOVER, window, cx);
        let track_ap = 1 + ap_round(grow);
        let head = if hovered || dragging { PURE_WHITE } else { WARM_WHITE };
        let disabled = self.disabled;
        let always_thumb = self.thumb;
        let line = self.line;
        let neutral = self.neutral;
        let bright = self.bright;
        let classic = self.classic;
        let buffered = self.buffered;
        let solco = self.solco;
        let hit_h = if solco.is_some() { SOLCO_H } else { SEEK_HIT_H };
        let still = reduced(cx);
        let pointed = drag.or(hover).filter(|_| hovered || dragging);
        let paint_state = state.clone();
        let track = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                paint_state.update(cx, |s, _| s.bounds = bounds);
                if let Some((groove, playing)) = &solco {
                    // The bar under the playhead is what is being heard, mostly its low and middle.
                    let live = levels()
                        .filter(|_| *playing && !still && !dragging)
                        .map(|[low, middle, _]| 0.15 + 0.85 * low.max(middle * 0.8));
                    let look = GroovePaint { heights: SOLCO_BARS, value: shown, live, disabled, still };
                    paint_groove(window, bounds, groove.as_deref(), look);
                    // Where you are: a white handle over the bars; under the mouse, a faint second one.
                    let handle = |window: &mut Window, at: f32, color: gpui::Hsla| {
                        let handle = size(dp(SOLCO_HANDLE), bounds.size.height - dp(6.0));
                        let x = bounds.origin.x + bounds.size.width * at - handle.width / 2.0;
                        let handle = Bounds::new(point(x, bounds.origin.y + dp(3.0)), handle);
                        window.paint_quad(fill(handle, color).corner_radii(dp(SOLCO_HANDLE / 2.0)));
                    };
                    if let Some(at) = pointed.filter(|_| !dragging) {
                        handle(window, at, md::on_surface().opacity(0.45));
                    }
                    if !disabled {
                        handle(window, shown, md::on_surface());
                    }
                    return;
                }
                if classic {
                    paint_classic(window, bounds, shown, buffered, disabled, hovered || dragging);
                    return;
                }
                if line {
                    let fill = if neutral {
                        LineFill::Neutral
                    } else if bright {
                        LineFill::Bright
                    } else {
                        LineFill::Accent
                    };
                    paint_line(window, bounds, shown, always_thumb || hovered || dragging, disabled, fill);
                    return;
                }
                let ap = Ap::of(window);
                paint_track(
                    window,
                    bounds,
                    ap,
                    shown,
                    buffered,
                    head,
                    track_ap,
                    always_thumb || track_ap > 1,
                    disabled,
                );
            },
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full();

        let mut root = div().id(self.id.clone()).relative().h(dp(hit_h)).flex_none();
        root = match self.width {
            Some(w) => root.w(dp(w)),
            None => root.w_full(),
        };
        if self.disabled {
            return root.child(track).into_any_element();
        }
        let on_change = self.on_change.clone();
        let on_commit = self.on_commit.clone();
        let commit_on_release = self.commit_on_release;
        let step = self.step;
        let (down, wheel, key, mv) = (state.clone(), state.clone(), state.clone(), state.clone());
        // Global drag listeners: they exist only while dragging.
        let drag_listeners = {
            let state = state.clone();
            let on_change = on_change.clone();
            let on_commit = on_commit.clone();
            canvas(
                |_, _, _| (),
                move |_, (), window, _| {
                    if !dragging || drag.is_none() {
                        return;
                    }
                    let (move_state, move_change) = (state.clone(), on_change.clone());
                    window.on_mouse_event(move |event: &MouseMoveEvent, _, window, cx| {
                        let frac = frac_at(move_state.read(cx).bounds, event.position.x);
                        move_state.update(cx, |s, cx| {
                            s.drag = Some(frac);
                            cx.notify();
                        });
                        if !commit_on_release && let Some(f) = &move_change {
                            f(frac, window, cx);
                        }
                    });
                    let (up_state, up_change, up_commit) =
                        (state.clone(), on_change.clone(), on_commit.clone());
                    window.on_mouse_event(move |event: &MouseUpEvent, _, window, cx| {
                        let frac = frac_at(up_state.read(cx).bounds, event.position.x);
                        up_state.update(cx, |s, cx| {
                            s.drag = None;
                            cx.notify();
                        });
                        if let Some(f) = &up_change {
                            f(frac, window, cx);
                        }
                        if let Some(f) = &up_commit {
                            f(frac, window, cx);
                        }
                    });
                },
            )
            .absolute()
        };
        let key_change = on_change.clone();
        let wheel_change = on_change.clone();
        let down_change = on_change.clone();
        // The wheel and the arrows have no release: each step is already a final value.
        let key_commit = on_commit.clone();
        let wheel_commit = on_commit.clone();
        let value = self.value;
        if line {
            let radius = if self.classic {
                psytify_design::identity::shape::ROUND
            } else {
                psytify_design::identity::shape::S
            };
            root = root.child(crate::md::shape::focus_ring(radius, focus.clone()));
        }
        let mut root = root
            .track_focus(&focus)
            .tab_stop(true)
            .cursor(CursorStyle::PointingHand)
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                let frac = frac_at(down.read(cx).bounds, event.position.x);
                down.update(cx, |s, cx| {
                    s.drag = Some(frac);
                    cx.notify();
                });
                if !commit_on_release && let Some(f) = &down_change {
                    f(frac, window, cx);
                }
            })
            .on_mouse_move(move |event: &MouseMoveEvent, _, cx| {
                let frac = frac_at(mv.read(cx).bounds, event.position.x);
                mv.update(cx, |s, cx| {
                    s.hover = Some(frac);
                    cx.notify();
                });
            })
            .on_hover({
                let state = state.clone();
                move |hovering, _, cx| {
                    if !*hovering {
                        state.update(cx, |s, cx| {
                            s.hover = None;
                            cx.notify();
                        });
                    }
                }
            })
            .on_scroll(move |event, window, cx| {
                let dy = f32::from(event.delta.pixel_delta(px(16.0)).y);
                if dy == 0.0 {
                    return;
                }
                let current = wheel.read(cx).drag.unwrap_or(value);
                let next = (current + dy.signum() * 0.05).clamp(0.0, 1.0);
                if let Some(f) = &wheel_change {
                    f(next, window, cx);
                }
                if let Some(f) = &wheel_commit {
                    f(next, window, cx);
                }
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let dir = match event.keystroke.key.as_str() {
                    "left" => -1.0,
                    "right" => 1.0,
                    _ => return,
                };
                let _ = &key;
                let next = (value + dir * step).clamp(0.0, 1.0);
                if let Some(f) = &key_change {
                    f(next, window, cx);
                }
                if let Some(f) = &key_commit {
                    f(next, window, cx);
                }
            })
            .child(track)
            .child(drag_listeners);
        // Preview (time or percentage) above the pointer, while hovering or dragging.
        if let (Some(label), true) = (&self.label, hovered || dragging) {
            let frac = drag.or(hover).unwrap_or(self.value);
            let width = to_dp(state.read(cx).bounds.size.width);
            root = root.child(
                div()
                    .absolute()
                    .bottom(dp(hit_h))
                    .left(dp((width * frac - 24.0).max(0.0)))
                    .child(TooltipBox::new(label(frac))),
            );
        }
        let _ = (SURFACE_RAISED, focus);
        root.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock_at(position_ms: u64, at: Instant, playing: bool) -> Clock {
        let position = Duration::from_millis(position_ms);
        if playing { Clock::running(position, at) } else { Clock::paused(position, at) }
    }

    #[test]
    fn steady_playback_wakes_the_view_at_most_five_times_a_second() {
        // Walk ten seconds of playback the way the views do: draw, ask for the next wakeup, jump there.
        let mut position_ms = 0u64;
        let mut wakeups = 0u32;
        while position_ms < 10_000 {
            position_ms += playback_step_ms(Duration::from_millis(position_ms));
            wakeups += 1;
        }
        assert!(wakeups <= 55, "{wakeups} wakeups in 10 s");
        // A second boundary is never overshot by more than a frame: the elapsed clock flips on time.
        assert_eq!(playback_step_ms(Duration::from_millis(1_990)), 16);
        assert_eq!(playback_step_ms(Duration::from_millis(1_000)), 200);
    }

    #[test]
    fn the_track_follows_the_clock_frame_by_frame() {
        let t0 = Instant::now();
        let clock = clock_at(10_000, t0, true);
        let total = Duration::from_secs(200);
        let mut track = PositionTrack::default();
        let mut last = track.at(&clock, true, total, t0);
        assert_eq!(last, Duration::from_secs(10));
        for frame in 1..=120_u64 {
            let now = t0 + Duration::from_millis(frame * 16);
            let position = track.at(&clock, true, total, now);
            assert_eq!(position - last, Duration::from_millis(16), "frame {frame}: one frame of motion");
            last = position;
        }
    }

    #[test]
    fn a_reanchor_is_absorbed_and_a_pause_or_a_stop_land_at_once() {
        let t0 = Instant::now();
        let total = Duration::from_secs(200);
        let mut track = PositionTrack::default();
        track.at(&clock_at(10_000, t0, true), true, total, t0);
        // 400 ms into the track the core re-anchors 300 ms ahead: the next frames do not jump.
        let t1 = t0 + Duration::from_millis(400);
        let before = track.at(&clock_at(10_000, t0, true), true, total, t1);
        let after = track.at(&clock_at(10_700, t1, true), true, total, t1 + Duration::from_millis(16));
        assert!(after - before <= Duration::from_millis(24), "{before:?} -> {after:?}");
        // A pause lands on the paused position.
        let paused = track.at(&clock_at(10_500, t1, false), true, total, t1 + Duration::from_millis(32));
        assert_eq!(paused, Duration::from_millis(10_500));
        // Nothing playing: zero.
        assert_eq!(track.at(&Clock::default(), false, total, t1), Duration::ZERO);
    }

    #[test]
    fn a_seek_is_shown_at_once_and_kept_until_the_core_answers() {
        let t0 = Instant::now();
        let total = Duration::from_secs(200);
        let old = clock_at(10_000, t0, true);
        let mut track = PositionTrack::default();
        track.at(&old, true, total, t0);
        track.asked().set(Some(Duration::from_secs(120)));
        let t1 = t0 + Duration::from_millis(100);
        assert_eq!(
            track.at(&old, true, total, t1),
            Duration::from_secs(120),
            "the target, not the old position"
        );
        let t2 = t1 + Duration::from_millis(50);
        assert_eq!(track.at(&old, true, total, t2), Duration::from_millis(120_050), "and it keeps moving");
        // The core answers: the line carries on from there.
        let answer = clock_at(120_030, t2, true);
        let t3 = t2 + Duration::from_millis(16);
        let position = track.at(&answer, true, total, t3);
        assert!(
            position.abs_diff(Duration::from_millis(120_066)) < Duration::from_millis(30),
            "{position:?}"
        );
        // A core that never answers does not hold the line forever.
        track.asked().set(Some(Duration::from_secs(50)));
        let stuck = t3 + SEEK_HOLD + Duration::from_millis(1);
        track.at(&answer, true, total, t3);
        assert_eq!(track.at(&answer, true, total, stuck), clock_at(120_030, t2, true).at(stuck));
    }

    #[test]
    fn the_position_never_passes_the_end() {
        let t0 = Instant::now();
        let total = Duration::from_secs(30);
        let mut track = PositionTrack::default();
        let clock = clock_at(29_900, t0, true);
        let position = track.at(&clock, true, total, t0 + Duration::from_secs(5));
        assert_eq!(position, total);
        assert_eq!(fraction_of(position, total), 1.0);
        assert_eq!(fraction_of(position, Duration::ZERO), 0.0);
    }

    #[test]
    fn pointer_position_maps_to_a_clamped_fraction() {
        let bounds = Bounds::new(point(px(100.0), px(0.0)), size(px(200.0), px(24.0)));
        assert_eq!(frac_at(bounds, px(100.0)), 0.0);
        assert_eq!(frac_at(bounds, px(200.0)), 0.5);
        assert_eq!(frac_at(bounds, px(300.0)), 1.0);
        assert_eq!(frac_at(bounds, px(-50.0)), 0.0);
        assert_eq!(frac_at(bounds, px(900.0)), 1.0);
        assert_eq!(frac_at(Bounds::default(), px(10.0)), 0.0);
    }
}
