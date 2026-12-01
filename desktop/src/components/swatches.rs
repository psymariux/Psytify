//! `Swatches`: a row of round colour choices (Impostazioni › Aspetto › Colore). A swatch is a 32 dp disc; the
//! chosen one has a tick and a ring in `primary`, a swatch without a colour (the cover) shows an icon on a
//! raised surface. Each has a tooltip with its name.

use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::tokens::color::Rgba;

use super::control::{OnClick, Preview, centered, wire, with_click};
use super::tooltip::with_tooltip;
use crate::md::icons::{self, Glyph, Icon};
use crate::theme::{dp, md};

const DISC: f32 = 32.0;
const RING: f32 = 2.0;

/// What a swatch is filled with.
#[derive(Clone, Copy)]
pub enum Fill {
    Colour(Rgba),
    /// The cover: a glyph on a raised surface.
    Glyph(Glyph),
}

pub struct Swatch {
    pub label: SharedString,
    pub fill: Fill,
}

type OnSelect = std::rc::Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Swatches {
    id: ElementId,
    items: Vec<Swatch>,
    selected: Option<usize>,
    on_select: Option<OnSelect>,
}

impl Swatches {
    pub fn new(id: impl Into<ElementId>, items: Vec<Swatch>, selected: Option<usize>) -> Self {
        Self { id: id.into(), items, selected, on_select: None }
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for Swatches {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let mut row = div().flex().flex_wrap().items_center().justify_end().gap(dp(8.0));
        for (ix, item) in self.items.into_iter().enumerate() {
            let chosen = self.selected == Some(ix);
            let id = ElementId::from(SharedString::from(format!("{}-{ix}", self.id)));
            let wired = wire(&id, false, Preview::Live, window, cx);
            let (fill, mark) = match item.fill {
                Fill::Colour(colour) => (md::c(colour), md::c(scheme.surface)),
                Fill::Glyph(_) => (md::c(scheme.surface_container_highest), md::c(scheme.on_surface)),
            };
            let mut disc = centered(div().size(dp(DISC)).rounded_full().bg(fill));
            if let Fill::Glyph(glyph) = item.fill {
                disc = disc.child(Icon::new(glyph, md::c(scheme.on_surface_variant)).size(18.0));
            }
            if chosen {
                disc = disc.child(Icon::new(icons::CHECK, mark).size(20.0));
            }
            // The ring sits outside the disc in `primary` when chosen, in the state layer's grey on hover.
            let ring = if chosen {
                md::c(scheme.on_surface)
            } else if wired.visual.hovered {
                md::alpha(scheme.on_surface, 0.4)
            } else {
                md::alpha(scheme.on_surface, 0.0)
            };
            let framed = centered(
                div().size(dp(DISC + 2.0 * (RING + 2.0))).rounded_full().border(dp(RING)).border_color(ring),
            )
            .child(disc);
            let handler = self.on_select.clone();
            let on_click: Option<OnClick> = handler.map(|handler| {
                std::rc::Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    handler(ix, window, cx)
                }) as OnClick
            });
            let element = with_click(wired.element.rounded_full().child(framed), on_click);
            row = row.child(with_tooltip(element, item.label, None));
        }
        row
    }
}
