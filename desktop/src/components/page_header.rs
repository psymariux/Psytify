//! PageHeader: the head of a page about something, lying on the table (D-057). Each kind has its own composition:
//!
//! - a release: its sleeve, the record coming out of it, with the bands of its real tracks;
//! - a set of songs (a playlist, a mix, the liked songs): the sleeves of the set one behind the other, as in a crate;
//! - an artist: a record with the portrait as its label, setting behind the list like a sun;
//! - a person: the portrait, in a ring of lacquer.
//!
//! The title is the protagonist: as large as its room allows, on one or two lines. Then one key to listen, and the
//! other actions as round keys. By day the head is printed on the table; by night it is a slab the lamp lights in the
//! colour of the world. App screens (Libreria, Scaricati) have `PageTitle` instead. [`PageHeader::loading`] is the
//! same head before its data.

use crate::components::press::Press as _;
use std::cell::RefCell;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, CursorStyle, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, Styled, Window, div,
};
use psytify_design::identity;
use psytify_design::identity::lacquer::{LIP, POSTER, SLAB, SLEEVE, THROW_SLAB};
use psytify_design::sprite;
use psytify_design::tokens::motion::ease_out;
use psytify_design::tokens::size::FRAME_MARGIN;

use super::badge::{Badge, BadgeKind};
use super::button::Button;
use super::control::OnClick;
use super::icon_button::IconButton;
use super::indicators::Skeleton;
use super::record::{Cut, OUT_HEAD, Record, SleeveAndRecord};
use super::tile::Cover;
use crate::covers::Covers;
use crate::md::icons::{self, Glyph, Icon};
use crate::md::lacquer::{standing, sun};
use crate::theme::{IdText, TitleRoom, dp, fit_title, geist_weight, md, title_block};
use crate::world::Look;

/// What the page is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderArt {
    /// A release: its cover (the placeholder until it arrives, or if there is none).
    Cover(Option<SharedString>),
    /// An artist's portrait.
    Round(Option<SharedString>),
    /// A person's portrait (the profile).
    Avatar(Option<SharedString>),
    /// A set of songs: its covers, the first in front.
    Mosaic(Vec<SharedString>),
    /// A set with a drawn front (the liked songs' heart).
    Sprite(&'static str),
}

/// Up to four different covers, in track order: what a set shows.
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

/// Whose set it is, beside the kind: the avatar (or the initial) and the name, which opens their page.
pub struct OwnerStrip {
    pub name: SharedString,
    pub avatar: Option<SharedString>,
    pub owner_click: Option<(ElementId, OnClick)>,
}

/// The head of an object page.
#[derive(IntoElement)]
pub struct PageHeader {
    art: HeaderArt,
    kicker: SharedString,
    kicker_icon: Option<Glyph>,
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
    /// The art is a button too (a playlist's own image, D-026): its id, its label and what it does.
    art_action: Option<(ElementId, SharedString, OnClick)>,
    art_click: Option<(ElementId, OnClick)>,
    /// The page's content width in dp, between the margins.
    room: f32,
    /// A sentence under the title.
    caption: SharedString,
    /// What the page shows is playing: its key pauses.
    playing: bool,
    /// The grooves of the record.
    cut: Cut,
    /// The covers behind the front one of a set.
    behind: Vec<SharedString>,
    /// The Home's: the words first and the art on the right, of this side.
    first_words: Option<f32>,
    /// See [`PageHeader::sets_behind_list`].
    sets: bool,
    look: Option<&'static Look>,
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
            art_action: None,
            art_click: None,
            room: DEFAULT_ROOM,
            caption: SharedString::default(),
            playing: false,
            cut: Cut::plain(),
            behind: Vec::new(),
            first_words: None,
            sets: false,
            look: None,
        }
    }

    /// The head is followed by a title and a list on a slab: the artist's record, larger, sets behind it.
    pub fn sets_behind_list(mut self, sets: bool) -> Self {
        self.sets = sets;
        self
    }

    /// The Home's composition: the words on the left, and on the right the sleeve, `side` dp wide, with its record.
    pub fn first_words(mut self, side: f32) -> Self {
        self.first_words = Some(side);
        self
    }

    /// The colours of another world than the page's: what the lamp lights on the Home is the record's own.
    pub fn look(mut self, look: &'static Look) -> Self {
        self.look = Some(look);
        self
    }

    /// A glyph beside the kicker (globe or lock on playlists).
    pub fn kicker_icon(mut self, glyph: Glyph) -> Self {
        self.kicker_icon = Some(glyph);
        self
    }

    /// Makes the kicker a pill that toggles («Playlist pubblica» / «Playlist privata»).
    pub fn kicker_action(
        mut self,
        id: impl Into<ElementId>,
        glyph: Glyph,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.kicker_icon = Some(glyph);
        self.kicker_action = Some((id.into(), Some(std::rc::Rc::new(handler))));
        self
    }

    /// The same pill without the toggle: no hover, no click, and `hint` as its tooltip (for example
    /// «Accedi per pubblicare» when the playlist cannot be served without an account).
    pub fn kicker_locked(
        mut self,
        id: impl Into<ElementId>,
        glyph: Glyph,
        hint: impl Into<SharedString>,
    ) -> Self {
        self.kicker_icon = Some(glyph);
        self.kicker_action = Some((id.into(), None));
        self.kicker_hint = Some(hint.into());
        self
    }

    /// Whose playlist it is, beside the kicker.
    pub fn owner_strip(mut self, strip: OwnerStrip) -> Self {
        self.owner_strip = Some(strip);
        self
    }

    /// Makes the art a button: under the pointer a veil with a glyph and `label` says what a click does (a
    /// playlist's «Cambia immagine»). The same action must also be among the page's own, which is what the keyboard
    /// reaches.
    pub fn art_action(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.art_action = Some((id.into(), label.into(), std::rc::Rc::new(handler)));
        self
    }

    /// A press on the art opens what it is about (the Home's record).
    pub fn art_click(
        mut self,
        id: impl Into<ElementId>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.art_click = Some((id.into(), std::rc::Rc::new(handler)));
        self
    }

    /// The page's content width in dp (`Frame::inner`): the title takes the largest size that fits beside the art.
    pub fn room(mut self, inner: f32) -> Self {
        self.room = inner;
        self
    }

    /// A sentence under the title, on one line.
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = caption.into();
        self
    }

    /// What the page shows is playing: «Ascolta» becomes «Pausa».
    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    /// The grooves of the record: an album's bands, a song's loudness.
    pub fn cut(mut self, cut: Cut) -> Self {
        self.cut = cut;
        self
    }

    /// The covers behind a set's front, when the front is not one of them.
    pub fn behind(mut self, covers: Vec<SharedString>) -> Self {
        self.behind = covers;
        self
    }

    /// The page's canvas margin (`components::frame`).
    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = margin;
        self
    }

    /// The one key of the head: «Ascolta».
    pub fn play(
        mut self,
        id: impl Into<ElementId>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.play = Some((id.into(), std::rc::Rc::new(handler)));
        self
    }

    /// A link after the kicker (an album's artist): underlined under the pointer.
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

    /// A quality badge after the data (`LOSSLESS`).
    pub fn quality(mut self, text: impl Into<SharedString>) -> Self {
        self.badge = Some(text.into());
        self
    }

    /// An action after the key, in reading order: a [`hero_button`] or a [`head_button`].
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The head of a page with `inner` dp between its margins, before its data.
    pub fn loading(inner: f32, margin: f32) -> impl IntoElement {
        Self::loading_at(side_for(inner), inner, margin, false)
    }

    /// The Home's head before its data, its art `side` dp wide on the right.
    pub fn loading_first_words(side: f32, inner: f32, margin: f32) -> impl IntoElement {
        Self::loading_at(side, inner, margin, true)
    }

    fn loading_at(side: f32, inner: f32, margin: f32, first_words: bool) -> Div {
        let look = crate::world::lit();
        let words = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .h(dp(side))
            .flex()
            .flex_col()
            .justify_between()
            .child(Skeleton::new(160.0, 16.0))
            .child(Skeleton::new((inner - side * (1.0 + OUT_HEAD) - AIR).clamp(120.0, 420.0), 72.0))
            .child(Skeleton::new(168.0, 54.0));
        let art = SleeveAndRecord::new(side, None).out(OUT_HEAD);
        let row = div().w_full().flex().gap(dp(AIR));
        let row = if first_words { row.child(words).child(art) } else { row.child(art).child(words) };
        stand(look, margin, row, false)
    }
}

/// A round key of a head's row of actions.
pub fn hero_button(id: impl Into<ElementId>, icon: &'static str) -> IconButton {
    hero_button_in(crate::world::lit(), id, icon)
}

/// [`hero_button`] in the colours of another world.
pub fn hero_button_in(look: &'static Look, id: impl Into<ElementId>, icon: &'static str) -> IconButton {
    IconButton::new(id, icon).table().look(look).size(KEY_SIDE).glyph_size(21.0)
}

/// A key with a label in a head's row of actions.
pub fn head_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id, label).large().table().look(crate::world::lit())
}

/// The content width assumed when the page does not give its own ([`PageHeader::room`]).
const DEFAULT_ROOM: f32 = 760.0;
/// The side of the art: a share of the page, between these.
const SHARE: f32 = 0.235;
const SIDE: (f32, f32) = (168.0, 272.0);
/// The air between the art and the words.
const AIR: f32 = 36.0;
/// The round keys of the actions.
const KEY_SIDE: f32 = 50.0;
/// The air over and under the head, and inside it when it is a slab.
const OVER: f32 = 14.0;
const UNDER: f32 = 30.0;
const INSIDE: f32 = 26.0;
/// How long the record takes to come out when the page opens, and how long it waits for a cover still on its way.
const OPENING: Duration = Duration::from_millis(620);
const PATIENCE: Duration = Duration::from_millis(1200);

/// The side of the art on a page `inner` dp wide. Pure.
pub fn side_for(inner: f32) -> f32 {
    (inner * SHARE).clamp(SIDE.0, SIDE.1).round()
}

/// The entrance of the head last opened. It is kept here and not on the element, which a list drops when the head
/// scrolls away: coming back to it is not an entrance.
struct Opened {
    key: SharedString,
    at: Instant,
    /// When its cover was there to be shown.
    shown: Option<Instant>,
}

thread_local! {
    static OPENED: RefCell<Option<Opened>> = const { RefCell::new(None) };
}

/// How far the entrance of the page `key` is, 0 to 1.
fn opening(key: &SharedString, ready: bool, now: Instant) -> f32 {
    OPENED.with_borrow_mut(|opened| {
        if opened.as_ref().is_none_or(|opened| opened.key != *key) {
            *opened = Some(Opened { key: key.clone(), at: now, shown: None });
        }
        let Some(opened) = opened else { return 1.0 };
        if opened.shown.is_none() && (ready || now.saturating_duration_since(opened.at) > PATIENCE) {
            opened.shown = Some(now);
        }
        let since = opened.shown.map_or(Duration::ZERO, |shown| now.saturating_duration_since(shown));
        ease_out((since.as_secs_f32() / OPENING.as_secs_f32()).min(1.0))
    })
}

/// The ground a head stands on: a slab in the colour of its world, the one large colour of a page; the table itself
/// where the world already fills the window. `flush`: what it holds reaches the slab's lower edge, and is cut there (an
/// artist's record, which sets).
pub fn stand(look: &Look, margin: f32, content: impl IntoElement, flush: bool) -> Div {
    let outer = div().flex_none().w_full().px(dp(margin)).pt(dp(OVER)).pb(dp(UNDER));
    if crate::world::is_full() {
        return outer.child(content);
    }
    let window = md::planes();
    let lip = md::c(md::lerp(look.planes.room, look.planes.text, 0.42));
    let slab = div()
        .relative()
        .w_full()
        .rounded(dp(SLAB))
        .bg(md::c(look.planes.room))
        .shadow(standing(THROW_SLAB, LIP, lip, md::c(window.shadow)))
        .px(dp(INSIDE))
        .pt(dp(INSIDE))
        .child(content);
    outer.child(if flush { slab.overflow_hidden() } else { slab.pb(dp(INSIDE)) })
}

/// What a head loses of the page's width when it is a slab.
pub fn stand_inset() -> f32 {
    if crate::world::is_full() { 0.0 } else { 2.0 * INSIDE }
}

/// A cover on the table, `side` dp wide, or what stands for it.
fn sleeve(look: &Look, side: f32, front: &Front) -> AnyElement {
    match front {
        Front::Cover(url, name) => {
            Cover::new(side).url(url.clone()).named(name.clone()).radius(SLEEVE).into_any_element()
        }
        Front::Drawn(glyph) => div()
            .size(dp(side))
            .rounded(dp(SLEEVE))
            .bg(md::c(look.planes.mark))
            .flex()
            .items_center()
            .justify_center()
            .child(Icon::new(*glyph, md::c(look.planes.on_mark)).size(side * 0.46))
            .into_any_element(),
    }
}

enum Front {
    /// The cover, and the name printed in its place when there is none.
    Cover(Option<SharedString>, SharedString),
    Drawn(Glyph),
}

/// How far each sleeve of a set stands out of the one before, and how much smaller it is, over the side.
const STEP: f32 = 0.15;
const SMALLER: f32 = 0.09;
/// Sleeves of a set, at most.
const SLEEVES: usize = 4;

/// The sleeves of a set, `out` (0 to 1) of the way out of the front one.
fn crate_of(look: &'static Look, side: f32, front: Front, behind: &[SharedString], out: f32) -> Div {
    let shade = md::c(look.planes.shadow);
    let throw = side * 0.045;
    let count = behind.len().min(SLEEVES - 1);
    // The place of sleeve `k`: its side, its left and its top.
    let place = |k: usize| {
        let k = k as f32;
        let own = side * (1.0 - SMALLER * k);
        (own, side + side * STEP * k * out - own, (side - own) / 2.0)
    };
    let mut stack = div().relative().flex_none().w(dp(side * (1.0 + STEP * count as f32))).h(dp(side));
    // First every shadow on the table, then the sleeves from the last to the front one.
    for k in (0..=count).rev() {
        let (own, left, top) = place(k);
        stack = stack.child(
            div()
                .absolute()
                .left(dp(left))
                .top(dp(top))
                .size(dp(own))
                .rounded(dp(SLEEVE))
                .shadow(sun(throw, shade)),
        );
    }
    for k in (1..=count).rev() {
        let (own, left, top) = place(k);
        let cover = Cover::new(own).url(behind.get(k - 1).cloned()).radius(SLEEVE);
        // The one in front throws its shadow on it.
        let (front_side, front_left, front_top) = place(k - 1);
        let edge = (front_left + front_side + throw - left).clamp(0.0, own);
        let from = (front_top + throw * 0.72 - top).max(0.0);
        let shadow = div()
            .absolute()
            .left_0()
            .top(dp(from))
            .w(dp(edge))
            .h(dp((own - from).max(0.0)))
            .bg(md::alpha(md::scheme().scrim, 0.34));
        stack = stack
            .child(div().absolute().left(dp(left)).top(dp(top)).size(dp(own)).child(cover).child(shadow));
    }
    stack.child(div().absolute().left_0().top_0().child(sleeve(look, side, &front)))
}

/// An artist's record over the side of the head, and at most over its width; how much of it is over the horizon; and the
/// height of the section title between the head and the list.
const SUN: f32 = 1.62;
const SUN_SHARE: f32 = 0.40;
const SUN_UP: f32 = 0.76;
const TITLE_ROW: f32 = 68.0;

/// The art as a button: under the pointer a veil shows a glyph and `label`.
fn editable(art: AnyElement, id: ElementId, label: SharedString, handler: OnClick, side: f32) -> AnyElement {
    let scheme = md::scheme();
    let group: SharedString = format!("{id}-group").into();
    let ink = md::c(crate::world::lit().planes.on_mark);
    let veil = div()
        .absolute()
        .top_0()
        .left_0()
        .size(dp(side))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(dp(identity::space::S2))
        .rounded(dp(SLEEVE))
        .bg(md::alpha(scheme.scrim, 0.58))
        .invisible()
        .group_hover(group.clone(), |style| style.visible())
        .child(Icon::new(icons::ADD_PHOTO_ALTERNATE, ink).size(30.0))
        .child(div().id_type(identity::typography::BODY).text_color(ink).child(label));
    div()
        .id(id)
        .group(group)
        .relative()
        .flex_none()
        .cursor(CursorStyle::PointingHand)
        .on_press(move |event, window, cx| handler(event, window, cx))
        .child(art)
        .child(veil)
        .into_any_element()
}

/// Words on the head, in one line.
fn words(text: SharedString, color: gpui::Hsla) -> Div {
    div()
        .min_w_0()
        .id_type(identity::typography::TRACK_TITLE)
        .font_weight(geist_weight(500))
        .text_color(color)
        .truncate()
        .child(text)
}

/// A link among those words.
fn link(id: ElementId, text: SharedString, handler: OnClick, color: gpui::Hsla) -> AnyElement {
    words(text, color)
        .font_weight(geist_weight(600))
        .id(id)
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.underline())
        .on_press(move |event, window, cx| handler(event, window, cx))
        .into_any_element()
}

/// The avatar of an owner, or the initial of the name.
fn owner_face(look: &Look, avatar: Option<SharedString>, name: &str) -> AnyElement {
    if avatar.is_some() {
        return Cover::new(26.0).url(avatar).circle().into_any_element();
    }
    let initial = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('P').to_uppercase().to_string();
    div()
        .flex_none()
        .size(dp(26.0))
        .rounded_full()
        .bg(md::c(look.planes.slab))
        .flex()
        .items_center()
        .justify_center()
        .id_type(identity::typography::METADATA)
        .font_weight(geist_weight(600))
        .text_color(md::c(look.planes.text))
        .child(initial)
        .into_any_element()
}

impl PageHeader {
    /// The line over the title: whose it is, what it is, and by whom.
    fn over_title(&mut self, look: &'static Look) -> Div {
        let (ink, deep) = (md::c(look.planes.text), md::c(look.planes.soft));
        let mut row = div().flex().items_center().gap(dp(8.0)).min_w_0().h(dp(30.0));
        if let Some(strip) = self.owner_strip.take() {
            row = row.child(owner_face(look, strip.avatar, &strip.name));
            row = match strip.owner_click {
                Some((id, handler)) => row.child(link(id, strip.name, handler, ink)),
                None => row.child(words(strip.name, ink)),
            };
        }
        let kicker = std::mem::take(&mut self.kicker);
        if let Some((id, handler)) = self.kicker_action.take() {
            let mut pill = div()
                .id(id)
                .flex_none()
                .h(dp(28.0))
                .px(dp(11.0))
                .flex()
                .items_center()
                .gap(dp(6.0))
                .rounded_full()
                .bg(md::c(look.scheme.surface_container_high));
            if let Some(handler) = handler {
                let over = md::c(look.scheme.surface_container_highest);
                pill = pill
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |style| style.bg(over))
                    .on_press(move |event, window, cx| handler(event, window, cx));
            }
            pill = pill.children(self.kicker_icon.map(|glyph| Icon::new(glyph, ink).size(15.0)));
            pill = pill.child(
                div()
                    .id_type(identity::typography::SECONDARY_BODY)
                    .font_weight(geist_weight(500))
                    .text_color(ink)
                    .child(kicker),
            );
            row = match self.kicker_hint.take() {
                Some(hint) => row.child(super::tooltip::with_tooltip(pill, hint, None)),
                None => row.child(pill),
            };
        } else if !kicker.is_empty() {
            row = row.children(self.kicker_icon.map(|glyph| Icon::new(glyph, deep).size(17.0)));
            row = row.child(words(kicker, deep).flex_none());
        }
        if let Some((id, text, handler)) = self.link.take() {
            row = row.child(link(id, text, handler, ink));
        }
        row
    }

    /// The keys, then the data.
    fn keys(&mut self, look: &'static Look) -> Option<Div> {
        let (label, icon) =
            if self.playing { ("Pausa", sprite::ICON_PAUSE) } else { ("Ascolta", sprite::ICON_PLAY) };
        let play = self.play.take().map(|(id, handler)| {
            Button::new(id, label)
                .primary()
                .hero()
                .look(look)
                .icon(icon)
                .on_click(move |event, window, cx| handler(event, window, cx))
        });
        let actions = std::mem::take(&mut self.actions);
        let meta = std::mem::take(&mut self.meta);
        if play.is_none() && actions.is_empty() && meta.is_empty() {
            return None;
        }
        let mut data = div().flex().items_center().gap(dp(identity::space::S2)).min_w_0();
        if !meta.is_empty() {
            data = data.child(words(meta, md::c(look.planes.soft)));
        }
        if let Some(badge) = self.badge.take() {
            data = data.child(Badge::new(badge, BadgeKind::Quality).look(look));
        }
        let mut row = div().flex().flex_wrap().items_center().gap_x(dp(12.0)).gap_y(dp(8.0));
        if play.is_some() || !actions.is_empty() {
            row = row.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(dp(12.0))
                    .mr(dp(8.0))
                    .children(play)
                    .children(actions),
            );
        }
        Some(row.child(data))
    }
}

impl RenderOnce for PageHeader {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = self.look.unwrap_or_else(crate::world::lit);
        let inner = self.room - stand_inset();
        let side = self.first_words.unwrap_or_else(|| side_for(self.room));
        let key = SharedString::from(format!("{}-{}", self.kicker, self.title));
        let cover = match &self.art {
            HeaderArt::Cover(url) | HeaderArt::Round(url) | HeaderArt::Avatar(url) => url.clone(),
            HeaderArt::Mosaic(urls) => urls.first().cloned(),
            HeaderArt::Sprite(_) => self.behind.first().cloned(),
        };
        let ready = cover.as_ref().is_none_or(|url| Covers::art(url, cx).is_some());
        let out = if crate::motion::reduced(cx) { 1.0 } else { opening(&key, ready, Instant::now()) };
        crate::motion::keep_running(window, out < 1.0);

        // The art, the width it takes beside the words, and whether it stands on the right, behind the list.
        let (art, taken, setting) = match std::mem::replace(&mut self.art, HeaderArt::Cover(None)) {
            HeaderArt::Cover(url) if self.behind.is_empty() => {
                let art = SleeveAndRecord::new(side, url)
                    .named(self.title.clone())
                    .out(OUT_HEAD * out)
                    .cut(self.cut.clone())
                    .look(look);
                (art.into_any_element(), SleeveAndRecord::width(side, OUT_HEAD), false)
            }
            HeaderArt::Cover(url) => {
                let behind: Vec<_> =
                    self.behind.iter().filter(|cover| Some(*cover) != url.as_ref()).cloned().collect();
                let taken = side * (1.0 + STEP * behind.len().min(SLEEVES - 1) as f32);
                (
                    crate_of(look, side, Front::Cover(url, self.title.clone()), &behind, out)
                        .into_any_element(),
                    taken,
                    false,
                )
            }
            HeaderArt::Mosaic(urls) => {
                let mut urls = urls.into_iter();
                let front = Front::Cover(urls.next(), self.title.clone());
                let behind: Vec<_> = urls.collect();
                let taken = side * (1.0 + STEP * behind.len().min(SLEEVES - 1) as f32);
                (crate_of(look, side, front, &behind, out).into_any_element(), taken, false)
            }
            HeaderArt::Sprite(name) => {
                let glyph = icons::for_sprite(name).unwrap_or(icons::LIBRARY_MUSIC);
                let taken = side * (1.0 + STEP * self.behind.len().min(SLEEVES - 1) as f32);
                let art = crate_of(look, side, Front::Drawn(glyph), &self.behind, out);
                (art.into_any_element(), taken, false)
            }
            HeaderArt::Round(url) => {
                let across = if self.sets || !crate::world::is_full() {
                    (side * SUN).min(inner * SUN_SHARE)
                } else {
                    side
                };
                let art = Record::new(across)
                    .cut(self.cut.clone())
                    .label(url)
                    .portrait()
                    .rim(md::c(look.planes.slab));
                (art.into_any_element(), across, true)
            }
            HeaderArt::Avatar(url) => {
                let ring = 6.0;
                let art = div()
                    .flex_none()
                    .size(dp(side))
                    .rounded_full()
                    .bg(md::c(look.planes.slab))
                    .shadow(standing(THROW_SLAB, LIP, md::c(look.planes.lip), md::c(look.planes.shadow)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Cover::new(side - 2.0 * ring).url(url).named(self.title.clone()).circle());
                (art.into_any_element(), side, false)
            }
        };
        let art = match self.art_action.take() {
            Some((id, label, handler)) => editable(art, id, label, handler, side),
            None => art,
        };
        let art = match self.art_click.take() {
            Some((id, handler)) => div()
                .id(id)
                .flex_none()
                .cursor(CursorStyle::PointingHand)
                .on_press(move |event, window, cx| handler(event, window, cx))
                .child(art)
                .into_any_element(),
            None => art,
        };

        let width = (inner - taken - AIR).max(160.0);
        let title = std::mem::take(&mut self.title);
        let caption = std::mem::take(&mut self.caption);
        let over = self.over_title(look);
        let keys = self.keys(look);
        // What is left between the line over the title and the keys.
        let tall = side - 30.0 - 58.0 - 24.0 - if caption.is_empty() { 0.0 } else { 30.0 };
        let (lines, size) =
            fit_title(&title, POSTER, TitleRoom { width, height: tall, lines: 2, least: 32.0 }, cx);
        let ink = md::c(look.planes.text);
        let cut_short = lines
            .iter()
            .any(|line| crate::theme::display_ems(line, size.weight, cx) * size.size > width + 1.0);
        let block = title_block(lines, size, width, ink, cx).id("page-title");
        let block = if cut_short {
            super::tooltip::with_tooltip(block, title, None).into_any_element()
        } else {
            block.into_any_element()
        };
        let mut middle = div().flex().flex_col().gap(dp(10.0)).child(block);
        if !caption.is_empty() {
            middle = middle.child(words(caption, md::c(look.planes.soft)));
        }
        let text = div()
            .flex_1()
            .min_w_0()
            .min_h(dp(side))
            .flex()
            .flex_col()
            .justify_between()
            .gap(dp(10.0))
            .child(over)
            .child(middle)
            .children(keys);

        if setting {
            // The record rises to its place. Its horizon is the edge of the head's own slab; where the head is the table
            // itself it is the slab of the list, one title under the head, which is drawn over it, and without a list
            // the record stands on the table.
            let across = taken;
            let bare = crate::world::is_full();
            let horizon = match (bare, self.sets) {
                (false, _) => 0.0,
                (true, true) => -(UNDER + TITLE_ROW),
                (true, false) => across * (1.0 - SUN_UP),
            };
            let sun =
                div().absolute().right_0().bottom(dp(horizon - across + across * SUN_UP * out)).child(
                    div().rounded_full().shadow(sun(THROW_SLAB, md::c(look.planes.shadow))).child(art),
                );
            let content = div()
                .relative()
                .w_full()
                .pb(dp(if bare { 0.0 } else { INSIDE }))
                .child(sun)
                .child(div().relative().pr(dp(across + AIR)).child(text));
            return stand(look, self.margin, content, true).into_any_element();
        }
        let row = div().w_full().flex().gap(dp(AIR));
        let row =
            if self.first_words.is_some() { row.child(text).child(art) } else { row.child(art).child(text) };
        stand(look, self.margin, row, false).into_any_element()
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
    fn the_art_is_a_share_of_the_page_within_its_bounds() {
        assert_eq!(side_for(400.0), SIDE.0);
        assert_eq!(side_for(1000.0), 235.0);
        assert_eq!(side_for(3000.0), SIDE.1);
    }

    #[test]
    fn the_entrance_waits_for_the_cover_and_plays_once() {
        let (key, t0) = (SharedString::from("entrance"), Instant::now());
        assert_eq!(opening(&key, false, t0), 0.0);
        assert_eq!(opening(&key, false, t0 + PATIENCE / 2), 0.0, "still arriving");
        let shown = t0 + PATIENCE / 2;
        assert_eq!(opening(&key, true, shown), 0.0);
        let half = opening(&key, true, shown + OPENING / 2);
        assert!(half > 0.5 && half < 1.0, "{half}");
        assert_eq!(opening(&key, true, shown + OPENING), 1.0);
        assert_eq!(opening(&key, true, shown + OPENING * 90), 1.0, "scrolling back to it is no entrance");
        let other = SharedString::from("another page");
        assert_eq!(opening(&other, false, shown), 0.0);
        assert_eq!(opening(&other, false, shown + PATIENCE * 2), 0.0);
        assert_eq!(opening(&other, false, shown + PATIENCE * 2 + OPENING), 1.0, "a cover that never came");
    }
}
