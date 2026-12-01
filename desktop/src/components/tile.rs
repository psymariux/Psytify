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
use psytify_design::sprite;

use super::badge::{Badge, BadgeKind};
use super::control::{OnClick, Preview, wire, with_click};
use super::icon_button::IconButton;
use super::indicators::{Equalizer, PlayState};
use super::playing_spot::PlayingSpot;
use crate::covers::{CoverArt, Covers};
use crate::theme::dp;
use crate::theme::md::{self, MdText};

/// The tile's play button.
const PLAY_SIDE: f32 = 40.0;

/// Copertina quadrata di `side` dp. `unavailable` la copre con un dither al 50 % di `DEEP_BLACK`.
#[derive(IntoElement)]
pub struct Cover {
    side: f32,
    unavailable: bool,
    round: bool,
    url: Option<SharedString>,
}

impl Cover {
    pub fn new(side: f32) -> Self {
        Self { side, unavailable: false, round: false, url: None }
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
fn paint_cover(window: &mut Window, cx: &mut App, art: &Art, slot: Bounds<gpui::Pixels>, radius: f32) {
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
    let _ =
        window.paint_image(bounds, bounds, Corners::all(px(radius.min(side / scale / 2.0))), image, 0, false);
}

impl RenderOnce for Cover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let device_px = f32::from(dp(self.side)) * window.scale_factor();
        let art = self.url.as_deref().and_then(|url| {
            // The small versions first: the 256 tier may ride on their answer.
            let sized = Covers::art(url, cx);
            match Covers::tier(url, device_px, cx) {
                Some(image) => Some(Art::Whole(image)),
                None => sized.map(Art::Sized),
            }
        });
        // The reference design's `ArtworkShape` (4 dp) or a circle; the placeholder is a tonal tile with the note.
        let radius = if self.round { self.side / 2.0 } else { md::shape::ARTWORK };
        let scheme = md::scheme();
        let content: AnyElement = match art {
            Some(art) => canvas(
                |_, _, _| (),
                move |bounds, (), window, cx| paint_cover(window, cx, &art, bounds, f32::from(dp(radius))),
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
            .rounded(dp(radius))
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

/// Il mosaico 2 x 2 di un mix: quattro copertine di mezzo lato, a filo (niente spazio fra le quattro).
fn mosaic(side: f32, urls: &[SharedString], disabled: bool) -> AnyElement {
    let half = side / 2.0;
    div()
        .flex_none()
        .size(dp(side))
        .flex()
        .flex_wrap()
        .children(
            urls.iter().take(4).map(|url| Cover::new(half).url(Some(url.clone())).unavailable(disabled)),
        )
        .into_any_element()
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
    on_play: Option<OnClick>,
    side: f32,
    selected: bool,
    disabled: bool,
    playing: Option<PlayState>,
    /// Dove `Shell` dipinge l'equalizzatore al posto del tile (vedi `playing_spot`).
    spot: Option<PlayingSpot>,
    /// A label on the corner of the cover («Nuovo»).
    badge: Option<SharedString>,
    /// A mix's 2 x 2 mosaic: up to four different covers in place of one.
    mosaic: Vec<SharedString>,
    preview: Preview,
    on_click: Option<OnClick>,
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
            on_play: None,
            side: 160.0,
            selected: false,
            disabled: false,
            playing: None,
            spot: None,
            badge: None,
            mosaic: Vec::new(),
            preview: Preview::Live,
            on_click: None,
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

    /// The Play on the cover (on hover): without it, the tile only opens.
    pub fn on_play(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_play = Some(std::rc::Rc::new(handler));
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

    /// A mix's mosaic: with four different covers a 2 x 2, otherwise the first.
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
}

impl RenderOnce for AlbumTile {
    /// The reference design's shelf card (`HomeItemContentPlaylist`, `HomeItemArtist`): an 8 dp clickable card padded
    /// 10 dp, the cover (4 dp, or a circle for an artist), the title in `titleSmall` (two lines) and the
    /// subtitle in `bodySmall`; on hover a state layer, and the round play button over the cover.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        let art = if self.mosaic.len() >= 4 {
            mosaic(self.side, &self.mosaic, self.disabled)
        } else {
            let url = self.mosaic.first().cloned().or_else(|| self.cover_url.clone());
            let mut art = Cover::new(self.side).url(url).unavailable(self.disabled);
            if self.round {
                art = art.circle();
            }
            art.into_any_element()
        };
        let t = if self.disabled { 0.0 } else { v.hover_t };
        let mut cover = div().relative().flex_none().size(dp(self.side)).child(art);
        if let Some(text) = self.badge.clone() {
            cover = cover
                .child(div().absolute().left(dp(8.0)).top(dp(8.0)).child(Badge::new(text, BadgeKind::Count)));
        }
        let show_play = self.playing.is_some() || t > 0.5;
        if let Some(play) = self.on_play.clone().filter(|_| show_play && !self.disabled) {
            let icon =
                if self.playing == Some(PlayState::Playing) { sprite::ICON_PAUSE } else { sprite::ICON_PLAY };
            cover = cover.child(
                div().absolute().right(dp(8.0)).bottom(dp(8.0)).child(
                    IconButton::new(SharedString::from(format!("{:?}-play", self.id)), icon)
                        .primary()
                        .size(PLAY_SIDE)
                        .on_click(move |event, window, cx| {
                            // The Play just plays: it does not also open the tile.
                            cx.stop_propagation();
                            play(event, window, cx);
                        }),
                ),
            );
        }
        let muted = if self.disabled { scheme.on_surface.with_alpha(97) } else { scheme.on_surface_variant };
        let mut subtitle =
            div().flex().items_center().gap(dp(4.0)).md(md::type_::BODY_SMALL).text_color(md::c(muted));
        if let Some(state) = self.playing {
            subtitle = subtitle.child(match &self.spot {
                Some(spot) => spot.marker(state).into_any_element(),
                None => Equalizer::new(state).into_any_element(),
            });
        }
        let subtitle = subtitle.child(div().truncate().child(self.subtitle));
        let title_color = if self.disabled {
            md::alpha(scheme.on_surface, 0.38)
        } else if self.selected {
            md::c(scheme.primary)
        } else {
            md::c(scheme.on_surface)
        };
        let mut text = div().w(dp(self.side)).flex().flex_col().gap(dp(2.0)).pt(dp(8.0));
        if self.round {
            text = text.items_center();
        }
        let title = div().md(md::type_::TITLE_SMALL).text_color(title_color).line_clamp(2).child(self.title);
        let mut element = wired
            .element
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .rounded(dp(md::shape::CARD))
            .pt(dp(10.0))
            .px(dp(10.0))
            .pb(dp(6.0))
            .child(cover)
            .child(text.child(title).child(subtitle));
        if v.pressed {
            element = element.bg(md::pressed_layer(scheme.on_surface));
        } else if t > 0.0 {
            element = element.bg(md::hover_layer(scheme.on_surface, t));
        }
        with_click(element, if self.disabled { None } else { self.on_click })
    }
}
