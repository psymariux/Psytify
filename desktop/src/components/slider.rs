//! Vertical slider bank (the equaliser bands in the settings), in the Moonlit language (D-017): each band is
//! a soft pill track ([`BAND_TRACK_W`] wide, [`BAND_TRACK`] tall, a faint `text-primary` wash) inside a
//! pill-shaped hit area as wide as an icon button. With a reference (`tick`, 0 dB) the filled part runs from
//! the reference to the value, so a cut and a boost read at a glance; without one it rises from the foot. A
//! round thumb always marks the value (`text-primary`, flat) and grows a little on hover and while
//! dragging; a small dot marks the reference on each track. Under each band the value (numeric) and the name
//! (metadata). Focus: the ring around the band's pill; up and down arrows move it by `step`.
//!
//! The value is 0..=1 and comes from the caller; while dragging the local one is shown.
//! `on_change` fires at every movement, `on_commit` on release (and at every wheel or arrow step, which
//! have no release): the equaliser is heard at once and saved only once.

use std::rc::Rc;

use gpui::{
    App, Bounds, Context, CursorStyle, ElementId, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, px,
};
use psytify_design::identity;
use psytify_design::tokens::size::ICON_BUTTON;

use super::control::Preview;
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::md;
use crate::theme::{IdText, dp, r};

/// The height of a band's track (dp): tall enough for half-dB steps under the pointer.
pub const BAND_TRACK: f32 = 152.0;
/// The width of a band's soft pill track (dp).
pub const BAND_TRACK_W: f32 = 6.0;
/// The thumb's diameter at rest and when lit (hover, drag), in dp.
const THUMB: f32 = 14.0;
const THUMB_LIT: f32 = 18.0;
/// The room above and below the track inside the band's pill, so the thumb never leaves it.
const BAND_PAD: f32 = THUMB_LIT / 2.0 + 4.0;

/// The alpha of a disabled control's ink, as `Toggle` and the other controls use.
const DISABLED_ALPHA: f32 = 0.38;

/// Callback with the band and the new value (0..=1).
pub type OnBand = Rc<dyn Fn(usize, f32, &mut Window, &mut App)>;

struct SliderState {
    bounds: Bounds<Pixels>,
    drag: Option<f32>,
    hover: bool,
    focus: FocusHandle,
}

/// The value under the pointer: 1 at the top, 0 at the bottom.
fn frac_at(bounds: Bounds<Pixels>, y: Pixels) -> f32 {
    let h = f32::from(bounds.size.height);
    if h <= 0.0 { 0.0 } else { (1.0 - f32::from(y - bounds.origin.y) / h).clamp(0.0, 1.0) }
}

/// The bank: a value, a value label and a name per slider.
#[derive(IntoElement)]
pub struct SliderBank {
    id: ElementId,
    values: Vec<f32>,
    values_text: Vec<SharedString>,
    names: Vec<SharedString>,
    tick: Option<f32>,
    step: f32,
    disabled: bool,
    previews: Vec<(usize, Preview)>,
    on_change: Option<OnBand>,
    on_commit: Option<OnBand>,
}

impl SliderBank {
    pub fn new(id: impl Into<ElementId>, values: Vec<f32>) -> Self {
        Self {
            id: id.into(),
            values: values.into_iter().map(|v| v.clamp(0.0, 1.0)).collect(),
            values_text: Vec::new(),
            names: Vec::new(),
            tick: None,
            step: 0.05,
            disabled: false,
            previews: Vec::new(),
            on_change: None,
            on_commit: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The value text under each slider («+3», «0»), already ready.
    pub fn values_text(mut self, texts: Vec<SharedString>) -> Self {
        self.values_text = texts;
        self
    }

    /// The name under the value («31», «1k»).
    pub fn names(mut self, names: Vec<SharedString>) -> Self {
        self.names = names;
        self
    }

    /// The reference line (0 dB) across the whole bank.
    pub fn tick(mut self, at: f32) -> Self {
        self.tick = Some(at.clamp(0.0, 1.0));
        self
    }

    /// Il passo di frecce e rotella.
    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    /// Gallery only: the state of a slider.
    pub fn preview(mut self, band: usize, preview: Preview) -> Self {
        self.previews.push((band, preview));
        self
    }

    pub fn on_change(mut self, handler: impl Fn(usize, f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    pub fn on_commit(mut self, handler: impl Fn(usize, f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_commit = Some(Rc::new(handler));
        self
    }
}

/// The filled span of a band, as fractions from the top of the track: from the reference `tick` (or the
/// foot) to `value`. Pure.
fn filled_span(value: f32, tick: Option<f32>) -> (f32, f32) {
    let from = tick.unwrap_or(0.0);
    let (low, high) = if value >= from { (from, value) } else { (value, from) };
    (1.0 - high, 1.0 - low)
}

struct BandOptions {
    index: usize,
    value: f32,
    tick: Option<f32>,
    step: f32,
    disabled: bool,
    preview: Preview,
    on_change: Option<OnBand>,
    on_commit: Option<OnBand>,
}

/// One vertical slider of the bank.
fn band(id: ElementId, opts: BandOptions, window: &mut Window, cx: &mut App) -> gpui::Stateful<gpui::Div> {
    let BandOptions { index, value, tick, step, disabled, preview, on_change, on_commit } = opts;
    let state: Entity<SliderState> =
        window.use_keyed_state(id.clone(), cx, |_, cx: &mut Context<SliderState>| SliderState {
            bounds: Bounds::default(),
            drag: None,
            hover: false,
            // GPUI's Tab reads the stop on the handle: `.tab_stop` on the element alone is ignored with
            // `track_focus`, and Tab would never reach the control.
            focus: cx.focus_handle().tab_stop(!disabled),
        });
    let (drag, hover, focus) = {
        let s = state.read(cx);
        (s.drag, s.hover, s.focus.clone())
    };
    let (hovered, dragging) = if disabled {
        (false, false)
    } else {
        match preview {
            Preview::Live => (hover, drag.is_some()),
            Preview::Rest | Preview::Focused => (false, false),
            Preview::Hover => (true, false),
            Preview::Pressed => (true, true),
        }
    };
    let shown = if disabled { value } else { drag.unwrap_or(value) };
    let lit = hovered || dragging;
    let scheme = md::scheme();
    let bounds_state = state.clone();
    // The track's bounds, for the pointer: the pill track's full height.
    let measure = canvas(
        |_, _, _| (),
        move |bounds, (), _, cx| {
            bounds_state.update(cx, |s, _| s.bounds = bounds);
        },
    )
    .absolute()
    .top(px(0.0))
    .left(px(0.0))
    .size_full();
    let (top, bottom) = filled_span(shown, tick);
    let x = (ICON_BUTTON - BAND_TRACK_W) / 2.0;
    let pill = |top: f32, height: f32| {
        div()
            .absolute()
            .left(dp(x))
            .top(dp(top))
            .w(dp(BAND_TRACK_W))
            .h(dp(height))
            .rounded(r(identity::shape::PILL))
    };
    // Disabled: the fill, the dot and the thumb dim to the disabled ink, the faint track stays.
    let (fill, ink) = if disabled {
        (md::alpha(scheme.on_surface, DISABLED_ALPHA), md::alpha(scheme.on_surface, DISABLED_ALPHA))
    } else {
        (md::alpha(scheme.on_surface, if lit { 0.95 } else { 0.78 }), md::c(scheme.on_surface))
    };
    let thumb_side = if lit { THUMB_LIT } else { THUMB };
    let thumb_y = (1.0 - shown) * BAND_TRACK - thumb_side / 2.0;
    let mut track = div()
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .top(dp(BAND_PAD))
        .h(dp(BAND_TRACK))
        .child(pill(0.0, BAND_TRACK).bg(md::alpha(scheme.on_surface, if lit { 0.16 } else { 0.10 })))
        .child(pill(top * BAND_TRACK, ((bottom - top) * BAND_TRACK).max(0.0)).bg(fill));
    if let Some(tick) = tick {
        let dot = 4.0;
        track = track.child(
            div()
                .absolute()
                .left(dp((ICON_BUTTON - dot) / 2.0))
                .top(dp((1.0 - tick) * BAND_TRACK - dot / 2.0))
                .size(dp(dot))
                .rounded(r(identity::shape::ROUND))
                .bg(if disabled {
                    md::alpha(scheme.on_surface_variant, DISABLED_ALPHA)
                } else {
                    md::c(scheme.on_surface_variant)
                }),
        );
    }
    let track = track.child(measure).child(
        div()
            .absolute()
            .left(dp((ICON_BUTTON - thumb_side) / 2.0))
            .top(dp(thumb_y))
            .size(dp(thumb_side))
            .rounded(r(identity::shape::ROUND))
            .bg(ink),
    );
    // The global drag listeners exist only while dragging.
    let drag_listeners = {
        let state = state.clone();
        let on_change = on_change.clone();
        let on_commit = on_commit.clone();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if drag.is_none() {
                    return;
                }
                let (move_state, move_change) = (state.clone(), on_change.clone());
                window.on_mouse_event(move |event: &MouseMoveEvent, _, window, cx| {
                    let frac = frac_at(move_state.read(cx).bounds, event.position.y);
                    move_state.update(cx, |s, cx| {
                        s.drag = Some(frac);
                        cx.notify();
                    });
                    if let Some(f) = &move_change {
                        f(index, frac, window, cx);
                    }
                });
                let (up_state, up_commit) = (state.clone(), on_commit.clone());
                window.on_mouse_event(move |event: &MouseUpEvent, _, window, cx| {
                    let frac = frac_at(up_state.read(cx).bounds, event.position.y);
                    let was_dragging = up_state.update(cx, |s, cx| {
                        let was = s.drag.take().is_some();
                        cx.notify();
                        was
                    });
                    if was_dragging && let Some(f) = &up_commit {
                        f(index, frac, window, cx);
                    }
                });
            },
        )
        .absolute()
    };
    let down = state.clone();
    let hover_state = state.clone();
    let wheel = state.clone();
    let (down_change, wheel_change, key_change) = (on_change.clone(), on_change.clone(), on_change);
    let (wheel_commit, key_commit) = (on_commit.clone(), on_commit);
    let ring = if preview == Preview::Focused {
        static_ring(identity::shape::PILL)
    } else {
        focus_ring(identity::shape::PILL, focus.clone())
    };
    let mut base = div()
        .id(id)
        .relative()
        .w(dp(ICON_BUTTON))
        .h(dp(BAND_TRACK + 2.0 * BAND_PAD))
        .rounded(r(identity::shape::PILL))
        .flex_none();
    if !disabled {
        base = base
            .track_focus(&focus)
            .tab_stop(true)
            .cursor(CursorStyle::PointingHand)
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                let frac = frac_at(down.read(cx).bounds, event.position.y);
                down.update(cx, |s, cx| {
                    s.drag = Some(frac);
                    cx.notify();
                });
                if let Some(f) = &down_change {
                    f(index, frac, window, cx);
                }
            })
            .on_hover(move |hovering, _, cx| {
                hover_state.update(cx, |s, cx| {
                    if s.hover != *hovering {
                        s.hover = *hovering;
                        cx.notify();
                    }
                });
            })
            .on_scroll(move |event, window, cx| {
                let dy = f32::from(event.delta.pixel_delta(px(16.0)).y);
                if dy == 0.0 {
                    return;
                }
                let current = wheel.read(cx).drag.unwrap_or(value);
                let next = (current + dy.signum() * step).clamp(0.0, 1.0);
                if let Some(f) = &wheel_change {
                    f(index, next, window, cx);
                }
                if let Some(f) = &wheel_commit {
                    f(index, next, window, cx);
                }
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let dir = match event.keystroke.key.as_str() {
                    "down" => -1.0,
                    "up" => 1.0,
                    _ => return,
                };
                let next = (value + dir * step).clamp(0.0, 1.0);
                if let Some(f) = &key_change {
                    f(index, next, window, cx);
                }
                if let Some(f) = &key_commit {
                    f(index, next, window, cx);
                }
                cx.stop_propagation();
            });
    }
    base.child(track).child(drag_listeners).child(ring)
}

impl RenderOnce for SliderBank {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let mut columns = div().relative().flex().items_start().gap(dp(identity::space::S4));
        for (ix, value) in self.values.iter().copied().enumerate() {
            let preview =
                self.previews.iter().find(|(band_ix, _)| *band_ix == ix).map_or(Preview::Live, |(_, p)| *p);
            let slider = band(
                (self.id.clone(), SharedString::from(format!("band-{ix}"))).into(),
                BandOptions {
                    index: ix,
                    value,
                    tick: self.tick,
                    step: self.step,
                    disabled: self.disabled,
                    preview,
                    on_change: self.on_change.clone(),
                    on_commit: self.on_commit.clone(),
                },
                window,
                cx,
            );
            let value_text = self.values_text.get(ix).cloned().unwrap_or_default();
            let name = self.names.get(ix).cloned().unwrap_or_default();
            columns = columns.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(dp(identity::space::S1))
                    .child(slider)
                    .child(
                        div()
                            .pt(dp(identity::space::S1))
                            .id_type(identity::typography::NUMERIC)
                            .text_color(if self.disabled {
                                md::alpha(scheme.on_surface, DISABLED_ALPHA)
                            } else {
                                md::c(scheme.on_surface)
                            })
                            .child(value_text),
                    )
                    .child(
                        div()
                            .id_type(identity::typography::METADATA)
                            .text_color(if self.disabled {
                                md::alpha(scheme.on_surface_variant, DISABLED_ALPHA)
                            } else {
                                md::c(scheme.on_surface_variant)
                            })
                            .child(name),
                    ),
            );
        }
        columns
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn the_fill_runs_from_the_reference_to_the_value() {
        assert_eq!(filled_span(0.75, Some(0.5)), (0.25, 0.5), "a boost fills above the 0 dB dot");
        assert_eq!(filled_span(0.25, Some(0.5)), (0.5, 0.75), "a cut fills below it");
        assert_eq!(filled_span(0.5, Some(0.5)), (0.5, 0.5), "flat: nothing filled");
        assert_eq!(filled_span(0.3, None), (0.7, 1.0), "without a reference it rises from the foot");
    }

    #[test]
    fn the_top_of_the_track_is_one_and_the_bottom_is_zero() {
        let bounds = Bounds::new(point(px(0.0), px(100.0)), size(px(32.0), px(128.0)));
        assert_eq!(frac_at(bounds, px(100.0)), 1.0);
        assert_eq!(frac_at(bounds, px(228.0)), 0.0);
        assert_eq!(frac_at(bounds, px(164.0)), 0.5);
        assert_eq!(frac_at(bounds, px(0.0)), 1.0, "sopra il binario resta in cima");
        assert_eq!(frac_at(bounds, px(900.0)), 0.0);
        assert_eq!(frac_at(Bounds::default(), px(10.0)), 0.0);
    }
}
