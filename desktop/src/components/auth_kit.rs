//! The pieces of the sign-in screen that the kit does not have: the segmented tabs, the tonal
//! provider button and the animated check of the confirmation. Colours and type come from `theme::md`.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, Bounds, ElementId, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, RenderOnce, SharedString,
    Styled, Window, canvas, div, point, px,
};

use super::control::{Preview, wire, with_click};
use crate::md::anim::request_refresh;
use crate::theme::dp;
use crate::theme::md::{self, MdText};

/// A brand mark SVG, `size` dp, in `color`.
pub fn icon(svg: &'static [u8], size: f32, color: Hsla) -> gpui::Svg {
    gpui::svg().data(svg).flex_none().size(dp(size)).text_color(color)
}

pub type OnSelect = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Two or three tabs as one pill: the selected one is a `secondaryContainer` capsule inside a
/// `surfaceContainerHigh` track.
#[derive(IntoElement)]
pub struct Segmented {
    id: &'static str,
    labels: Vec<SharedString>,
    selected: usize,
    disabled: bool,
    on_select: Option<OnSelect>,
}

impl Segmented {
    pub fn new(id: &'static str, labels: Vec<SharedString>, selected: usize) -> Self {
        Self { id, labels, selected, disabled: false, on_select: None }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let mut track = div()
            .w_full()
            .h(dp(48.0))
            .p(dp(4.0))
            .flex()
            .gap(dp(4.0))
            .rounded_full()
            .bg(md::c(scheme.surface_container_high));
        for (ix, label) in self.labels.into_iter().enumerate() {
            let selected = ix == self.selected;
            let id: ElementId = (self.id, ix).into();
            let wired = wire(&id, self.disabled || selected, Preview::Live, window, cx);
            let text = if selected { scheme.on_secondary_container } else { scheme.on_surface_variant };
            let mut segment = wired
                .element
                .relative()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .md(md::type_::LABEL_SMALL)
                .text_color(md::c(text))
                .whitespace_nowrap();
            if selected {
                segment = segment.bg(md::c(scheme.secondary_container));
            } else if wired.visual.pressed {
                segment = segment.bg(md::pressed_layer(text));
            } else if wired.visual.hover_t > 0.0 {
                segment = segment.bg(md::hover_layer(text, wired.visual.hover_t * 2.0));
            }
            let on_select = self.on_select.clone().filter(|_| !self.disabled);
            let segment = segment.child(label);
            track = track.child(with_click(
                segment,
                on_select.map(|on_select| {
                    Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                        on_select(ix, window, cx)
                    }) as super::control::OnClick
                }),
            ));
        }
        track
    }
}

/// A provider as a tonal pill: its mark and its name, to be put in a row (`flex_1`).
#[derive(IntoElement)]
pub struct ProviderButton {
    id: ElementId,
    label: SharedString,
    mark: &'static [u8],
    disabled: bool,
    on_click: Option<super::control::OnClick>,
}

impl ProviderButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, mark: &'static [u8]) -> Self {
        Self { id: id.into(), label: label.into(), mark, disabled: false, on_click: None }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ProviderButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, self.disabled, Preview::Live, window, cx);
        let text = if self.disabled { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.on_surface) };
        let mut pill = wired
            .element
            .relative()
            .flex_1()
            .min_w_0()
            .h(dp(48.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(dp(8.0))
            .px(dp(8.0))
            .rounded_full()
            .bg(md::c(scheme.surface_container_highest))
            .text_color(text)
            .md(md::type_::LABEL_SMALL)
            .whitespace_nowrap();
        if wired.visual.pressed {
            pill = pill.child(layer(md::pressed_layer(scheme.on_surface)));
        } else if wired.visual.hover_t > 0.0 {
            pill = pill.child(layer(md::hover_layer(scheme.on_surface, wired.visual.hover_t * 2.0)));
        }
        let pill = pill.child(icon(self.mark, 20.0, text)).child(div().relative().child(self.label));
        with_click(pill, if self.disabled { None } else { self.on_click })
    }
}

fn layer(color: Hsla) -> gpui::Div {
    div().absolute().top_0().left_0().size_full().rounded_full().bg(color)
}

/// How long the check takes to draw.
pub const CHECK_MS: f32 = 560.0;

/// The ring and the tick at time `t` (0..=1): the ring is drawn in the first 55 %, the tick in the rest.
/// Pure: the fractions of the ring's sweep and of the tick's two strokes.
pub fn check_progress(t: f32) -> (f32, f32, f32) {
    let t = t.clamp(0.0, 1.0);
    let ring = (t / 0.55).min(1.0);
    let tick = ((t - 0.55) / 0.45).clamp(0.0, 1.0);
    // The short stroke takes 36 % of the tick, the long one the rest.
    let short = (tick / 0.36).min(1.0);
    let long = ((tick - 0.36) / 0.64).clamp(0.0, 1.0);
    (ring, short, long)
}

/// The confirmation's check: a `primaryContainer` disc, a ring and a tick that draw themselves from `started`
/// (once; a cut with reduced motion). It asks for frames only while it draws.
#[derive(IntoElement)]
pub struct CheckMark {
    side: f32,
    started: Instant,
    still: bool,
}

impl CheckMark {
    pub fn new(side: f32, started: Instant, still: bool) -> Self {
        Self { side, started, still }
    }
}

fn paint_check(bounds: Bounds<Pixels>, started: Instant, still: bool, window: &mut Window, cx: &mut App) {
    let scheme = md::scheme();
    let elapsed = started.elapsed().as_secs_f32() * 1000.0;
    let t = if still { 1.0 } else { (elapsed / CHECK_MS).clamp(0.0, 1.0) };
    let (ring, short, long) = check_progress(t);
    let side = f32::from(bounds.size.width.min(bounds.size.height));
    let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let c = side / 2.0;
    // The disc fades in with the ring.
    let mut disc = md::c(scheme.primary_container);
    disc.a *= ring;
    window.paint_quad(gpui::fill(bounds, disc).corner_radii(px(side / 2.0)));
    let stroke = (side / 14.0).max(2.5);
    let radius = c - stroke / 2.0;
    let at = |deg: f32| {
        let rad = deg.to_radians();
        point(px(ox + c + radius * rad.cos()), px(oy + c + radius * rad.sin()))
    };
    let accent = md::c(scheme.primary);
    if ring > 0.0 {
        let sweep = (360.0 * ring).min(359.0);
        let mut path = PathBuilder::stroke(px(stroke));
        path.move_to(at(-90.0));
        path.arc_to(point(px(radius), px(radius)), px(0.0), sweep > 180.0, true, at(-90.0 + sweep));
        if let Ok(path) = path.build() {
            window.paint_path(path, accent);
        }
    }
    let p = |fx: f32, fy: f32| point(px(ox + side * fx), px(oy + side * fy));
    let (a, b, d) = ((0.30, 0.52), (0.44, 0.66), (0.71, 0.37));
    let lerp = |from: (f32, f32), to: (f32, f32), t: f32| {
        (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
    };
    if short > 0.0 {
        let mut path = PathBuilder::stroke(px(stroke * 1.15));
        path.move_to(p(a.0, a.1));
        let mid = lerp(a, b, short);
        path.line_to(p(mid.0, mid.1));
        if long > 0.0 {
            let end = lerp(b, d, long);
            path.line_to(p(end.0, end.1));
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, accent);
        }
    }
    if t < 1.0 {
        request_refresh(window, cx, 16);
    }
}

impl RenderOnce for CheckMark {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let (started, still) = (self.started, self.still);
        canvas(|_, _, _| (), move |bounds, (), window, cx| paint_check(bounds, started, still, window, cx))
            .flex_none()
            .size(dp(self.side))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_draws_ring_then_short_stroke_then_long_one() {
        assert_eq!(check_progress(0.0), (0.0, 0.0, 0.0));
        let (ring, short, long) = check_progress(0.55);
        assert!((ring - 1.0).abs() < 1e-6 && short == 0.0 && long == 0.0);
        let (_, short, long) = check_progress(0.55 + 0.45 * 0.36);
        assert!((short - 1.0).abs() < 1e-5 && long < 1e-5);
        assert_eq!(check_progress(1.0), (1.0, 1.0, 1.0));
        assert_eq!(check_progress(7.0), (1.0, 1.0, 1.0), "past the end it stays drawn");
    }
}
