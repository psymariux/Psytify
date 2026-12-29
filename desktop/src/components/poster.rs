//! Poster (D-057): where Psytify speaks for itself (the DJ on the Home, friends, a jam). The title is printed on the
//! table, Kaki leans over the edge of the slab that says what it is, and the key stands on the slab.

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, StyledImage, Window, div,
};
use psytify_design::identity::lacquer::{KEY, POSTER, SLAB, THROW_SLAB};
use psytify_design::identity::space::{S2, S3, S4, S5};
use psytify_design::identity::typography;

use super::control::{OnClick, Preview, wire, with_click};
use crate::md::brand::dj_character;
use crate::md::lacquer::Lacquer as _;
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::{IdText, TitleRoom, dp, fit_title, geist_weight, md, title_block};

/// Under this width the picture shrinks, so the title keeps its room.
const COMPACT_W: f32 = 620.0;
/// How much of a persimmon stands above the slab: its closed eyes and its smile.
const ABOVE: f32 = 0.66;
/// The room over the slab, where the title is printed.
const BAND: f32 = 150.0;

/// Who leans over the slab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cast {
    /// The DJ alone; its mouth open while its voice plays.
    Dj { speaking: bool },
    /// Two friends, one singing to the other.
    Pair,
    /// A jam: three, each at its own height.
    Crowd,
}

/// One persimmon of the picture: its side and its place from the slab's right end, in dp, and how much of it stands
/// above the slab.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Figure {
    side: f32,
    right: f32,
    above: f32,
    speaking: bool,
}

/// The figures of a cast at `scale`, the farthest first. Pure.
fn figures(cast: Cast, scale: f32) -> Vec<Figure> {
    let figure = |side: f32, right: f32, above: f32, speaking| Figure {
        side: side * scale,
        right: right * scale,
        above,
        speaking,
    };
    match cast {
        Cast::Dj { speaking } => vec![figure(212.0, 26.0, ABOVE, speaking)],
        Cast::Pair => vec![figure(172.0, 24.0, ABOVE, false), figure(204.0, 170.0, ABOVE, true)],
        Cast::Crowd => vec![
            figure(150.0, 284.0, ABOVE, false),
            figure(150.0, 22.0, 0.60, false),
            figure(206.0, 124.0, 0.70, true),
        ],
    }
}

/// How much of the slab's right the picture takes. Pure.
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

    /// A small element in the row under the text (a [`PosterChip`]).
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
        let planes = md::planes();
        let compact = self.width < COMPACT_W;
        let cast = figures(self.cast, if compact { 0.72 } else { 1.0 });
        let room = (self.width - reach(&cast) - S5).max(160.0);
        let (lines, size) = fit_title(
            &self.title,
            POSTER,
            TitleRoom { width: room, height: BAND - S4, lines: 2, least: 34.0 },
            cx,
        );
        let title = div()
            .absolute()
            .left_0()
            .top_0()
            .h(dp(BAND))
            .pb(dp(S4))
            .flex()
            .flex_col()
            .justify_end()
            .child(title_block(lines, size, room, md::c(planes.text), cx));
        let pictures = cast.into_iter().map(|figure| {
            gpui::img(dj_character(figure.speaking))
                .absolute()
                .right(dp(figure.right))
                .top(dp(BAND - figure.side * figure.above))
                .size(dp(figure.side))
                .object_fit(gpui::ObjectFit::Contain)
        });
        let wired = wire(&self.id, self.on_click.is_none(), Preview::Live, window, cx);
        let v = wired.visual;
        let mut text = div()
            .flex_1()
            .min_w(dp(240.0))
            .flex()
            .flex_col()
            .gap(dp(S3))
            .child(div().id_type(typography::BODY).text_color(md::on_surface()).child(self.body));
        if !self.foot.is_empty() {
            text = text.child(div().flex().flex_wrap().gap(dp(S2)).children(self.foot));
        }
        let ring = if v.force_ring { static_ring(SLAB) } else { focus_ring(SLAB, wired.focus.clone()) };
        let lit = if v.pressed { 1.0 } else { 0.6 * v.hover_t };
        let mut slab = wired
            .element
            .relative()
            .w_full()
            .lacquer_of(planes, SLAB, THROW_SLAB)
            .p(dp(S5))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(dp(S5))
            .child(text)
            .child(ring);
        if self.on_click.is_some() {
            slab = slab.bg(md::c(md::lerp(planes.slab, planes.raised, lit)));
        }
        if !self.actions.is_empty() {
            slab = slab.child(div().flex_none().flex().items_center().gap(dp(S2)).children(self.actions));
        }
        div()
            .relative()
            .w_full()
            .pt(dp(BAND))
            .child(title)
            .children(pictures)
            .child(with_click(slab, self.on_click))
    }
}

/// A quick choice on a poster: a small flat key.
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
        let scheme = md::scheme();
        let wired = wire(&self.id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let t = if v.pressed { 1.0 } else { v.hover_t };
        let element = wired
            .element
            .relative()
            .h(dp(36.0))
            .px(dp(S3 + 2.0))
            .flex()
            .items_center()
            .rounded(dp(KEY))
            .bg(md::c(md::lerp(scheme.surface_container_high, scheme.surface_container_highest, t)))
            .id_type(typography::SECONDARY_BODY)
            .font_weight(geist_weight(500))
            .text_color(md::on_surface())
            .whitespace_nowrap()
            .child(self.label)
            .child(if v.force_ring { static_ring(KEY) } else { focus_ring(KEY, wired.focus.clone()) })
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation());
        with_click(element, Some(self.on_click))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cast_leaves_the_title_its_room() {
        for cast in [Cast::Dj { speaking: false }, Cast::Pair, Cast::Crowd] {
            assert!(reach(&figures(cast, 1.0)) + S5 + 160.0 <= COMPACT_W);
            assert!(reach(&figures(cast, 0.72)) + S5 + 160.0 <= 520.0);
        }
    }

    #[test]
    fn nobody_leaves_the_band_or_falls_behind_the_slab() {
        for cast in [Cast::Dj { speaking: true }, Cast::Pair, Cast::Crowd] {
            for figure in figures(cast, 1.0) {
                // The headphones start a tenth down the picture.
                assert!(figure.side * (figure.above - 0.1) <= BAND, "{figure:?}");
                // The smile ends at 63% of it.
                assert!(figure.above >= 0.6, "{figure:?}");
            }
        }
    }
}
