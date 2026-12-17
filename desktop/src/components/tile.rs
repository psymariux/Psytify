//! Cover (placeholder or artwork) and AlbumTile/ArtistTile. The artwork comes from the deposit
//! (`crate::covers`, which asks the core) in the version or tier that covers the drawn device pixels, and
//! is painted on the device pixel grid; until it is there, or if it does not exist, the placeholder stays:
//! a `GRAPHITE` field with `icon_library` (side < 64 dp) or `album_placeholder` (larger), as the tokens say.
//! The gallery has no deposit and shows the placeholder.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Corners, ElementId, IntoElement, ParentElement, RenderImage, RenderOnce,
    SharedString, Styled, Window, canvas, div, point, px, size,
};
use psytify_design::identity;

use super::badge::{Badge, BadgeKind};
use super::collage::Collage;
use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::indicators::{Equalizer, PlayState};
use super::playing_spot::PlayingSpot;
use crate::covers::{CoverArt, Covers};
use crate::md::shape::{focus_ring, hairline_border, static_ring};
use crate::theme::md;
use crate::theme::{IdText, dp, hairline, r};

/// Copertina quadrata di `side` dp. `unavailable` la copre con un dither al 50 % di `DEEP_BLACK`.
#[derive(IntoElement)]
pub struct Cover {
    side: f32,
    unavailable: bool,
    round: bool,
    url: Option<SharedString>,
    /// An image already decoded in memory (the preview of a picked file): drawn in place of `url`.
    image: Option<Arc<RenderImage>>,
    /// The corner radii in dp (top left, top right, bottom right, bottom left): `XS` unless set.
    corners: [f32; 4],
}

impl Cover {
    pub fn new(side: f32) -> Self {
        Self {
            side,
            unavailable: false,
            round: false,
            url: None,
            image: None,
            corners: [identity::shape::XS; 4],
        }
    }

    /// An image the app already holds (not fetched from the backend), square: it takes the place of the
    /// address.
    pub fn image(mut self, image: Arc<RenderImage>) -> Self {
        self.image = Some(image);
        self
    }

    /// The corner radius in dp (`identity::shape::TILE`, `HERO`...), clamped to half the side.
    pub fn radius(mut self, radius: f32) -> Self {
        self.corners = [radius; 4];
        self
    }

    /// Each corner's radius (top left, top right, bottom right, bottom left): a mosaic rounds only its outer
    /// corners.
    pub fn corners(mut self, corners: [f32; 4]) -> Self {
        self.corners = corners;
        self
    }

    /// Kept for its callers: every cover now picks its tier (up to 512 px) from its drawn size.
    pub fn large(self) -> Self {
        self
    }

    /// The address of the real cover: the store asks the core for it the first time and draws it
    /// when it arrives.
    pub fn url(mut self, url: Option<SharedString>) -> Self {
        self.url = url;
        self
    }

    pub fn unavailable(mut self, unavailable: bool) -> Self {
        self.unavailable = unavailable;
        self
    }

    /// Pixel circle mask (`MASK_PIXEL_CIRCLE`, artist photo and avatar): the field and the photo are
    /// painted only inside the circle rasterised at AP resolution, stepped edges of 1 AP. Outside the
    /// cerchio resta la superficie sotto (la riga in hover, la tela).
    pub fn circle(mut self) -> Self {
        self.round = true;
        self
    }
}

/// The image to draw: a cover in its two small versions, or a tier.
enum Art {
    Sized(CoverArt),
    Whole(Arc<RenderImage>),
}

/// Draws the cover in its box, with the origin and the side rounded to physical pixels (the
/// sampler stays near 1:1) and the smallest version that covers those pixels.
fn paint_cover(window: &mut Window, cx: &mut App, art: &Art, slot: Bounds<gpui::Pixels>, corners: [f32; 4]) {
    Covers::drain_retired(window, cx);
    let scale = window.scale_factor();
    let (x, y) = ((f32::from(slot.origin.x) * scale).round(), (f32::from(slot.origin.y) * scale).round());
    let side = (f32::from(slot.size.width) * scale).round();
    let image = match art {
        Art::Sized(art) => art.for_device_px(side),
        Art::Whole(image) => Arc::clone(image),
    };
    let bounds = Bounds::new(point(px(x / scale), px(y / scale)), size(px(side / scale), px(side / scale)));
    // If the image does not fit in the atlas, the `GRAPHITE` field stays behind it.
    let half = side / scale / 2.0;
    let [tl, tr, br, bl] = corners.map(|radius| px(radius.min(half)));
    let corners = Corners { top_left: tl, top_right: tr, bottom_right: br, bottom_left: bl };
    let _ = window.paint_image(bounds, bounds, corners, image, 0, false);
}

/// A cover that fills a box of any shape (a genre card): the square image is scaled until it covers the
/// whole box and centred, and what overflows is cropped, as CSS `object-fit: cover`. It draws nothing until
/// the artwork is there, so the surface under it (the placeholder) shows meanwhile.
#[derive(IntoElement)]
pub struct CoverBackdrop {
    url: SharedString,
    radius: f32,
    /// The expected width in dp of the box, to pick the version that covers its device pixels.
    width_hint: f32,
}

impl CoverBackdrop {
    pub fn new(url: impl Into<SharedString>, width_hint: f32) -> Self {
        Self { url: url.into(), radius: identity::shape::XS, width_hint }
    }

    /// The corner radius in dp.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
}

impl RenderOnce for CoverBackdrop {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let device_px = f32::from(dp(self.width_hint)) * window.scale_factor();
        let sized = Covers::art(&self.url, cx);
        let art = match Covers::tier(&self.url, device_px, cx) {
            Some(image) => Some(Art::Whole(image)),
            None => sized.map(Art::Sized),
        };
        let radius = f32::from(dp(self.radius));
        match art {
            Some(art) => canvas(
                |_, _, _| (),
                move |bounds, (), window, cx| paint_backdrop(window, cx, &art, bounds, radius),
            )
            .absolute()
            .size_full()
            .into_any_element(),
            None => div().absolute().size_full().into_any_element(),
        }
    }
}

/// Paints `art` over `slot` so that it covers it entirely, centred, cropped to the slot.
fn paint_backdrop(window: &mut Window, cx: &mut App, art: &Art, slot: Bounds<gpui::Pixels>, radius: f32) {
    Covers::drain_retired(window, cx);
    let scale = window.scale_factor();
    let (width, height) = (f32::from(slot.size.width), f32::from(slot.size.height));
    let side = width.max(height);
    let image = match art {
        Art::Sized(art) => art.for_device_px(side * scale),
        Art::Whole(image) => Arc::clone(image),
    };
    let origin = point(
        px(f32::from(slot.origin.x) - (side - width) / 2.0),
        px(f32::from(slot.origin.y) - (side - height) / 2.0),
    );
    let image_bounds = Bounds::new(origin, size(px(side), px(side)));
    let r = px(radius.min(width.min(height) / 2.0));
    let corners = Corners { top_left: r, top_right: r, bottom_right: r, bottom_left: r };
    let _ = window.paint_image(slot, image_bounds, corners, image, 0, false);
}

impl RenderOnce for Cover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let device_px = f32::from(dp(self.side)) * window.scale_factor();
        let held = self.image.clone().map(Art::Whole);
        let art = held.or_else(|| {
            self.url.as_deref().and_then(|url| {
                // The small versions first: the 256 tier may ride on their answer.
                let sized = Covers::art(url, cx);
                match Covers::tier(url, device_px, cx) {
                    Some(image) => Some(Art::Whole(image)),
                    None => sized.map(Art::Sized),
                }
            })
        });
        // The reference design's `ArtworkShape` (4 dp) or a circle; the placeholder is a tonal tile with the note.
        let half = self.side / 2.0;
        let corners = if self.round { [half; 4] } else { self.corners.map(|radius| radius.min(half)) };
        let scheme = md::scheme();
        let content: AnyElement = match art {
            Some(art) => canvas(
                |_, _, _| (),
                move |bounds, (), window, cx| {
                    paint_cover(window, cx, &art, bounds, corners.map(|radius| f32::from(dp(radius))))
                },
            )
            .absolute()
            .size_full()
            .into_any_element(),
            None => {
                let glyph = if self.round { crate::md::icons::PERSON } else { crate::md::icons::MUSIC_NOTE };
                crate::md::icons::Icon::new(glyph, md::c(scheme.on_surface_variant))
                    .size((self.side * 0.4).clamp(16.0, 64.0))
                    .into_any_element()
            }
        };
        let mut field = div()
            .relative()
            .flex_none()
            .size(dp(self.side))
            .rounded_tl(dp(corners[0]))
            .rounded_tr(dp(corners[1]))
            .rounded_br(dp(corners[2]))
            .rounded_bl(dp(corners[3]))
            .bg(md::c(scheme.surface_container_highest))
            .flex()
            .items_center()
            .justify_center()
            .child(content);
        if self.unavailable {
            field = field.opacity(0.4);
        }
        field.into_any_element()
    }
}

/// Album or artist tile: cover, title, subtitle. Hover: the cover rises 1 AP over a 2 AP hard ledge, the
/// 40 dp play button steps in at the bottom right (only with [`AlbumTile::on_play`]) and the title brightens;
/// pressed: down 1 AP without the ledge; selected: `WARM_WHITE` frame;
/// in playback: `eq` before the subtitle. ArtistTile ([`AlbumTile::round`]): photo in the pixel circle
/// and centred text.
#[derive(IntoElement)]
pub struct AlbumTile {
    id: ElementId,
    title: SharedString,
    subtitle: SharedString,
    cover_url: Option<SharedString>,
    round: bool,
    side: f32,
    selected: bool,
    disabled: bool,
    playing: Option<PlayState>,
    /// Dove `Shell` dipinge l'equalizzatore al posto del tile (vedi `playing_spot`).
    spot: Option<PlayingSpot>,
    /// A label on the corner of the cover («Nuovo»).
    badge: Option<SharedString>,
    /// The covers of a set (liked songs, a mix): a [`Collage`] in place of one cover.
    mosaic: Vec<SharedString>,
    meta: Option<SharedString>,
    /// The subtitle in the mono metadata role, upper case («PLAYLIST · 4 DI 11»).
    mono_subtitle: bool,
    /// A thin line under the text, filled to this fraction (*Riprendi*: how much of the set was heard).
    progress: Option<f32>,
    on_play: Option<OnClick>,
    preview: Preview,
    on_click: Option<OnClick>,
    on_menu: Option<OnClick>,
}

impl AlbumTile {
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            cover_url: None,
            round: false,
            side: 160.0,
            selected: false,
            disabled: false,
            playing: None,
            spot: None,
            badge: None,
            mosaic: Vec::new(),
            meta: None,
            mono_subtitle: false,
            progress: None,
            on_play: None,
            preview: Preview::Live,
            on_click: None,
            on_menu: None,
        }
    }

    pub fn side(mut self, side: f32) -> Self {
        self.side = side;
        self
    }

    /// The real cover (or the photo, for an artist).
    pub fn cover_url(mut self, url: Option<SharedString>) -> Self {
        self.cover_url = url;
        self
    }

    /// ArtistTile: photo in the pixel circle, centred text.
    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }

    /// Play, on Enter or Space with the tile focused (a mouse click opens it). There is no play disc on the
    /// cover; the context menu is the other way to play.
    pub fn on_play(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_play = Some(std::rc::Rc::new(handler));
        self
    }

    /// A mono line under the artist (year, kind): the discography only.
    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The subtitle as a mono metadata line, upper case (the Home's *Riprendi*).
    pub fn mono_subtitle(mut self) -> Self {
        self.mono_subtitle = true;
        self
    }

    /// A thin progress line under the text, `fraction` of it in the accent.
    pub fn progress(mut self, fraction: f32) -> Self {
        self.progress = Some(fraction.clamp(0.0, 1.0));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn playing(mut self, state: PlayState) -> Self {
        self.playing = Some(state);
        self
    }

    /// Come [`AlbumTile::playing`], ma l'equalizzatore lo dipinge `Shell` sopra la vista in cache.
    pub fn playing_at(mut self, state: PlayState, spot: &PlayingSpot) -> Self {
        self.playing = Some(state);
        self.spot = Some(spot.clone());
        self
    }

    /// A label on the top-left corner of the cover (count `Badge`: «Nuovo»).
    pub fn badge(mut self, text: impl Into<SharedString>) -> Self {
        self.badge = Some(text.into());
        self
    }

    /// The covers of a set, drawn as a [`Collage`]: with four different covers a 2 x 2, otherwise the first.
    pub fn mosaic(mut self, urls: Vec<SharedString>) -> Self {
        self.mosaic = urls;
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

    /// The right button: opens the tile's context menu where the click was.
    pub fn on_menu(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(std::rc::Rc::new(handler));
        self
    }
}

/// The room an [`AlbumTile`] keeps around its cover (for the outset focus ring): a row that wants the
/// covers on the margin starts this much before it and closes the gap by twice this.
pub const TILE_PAD: f32 = 10.0;

impl RenderOnce for AlbumTile {
    /// The identity tile (D-013): the cover (`XS` corners, or a circle for an artist) with no card fill; the
    /// title in the track-title role on one line over the artist in secondary body, and in a discography a
    /// mono line (year, kind). Hover: a 6 % `text-primary` layer over the cover and an underlined title;
    /// pressed 10 %. There is no floating play disc: the tile opens, and Enter or Space plays.
    /// Focus: an outset ring around the cover. Selected: a hairline in the accent around the cover.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        let art = if !self.mosaic.is_empty() {
            Collage::new(self.side, self.mosaic.clone())
                .radius(identity::shape::TILE)
                .disabled(self.disabled)
                .into_any_element()
        } else {
            let url = self.cover_url.clone();
            let mut art =
                Cover::new(self.side).url(url).unavailable(self.disabled).radius(identity::shape::TILE);
            if self.round {
                art = art.circle();
            }
            art.into_any_element()
        };
        let t = if self.disabled { 0.0 } else { v.hover_t };
        let cover_radius = if self.round { identity::shape::ROUND } else { identity::shape::TILE };
        let mut cover = div().relative().flex_none().size(dp(self.side)).child(art);
        if let Some(text) = self.badge.clone() {
            cover = cover
                .child(div().absolute().left(dp(8.0)).top(dp(8.0)).child(Badge::new(text, BadgeKind::Count)));
        }
        // The hover and press layers sit over the artwork.
        let layer = if v.pressed && !self.disabled {
            Some(md::alpha(scheme.on_surface, 0.10))
        } else if t > 0.0 {
            Some(md::alpha(scheme.on_surface, 0.06 * t))
        } else {
            None
        };
        if let Some(layer) = layer {
            cover =
                cover.child(div().absolute().top_0().left_0().size_full().rounded(r(cover_radius)).bg(layer));
        }
        if self.selected {
            cover = cover.child(
                hairline_border(
                    div().absolute().top_0().left_0().size_full().rounded(r(cover_radius)),
                    hairline(window),
                )
                .border_color(md::c(scheme.primary)),
            );
        }
        cover = cover.child(if v.force_ring {
            static_ring(cover_radius)
        } else {
            focus_ring(cover_radius, wired.focus.clone())
        });
        let muted =
            if self.disabled { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.on_surface_variant) };
        let mut subtitle = div().flex().items_center().gap(dp(4.0)).min_w_0().text_color(muted);
        if self.round {
            subtitle = subtitle.justify_center();
        }
        subtitle = subtitle.id_type(if self.mono_subtitle {
            identity::typography::METADATA
        } else {
            identity::typography::SECONDARY_BODY
        });
        if let Some(state) = self.playing {
            subtitle = subtitle.child(match &self.spot {
                Some(spot) => spot.marker(state).into_any_element(),
                None => Equalizer::new(state).into_any_element(),
            });
        }
        let subtitle_text =
            if self.mono_subtitle { SharedString::from(self.subtitle.to_uppercase()) } else { self.subtitle };
        let subtitle = subtitle.child(div().truncate().child(subtitle_text));
        let title_color =
            if self.disabled { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.on_surface) };
        let mut text = div().w(dp(self.side)).flex().flex_col().gap(dp(2.0)).pt(dp(identity::space::S3));
        if self.round {
            text = text.items_center();
        }
        let mut title = div()
            .id_type(identity::typography::TRACK_TITLE)
            .text_color(title_color)
            .truncate()
            .child(self.title);
        if v.hovered && !self.disabled {
            title = title.underline();
        }
        let mut text = text.child(title).child(subtitle);
        if let Some(meta) = self.meta.clone() {
            text = text.child(
                div().id_type(identity::typography::METADATA).text_color(muted).truncate().child(meta),
            );
        }
        if let Some(fraction) = self.progress {
            // A 3 dp line with round ends: the faint rest, the heard part in the accent.
            let line = dp(3.0);
            text = text.child(
                div()
                    .mt(dp(identity::space::S2))
                    .w_full()
                    .h(line)
                    .rounded(line)
                    .bg(md::alpha(scheme.on_surface, 0.10))
                    .child(
                        div().h_full().w(gpui::relative(fraction)).rounded(line).bg(md::c(scheme.primary)),
                    ),
            );
        }
        let element = wired
            .element
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .pt(dp(TILE_PAD))
            .px(dp(TILE_PAD))
            .pb(dp(6.0))
            .child(cover)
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
        let element = with_secondary_click(element, if self.disabled { None } else { self.on_menu });
        with_click(element, if self.disabled { None } else { handler })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn album_tile_stores_on_menu_and_round() {
        let tile = AlbumTile::new("t", "Artista", "Dettaglio")
            .round()
            .side(160.0)
            .on_click(|_, _, _| {})
            .on_menu(|_, _, _| {});
        assert!(tile.round);
        assert_eq!(tile.side, 160.0);
        assert!(tile.on_click.is_some());
        assert!(tile.on_menu.is_some());
    }
}
