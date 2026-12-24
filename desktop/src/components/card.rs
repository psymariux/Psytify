//! Card (`SURFACE_RAISED`, notch 2, padding `SPACE_5`) and Panel (chrome regions).
//! The Card has no border or shadow at rest; if clickable it has hover, pressed, focus and selected states.
//! [`Card::soft`] is the Moonlit card (D-017): `TILE` corners and a faint `text-primary` wash instead of the
//! notched plate, no border in any state.

use gpui::{AnyElement, App, ElementId, IntoElement, ParentElement, RenderOnce, Styled, Window, div};
use psytify_design::identity;
use psytify_design::tokens::color::{
    CONTROL_BORDER_HOVER, LINE_STRONG, SURFACE_CHROME, SURFACE_RAISED, SURFACE_SELECTED, TEXT_DISABLED,
    TEXT_PRIMARY, TEXT_TERTIARY,
};
use psytify_design::tokens::shape::NOTCH_2;
use psytify_design::tokens::space::{SPACE_3, SPACE_5};
use psytify_design::tokens::type_::TYPE_LABEL;

use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::separator::Separator;
use crate::md::shape::{focus_ring, notch_box, static_ring};
use crate::theme::md;
use crate::theme::{TypeStyle, cased, col, dp, fade};

#[derive(IntoElement)]
pub struct Card {
    id: Option<ElementId>,
    selected: bool,
    disabled: bool,
    preview: Preview,
    on_click: Option<OnClick>,
    on_menu: Option<OnClick>,
    children: Vec<AnyElement>,
    /// The Moonlit card (D-017), see [`Card::soft`].
    soft: bool,
    /// A solid ground for the soft card instead of the wash, see [`Card::field`].
    field: Option<psytify_design::tokens::color::Rgba>,
    /// No padding, see [`Card::flush`].
    flush: bool,
}

impl Card {
    pub fn new() -> Self {
        Self {
            id: None,
            selected: false,
            disabled: false,
            preview: Preview::Live,
            on_click: None,
            on_menu: None,
            children: Vec::new(),
            soft: false,
            field: None,
            flush: false,
        }
    }

    /// A solid ground for the soft card (a promo card's own colour, D-042): the card is `field` instead of the
    /// faint wash, a touch towards `text-primary` on hover and pressed. The caller keeps `text-primary` legible
    /// on it (`md::swatches` guarantees 6.5:1 for a cover's field).
    pub fn field(mut self, field: psytify_design::tokens::color::Rgba) -> Self {
        self.field = Some(field);
        self
    }

    /// The Moonlit card (D-017): `TILE` corners, a faint `text-primary` wash (stronger on hover, pressed
    /// and selected), the focus ring at the same corners; no notch and no border.
    pub fn soft(mut self) -> Self {
        self.soft = true;
        self
    }

    /// The soft card without its padding: a picture reaches the edge.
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

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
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
        if self.soft {
            return self.render_soft(window, cx);
        }
        let body = div().relative().p(dp(SPACE_5)).text_color(col(TEXT_PRIMARY));
        let Some(id) = self.id else {
            return body
                .child(notch_box(NOTCH_2, Some(col(SURFACE_RAISED)), None))
                .child(div().relative().children(self.children))
                .into_any_element();
        };
        let wired = wire(&id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        let fill = if v.pressed { SURFACE_SELECTED } else { SURFACE_RAISED };
        // The hover border eases in `MOTION_HOVER`.
        let border = if self.selected {
            Some(col(CONTROL_BORDER_HOVER))
        } else if v.hover_t > 0.0 {
            Some(fade(LINE_STRONG, v.hover_t))
        } else {
            None
        };
        let ring = if v.force_ring {
            static_ring(identity::shape::M)
        } else {
            focus_ring(identity::shape::M, wired.focus.clone())
        };
        let element = wired
            .element
            .relative()
            .p(dp(SPACE_5))
            .text_color(col(if self.disabled { TEXT_DISABLED } else { TEXT_PRIMARY }))
            .child(notch_box(NOTCH_2, Some(col(fill)), border))
            .child(div().relative().children(self.children))
            .child(ring);
        let element = with_secondary_click(element, if self.disabled { None } else { self.on_menu });
        with_click(element, if self.disabled { None } else { self.on_click }).into_any_element()
    }
}

impl Card {
    /// The Moonlit card (see [`Card::soft`]).
    fn render_soft(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let scheme = md::scheme();
        let radius = identity::shape::TILE;
        let pad = if self.flush { 0.0 } else { SPACE_5 };
        let Some(id) = self.id else {
            return div()
                .relative()
                .p(dp(pad))
                .rounded(crate::theme::r(radius))
                .bg(self.field.map_or_else(|| md::alpha(scheme.on_surface, WASH), md::c))
                .text_color(md::c(scheme.on_surface))
                .children(self.children)
                .into_any_element();
        };
        let wired = wire(&id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        let wash = if v.pressed || self.selected { WASH * 2.5 } else { WASH * (1.0 + v.hover_t) };
        let ground = match self.field {
            Some(field) => {
                let toward = if v.pressed || self.selected { 0.10 } else { 0.05 * v.hover_t };
                md::c(md::lerp(field, scheme.on_surface, toward))
            }
            None => md::alpha(scheme.on_surface, wash),
        };
        let ring = if v.force_ring { static_ring(radius) } else { focus_ring(radius, wired.focus.clone()) };
        let element = wired
            .element
            .relative()
            .p(dp(pad))
            .rounded(crate::theme::r(radius))
            .bg(ground)
            .text_color(if self.disabled {
                md::alpha(scheme.on_surface, 0.38)
            } else {
                md::c(scheme.on_surface)
            })
            .children(self.children)
            .child(ring);
        let element = with_secondary_click(element, if self.disabled { None } else { self.on_menu });
        with_click(element, if self.disabled { None } else { self.on_click }).into_any_element()
    }
}

/// The soft card's resting wash: `text-primary` at this opacity over the page.
const WASH: f32 = 0.045;

/// Chrome region: `SURFACE_CHROME` fill, 40 dp header with a `TYPE_LABEL` title and
/// actions on the right, 1 AP separator. No radius, no shadow.
#[derive(IntoElement)]
pub struct Panel {
    title: Option<gpui::SharedString>,
    actions: Vec<AnyElement>,
    children: Vec<AnyElement>,
}

impl Panel {
    pub fn new() -> Self {
        Self { title: None, actions: Vec::new(), children: Vec::new() }
    }

    pub fn title(mut self, title: impl Into<gpui::SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Panel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Panel {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let header = self.title.map(|title| {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .child(
                    div()
                        .h(dp(40.0))
                        .px(dp(SPACE_5))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .type_role(TYPE_LABEL)
                                .text_color(col(TEXT_TERTIARY))
                                .child(cased(&title, TYPE_LABEL)),
                        )
                        .child(div().flex().items_center().gap(dp(SPACE_3)).children(self.actions)),
                )
                .child(Separator::horizontal())
        });
        div()
            .flex()
            .flex_col()
            .bg(col(SURFACE_CHROME))
            .children(header)
            .child(div().flex_1().min_h_0().children(self.children))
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
