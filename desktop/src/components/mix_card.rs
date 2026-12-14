//! MixCard: the Home's *Creati per te* card for a personal mix (D-037). A square of artwork with `TILE`
//! corners that shows the mix's lead picture full bleed (the lead artist's portrait, else the first cover) and,
//! over its bottom, an editorial label band on a scrim of the window colour: the mix number and kind in Geist
//! Mono (`01 · DAILY MIX`) over the mix name in Geist Sans. Under the card, the artists in secondary text
//! (two lines): the name is already on the artwork. A mix with no picture at all is a typographic card: the name, large, on
//! `surface-container-high`, never a grid of placeholder notes.
//!
//! Hover: a 6 % `text-primary` layer over the artwork and a round play button at its top right. A click opens
//! the mix; the play button (or Enter or Space on the focused card) plays it; the right button opens the menu.
//! The one colour that comes from the artwork is the artwork itself, inside the square: the label band is the
//! scheme's own colour on a darkened scrim. The small mark at the top left is the Psytify logo.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div,
};
use psytify_design::identity;
use psytify_design::sprite;

use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::icon_button::IconButton;
use super::tile::{Cover, TILE_PAD};
use crate::md::brand;
use crate::md::paint::smooth_vertical;
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::md;
use crate::theme::{IdText, dp, r};

/// The share of the square the bottom scrim covers.
const SCRIM_SHARE: f32 = 0.66;
/// The label band's padding inside the artwork.
const BAND_PAD: f32 = 12.0;
/// The round play button's side.
const PLAY: f32 = 36.0;
/// From this side the artwork is the mix page's: `HERO` corners and a larger name.
const LARGE: f32 = 240.0;
/// From this side the name takes the page-title step.
const BOLD: f32 = 180.0;

/// The mono line of the band: the number as «01» and the kind in capitals. Pure.
pub fn kicker(number: usize, kind: &str) -> SharedString {
    format!("{number:02} · {}", kind.to_uppercase()).into()
}

#[derive(IntoElement)]
pub struct MixCard {
    id: gpui::ElementId,
    number: usize,
    kind: SharedString,
    title: SharedString,
    subtitle: SharedString,
    cover_url: Option<SharedString>,
    side: f32,
    on_play: Option<OnClick>,
    on_click: Option<OnClick>,
    on_menu: Option<OnClick>,
    preview: Preview,
}

impl MixCard {
    /// A card for the mix `number` (1-based, as listed), of `kind` (`MixKind::badge`).
    pub fn new(
        id: impl Into<gpui::ElementId>,
        number: usize,
        kind: impl Into<SharedString>,
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            number,
            kind: kind.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            cover_url: None,
            side: 160.0,
            on_play: None,
            on_click: None,
            on_menu: None,
            preview: Preview::Live,
        }
    }

    /// The lead picture; none makes the typographic card.
    pub fn cover_url(mut self, url: Option<SharedString>) -> Self {
        self.cover_url = url.filter(|url| !url.trim().is_empty());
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

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }
}

/// The artwork square of a mix, `side` dp wide with `TILE` corners (the Home card) or `HERO` ones (the mix's
/// page): the lead picture full bleed under the scrims, the mark at the top left and the label band at the
/// bottom, or the typographic card when there is no picture. It is a `Div` so that the card can lay its hover
/// layer, play button and focus ring over it.
pub fn mix_art(
    side: f32,
    number: usize,
    kind: &str,
    name: &SharedString,
    cover: Option<SharedString>,
) -> gpui::Div {
    let scheme = md::scheme();
    let radius = if side >= LARGE { identity::shape::HERO } else { identity::shape::TILE };
    let has_art = cover.is_some();
    let mut art = div()
        .relative()
        .flex_none()
        .size(dp(side))
        .overflow_hidden()
        .rounded(r(radius))
        .bg(md::c(scheme.surface_container_high));
    if let Some(url) = cover {
        art = art.child(Cover::new(side).url(Some(url)).radius(radius));
        // The top scrim keeps the mark readable on a bright picture; the bottom one carries the band.
        art = art
            .child(div().absolute().top_0().left_0().w_full().h(dp(side * 0.3)).child(smooth_vertical(
                md::alpha(scheme.background, 0.45),
                md::alpha(scheme.background, 0.0),
                6,
            )))
            .child(div().absolute().bottom_0().left_0().w_full().h(dp(side * SCRIM_SHARE)).child(
                smooth_vertical(md::alpha(scheme.background, 0.0), md::alpha(scheme.background, 0.92), 10),
            ));
    }
    let pad = if side >= LARGE { BAND_PAD + 6.0 } else { BAND_PAD };
    art = art.child(
        div().absolute().top(dp(pad)).left(dp(pad)).opacity(0.9).child(brand::mark_small(if side >= LARGE {
            20.0
        } else {
            16.0
        })),
    );
    // The label band: the kicker in mono over the name; the typographic card, and the large one, set the
    // name a step larger.
    let name_role = if side >= BOLD || !has_art {
        identity::typography::PAGE_TITLE
    } else {
        identity::typography::SECTION_TITLE
    };
    let kicker = div()
        .id_type(identity::typography::METADATA)
        .text_color(md::alpha(scheme.on_surface, 0.78))
        .truncate()
        .child(kicker(number, kind));
    let name = div()
        .id_type(name_role)
        .text_color(md::c(scheme.on_surface))
        .line_clamp(if has_art { 2 } else { 4 })
        .child(name.clone());
    art.child(
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .w_full()
            .px(dp(pad))
            .pb(dp(pad))
            .flex()
            .flex_col()
            .gap(dp(identity::space::S1))
            .child(kicker)
            .child(name),
    )
}

/// A button inside the card must not also open it.
fn alone(button: IconButton) -> AnyElement {
    div()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(button)
        .into_any_element()
}

impl RenderOnce for MixCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, false, self.preview, window, cx);
        let v = wired.visual;
        let side = self.side;
        let radius = if side >= LARGE { identity::shape::HERO } else { identity::shape::TILE };

        let mut art = mix_art(side, self.number, &self.kind, &self.title, self.cover_url.clone());

        // The hover layer sits over the artwork and the band.
        let layer = if v.pressed {
            Some(md::alpha(scheme.on_surface, 0.10))
        } else if v.hover_t > 0.0 {
            Some(md::alpha(scheme.on_surface, 0.06 * v.hover_t))
        } else {
            None
        };
        if let Some(layer) = layer {
            art = art.child(div().absolute().top_0().left_0().size_full().rounded(r(radius)).bg(layer));
        }
        if v.hover_t > 0.0
            && let Some(play) = self.on_play.clone()
        {
            let button = IconButton::new(gpui::ElementId::from((self.id.clone(), "play")), sprite::ICON_PLAY)
                .primary()
                .size(PLAY)
                .glyph_size(18.0)
                .tooltip("Riproduci", None)
                .on_click(move |event, window, cx| play(event, window, cx));
            art = art.child(
                div()
                    .absolute()
                    .top(dp(BAND_PAD - 2.0))
                    .right(dp(BAND_PAD - 2.0))
                    .opacity(v.hover_t)
                    .child(alone(button)),
            );
        }
        art = art.child(if v.force_ring {
            static_ring(radius)
        } else {
            focus_ring(radius, wired.focus.clone())
        });

        // Under the card only who is in the mix, over two lines: the name is already on the artwork.
        let text = div().w(dp(side)).pt(dp(identity::space::S3)).child(
            div()
                .id_type(identity::typography::SECONDARY_BODY)
                .text_color(md::c(scheme.on_surface_variant))
                .line_clamp(2)
                .child(self.subtitle),
        );

        let element = wired
            .element
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .pt(dp(TILE_PAD))
            .px(dp(TILE_PAD))
            .pb(dp(6.0))
            .child(art)
            .child(text);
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
        with_click(with_secondary_click(element, self.on_menu), handler)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kicker_is_a_two_digit_number_and_the_kind_in_capitals() {
        assert_eq!(kicker(1, "Daily Mix").as_ref(), "01 · DAILY MIX");
        assert_eq!(kicker(12, "Scoperta").as_ref(), "12 · SCOPERTA");
    }

    #[test]
    fn a_blank_address_is_no_picture() {
        let card = MixCard::new("m", 1, "Daily Mix", "Daily Mix 1", "A e B").cover_url(Some("  ".into()));
        assert!(card.cover_url.is_none());
        let card = card.cover_url(Some("https://cdn.example/a.jpg".into()));
        assert!(card.cover_url.is_some());
    }
}
