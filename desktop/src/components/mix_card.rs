//! MixCard: the Home's *Creati per te* card for a personal mix (D-037, redone in D-042). A square of artwork
//! with `TILE` corners that reads as a family with its siblings through colour: the mix's lead picture (the lead
//! artist's portrait, else the first cover) fills the square, and a flat band in *the mix's own colour* (the
//! `field` of that picture, `md::swatches`) carries the label: the number and kind in Geist Mono, lifted to the
//! picture's `bright`, over the mix name in Geist Sans, set bold. At the band's right, up to two more covers of
//! the mix overlap as small circles: who is in it. Under the card, the artists in secondary text (two lines).
//! A mix with no picture is a typographic card: the name large on its colour; until the colour has arrived
//! (the core computes it off the UI thread) the band is `surface-container-high`.
//!
//! Hover: a 6 % `text-primary` layer over the artwork and a round play button at its top right. A click opens
//! the mix; the play button (or Enter or Space on the focused card) plays it; the right button opens the menu.
//! The one colour that comes from the artwork is the artwork's own, inside the square; the text is the scheme's
//! `text-primary` on a field it reads on at 6.5:1 or more. The small mark at the top left is the Psytify logo.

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
use crate::md::swatches::Swatch;
use crate::theme::md;
use crate::theme::{IdText, dp, r};

/// The share of the square the top scrim covers (it keeps the mark readable on a bright picture).
const TOP_SCRIM: f32 = 0.3;
/// The side of the small round covers at the band's right, and how far each overlaps the one before.
const FACE: f32 = 30.0;
const FACE_OVERLAP: f32 = 10.0;
/// The ring around a small cover, in the band's colour, so that the circles read as stacked.
const FACE_RING: f32 = 2.0;
/// From this side the band has room for the small covers.
const FACES_FROM: f32 = 170.0;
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
    covers: Vec<SharedString>,
    swatch: Option<Swatch>,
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
            covers: Vec::new(),
            swatch: None,
            side: 160.0,
            on_play: None,
            on_click: None,
            on_menu: None,
            preview: Preview::Live,
        }
    }

    /// The mix's pictures, the lead first; none makes the typographic card. Blank addresses are no picture.
    pub fn covers(mut self, covers: &[SharedString]) -> Self {
        self.covers = usable_covers(covers);
        self
    }

    /// The mix's colour, once the core has it.
    pub fn swatch(mut self, swatch: Option<Swatch>) -> Self {
        self.swatch = swatch;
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

/// The pictures of a mix that are really addresses, in order. Pure.
pub fn usable_covers(covers: &[SharedString]) -> Vec<SharedString> {
    covers.iter().filter(|url| !url.trim().is_empty()).cloned().collect()
}

/// The artwork square of a mix, `side` dp wide with `TILE` corners (the Home card) or `HERO` ones (the mix's
/// page): the lead picture full bleed, the mark at the top left and, at the bottom, the band in the mix's
/// colour with the kicker and the name and, from [`FACES_FROM`], the next covers as small circles. With no
/// picture the whole square is the colour and the name is set large. It is a `Div` so that the card can lay its
/// hover layer, play button and focus ring over it.
pub fn mix_art(
    side: f32,
    number: usize,
    kind: &str,
    name: &SharedString,
    covers: &[SharedString],
    swatch: Option<Swatch>,
) -> gpui::Div {
    let scheme = md::scheme();
    let radius = if side >= LARGE { identity::shape::HERO } else { identity::shape::TILE };
    let ground = swatch.map_or(scheme.surface_container_high, |swatch| swatch.field);
    let has_art = !covers.is_empty();
    let mut art =
        div().relative().flex_none().size(dp(side)).overflow_hidden().rounded(r(radius)).bg(md::c(ground));
    if let Some(lead) = covers.first() {
        art = art.child(Cover::new(side).url(Some(lead.clone())).radius(radius));
        art = art.child(div().absolute().top_0().left_0().w_full().h(dp(side * TOP_SCRIM)).child(
            smooth_vertical(md::alpha(scheme.background, 0.45), md::alpha(scheme.background, 0.0), 6),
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
    // The band: the kicker in mono, lifted to the picture's bright, over the name, set bold; the typographic
    // card and the large one set the name a step larger.
    let name_role = if side >= BOLD || !has_art {
        identity::typography::PAGE_TITLE
    } else {
        identity::typography::SECTION_TITLE
    };
    let kicker_colour = swatch.map_or(md::alpha(scheme.on_surface, 0.78), |swatch| md::c(swatch.bright));
    let kicker = div()
        .id_type(identity::typography::METADATA)
        .text_color(kicker_colour)
        .truncate()
        .child(kicker(number, kind));
    let name = div()
        .id_type(name_role)
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(md::c(scheme.on_surface))
        .line_clamp(if has_art { 2 } else { 5 })
        .child(name.clone());
    let text =
        div().flex_1().min_w_0().flex().flex_col().gap(dp(identity::space::S1)).child(kicker).child(name);
    let mut band = div()
        .absolute()
        .bottom_0()
        .left_0()
        .w_full()
        .px(dp(pad))
        .pt(dp(pad))
        .pb(dp(pad))
        .flex()
        .items_end()
        .gap(dp(identity::space::S2))
        .child(text);
    if has_art {
        band = band.bg(md::c(ground));
    }
    if side >= FACES_FROM && covers.len() > 1 {
        let faces = covers.iter().skip(1).take(2).enumerate().map(|(ix, url)| {
            div()
                .flex_none()
                .ml(dp(if ix > 0 { -FACE_OVERLAP } else { 0.0 }))
                .size(dp(FACE + 2.0 * FACE_RING))
                .rounded(r(identity::shape::ROUND))
                .bg(md::c(ground))
                .p(dp(FACE_RING))
                .child(Cover::new(FACE).circle().url(Some(url.clone())))
        });
        band = band.child(div().flex_none().flex().items_center().children(faces));
    }
    art.child(band)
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

        let mut art = mix_art(side, self.number, &self.kind, &self.title, &self.covers, self.swatch);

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
        let card = MixCard::new("m", 1, "Daily Mix", "Daily Mix 1", "A e B").covers(&["  ".into()]);
        assert!(card.covers.is_empty());
        let card =
            card.covers(&["https://cdn.example/a.jpg".into(), "".into(), "https://cdn.example/b.jpg".into()]);
        assert_eq!(card.covers.len(), 2);
        assert_eq!(card.covers[0].as_ref(), "https://cdn.example/a.jpg");
    }
}
