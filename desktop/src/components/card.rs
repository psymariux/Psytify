//! Card: a small slab of lacquer on the table. If it can be clicked it goes down like a key when pressed; hovered or
//! selected, its face takes a tint.

use gpui::{AnyElement, App, ElementId, IntoElement, ParentElement, RenderOnce, Styled, Window, div};
use psytify_design::identity::lacquer::{CARD, THROW_CARD};
use psytify_design::tokens::space::SPACE_5;

use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use crate::md::lacquer::{Lacquer as _, sink};
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::{dp, md};

#[derive(IntoElement)]
pub struct Card {
    id: Option<ElementId>,
    selected: bool,
    preview: Preview,
    on_click: Option<OnClick>,
    on_menu: Option<OnClick>,
    children: Vec<AnyElement>,
    /// No padding, see [`Card::flush`].
    flush: bool,
}

impl Card {
    pub fn new() -> Self {
        Self {
            id: None,
            selected: false,
            preview: Preview::Live,
            on_click: None,
            on_menu: None,
            children: Vec::new(),
            flush: false,
        }
    }

    /// Without its padding: a picture reaches the edge.
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    /// Makes the card clickable (hover, pressed, focus).
    pub fn interactive(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }

    /// The right button: opens the card's context menu where the click was (requires [`Card::interactive`]).
    pub fn on_menu(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(std::rc::Rc::new(handler));
        self
    }
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Card {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let planes = md::planes();
        let pad = if self.flush { 0.0 } else { SPACE_5 };
        let Some(id) = self.id else {
            return div()
                .relative()
                .p(dp(pad))
                .lacquer_card()
                .text_color(md::on_surface())
                .children(self.children)
                .into_any_element();
        };
        let wired = wire(&id, false, self.preview, window, cx);
        let v = wired.visual;
        let down = if v.pressed { 1.0 } else { 0.0 };
        let tint = if self.selected { 1.0 } else { 0.6 * v.hover_t };
        let ring = if v.force_ring { static_ring(CARD) } else { focus_ring(CARD, wired.focus.clone()) };
        let element = wired
            .element
            .relative()
            .top(dp(sink(down)))
            .p(dp(pad))
            .lacquer_of(planes, CARD, THROW_CARD * (1.0 - 0.5 * down))
            .bg(md::c(md::lerp(planes.slab, planes.raised, tint)))
            .text_color(md::on_surface())
            .children(self.children)
            .child(ring);
        with_click(with_secondary_click(element, self.on_menu), self.on_click).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_stores_on_menu_for_interactive_cards() {
        let card = Card::new().interactive("card-test").on_click(|_, _, _| {}).on_menu(|_, _, _| {});
        assert!(card.id.is_some());
        assert!(card.on_click.is_some());
        assert!(card.on_menu.is_some());
    }
}
