//! Poster (D-050, D-053): the card Psytify uses when it speaks for itself (the DJ, a jam, friends). A dark ground
//! that warms towards the persimmon at the right, a bold title, a line of what it is and its actions.

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, StyledImage, Window, div,
};
use psytify_design::identity;

use super::control::{OnClick, Preview, wire, with_click};
use crate::md::brand::dj_character;
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::md;
use crate::theme::{IdText, dp, r};

/// Under this width the picture shrinks, so the text keeps its room.
const COMPACT_W: f32 = 620.0;
/// The least height, on a wide and on a compact card.
const HEIGHT: f32 = 236.0;
/// The secondary text on the card: `text-primary` let down.
const SOFT_INK: f32 = 0.74;

/// The card's ground: neutral under the words, warm behind the persimmon; `lift` of `text-primary` on hover.
pub fn ground(lift: f32) -> gpui::Background {
    let scheme = md::scheme();
    let tone = |colour| md::c(md::lerp(colour, scheme.on_surface, lift));
    gpui::linear_gradient(
        90.0,
        gpui::linear_color_stop(tone(scheme.surface_container_high), 0.15),
        gpui::linear_color_stop(tone(scheme.primary_container), 1.0),
    )
}

/// Who is in the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cast {
    /// The DJ alone; its mouth open while its voice plays.
    Dj { speaking: bool },
    /// Two friends.
    Pair,
    /// A jam.
    Crowd,
}

/// One persimmon of the picture, in dp from the card's right and foot (negative: under the edge).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Figure {
    side: f32,
    right: f32,
    bottom: f32,
    speaking: bool,
}

/// The figures of a cast at `scale`, the farthest first. Pure.
fn figures(cast: Cast, scale: f32) -> Vec<Figure> {
    let figure = |side: f32, right: f32, bottom: f32, speaking| Figure {
        side: side * scale,
        right: right * scale,
        bottom: bottom * scale,
        speaking,
    };
    match cast {
        Cast::Dj { speaking } => vec![figure(272.0, 12.0, -44.0, speaking)],
        Cast::Pair => vec![figure(176.0, 172.0, -30.0, false), figure(232.0, 8.0, -42.0, true)],
        Cast::Crowd => vec![
            figure(148.0, 232.0, -20.0, false),
            figure(140.0, 0.0, -16.0, false),
            figure(220.0, 82.0, -48.0, true),
        ],
    }
}

/// How much of the card's right the picture takes. Pure.
fn reach(figures: &[Figure]) -> f32 {
    figures.iter().map(|figure| figure.right + figure.side).fold(0.0, f32::max)
}

#[derive(IntoElement)]
pub struct Poster {
    id: ElementId,
    width: f32,
    cast: Cast,
    title: SharedString,
    body: SharedString,
    actions: Vec<AnyElement>,
    foot: Vec<AnyElement>,
    on_click: Option<OnClick>,
}

impl Poster {
    /// A poster `width` dp wide (it chooses the picture's size).
    pub fn new(
        id: impl Into<ElementId>,
        width: f32,
        cast: Cast,
        title: impl Into<SharedString>,
        body: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            width,
            cast,
            title: title.into(),
            body: body.into(),
            actions: Vec::new(),
            foot: Vec::new(),
            on_click: None,
        }
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// A small element in the row under the actions (a [`PosterChip`]).
    pub fn foot(mut self, element: impl IntoElement) -> Self {
        self.foot.push(element.into_any_element());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for Poster {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let ink = md::c(scheme.on_surface);
        let radius = identity::shape::HERO;
        let scale = if self.width < COMPACT_W { 0.72 } else { 1.0 };
        let cast = figures(self.cast, scale);
        let reach = reach(&cast);
        let pad = identity::space::S6;
        let wired = wire(&self.id, self.on_click.is_none(), Preview::Live, window, cx);
        let v = wired.visual;
        let lift = if v.pressed { 0.08 } else { 0.04 * v.hover_t };
        let ground = ground(lift);
        let pictures = cast.into_iter().map(|figure| {
            gpui::img(dj_character(figure.speaking))
                .absolute()
                .right(dp(figure.right))
                .bottom(dp(figure.bottom))
                .size(dp(figure.side))
                .object_fit(gpui::ObjectFit::Contain)
        });
        let mut text = div()
            .w(dp((self.width - reach - 2.0 * pad).max(200.0)))
            .flex()
            .flex_col()
            .child(
                div()
                    .id_type(identity::typography::DISPLAY)
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(ink)
                    .child(self.title),
            )
            .child(
                div()
                    .pt(dp(identity::space::S2))
                    .id_type(identity::typography::BODY)
                    .text_color(ink.opacity(SOFT_INK))
                    .child(self.body),
            );
        if !self.actions.is_empty() {
            text = text.child(
                div()
                    .pt(dp(identity::space::S5))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(dp(identity::space::S2))
                    .children(self.actions),
            );
        }
        if !self.foot.is_empty() {
            text = text.child(
                div()
                    .pt(dp(identity::space::S3))
                    .flex()
                    .flex_wrap()
                    .gap(dp(identity::space::S2))
                    .children(self.foot),
            );
        }
        let ring = if v.force_ring { static_ring(radius) } else { focus_ring(radius, wired.focus.clone()) };
        let element = wired
            .element
            .relative()
            .w_full()
            .min_h(dp(HEIGHT))
            .flex()
            .items_center()
            .p(dp(pad))
            .rounded(r(radius))
            .bg(ground)
            .child(div().absolute().top_0().left_0().size_full().overflow_hidden().children(pictures))
            .child(text.relative())
            .child(ring);
        with_click(element, self.on_click)
    }
}

/// A quick choice on a poster: a pill with a faint wash.
#[derive(IntoElement)]
pub struct PosterChip {
    id: ElementId,
    label: SharedString,
    on_click: OnClick,
}

impl PosterChip {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self { id: id.into(), label: label.into(), on_click: std::rc::Rc::new(on_click) }
    }
}

impl RenderOnce for PosterChip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ink = md::c(md::scheme().on_surface);
        let wired = wire(&self.id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let wash = if v.pressed { 0.18 } else { 0.07 + 0.06 * v.hover_t };
        let element = wired
            .element
            .relative()
            .h(dp(32.0))
            .px(dp(identity::space::S3))
            .flex()
            .items_center()
            .rounded(r(identity::shape::PILL))
            .bg(ink.opacity(wash))
            .id_type(identity::typography::SECONDARY_BODY)
            .text_color(ink)
            .whitespace_nowrap()
            .child(self.label)
            .child(if v.force_ring {
                static_ring(identity::shape::PILL)
            } else {
                focus_ring(identity::shape::PILL, wired.focus.clone())
            })
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation());
        with_click(element, Some(self.on_click))
    }
}

#[cfg(test)]
mod tests {
    use psytify_design::contrast::contrast_ratio;

    use super::*;

    #[test]
    fn every_cast_leaves_the_text_its_room() {
        for cast in [Cast::Dj { speaking: false }, Cast::Pair, Cast::Crowd] {
            assert!(reach(&figures(cast, 1.0)) + 2.0 * identity::space::S6 + 200.0 <= COMPACT_W + 60.0);
            assert!(reach(&figures(cast, 0.72)) < 300.0);
        }
    }

    #[test]
    fn soft_ink_reads_on_the_light_ground() {
        let scheme = md::scheme();
        let ink = md::lerp(scheme.on_surface, scheme.background, SOFT_INK);
        assert!(contrast_ratio(ink, scheme.on_surface) >= 4.5);
    }
}
