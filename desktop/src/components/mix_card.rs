//! MixCard: the Home's *Creati per te* card for a personal mix (D-037, redone in D-055): the name, then the mix's
//! lead picture whole and clean under it. Nothing is written on the picture; who is in the mix is the tooltip.
//!
//! Hover: the picture grows a little inside its square and a round play button comes up at its foot. A click opens
//! the mix; the play button (or Enter or Space on the focused card) plays it; the right button opens the menu.

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
};
use psytify_design::identity;
use psytify_design::sprite;
use psytify_design::tokens::motion::{COVER_ZOOM, MOTION_LIFT};

use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::icon_button::IconButton;
use super::tile::{Cover, TILE_PAD};
use super::tooltip::with_tooltip;
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::md;
use crate::theme::{IdText, dp, geist_weight, r};

/// The round play button's side, and its distance from the picture's corner.
const PLAY: f32 = 40.0;
const PLAY_PAD: f32 = identity::space::S2;

#[derive(IntoElement)]
pub struct MixCard {
    id: gpui::ElementId,
    title: SharedString,
    subtitle: SharedString,
    cover: Option<SharedString>,
    side: f32,
    on_play: Option<OnClick>,
    on_click: Option<OnClick>,
    on_menu: Option<OnClick>,
    preview: Preview,
}

impl MixCard {
    /// A card for a mix: its name and who is in it.
    pub fn new(
        id: impl Into<gpui::ElementId>,
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            cover: None,
            side: 160.0,
            on_play: None,
            on_click: None,
            on_menu: None,
            preview: Preview::Live,
        }
    }

    /// The mix's pictures, the lead first. Blank addresses are no picture.
    pub fn covers(mut self, covers: &[SharedString]) -> Self {
        self.cover = usable_covers(covers).into_iter().next();
        self
    }

    pub fn side(mut self, side: f32) -> Self {
        self.side = side;
        self
    }

    pub fn on_play(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_play = Some(std::rc::Rc::new(handler));
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }

    pub fn on_menu(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(std::rc::Rc::new(handler));
        self
    }
}

/// The pictures of a mix that are really addresses, in order. Pure.
pub fn usable_covers(covers: &[SharedString]) -> Vec<SharedString> {
    covers.iter().filter(|url| !url.trim().is_empty()).cloned().collect()
}

impl RenderOnce for MixCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, false, self.preview, window, cx);
        let v = wired.visual;
        let side = self.side;
        let radius = identity::shape::TILE;
        let lift = crate::motion::follow(
            gpui::ElementId::from((self.id.clone(), "lift")),
            if v.hovered { 1.0 } else { 0.0 },
            MOTION_LIFT,
            window,
            cx,
        );
        let mut art = div()
            .relative()
            .flex_none()
            .size(dp(side))
            .child(Cover::new(side).url(self.cover).radius(radius).zoom(COVER_ZOOM * lift));
        if v.pressed {
            let layer = md::alpha(scheme.on_surface, 0.10);
            art = art.child(div().absolute().top_0().left_0().size_full().rounded(r(radius)).bg(layer));
        }
        if lift > 0.0
            && let Some(play) = self.on_play.clone()
        {
            let button = IconButton::new(gpui::ElementId::from((self.id.clone(), "play")), sprite::ICON_PLAY)
                .primary()
                .size(PLAY)
                .glyph_size(18.0)
                .tooltip("Riproduci", None)
                .on_click(move |event, window, cx| play(event, window, cx));
            // A button inside the card must not also open it.
            art = art.child(
                div()
                    .absolute()
                    .bottom(dp(PLAY_PAD - 8.0 * (1.0 - lift)))
                    .right(dp(PLAY_PAD))
                    .opacity(lift)
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(button),
            );
        }
        let name = div()
            .w(dp(side))
            .id_type(identity::typography::BODY)
            .line_height(dp(20.0))
            .font_weight(geist_weight(600))
            .text_color(md::c(scheme.on_surface))
            .truncate()
            .child(self.title);
        let element = wired
            .element
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .gap(dp(identity::space::S2))
            .p(dp(TILE_PAD))
            .child(name)
            .child(art)
            .child(if v.force_ring { static_ring(radius) } else { focus_ring(radius, wired.focus.clone()) });
        let (open, play) = (self.on_click, self.on_play);
        let handler: Option<OnClick> = match (open, play) {
            (None, None) => None,
            (open, play) => {
                Some(std::rc::Rc::new(move |event: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    match (&play, event.is_keyboard()) {
                        (Some(play), true) => play(event, window, cx),
                        _ => {
                            if let Some(open) = &open {
                                open(event, window, cx);
                            }
                        }
                    }
                }))
            }
        };
        let card = with_click(with_secondary_click(element, self.on_menu), handler);
        with_tooltip(card, self.subtitle, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_address_is_no_picture() {
        let card = MixCard::new("m", "Daily Mix 1", "A e B").covers(&["  ".into()]);
        assert!(card.cover.is_none());
        let card = card.covers(&["".into(), "https://cdn.example/a.jpg".into()]);
        assert_eq!(card.cover.as_deref(), Some("https://cdn.example/a.jpg"));
    }
}
