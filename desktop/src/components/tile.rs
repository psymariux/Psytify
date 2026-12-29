//! Cover (the artwork, or what stands for it) and AlbumTile. The artwork comes from the deposit (`crate::covers`, which
//! asks the core) in the version or tier that covers the drawn device pixels, and is painted on the device pixel grid.
//! While it is on its way its place is a tint; a thing that has none is printed in a world of its own with its initial
//! ([`Cover::named`]), so a missing cover is never a grey hole.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Corners, ElementId, InteractiveElement, IntoElement, ParentElement, RenderImage,
    RenderOnce, SharedString, Styled, Window, canvas, div, point, px, size,
};
use psytify_design::identity;
use psytify_design::identity::lacquer::{POSTER, SLEEVE, THROW_CARD};
use psytify_design::identity::world::WORLDS;
use psytify_design::tokens::motion::{COVER_ZOOM, MOTION_LIFT, MOTION_TRACK};

use super::badge::{Badge, BadgeKind};
use super::collage::Collage;
use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::indicators::{Equalizer, PlayState};
use super::playing_spot::PlayingSpot;
use crate::covers::{CoverArt, Covers};
use crate::md::lacquer::sun;
use crate::md::shape::{focus_ring, hairline_border, static_ring};
use crate::theme::md;
use crate::theme::{DisplayText as _, IdText, dp, hairline, r};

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
    /// How much larger than its frame the picture is drawn (0: exactly the frame).
    zoom: f32,
    /// Whose it is, see [`Cover::named`].
    name: Option<SharedString>,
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
            zoom: 0.0,
            name: None,
        }
    }

    /// Whose it is. With no address, its initial is printed in its place, in a world that the name chooses.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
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

    /// The picture comes closer inside its frame, which keeps its size and corners (`COVER_ZOOM` under the pointer).
    pub fn zoom(mut self, zoom: f32) -> Self {
        self.zoom = zoom.max(0.0);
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

/// How much of the ink is in the thin edge of a cover: enough for a white sleeve on a white slab, or a black one at
/// night, to keep its outline.
const EDGE: f32 = 0.12;

/// Draws the cover in its box, with the origin and the side rounded to physical pixels (the
/// sampler stays near 1:1) and the smallest version that covers those pixels, and its thin `edge`.
fn paint_cover(
    window: &mut Window,
    cx: &mut App,
    art: &Art,
    slot: Bounds<gpui::Pixels>,
    corners: [f32; 4],
    zoom: f32,
    edge: gpui::Hsla,
) {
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
    let grow = px(side / scale * zoom / 2.0);
    let picture = if zoom > 0.0 { bounds.dilate(grow) } else { bounds };
    let _ = window.paint_image(bounds, picture, corners, image, 0, false);
    window.paint_quad(
        gpui::outline(bounds, edge, gpui::BorderStyle::Solid)
            .border_widths(px(1.0 / scale))
            .corner_radii(corners),
    );
}

/// The first letter or figure of a name, as a capital. Pure.
fn initial(name: &str) -> Option<SharedString> {
    let first = name.chars().find(|c| c.is_alphanumeric())?;
    Some(first.to_uppercase().collect::<String>().into())
}

/// The world a name is printed in: always the same for the same name, never the table's (`house`). Pure.
fn world_of_name(name: &str, house: usize) -> usize {
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let all = WORLDS.len();
    #[allow(clippy::cast_possible_truncation)]
    let ix = (hash >> 32) as usize % all;
    if ix == house { (ix + 1) % all } else { ix }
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
        let zoom = self.zoom;
        let edge = md::alpha(scheme.on_surface, EDGE);
        let mut ground = md::c(scheme.surface_container_highest);
        let printed = self
            .name
            .as_ref()
            .filter(|_| art.is_none() && self.url.is_none())
            .and_then(|name| Some((initial(name)?, world_of_name(name, crate::world::house_ix()))));
        let content: AnyElement = match art {
            Some(art) => canvas(
                |_, _, _| (),
                move |bounds, (), window, cx| {
                    let corners = corners.map(|radius| f32::from(dp(radius)));
                    paint_cover(window, cx, &art, bounds, corners, zoom, edge);
                },
            )
            .absolute()
            .size_full()
            .into_any_element(),
            None if printed.is_some() => {
                let (letter, world) = printed.unwrap_or_default();
                let planes = &crate::world::lit_of(world).planes;
                ground = md::c(planes.room);
                let size = POSTER.at(self.side * 0.52);
                div()
                    .display(size)
                    .line_height(dp(self.side))
                    .text_color(md::c(planes.text))
                    .child(letter)
                    .into_any_element()
            }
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
            .bg(ground)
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

/// Album or artist tile: cover, title, subtitle. Under the pointer the record comes out of the sleeve and the play key
/// rises at the bottom right (only with [`AlbumTile::on_play`]); in playback both stay, the key as a pause, with the
/// bars before the subtitle. ArtistTile ([`AlbumTile::round`]): a round photo and centred text.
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
    /// A drawn picture in place of a cover (the liked songs' heart, the DJ).
    art: Option<super::list_row::RowArt>,
    /// A sleeve printed in one colour with its name on it (a mix).
    printed: Option<Printed>,
    meta: Option<SharedString>,
    /// The subtitle in the metadata role («Playlist · 4 di 11»).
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
            art: None,
            printed: None,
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

    /// A sleeve of its own colour with the name printed on it, for a set that has no cover: a mix. The line under it is
    /// the subtitle alone.
    pub fn printed(mut self, printed: Printed) -> Self {
        self.cover_url = printed.faces.first().cloned();
        self.printed = Some(printed);
        self
    }

    /// ArtistTile: photo in the pixel circle, centred text.
    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }

    /// Play: the disc that rises on the cover, and Enter or Space with the tile focused (a click opens it). With
    /// [`AlbumTile::playing`] the handler must also pause.
    pub fn on_play(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_play = Some(std::rc::Rc::new(handler));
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

    /// A drawn picture in place of the cover (the liked songs' heart, the DJ).
    pub fn art(mut self, art: super::list_row::RowArt) -> Self {
        self.art = Some(art);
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

/// The cover of what plays, which changes under the eye: the new one dissolves in over the old while it settles from a
/// little closer (`MOTION_TRACK`, D-054). The first cover, and reduced motion, are a cut.
#[derive(IntoElement)]
pub struct LiveCover {
    id: ElementId,
    side: f32,
    radius: f32,
    url: Option<SharedString>,
}

/// How long the old cover waits for a new one that is not here yet, before the placeholder takes over.
const TURN_WAIT_MS: u64 = 900;

/// The cover shown, the one before it, and how far the change is.
struct Turn {
    url: Option<SharedString>,
    /// Since when another cover is wanted and not here.
    waiting: Option<std::time::Instant>,
    before: Option<SharedString>,
    t: crate::motion::Tween,
}

impl LiveCover {
    pub fn new(id: impl Into<ElementId>, side: f32, url: Option<SharedString>) -> Self {
        Self { id: id.into(), side, radius: identity::shape::XS, url }
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
}

impl RenderOnce for LiveCover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ms = crate::motion::duration(MOTION_TRACK, cx);
        let first = self.url.clone();
        let state = window.use_keyed_state(self.id, cx, |_, _: &mut gpui::Context<Turn>| Turn {
            url: first,
            waiting: None,
            before: None,
            t: crate::motion::Tween::at(1.0),
        });
        let now = std::time::Instant::now();
        let here = self.url.as_deref().is_some_and(|url| Covers::art(url, cx).is_some());
        let (url, before, t, waiting) = state.update(cx, |turn, _| {
            if turn.url == self.url {
                turn.waiting = None;
            } else if !here
                && turn.url.is_some()
                && now.saturating_duration_since(*turn.waiting.get_or_insert(now)).as_millis()
                    < u128::from(TURN_WAIT_MS)
            {
                // Never a hole between two covers: the old one stays until the new one can take its place.
            } else {
                turn.waiting = None;
                turn.before = std::mem::replace(&mut turn.url, self.url.clone());
                turn.t = crate::motion::Tween::at(0.0);
                turn.t.set(1.0, ms, now);
            }
            if !turn.t.running(now) {
                turn.before = None;
            }
            (turn.url.clone(), turn.before.clone(), turn.t, turn.waiting.is_some())
        });
        if waiting {
            crate::md::anim::request_refresh(window, cx, TURN_WAIT_MS);
        }
        crate::motion::keep_running(window, t.running(now));
        let t = t.value(now);
        let cover = |url| Cover::new(self.side).url(url).radius(self.radius);
        let mut stack = div().relative().flex_none().size(dp(self.side));
        if t < 1.0 {
            stack = stack.child(div().absolute().top_0().left_0().child(cover(before)));
        }
        stack.child(
            div().absolute().top_0().left_0().opacity(t).child(cover(url).zoom(2.0 * COVER_ZOOM * (1.0 - t))),
        )
    }
}

/// The front of a sleeve printed in one colour (D-057): the name as large as it fits, and who is in it as small round
/// portraits at the foot. The colour is that of the world its first cover chooses.
pub struct Printed {
    pub world: usize,
    pub title: SharedString,
    pub faces: Vec<SharedString>,
}

impl Printed {
    pub fn draw(self, side: f32, cx: &App) -> impl IntoElement + use<> {
        /// Portraits on the foot of the sleeve, at most.
        const FACES: usize = 4;
        let planes = &crate::world::lit_of(self.world).planes;
        let pad = (side * 0.085).round();
        let face = (side * 0.23).round();
        let room = crate::theme::TitleRoom {
            width: side - 2.0 * pad,
            height: side - 2.0 * pad - face - 6.0,
            lines: 3,
            least: 17.0,
        };
        let (lines, size) =
            crate::theme::fit_title(&self.title, POSTER.at((side * 0.27).min(56.0)), room, cx);
        let title = crate::theme::title_block(lines, size, room.width, md::c(planes.text), cx);
        let faces = self.faces.into_iter().take(FACES).enumerate().map(|(ix, url)| {
            div()
                .flex_none()
                .when_not_first(ix, face)
                .p(dp(2.0))
                .rounded_full()
                .bg(md::c(planes.room))
                .child(Cover::new(face - 4.0).url(Some(url)).circle())
        });
        div()
            .size(dp(side))
            .rounded(r(SLEEVE))
            .bg(md::c(planes.room))
            .p(dp(pad))
            .flex()
            .flex_col()
            .justify_between()
            .child(title)
            .child(div().flex().items_center().children(faces))
    }
}

/// The portraits of a row overlap a little, the first at the edge.
trait Overlap: Styled + Sized {
    fn when_not_first(self, ix: usize, side: f32) -> Self {
        if ix == 0 { self.ml(dp(-2.0)) } else { self.ml(dp(-side * 0.26)) }
    }
}

impl Overlap for gpui::Div {}

/// The room an [`AlbumTile`] keeps around its cover (for the outset focus ring): a row that wants the
/// covers on the margin starts this much before it and closes the gap by twice this.
pub const TILE_PAD: f32 = 10.0;

/// How far out the record of what is playing stays, over the side of its sleeve.
const OUT_PLAYING: f32 = 0.18;

/// The play key on a cover: its side, its distance from the corner, and how far below it starts.
pub const DISC: f32 = 46.0;
const DISC_INSET: f32 = 8.0;
const DISC_RISE: f32 = 10.0;

/// The play key over the bottom right corner of a picture, `t` (0 to 1) of the way in: it rises and grows. A press
/// on it does not open what is under it.
pub fn play_disc(id: impl Into<ElementId>, t: f32, playing: bool, on_play: OnClick) -> AnyElement {
    let side = DISC * (0.8 + 0.2 * t);
    div()
        .absolute()
        .right(dp(DISC_INSET + (DISC - side) / 2.0))
        .bottom(dp(DISC_INSET + (DISC - side) / 2.0 - DISC_RISE * (1.0 - t)))
        .opacity(t)
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            super::icon_button::IconButton::new(
                id,
                if playing { psytify_design::sprite::ICON_PAUSE } else { psytify_design::sprite::ICON_PLAY },
            )
            .primary()
            .size(side)
            .glyph_size(20.0 * side / DISC)
            .tooltip(if playing { "Pausa" } else { "Riproduci" }, None)
            .on_click(move |event, window, cx| on_play(event, window, cx)),
        )
        .into_any_element()
}

impl RenderOnce for AlbumTile {
    /// A sleeve lying on the table with its title under it (D-057). Under the pointer the record comes out of it and
    /// the play key rises; what is playing keeps its record out. An artist is a round photo, and no record. Focus is
    /// an outset ring around the cover; selected, a ring in the action colour.
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        // The record and the key take their time (`MOTION_LIFT`); the title answers at once.
        let near = v.hovered && !self.disabled;
        let lift = crate::motion::follow(
            ElementId::from((self.id.clone(), "lift")),
            if near { 1.0 } else { 0.0 },
            MOTION_LIFT,
            window,
            cx,
        );
        let cover_radius = if self.round { identity::shape::ROUND } else { SLEEVE };
        let label = self.cover_url.clone().or_else(|| self.mosaic.first().cloned());
        let is_printed = self.printed.is_some();
        let art = if let Some(printed) = self.printed.take() {
            printed.draw(self.side, cx).into_any_element()
        } else if let Some(art) = self.art.clone() {
            super::list_row::row_art(art, self.side, &self.title)
        } else if !self.mosaic.is_empty() {
            Collage::new(self.side, self.mosaic.clone())
                .radius(SLEEVE)
                .disabled(self.disabled)
                .into_any_element()
        } else if self.cover_url.is_none() && !self.round && !self.title.is_empty() {
            // Without a cover the sleeve has its title on it.
            let world = world_of_name(&self.title, crate::world::house_ix());
            Printed { world, title: self.title.clone(), faces: Vec::new() }
                .draw(self.side, cx)
                .into_any_element()
        } else {
            let mut art = Cover::new(self.side)
                .url(self.cover_url.clone())
                .named(self.title.clone())
                .unavailable(self.disabled)
                .radius(SLEEVE);
            if self.round {
                // A face has no record: the picture comes a little closer instead.
                art = art.circle().zoom(COVER_ZOOM * lift);
            }
            art.into_any_element()
        };
        let mut cover = div().relative().flex_none().size(dp(self.side));
        if !self.round && self.side >= super::record::LEAST_SIDE {
            let resting = if self.playing.is_some() { OUT_PLAYING } else { 0.0 };
            let out = resting + (super::record::OUT_HOVER - resting) * lift;
            if !self.disabled {
                cover = cover.child(super::record::UnderSleeve::new(self.side, out, label));
            }
        }
        // A face, and a sleeve too small to open, throw the same shadow by themselves.
        let alone = self.round || self.side < super::record::LEAST_SIDE;
        let shadow =
            if self.disabled || !alone { Vec::new() } else { sun(THROW_CARD, md::c(md::planes().shadow)) };
        cover = cover.child(div().relative().size_full().rounded(r(cover_radius)).shadow(shadow).child(art));
        if let Some(text) = self.badge.clone() {
            cover = cover
                .child(div().absolute().left(dp(8.0)).top(dp(8.0)).child(Badge::new(text, BadgeKind::Count)));
        }
        // The press layer sits over the artwork.
        if v.pressed && !self.disabled {
            let layer = md::alpha(scheme.on_surface, 0.10);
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
        if let Some(play) = self.on_play.clone().filter(|_| !self.disabled) {
            let playing = self.playing.is_some_and(|state| state != PlayState::Paused);
            let shown = if self.playing.is_some() { 1.0 } else { lift };
            if shown > 0.0 {
                cover =
                    cover.child(play_disc(ElementId::from((self.id.clone(), "play")), shown, playing, play));
            }
        }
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
        let subtitle_text = self.subtitle;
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
        // The name is on the sleeve already.
        let mut text = if is_printed { text.child(subtitle) } else { text.child(title).child(subtitle) };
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
                    .bg(md::alpha(scheme.on_surface, 0.16))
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
    fn a_name_has_its_initial_and_its_world() {
        assert_eq!(initial("  marea kuroi").as_deref(), Some("M"));
        assert_eq!(initial("«1999»").as_deref(), Some("1"));
        assert_eq!(initial("…"), None);
        let world = world_of_name("Marea Kuroi", 0);
        assert_eq!(world, world_of_name("Marea Kuroi", 0));
        for house in 0..WORLDS.len() {
            assert_ne!(world_of_name("Marea Kuroi", house), house);
        }
    }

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
