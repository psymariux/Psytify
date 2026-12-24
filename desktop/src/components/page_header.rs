//! PageHeader: the head of a page that shows an object (album, artist, playlist, liked songs, a profile).
//! D-013: flat on `background`, no cover wash, left-aligned on the 12-column grid. The art sits in the first
//! four columns (a cover 232 dp `XS`, an artist photo or a person 160 dp round, a playlist's 2 x 2 mosaic or
//! a sprite on `surface-elevated`), the text in the others, bottom-aligned: a mono kicker ("ALBUM · 2025"),
//! the name in display type (two lines at most), an optional link (the album's artist), the mono data line
//! with a quality badge, and the action row led by the labelled primary "Riproduci" (44 dp). A hairline
//! closes the head, with 24 dp under it. When the page is too narrow for both, the text wraps under the art.
//! Everything is in dp, so the head grows with the zoom.
//!
//! App screens (Libreria, Scaricati) keep `PageTitle::screen`. [`PageHeader::loading`] is the skeleton at the
//! same size.

use gpui::{
    AnyElement, App, ClickEvent, CursorStyle, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, relative,
};
use psytify_design::identity;
use psytify_design::sprite;
use psytify_design::tokens::size::FRAME_MARGIN;
use psytify_design::tokens::size::cover::{ART_HEADER, AVATAR_L};

use super::badge::{Badge, BadgeKind};
use super::button::Button;
use super::collage::Collage;
use super::control::OnClick;
use super::cover_head::{self, CoverHead};
use super::indicators::Skeleton;
use super::separator::Separator;
use super::tile::Cover;
use crate::theme::md;
use crate::theme::{IdText, dp};

/// The photo of an artist or a person: 160 dp, the circle.
const PHOTO: f32 = AVATAR_L;

/// The art on the left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderArt {
    /// A cover (the placeholder until it arrives, or if there is none).
    Cover(Option<SharedString>),
    /// An artist photo in the pixel circle.
    Round(Option<SharedString>),
    /// A person's avatar in the pixel circle (the profile).
    Avatar(Option<SharedString>),
    /// The covers of a playlist's first tracks: a 2 x 2 mosaic with four different ones, else the first
    /// (or the placeholder).
    Mosaic(Vec<SharedString>),
    /// A sprite on a `surface-elevated` field (liked songs: the filled heart, `text-primary`).
    Sprite(&'static str),
}

impl HeaderArt {
    /// The side of the art: photos are smaller than covers.
    fn side(&self) -> f32 {
        match self {
            Self::Round(_) | Self::Avatar(_) => PHOTO,
            _ => ART_HEADER,
        }
    }
}

/// Up to four different covers, in track order: what the mosaic needs.
pub fn mosaic_urls<'a>(urls: impl IntoIterator<Item = Option<&'a str>>) -> Vec<SharedString> {
    let mut found: Vec<SharedString> = Vec::with_capacity(4);
    for url in urls.into_iter().flatten() {
        if !found.iter().any(|known| known.as_ref() == url) {
            found.push(SharedString::from(url.to_owned()));
            if found.len() == 4 {
                break;
            }
        }
    }
    found
}

fn art(art: HeaderArt) -> AnyElement {
    let side = art.side();
    match art {
        HeaderArt::Cover(url) => Cover::new(side).url(url).into_any_element(),
        HeaderArt::Round(url) | HeaderArt::Avatar(url) => {
            Cover::new(side).url(url).circle().into_any_element()
        }
        HeaderArt::Mosaic(urls) => Collage::new(side, urls).into_any_element(),
        HeaderArt::Sprite(name) => div()
            .flex_none()
            .size(dp(side))
            .rounded(crate::theme::r(identity::shape::XS))
            .bg(md::c(md::scheme().primary))
            .flex()
            .items_center()
            .justify_center()
            .child(
                crate::md::icons::Icon::new(
                    crate::md::icons::for_sprite(name).unwrap_or(crate::md::icons::LIBRARY_MUSIC),
                    md::c(md::scheme().on_primary),
                )
                .size(112.0),
            )
            .into_any_element(),
    }
}

/// Owner metadata strip under a playlist hero title: circular avatar (or initial fallback), bold owner
/// name, and `• N brani, ...` summary.
pub struct OwnerStrip {
    pub name: SharedString,
    pub avatar: Option<SharedString>,
    pub owner_click: Option<(ElementId, OnClick)>,
    pub details: SharedString,
}

/// The head of an object page.
#[derive(IntoElement)]
pub struct PageHeader {
    art: HeaderArt,
    kicker: SharedString,
    kicker_icon: Option<crate::md::icons::Glyph>,
    kicker_action: Option<(ElementId, Option<OnClick>)>,
    /// Why the kicker pill does nothing (shown as its tooltip); set with [`PageHeader::kicker_locked`].
    kicker_hint: Option<SharedString>,
    title: SharedString,
    link: Option<(ElementId, SharedString, OnClick)>,
    owner_strip: Option<OwnerStrip>,
    meta: SharedString,
    badge: Option<SharedString>,
    play: Option<(ElementId, OnClick)>,
    actions: Vec<AnyElement>,
    margin: f32,
    /// The Moonlit hero (D-017), see [`PageHeader::hero`].
    hero: bool,
    /// The art is a button too (a playlist's own image, D-026): its id, its label and what it does.
    art_action: Option<(ElementId, SharedString, OnClick)>,
    /// The page's content width in dp (between the margins), for the hero title's size; see
    /// [`PageHeader::room`].
    room: Option<f32>,
    /// The cover in the corner of the page, see [`PageHeader::cover_head`].
    cover_head: bool,
    /// The side of a cover head's cover, when the page has its own rule.
    side: Option<f32>,
    /// A line in the top left corner of a cover head.
    over: Option<AnyElement>,
    /// A sentence under a cover head's title.
    caption: SharedString,
    /// What the page shows is playing: its button pauses.
    playing: bool,
    /// A click on a cover head's cover.
    art_click: Option<(ElementId, OnClick)>,
}

impl PageHeader {
    pub fn new(art: HeaderArt, kicker: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            art,
            kicker: kicker.into(),
            kicker_icon: None,
            kicker_action: None,
            kicker_hint: None,
            title: title.into(),
            link: None,
            owner_strip: None,
            meta: SharedString::default(),
            badge: None,
            play: None,
            actions: Vec::new(),
            margin: FRAME_MARGIN,
            hero: false,
            art_action: None,
            room: None,
            cover_head: false,
            side: None,
            over: None,
            caption: SharedString::default(),
            playing: false,
            art_click: None,
        }
    }

    /// Adds a leading icon beside the kicker text (for example globe/lock on playlists).
    pub fn kicker_icon(mut self, glyph: crate::md::icons::Glyph) -> Self {
        self.kicker_icon = Some(glyph);
        self
    }

    /// Makes the hero kicker an interactive pill toggle (for example `PLAYLIST PUBBLICA` /
    /// `PLAYLIST PRIVATA`) with a leading icon.
    pub fn kicker_action(
        mut self,
        id: impl Into<ElementId>,
        glyph: crate::md::icons::Glyph,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.kicker_icon = Some(glyph);
        self.kicker_action = Some((id.into(), Some(std::rc::Rc::new(handler))));
        self
    }

    /// The same pill without the toggle: dimmed, no hover and no click, and `hint` as its tooltip (for example
    /// «Accedi per pubblicare» when the playlist cannot be served without an account).
    pub fn kicker_locked(
        mut self,
        id: impl Into<ElementId>,
        glyph: crate::md::icons::Glyph,
        hint: impl Into<SharedString>,
    ) -> Self {
        self.kicker_icon = Some(glyph);
        self.kicker_action = Some((id.into(), None));
        self.kicker_hint = Some(hint.into());
        self
    }

    /// Shows the Spotify-style playlist owner metadata strip below the hero title.
    pub fn owner_strip(mut self, strip: OwnerStrip) -> Self {
        self.owner_strip = Some(strip);
        self
    }

    /// Makes the hero's art a button: on hover a veil with a glyph and `label` says what a click does
    /// (a playlist's «Cambia immagine»). The same action must also be in the action row, which is what the
    /// keyboard reaches.
    pub fn art_action(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.art_action = Some((id.into(), label.into(), std::rc::Rc::new(handler)));
        self
    }

    /// The Moonlit hero (D-017), as the Home's: a big cover at `HERO` corners with a deep soft shadow (an
    /// artist's portrait round), the mono kicker in the accent, the display title, the link, the mono meta, the
    /// pill «Riproduci» and the actions (round soft icon buttons, given by the page). No hairline: space under
    /// it. The text wraps under the art on a narrow page.
    pub fn hero(mut self) -> Self {
        self.hero = true;
        self
    }

    /// The page's content width in dp (`Frame::inner`): the hero title takes the largest size at which it fits
    /// beside the art (or under it, on a narrow page) in two lines, else three, and never runs over the art.
    pub fn room(mut self, inner: f32) -> Self {
        self.room = Some(inner);
        self
    }

    /// The cover whole in the page's top right corner, its light beside it, the words on the left (D-055): the head
    /// of an album, an artist, a playlist. The page gives its content width with [`PageHeader::room`].
    pub fn cover_head(mut self) -> Self {
        self.hero = true;
        self.cover_head = true;
        self
    }

    /// The side of a cover head's cover, in dp, instead of the usual share of the page.
    pub fn side(mut self, side: f32) -> Self {
        self.side = Some(side);
        self
    }

    /// A line in the top left corner of a cover head (the Home's greeting).
    pub fn over(mut self, over: impl IntoElement) -> Self {
        self.over = Some(over.into_any_element());
        self
    }

    /// A sentence under a cover head's title, on two lines at most.
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = caption.into();
        self
    }

    /// What the page shows is playing: «Riproduci» becomes «Pausa».
    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    /// A click on a cover head's cover opens what it shows (nothing is drawn over it).
    pub fn art_click(
        mut self,
        id: impl Into<ElementId>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.art_click = Some((id.into(), std::rc::Rc::new(handler)));
        self
    }

    /// The page's canvas margin (`components::frame`).
    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = margin;
        self
    }

    /// The labelled primary "Riproduci" (44 dp) that leads the action row.
    pub fn play(
        mut self,
        id: impl Into<ElementId>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.play = Some((id.into(), std::rc::Rc::new(handler)));
        self
    }

    /// A link under the title (an album's artist): underlined on hover.
    pub fn link(
        mut self,
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.link = Some((id.into(), text.into(), std::rc::Rc::new(handler)));
        self
    }

    /// The data line (tracks, duration, listeners), ready made.
    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = meta.into();
        self
    }

    /// A quality badge after the data (`LOSSLESS`): quality is not a state, so it is not accent.
    pub fn quality(mut self, text: impl Into<SharedString>) -> Self {
        self.badge = Some(text.into());
        self
    }

    /// A button of the action row, in reading order (after the play button).
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The skeleton of the head at the same size: art, kicker, title, data and the action row.
    pub fn loading(round: bool, margin: f32) -> impl IntoElement {
        Self::skeleton(if round { PHOTO } else { ART_HEADER }, round, margin)
    }

    /// The skeleton of a profile head (the avatar in the circle).
    pub fn loading_person(margin: f32) -> impl IntoElement {
        Self::skeleton(PHOTO, true, margin)
    }

    /// The skeleton of a hero head (`hero`): the art at the hero's size and its text, no hairline.
    pub fn loading_hero(round: bool, margin: f32) -> impl IntoElement {
        let side = if round { HERO_PHOTO } else { HERO_COVER };
        let art = if round {
            Cover::new(side).circle().into_any_element()
        } else {
            div()
                .flex_none()
                .size(dp(side))
                .rounded(crate::theme::r(identity::shape::HERO))
                .overflow_hidden()
                .child(Skeleton::new(side, side))
                .into_any_element()
        };
        let text = div()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(dp(identity::space::S3))
            .child(Skeleton::new(96.0, 12.0))
            .child(Skeleton::new(320.0, 44.0))
            .child(Skeleton::new(200.0, 12.0))
            .child(
                div().pt(dp(identity::space::S4)).child(Skeleton::new(132.0, identity::space::CONTROL_LARGE)),
            );
        div().flex_none().w_full().px(dp(margin)).child(hero_split(art, text))
    }

    /// The skeleton of a cover head (`cover_head`) on a page with `inner` dp between its margins.
    pub fn loading_cover_head(inner: f32, margin: f32) -> impl IntoElement {
        Self::loading_cover_head_at(cover_head::side_for(inner + 2.0 * margin), margin)
    }

    /// The same with a cover `side` dp wide.
    pub fn loading_cover_head_at(side: f32, margin: f32) -> impl IntoElement {
        let text = div()
            .absolute()
            .left(dp(margin))
            .right(dp(side + cover_head::AIR))
            .bottom(dp(cover_head::AIR))
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(dp(identity::space::S3))
            .child(Skeleton::new(72.0, 12.0))
            .child(Skeleton::new(280.0, 44.0))
            .child(Skeleton::new(180.0, 12.0));
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(dp(side))
            .mb(dp(identity::space::S4))
            .child(div().absolute().top_0().right_0().child(Skeleton::new(side, side)))
            .child(text)
    }

    fn skeleton(side: f32, round: bool, margin: f32) -> impl IntoElement {
        let art = if round {
            Cover::new(side).circle().into_any_element()
        } else {
            Skeleton::new(side, side).into_any_element()
        };
        let text = div()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(dp(identity::space::S3))
            .child(Skeleton::new(64.0, 12.0))
            .child(Skeleton::new(320.0, 36.0))
            .child(Skeleton::new(200.0, 12.0))
            .child(
                div().pt(dp(identity::space::S3)).child(Skeleton::new(160.0, identity::space::CONTROL_LARGE)),
            );
        div().flex_none().w_full().px(dp(margin)).child(split(art, text)).child(rule())
    }
}

/// The head's split: the art in the first third (four of twelve columns), the text bottom-aligned in the rest.
/// Under about 560 dp the text wraps below the art.
fn split(art: AnyElement, text: impl IntoElement) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_end()
        .gap(dp(identity::space::GRID_GUTTER))
        .pt(dp(identity::space::S6))
        .pb(dp(identity::space::S5))
        .child(div().flex_none().w(relative(1.0 / 3.0)).min_w(dp(ART_HEADER)).child(art))
        .child(div().flex_1().min_w(dp(320.0)).child(text))
}

/// A round action of a hero's button row (D-017, as the Home's): a soft 44 dp circle with a 20 dp glyph.
pub fn hero_button(id: impl Into<ElementId>, icon: &'static str) -> super::icon_button::IconButton {
    super::icon_button::IconButton::new(id, icon).soft().size(identity::space::CONTROL_LARGE).glyph_size(20.0)
}

/// The content width assumed for the hero title when the page does not give its own ([`PageHeader::room`]).
const DEFAULT_ROOM: f32 = 760.0;

/// The cover's side in the hero head (D-017).
pub const HERO_COVER: f32 = 248.0;
/// The artist's portrait in the hero head: a circle a little smaller than a cover.
pub const HERO_PHOTO: f32 = 220.0;

/// The least width of the hero's text beside the art; under it the text wraps below the art.
const HERO_TEXT_MIN: f32 = 300.0;

/// The width the hero's title has on a page `inner` dp wide with art `art` dp wide: beside the art when the
/// text fits there, else the whole width under it. Pure.
fn hero_title_room(inner: f32, art: f32) -> f32 {
    let beside = inner - art - identity::space::S6;
    if beside >= HERO_TEXT_MIN { beside } else { inner }
}

/// The hero's split: the art, then the text centred beside it, airy; under about 600 dp the text wraps
/// below the art.
fn hero_split(art: AnyElement, text: impl IntoElement) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(dp(identity::space::S6))
        .gap_y(dp(identity::space::S5))
        .pt(dp(identity::space::S7))
        .pb(dp(identity::space::S7))
        .child(div().flex_none().child(art))
        .child(div().flex_1().min_w(dp(HERO_TEXT_MIN)).child(text))
}

/// The hero's art: `HERO` corners (a collage rounds its outer corners), a portrait round, flat.
fn hero_art(art: HeaderArt) -> AnyElement {
    use identity::shape::HERO;
    let side = HERO_COVER;
    let holder = |radius: gpui::Pixels| div().flex_none().rounded(radius);
    match art {
        HeaderArt::Cover(url) => {
            holder(crate::theme::r(HERO)).child(Cover::new(side).url(url).radius(HERO)).into_any_element()
        }
        HeaderArt::Round(url) | HeaderArt::Avatar(url) => holder(crate::theme::r(identity::shape::ROUND))
            .child(Cover::new(HERO_PHOTO).url(url).circle())
            .into_any_element(),
        HeaderArt::Mosaic(urls) => {
            holder(crate::theme::r(HERO)).child(Collage::new(side, urls).radius(HERO)).into_any_element()
        }
        HeaderArt::Sprite(name) => holder(crate::theme::r(HERO))
            .size(dp(side))
            .bg(md::c(md::scheme().primary))
            .flex()
            .items_center()
            .justify_center()
            .child(
                crate::md::icons::Icon::new(
                    crate::md::icons::for_sprite(name).unwrap_or(crate::md::icons::LIBRARY_MUSIC),
                    md::c(md::scheme().on_primary),
                )
                .size(112.0),
            )
            .into_any_element(),
    }
}

/// The art of a cover head: square to the edge, `side` dp wide.
fn corner_art(art: HeaderArt, side: f32) -> AnyElement {
    match art {
        HeaderArt::Cover(url) | HeaderArt::Round(url) | HeaderArt::Avatar(url) => {
            Cover::new(side).url(url).radius(0.0).into_any_element()
        }
        HeaderArt::Mosaic(urls) => Collage::new(side, urls).radius(0.0).into_any_element(),
        HeaderArt::Sprite(name) => {
            let glyph = crate::md::icons::for_sprite(name).unwrap_or(crate::md::icons::LIBRARY_MUSIC);
            let icon = crate::md::icons::Icon::new(glyph, md::c(md::scheme().on_primary)).size(side * 0.42);
            div()
                .size(dp(side))
                .bg(md::c(md::scheme().primary))
                .flex()
                .items_center()
                .justify_center()
                .child(icon)
                .into_any_element()
        }
    }
}

/// The sizes of a cover head's title, as (size, line height) in dp, largest first.
const HEAD_STEPS: [(f32, f32); 4] = [(60.0, 62.0), (48.0, 52.0), (40.0, 44.0), (32.0, 36.0)];

/// The size of the title of a cover head: the largest that takes at most two lines in `room` dp and stays under
/// `height`, else the smallest. Pure.
fn head_title(title: &str, room: f32, height: f32) -> (f32, f32) {
    HEAD_STEPS
        .into_iter()
        .find(|(size, line)| {
            let lines = crate::md::moonlit::title_lines(title, *size, room);
            lines <= 2 && lines as f32 * line <= height
        })
        .unwrap_or(HEAD_STEPS[3])
}

/// The hero's art as a button: a click runs `handler`; on hover (or focus) a veil of `scrim` at the cover's
/// corners shows a glyph and `label`. No glow, no colour from the artwork (D-019).
fn editable_art(
    art: AnyElement,
    id: ElementId,
    label: SharedString,
    handler: OnClick,
    corner: f32,
) -> AnyElement {
    let scheme = md::scheme();
    let group: SharedString = format!("{id}-group").into();
    let veil = div()
        .absolute()
        .top(gpui::px(0.0))
        .left(gpui::px(0.0))
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(dp(identity::space::S2))
        .rounded(crate::theme::r(corner))
        .bg(md::alpha(scheme.scrim, 0.55))
        .invisible()
        .group_hover(group.clone(), |style| style.visible())
        .child(
            crate::md::icons::Icon::new(crate::md::icons::ADD_PHOTO_ALTERNATE, md::c(scheme.on_surface))
                .size(28.0),
        )
        .child(
            div().id_type(identity::typography::METADATA).text_color(md::c(scheme.on_surface)).child(label),
        );
    div()
        .id(id)
        .group(group)
        .relative()
        .flex_none()
        .overflow_hidden()
        .rounded(crate::theme::r(corner))
        .cursor(CursorStyle::PointingHand)
        .on_click(move |event, window, cx| handler(event, window, cx))
        .child(art)
        .child(veil)
        .into_any_element()
}

/// The hairline under the head, between the margins, with 24 dp under it before the list starts.
fn rule() -> gpui::Div {
    div().w_full().pb(dp(identity::space::S5)).child(Separator::horizontal())
}

/// A mono line of the head (kicker, data): metadata role, upper case, `text-secondary`.
fn mono_line(text: &SharedString) -> impl IntoElement {
    div()
        .min_w_0()
        .id_type(identity::typography::METADATA)
        .text_color(md::c(md::scheme().on_surface_variant))
        .truncate()
        .child(SharedString::from(text))
}

impl PageHeader {
    /// The Moonlit hero (see [`PageHeader::hero`]).
    fn render_hero(self) -> AnyElement {
        let scheme = md::scheme();
        // Beside a cover every word is `text-primary`: its light may be bright under them.
        let on_cover = self.cover_head;
        let accent = if on_cover { scheme.on_surface } else { scheme.primary };
        let soft = md::c(if on_cover { scheme.on_surface } else { scheme.on_surface_variant });
        let mono = |text: &SharedString, color: gpui::Hsla| {
            div()
                .min_w_0()
                .id_type(identity::typography::METADATA)
                .text_color(color)
                .truncate()
                .child(SharedString::from(text))
        };
        // Every line of the text starts on one left edge, beside the art and never over it; a long title
        // takes a smaller size so that it stays within two lines, or three at most.
        let art_side = match self.art {
            HeaderArt::Round(_) | HeaderArt::Avatar(_) => HERO_PHOTO,
            _ => HERO_COVER,
        };
        let inner = self.room.unwrap_or(DEFAULT_ROOM);
        let page = inner + 2.0 * self.margin;
        let side = self.side.unwrap_or_else(|| cover_head::side_for(page));
        let narrow = page < cover_head::NARROW;
        let (title_size, title_line) = if on_cover {
            let lines = usize::from(!self.kicker.is_empty())
                + usize::from(self.link.is_some())
                + usize::from(self.owner_strip.is_some() || !self.meta.is_empty() || self.badge.is_some());
            let words = lines as f32 * 30.0
                + if self.over.is_some() { 40.0 } else { 0.0 }
                + if self.caption.is_empty() { 0.0 } else { 48.0 }
                + if narrow { 0.0 } else { 72.0 };
            let height = side - 2.0 * cover_head::AIR - words;
            head_title(&self.title, inner - side - cover_head::AIR + self.margin, height)
        } else {
            let room = hero_title_room(inner, art_side);
            crate::md::moonlit::title_step(&self.title, room, crate::md::moonlit::OBJECT_STEPS)
        };
        let full_title = on_cover
            && crate::md::moonlit::title_lines(
                &self.title,
                title_size,
                inner - side - cover_head::AIR + self.margin,
            ) > crate::md::moonlit::TITLE_MAX_LINES;
        let key = SharedString::from(format!("{}-{}", self.kicker, self.title));
        let mut text = div().w_full().flex().flex_col().min_w_0();
        if let Some((id, handler)) = self.kicker_action {
            let tone = if handler.is_some() { accent } else { scheme.on_surface_variant };
            let mut pill = div()
                .id(id)
                .self_start()
                .flex()
                .items_center()
                .gap(dp(identity::space::S1 + 2.0))
                .px(dp(identity::space::S2))
                .py(dp(3.0))
                .rounded_full()
                .bg(md::c(scheme.surface_container_high))
                .border_1()
                .border_color(md::c(scheme.outline_variant));
            if let Some(handler) = handler {
                pill = pill
                    .cursor(CursorStyle::PointingHand)
                    .hover(|style| style.bg(md::c(scheme.surface_container_highest)))
                    .on_click(move |event, window, cx| handler(event, window, cx));
            }
            if let Some(glyph) = self.kicker_icon {
                pill = pill.child(crate::md::icons::Icon::new(glyph, md::c(tone)).size(13.0));
            }
            if !self.kicker.is_empty() {
                pill = pill.child(mono(&self.kicker, md::c(tone)));
            }
            text = match self.kicker_hint {
                Some(hint) => text.child(super::tooltip::with_tooltip(pill, hint, None)),
                None => text.child(pill),
            };
        } else if !self.kicker.is_empty() {
            if let Some(glyph) = self.kicker_icon {
                text = text.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(identity::space::S1 + 2.0))
                        .min_w_0()
                        .child(crate::md::icons::Icon::new(glyph, md::c(accent)).size(13.0))
                        .child(mono(&self.kicker, md::c(accent))),
                );
            } else {
                text = text.child(mono(&self.kicker, md::c(accent)));
            }
        }
        let title = div()
            .id("page-title")
            .w_full()
            .pt(dp(identity::space::S2))
            .id_type(identity::typography::DISPLAY)
            .text_size(dp(title_size))
            .line_height(dp(title_line))
            .text_color(md::c(scheme.on_surface))
            .line_clamp(crate::md::moonlit::TITLE_MAX_LINES)
            .text_ellipsis()
            .child(self.title.clone());
        text = if full_title {
            text.child(super::tooltip::with_tooltip(title, self.title, None))
        } else {
            text.child(title)
        };
        if !self.caption.is_empty() {
            text = text.child(
                div()
                    .pt(dp(identity::space::S2))
                    .max_w(dp(520.0))
                    .id_type(identity::typography::BODY)
                    .text_color(md::c(scheme.on_surface))
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(self.caption),
            );
        }
        if let Some(strip) = self.owner_strip {
            let mut row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(dp(identity::space::S2))
                .min_w_0()
                .pt(dp(identity::space::S3));
            let avatar = match strip.avatar {
                Some(url) => Cover::new(24.0).url(Some(url)).circle().into_any_element(),
                None => {
                    let initial = strip
                        .name
                        .chars()
                        .find(|c| c.is_alphanumeric())
                        .unwrap_or('P')
                        .to_uppercase()
                        .to_string();
                    div()
                        .flex_none()
                        .size(dp(24.0))
                        .rounded_full()
                        .bg(md::c(scheme.surface_container_highest))
                        .flex()
                        .items_center()
                        .justify_center()
                        .id_type(identity::typography::METADATA)
                        .text_size(dp(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(md::c(scheme.on_surface))
                        .child(initial)
                        .into_any_element()
                }
            };
            row = row.child(avatar);
            let owner_text = div()
                .min_w_0()
                .id_type(identity::typography::BODY)
                .text_size(dp(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(md::c(scheme.on_surface))
                .truncate()
                .child(strip.name);
            let owner_el = match strip.owner_click {
                Some((owner_id, owner_handler)) => owner_text
                    .id(owner_id)
                    .cursor(CursorStyle::PointingHand)
                    .hover(|style| style.underline())
                    .on_click(move |event, window, cx| owner_handler(event, window, cx))
                    .into_any_element(),
                None => owner_text.into_any_element(),
            };
            row = row.child(owner_el);
            if !strip.details.is_empty() {
                row = row.child(
                    div()
                        .min_w_0()
                        .id_type(identity::typography::BODY)
                        .text_size(dp(14.0))
                        .text_color(soft)
                        .truncate()
                        .child(format!("· {}", strip.details)),
                );
            }
            text = text.child(row);
        } else {
            if let Some((id, label, handler)) = self.link {
                text = text.child(
                    div().flex().min_w_0().pt(dp(identity::space::S3)).child(
                        div()
                            .id(id)
                            .min_w_0()
                            .id_type(identity::typography::TRACK_TITLE)
                            .text_size(dp(identity::typography::SECTION_TITLE.min_size))
                            .text_color(md::c(scheme.on_surface))
                            .truncate()
                            .cursor(CursorStyle::PointingHand)
                            .hover(|style| style.underline())
                            .on_click(move |event, window, cx| handler(event, window, cx))
                            .child(label),
                    ),
                );
            }
            if !self.meta.is_empty() || self.badge.is_some() {
                let mut meta = div()
                    .flex()
                    .items_center()
                    .gap(dp(identity::space::S2))
                    .min_w_0()
                    .pt(dp(identity::space::S2));
                if !self.meta.is_empty() {
                    meta = meta.child(mono(&self.meta, soft));
                }
                if let Some(badge) = self.badge {
                    meta = meta.child(div().flex_none().child(Badge::new(badge, BadgeKind::Quality)));
                }
                text = text.child(meta);
            }
        }
        let (play_label, play_icon) =
            if self.playing { ("Pausa", sprite::ICON_PAUSE) } else { ("Riproduci", sprite::ICON_PLAY) };
        let play = self.play.map(|(id, handler)| {
            Button::new(id, play_label)
                .primary()
                .icon(play_icon)
                .large()
                .on_click(move |event, window, cx| handler(event, window, cx))
        });
        let buttons = (play.is_some() || !self.actions.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(dp(identity::space::S2))
                .children(play)
                .children(self.actions)
        });
        if on_cover {
            let light = match &self.art {
                HeaderArt::Cover(url) | HeaderArt::Round(url) | HeaderArt::Avatar(url) => url.clone(),
                HeaderArt::Mosaic(urls) => urls.first().cloned(),
                HeaderArt::Sprite(_) => None,
            };
            let art = corner_art(self.art, side);
            let art = match self.art_action {
                Some((id, label, handler)) => editable_art(art, id, label, handler, 0.0),
                None => art,
            };
            let art = match self.art_click {
                Some((id, handler)) => div()
                    .id(id)
                    .cursor(CursorStyle::PointingHand)
                    .on_click(move |event, window, cx| handler(event, window, cx))
                    .child(art)
                    .into_any_element(),
                None => art,
            };
            let over = self
                .over
                .map(|over| div().absolute().top(dp(identity::space::S5)).left_0().right_0().child(over));
            let (beside, under) = if narrow { (None, buttons) } else { (buttons, None) };
            let body = div()
                .relative()
                .size_full()
                .pb(dp(cover_head::AIR))
                .flex()
                .flex_col()
                .justify_end()
                .children(over)
                .child(text)
                .children(beside.map(|buttons| buttons.pt(dp(identity::space::S5))));
            let head = CoverHead::new(key, side, self.margin, art, body)
                .light(light)
                .under(under.map(IntoElement::into_any_element));
            return div().flex_none().w_full().pb(dp(identity::space::S4)).child(head).into_any_element();
        }
        if let Some(buttons) = buttons {
            text = text.child(buttons.pt(dp(identity::space::S5 + 4.0)));
        }
        div()
            .flex_none()
            .w_full()
            .px(dp(self.margin))
            .child(hero_split(
                match self.art_action {
                    Some((id, label, handler)) => {
                        editable_art(hero_art(self.art), id, label, handler, identity::shape::HERO)
                    }
                    None => hero_art(self.art),
                },
                text,
            ))
            .into_any_element()
    }
}

impl RenderOnce for PageHeader {
    /// The flat head (D-013): art left, text bottom-aligned right, a hairline under it; or the Moonlit hero.
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        if self.hero {
            return self.render_hero();
        }
        let scheme = md::scheme();
        let mut text = div().w_full().flex().flex_col().gap(dp(identity::space::S2)).min_w_0();
        if !self.kicker.is_empty() {
            text = text.child(mono_line(&self.kicker));
        }
        text = text.child(
            div()
                .w_full()
                .id_type(identity::typography::DISPLAY)
                .text_color(md::c(scheme.on_surface))
                .line_clamp(2)
                .text_ellipsis()
                .child(self.title),
        );
        if let Some((id, label, handler)) = self.link {
            text = text.child(
                div().flex().min_w_0().child(
                    div()
                        .id(id)
                        .min_w_0()
                        .id_type(identity::typography::TRACK_TITLE)
                        .text_size(dp(15.0))
                        .text_color(md::c(scheme.on_surface_variant))
                        .truncate()
                        .cursor(CursorStyle::PointingHand)
                        .hover(|style| style.underline().text_color(md::c(md::scheme().on_surface)))
                        .on_click(move |event, window, cx| handler(event, window, cx))
                        .child(label),
                ),
            );
        }
        if !self.meta.is_empty() || self.badge.is_some() {
            let mut meta = div().flex().items_center().gap(dp(identity::space::S2)).min_w_0();
            if !self.meta.is_empty() {
                meta = meta.child(mono_line(&self.meta));
            }
            if let Some(badge) = self.badge {
                meta = meta.child(div().flex_none().child(Badge::new(badge, BadgeKind::Quality)));
            }
            text = text.child(meta);
        }
        let play = self.play.map(|(id, handler)| {
            Button::new(id, "Riproduci")
                .primary()
                .icon(sprite::ICON_PLAY)
                .large()
                .on_click(move |event, window, cx| handler(event, window, cx))
        });
        if play.is_some() || !self.actions.is_empty() {
            text = text.child(
                div()
                    .pt(dp(identity::space::S3))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(dp(identity::space::S2))
                    .children(play)
                    .children(self.actions),
            );
        }
        div()
            .flex_none()
            .w_full()
            .px(dp(self.margin))
            .child(split(art(self.art), text))
            .child(rule())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mosaic_takes_four_different_covers_in_order() {
        let urls = [Some("a"), None, Some("a"), Some("b"), Some("c"), Some("d"), Some("e")];
        let found: Vec<String> = mosaic_urls(urls).iter().map(ToString::to_string).collect();
        assert_eq!(found, ["a", "b", "c", "d"]);
        assert_eq!(mosaic_urls([Some("a"), Some("a")]).len(), 1);
        assert!(mosaic_urls([None, None]).is_empty());
    }

    #[test]
    fn the_hero_title_has_the_room_beside_the_art_or_the_whole_width_under_it() {
        assert_eq!(hero_title_room(900.0, HERO_COVER), 900.0 - HERO_COVER - identity::space::S6);
        assert_eq!(hero_title_room(500.0, HERO_COVER), 500.0, "the text wraps under the art");
    }

    #[test]
    fn a_head_title_takes_the_largest_size_that_fits() {
        assert_eq!(head_title("Mizu", 400.0, 200.0).0, 60.0);
        assert_eq!(head_title("Mizu", 400.0, 50.0).0, 40.0, "a low head");
        assert_eq!(head_title("Yoru no Naviglio (Notte Lunga)", 291.0, 120.0).0, 32.0);
        let long = "Concerto per pianoforte e orchestra n. 21 in do maggiore";
        assert_eq!(head_title(long, 291.0, 120.0).0, 32.0);
    }

    #[test]
    fn an_artist_photo_is_smaller_than_a_cover() {
        assert_eq!(HeaderArt::Round(None).side(), PHOTO);
        assert_eq!(HeaderArt::Cover(None).side(), ART_HEADER);
        assert_eq!(HeaderArt::Sprite("x").side(), ART_HEADER);
        assert_eq!(HeaderArt::Avatar(None).side(), PHOTO, "a profile: a 160 avatar");
    }
}
