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
use std::time::Duration;

use gpui::{
    App, Bounds, Context, CursorStyle, ElementId, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    RenderOnce, StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, px, size,
};
use psytify_design::tokens::color::{PURE_WHITE, SURFACE_RAISED, WARM_WHITE};
use psytify_design::tokens::motion::MOTION_HOVER;
use psytify_design::tokens::size::{SEEK_HIT_H, VOLUME_W};

use super::control::Preview;
use super::tooltip::TooltipBox;
use crate::motion::{ap_round, follow};
use crate::theme::md;
use crate::theme::{Ap, dp, to_dp};

/// Callback with the new value (0..=1).
pub type OnValue = Rc<dyn Fn(f32, &mut Window, &mut App)>;
/// Preview text (target time, percentage) for a value 0..=1.
pub type Label = Rc<dyn Fn(f32) -> String>;

/// The device-pixel width of a progress line, written by the line at each paint and read by the view's
/// progress timer.
pub type LineWidth = Rc<Cell<f32>>;

/// Gates the 250 ms progress timer of a view: a tick asks for a frame only when it would show something new,
/// the second of the clock or one device pixel of the line. GPUI redraws the whole window at every frame, so
/// on a 150 s track and a 300 px line (2 px/s) most ticks would repaint every pixel for nothing.
#[derive(Default)]
pub struct ProgressTick {
    shown: Option<(u64, u32)>,
}

impl ProgressTick {
    /// Whether this tick changes what the view shows. `line_px` is the line's width in device pixels (0 before
    /// its first paint: every tick is due).
    pub fn due(&mut self, position: Duration, duration: Duration, line_px: f32) -> bool {
        if line_px <= 0.0 {
            return true;
        }
        let step = if duration.is_zero() {
            0
        } else {
            let fraction = (position.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
            (fraction * line_px) as u32
        };
        let key = (position.as_secs(), step);
        if self.shown == Some(key) {
            return false;
        }
        self.shown = Some(key);
        true
    }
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
    width_out: Option<LineWidth>,
    thumb: bool,
    /// The identity line (D-013): see [`ProgressBar::line`].
    line: bool,
    /// The line's fill in `text-secondary` instead of the accent ([`ProgressBar::neutral`]).
    neutral: bool,
    /// The line's fill in `text-primary` ([`ProgressBar::bright`]).
    bright: bool,
    /// The Moonlit seek line ([`ProgressBar::wave`]).
    wave: Option<Wave>,
}

/// The Moonlit seek line (D-017): the played part a gentle sine, the rest a flat faint line, a round thumb.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wave {
    /// The sine's phase in radians: the caller moves it with the position, so it drifts while playing.
    phase: f32,
    /// The colour the played part starts from (the cover's light), easing into `text-primary`.
    tint: gpui::Hsla,
}

/// The wave's half height and wavelength in dp.
const WAVE_AMPLITUDE: f32 = 3.0;
const WAVE_LENGTH: f32 = 41.0;
/// The wave's stroke in dp.
const WAVE_STROKE: f32 = 3.0;

/// The wave's offset at `x` dp of a played part `played` dp long: the sine, eased to zero over the first
/// and the last few dp so it leaves the start and meets the thumb on the centre line. Pure.
pub fn wave_offset(x: f32, played: f32, phase: f32) -> f32 {
    let ease = |d: f32, span: f32| {
        let t = (d / span).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let envelope = ease(x, 10.0) * ease(played - x, 14.0);
    (x / WAVE_LENGTH * std::f32::consts::TAU + phase).sin() * WAVE_AMPLITUDE * envelope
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
            width_out: None,
            thumb: false,
            line: false,
            neutral: false,
            bright: false,
            wave: None,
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

    /// The Moonlit seek line (D-017): the played part a gentle sine wave from `tint` into `text-primary`, the
    /// rest a flat faint line, a round `text-primary` thumb always shown. `phase` (radians) is the wave's
    /// drift: the caller moves it with the playback position and keeps it still under reduced motion.
    pub fn wave(mut self, phase: f32, tint: gpui::Hsla) -> Self {
        self.line = true;
        self.thumb = true;
        self.wave = Some(Wave { phase, tint });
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

    /// Writes the line's device-pixel width into `width` at each paint (for [`ProgressTick`]).
    pub fn width_out(mut self, width: LineWidth) -> Self {
        self.width_out = Some(width);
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

/// Paints the Moonlit seek line ([`ProgressBar::wave`]).
fn paint_wave(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    value: f32,
    wave: Wave,
    disabled: bool,
    hovered: bool,
) {
    use gpui::PathBuilder;
    let scheme = md::scheme();
    let unit = f32::from(dp(1.0));
    let w = f32::from(bounds.size.width);
    let x0 = f32::from(bounds.origin.x);
    let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.0;
    let value = value.clamp(0.0, 1.0);
    let thumb_x = x0 + w * value;
    let stroke = px(WAVE_STROKE * unit);
    // The rest: a flat faint line with round ends.
    if value < 1.0 {
        let mut rest = PathBuilder::stroke(stroke);
        rest.move_to(point(px(thumb_x), px(cy)));
        rest.line_to(point(px(x0 + w), px(cy)));
        if let Ok(path) = rest.build() {
            window.paint_path(path, md::alpha(scheme.on_surface, 0.12));
        }
    }
    // The played part: short strokes so the colour can ease from the cover's light into `text-primary`.
    let played = w * value / unit;
    if played > 0.5 {
        let end = if disabled { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.on_surface) };
        let start = if disabled { end } else { wave.tint };
        let pieces = ((played / 6.0).ceil() as usize).max(1);
        let at = |d: f32| point(px(x0 + d * unit), px(cy + wave_offset(d, played, wave.phase) * unit));
        for piece in 0..pieces {
            let (a, b) = (piece as f32 * played / pieces as f32, (piece + 1) as f32 * played / pieces as f32);
            let mut path = PathBuilder::stroke(stroke);
            path.move_to(at(a));
            let steps = 4;
            for step in 1..=steps {
                path.line_to(at(a + (b - a) * step as f32 / steps as f32));
            }
            let t = (a + b) / 2.0 / played.max(1.0);
            let color = gpui::Hsla {
                h: if t < 0.5 { start.h } else { end.h },
                s: start.s + (end.s - start.s) * t,
                l: start.l + (end.l - start.l) * t,
                a: (start.a * 0.7) + (end.a - start.a * 0.7) * t,
            };
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
    }
    if !disabled {
        let side = (if hovered { 16.0 } else { 14.0 }) * unit;
        let center = point(px(thumb_x), px(cy));
        if hovered {
            // The hover state layer (a plain translucent disc, no blur); at rest the thumb is bare.
            let ring = Bounds::centered_at(center, size(px(side + 10.0 * unit), px(side + 10.0 * unit)));
            window.paint_quad(
                fill(ring, md::alpha(scheme.on_surface, 0.12)).corner_radii(px((side + 10.0 * unit) / 2.0)),
            );
        }
        let b = Bounds::centered_at(center, size(px(side), px(side)));
        window.paint_quad(fill(b, md::c(scheme.on_surface)).corner_radii(px(side / 2.0)));
    }
}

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
        let wave = self.wave;
        let buffered = self.buffered;
        let paint_state = state.clone();
        let width_out = self.width_out.clone();
        let track = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                paint_state.update(cx, |s, _| s.bounds = bounds);
                if let Some(width) = &width_out {
                    width.set(f32::from(bounds.size.width) * window.scale_factor());
                }
                if let Some(wave) = wave {
                    paint_wave(window, bounds, shown, wave, disabled, hovered || dragging);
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

        let mut root = div().id(self.id.clone()).relative().h(dp(SEEK_HIT_H)).flex_none();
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
            let radius = if self.wave.is_some() {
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
                    .bottom(dp(SEEK_HIT_H))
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

    #[test]
    fn a_tick_is_due_only_for_a_new_second_or_pixel() {
        let mut tick = ProgressTick::default();
        let total = Duration::from_secs(150);
        let ms = Duration::from_millis;
        // 300 px over 150 s: one pixel every 500 ms.
        assert!(tick.due(ms(10_000), total, 300.0));
        assert!(!tick.due(ms(10_250), total, 300.0));
        assert!(tick.due(ms(10_600), total, 300.0));
        assert!(!tick.due(ms(10_800), total, 300.0));
        assert!(tick.due(ms(11_000), total, 300.0));
        // Before the line's first paint every tick draws.
        assert!(tick.due(ms(11_000), total, 0.0));
    }

    #[test]
    fn the_wave_leaves_the_start_and_meets_the_thumb_on_the_centre_line() {
        assert!(wave_offset(0.0, 120.0, 1.3).abs() < 1e-4);
        assert!(wave_offset(120.0, 120.0, 0.7).abs() < 1e-4);
        let peak = (0..1200).map(|i| wave_offset(i as f32 / 10.0, 120.0, 0.0).abs()).fold(0.0, f32::max);
        assert!(peak <= WAVE_AMPLITUDE + 1e-4 && peak > WAVE_AMPLITUDE * 0.8);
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
