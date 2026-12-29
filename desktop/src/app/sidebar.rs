//! The sidebar (desktop v2 §4, Moonlit D-017, reworked by D-021). Two widths, one toggle (the button at the end
//! of the library header, the one at the top of the rail's library, and Ctrl+B), remembered in `SaveUiPrefs`
//! (`sidebar`: `"expanded"` or `"rail"`, `sidebar_width` in dp, no longer read for the width):
//!
//! - expanded (`EXPANDED_W`): the navigation as soft rows (the open page on a soft filled row), the *Jam* card
//!   while a jam is live, *La tua libreria* (section title, library search, collapse), the kind pills, the
//!   library rows (40 dp covers, title over kind and count) filling the column and scrolling, and *Tutta la
//!   libreria*; one left edge (24 dp) for every glyph, cover and heading;
//! - rail (`RAIL_W`): nav squares, the expand toggle, the library as 40 dp covers with tooltips;
//! - under `BP_RAIL` of window it is a rail whatever the setting, and the toggle lays the expanded sidebar over
//!   the canvas.
//!
//! The width eases in `MOTION_PANEL`. The sidebar is drawn by `Shell` in its cached `Chrome` view; what it
//! shows is in `ChromeKey::Sidebar` (with `rev`, bumped whenever the library rows or the jam card change).

use crate::components::press::Press as _;
use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, Styled, UniformListScrollHandle, Window, div, uniform_list,
};
use psytify_core::api::SourcePlaylist;
use psytify_core::catalog::Load;
use psytify_core::snapshot::{
    DjView, JamPhase, JamView, LibraryView, PlaybackView, SpotifyLibrary, SpotifySet,
};
use psytify_design::identity;
use psytify_design::identity::lacquer::{CARD_TITLE, GAP, ROW};
use psytify_design::sprite;
use psytify_design::tokens::motion::MOTION_BASE;
use psytify_design::tokens::size::{BP_RAIL, SIDEBAR_DEFAULT_W, SIDEBAR_MAX_W, SIDEBAR_MIN_W};
use serde_json::{Map, Value};
use uuid::Uuid;

use super::Shell;
use super::nav::{Nav, Page, SourceKey};
use crate::components::badge::{Badge, BadgeKind};
use crate::components::control::{OnClick, Preview, wire, with_click};
use crate::components::indicators::{Equalizer, PlayState};
use crate::components::list_row::{RowArt, row_art};
use crate::components::navigation::NavigationItem;
use crate::components::search_field::SearchField;
use crate::components::tile::Cover;
use crate::components::tooltip::with_tooltip;
use crate::format;
use crate::md::icons::{self, Icon};
use crate::md::shape::inset_ring;
use crate::md::tap::Tap;
use crate::theme::md;
use crate::theme::{DisplayText as _, IdText, dp, r};

pub const MODE_KEY: &str = "sidebar";
/// The room the sidebar's slab takes in the row, its gap from the window's edge included; the gap from the page is the
/// page's own margin.
pub const EXPANDED_W: f32 = 266.0;
pub const RAIL_W: f32 = 86.0;
/// The slab itself, expanded.
pub const SLAB_W: f32 = EXPANDED_W - GAP;
pub const WIDTH_KEY: &str = "sidebar_width";

/// Avatars shown on the Jam card; the rest is a count.
const JAM_AVATARS: usize = 4;
const JAM_AVATAR: f32 = 24.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Expanded,
    Rail,
}

/// The saved choice: the mode and the expanded width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    pub mode: Mode,
    pub width: f32,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { mode: Mode::Expanded, width: SIDEBAR_DEFAULT_W }
    }
}

impl Prefs {
    /// The saved preference; unknown values fall back to the defaults.
    pub fn read(ui: &Map<String, Value>) -> Self {
        let mode = match ui.get(MODE_KEY).and_then(Value::as_str) {
            Some("rail") => Mode::Rail,
            _ => Mode::Expanded,
        };
        // A width in dp: a few hundred, `f32` is exact.
        #[allow(clippy::cast_possible_truncation)]
        let width =
            ui.get(WIDTH_KEY).and_then(Value::as_f64).map_or(SIDEBAR_DEFAULT_W, |w| clamp_width(w as f32));
        Self { mode, width }
    }

    pub fn prefs(self) -> Map<String, Value> {
        let mut prefs = Map::new();
        let mode = match self.mode {
            Mode::Expanded => "expanded",
            Mode::Rail => "rail",
        };
        prefs.insert(MODE_KEY.to_owned(), Value::String(mode.to_owned()));
        if let Some(width) = serde_json::Number::from_f64(f64::from(self.width.round())) {
            prefs.insert(WIDTH_KEY.to_owned(), Value::Number(width));
        }
        prefs
    }
}

/// A dragged width, on whole dp between the limits.
pub fn clamp_width(width: f32) -> f32 {
    if width.is_finite() { width.round().clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W) } else { SIDEBAR_DEFAULT_W }
}

/// How the sidebar sits in a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The width it takes in the row, beside the canvas.
    pub flow: f32,
    /// It shows the rail (icons and covers).
    pub rail: bool,
    /// The expanded sidebar lies over the canvas (under `BP_RAIL`), `width` wide.
    pub overlay: Option<f32>,
    /// The right edge can be dragged.
    pub resizable: bool,
}

/// The layout for a window `window_w` dp wide.
pub fn layout(window_w: f32, prefs: Prefs, overlay: bool) -> Layout {
    // The reference design's sidebar: 280 dp expanded, 72 dp collapsed, no drag handle.
    let _ = prefs.width;
    if window_w < BP_RAIL {
        return Layout {
            flow: RAIL_W,
            rail: !overlay,
            overlay: overlay.then_some(EXPANDED_W),
            resizable: false,
        };
    }
    match prefs.mode {
        Mode::Expanded => Layout { flow: EXPANDED_W, rail: false, overlay: None, resizable: false },
        Mode::Rail => Layout { flow: RAIL_W, rail: true, overlay: None, resizable: false },
    }
}

/// A tab of *La tua libreria*.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Playlists,
    Albums,
    Artists,
}

impl Tab {
    pub const ALL: [Self; 3] = [Self::Playlists, Self::Albums, Self::Artists];

    pub fn label(self) -> &'static str {
        match self {
            Self::Playlists => "Playlist",
            Self::Albums => "Album",
            Self::Artists => "Artisti",
        }
    }

    fn ix(self) -> usize {
        match self {
            Self::Playlists => 0,
            Self::Albums => 1,
            Self::Artists => 2,
        }
    }
}

/// A library row, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: SharedString,
    pub meta: SharedString,
    pub art: Art,
    pub page: Page,
    /// What to open for a set of the listener's Spotify library (its page needs the sheet).
    pub sheet: Option<Arc<SourcePlaylist>>,
    /// Title and meta in lower case, for the filter.
    key: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Art {
    Cover(Option<SharedString>),
    Round(Option<SharedString>),
    Liked,
    Downloads,
    /// The most played on Spotify.
    Chart,
}

impl Art {
    fn row(&self) -> RowArt {
        match self {
            Self::Cover(url) => RowArt::Cover(url.clone()),
            Self::Round(url) => RowArt::Round(url.clone()),
            Self::Liked => RowArt::Accent(sprite::ICON_HEART_FILL),
            Self::Downloads => RowArt::Sprite(sprite::ICON_DOWNLOADED),
            Self::Chart => RowArt::Glyph(icons::TRENDING_UP),
        }
    }
}

fn entry(title: impl Into<SharedString>, meta: String, art: Art, page: Page) -> Entry {
    let title = title.into();
    let key = format!("{title} {meta}").to_lowercase();
    Entry { title, meta: meta.into(), art, page, sheet: None, key }
}

/// A set of the listener's Spotify library.
fn spotify_entry(sheet: &SourcePlaylist, count: Option<usize>, art: Art) -> Entry {
    let meta = count.map_or_else(|| "Spotify".to_owned(), |n| format!("Spotify · {}", format::tracks(n)));
    let page = Page::Source(SourceKey::of(sheet.source, &sheet.id));
    Entry { sheet: Some(Arc::new(sheet.clone())), ..entry(sheet.title.clone(), meta, art, page) }
}

/// The playlists and the albums of the listener's Spotify library that can be opened, in Spotify's order. Pure.
fn spotify_entries(library: &SpotifyLibrary) -> (Vec<Entry>, Vec<Entry>) {
    let of = |sets: &[SpotifySet]| -> Vec<Entry> {
        let open = sets.iter().filter(|set| set.open);
        open.map(|set| {
            let cover = Art::Cover(set.sheet.cover_url.clone().map(SharedString::from));
            spotify_entry(&set.sheet, set.count, cover)
        })
        .collect()
    };
    let mut playlists = vec![
        spotify_entry(&psytify_core::spotify::liked_sheet(), Some(library.liked), Art::Liked),
        spotify_entry(&psytify_core::spotify::top_sheet(), None, Art::Chart),
    ];
    playlists.extend(of(&library.playlists));
    (playlists, of(&library.albums))
}

/// The rows of each tab, in order; "Brani che ti piacciono" is pinned first among the playlists, and what the listener has
/// on Spotify comes after what they have here. Pure.
pub fn entries(view: &LibraryView, spotify: Option<&SpotifyLibrary>) -> [Vec<Entry>; 4] {
    let (their_playlists, their_albums) = spotify.map(spotify_entries).unwrap_or_default();
    let mut playlists = Vec::with_capacity(view.playlists.len() + 1);
    playlists.push(entry(
        "Brani che ti piacciono",
        format!("Playlist · {}", format::tracks(view.liked.len())),
        Art::Liked,
        Page::Liked,
    ));
    playlists.extend(view.playlists.iter().map(|playlist| {
        entry(
            playlist.name.clone(),
            format!("Playlist · {}", format::tracks(playlist.tracks.len())),
            Art::Cover(playlist.art_url().map(SharedString::from)),
            Page::Playlist(playlist.id),
        )
    }));
    playlists.extend(their_playlists);
    let mut albums: Vec<Entry> = view
        .saved_albums
        .iter()
        .map(|album| {
            entry(
                album.title.clone(),
                format!("Album · {}", album.artist.name),
                Art::Cover(album.cover_url.clone().map(SharedString::from)),
                Page::Album(album.id),
            )
        })
        .collect();
    albums.extend(their_albums);
    let artists: Vec<Entry> = view
        .followed
        .iter()
        .map(|artist| {
            entry(
                artist.name.clone(),
                "Artista".to_owned(),
                Art::Round(artist.cover_url.clone().map(SharedString::from)),
                Page::Artist(artist.id),
            )
        })
        .collect();
    // With no chip on, the reference design lists everything: the pinned Favourite and Downloaded, then the rest.
    let mut all = Vec::with_capacity(playlists.len() + albums.len() + artists.len() + 1);
    all.extend(playlists.first().cloned());
    all.push(entry("Scaricati", "Playlist · sul dispositivo".to_owned(), Art::Downloads, Page::Downloads));
    all.extend(playlists.iter().skip(1).cloned());
    all.extend(albums.iter().cloned());
    all.extend(artists.iter().cloned());
    [playlists, albums, artists, all]
}

/// The positions of `entries` that match `filter` (case-insensitive, on the title and the meta line).
pub fn filtered(entries: &[Entry], filter: &str) -> Vec<usize> {
    let needle = filter.trim().to_lowercase();
    entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| needle.is_empty() || entry.key.contains(&needle))
        .map(|(ix, _)| ix)
        .collect()
}

/// The Jam card while a jam is live.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JamCard {
    pub members: Vec<SharedString>,
    pub meta: SharedString,
}

/// The card for a jam view: only while the room is open.
pub fn jam_card(jam: &JamView) -> Option<JamCard> {
    if jam.phase != JamPhase::Open {
        return None;
    }
    let members: Vec<SharedString> = jam.members.iter().map(|m| SharedString::from(m.name.clone())).collect();
    let meta = match members.len() {
        1 => "Solo tu, per ora".to_owned(),
        n => format!("{n} persone"),
    };
    Some(JamCard { members, meta: meta.into() })
}

/// The sidebar state `Shell` keeps.
pub struct Sidebar {
    pub prefs: Prefs,
    /// The chip on (`None`: everything, the reference design's default).
    pub tab: Option<Tab>,
    /// The library filter field replaces the header (the reference design's search button).
    pub searching: bool,
    /// The expanded sidebar lies over the canvas (window under `BP_RAIL`).
    pub overlay: bool,
    pub filter: Entity<SearchField>,
    filter_text: String,
    entries: [Arc<[Entry]>; 4],
    shown: Arc<[usize]>,
    jam: Option<JamCard>,
    /// What plays: the album and the artist of the track, its state, and whether the DJ put it on.
    pub on_air: Option<OnAir>,
    library: Arc<LibraryView>,
    spotify: Option<Arc<SpotifyLibrary>>,
    /// A drag of the right edge: the pointer x and the width when it started, in dp.
    pub drag: Option<(f32, f32)>,
    /// The width drawn now, easing to the layout's.
    width: Option<crate::motion::Tween>,
    scroll: UniformListScrollHandle,
    /// Bumped whenever the rows or the jam card change (for `ChromeKey::Sidebar`).
    pub rev: u64,
}

/// What the sidebar marks with the live bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnAir {
    pub state: PlayState,
    album: Option<Uuid>,
    artist: Uuid,
    pub dj: bool,
}

impl OnAir {
    /// From the core's playback and DJ.
    pub fn of(playback: &PlaybackView, dj: &DjView) -> Option<Self> {
        let track = playback.queue.current()?;
        let (id, state) = super::track_list::now_playing(playback)?;
        Some(Self {
            state,
            album: track.album.as_ref().map(|album| album.id),
            artist: track.artist.id,
            dj: dj.is_active() && dj.set_tracks.iter().any(|track| track.id == id),
        })
    }

    /// The one row to mark among `pages`: the album when it is there, else the artist. One at the most, so that
    /// the list keeps a single animation. Pure.
    fn row(&self, pages: impl Iterator<Item = Page> + Clone) -> Option<Page> {
        let album = self.album.map(Page::Album);
        let artist = Page::Artist(self.artist);
        album
            .filter(|page| pages.clone().any(|p| p == *page))
            .or_else(|| pages.clone().find(|p| *p == artist))
    }
}

impl Sidebar {
    /// Takes what plays; `true` if a mark changed.
    pub fn set_on_air(&mut self, on_air: Option<OnAir>) -> bool {
        let changed = on_air != self.on_air;
        if changed {
            self.on_air = on_air;
            self.rev += 1;
        }
        changed
    }

    pub fn new(
        prefs: Prefs,
        filter: Entity<SearchField>,
        library: Arc<LibraryView>,
        spotify: &Load<Arc<SpotifyLibrary>>,
        jam: &JamView,
    ) -> Self {
        let mut sidebar = Self {
            prefs,
            tab: None,
            searching: false,
            overlay: false,
            filter,
            filter_text: String::new(),
            entries: Default::default(),
            shown: Arc::from([]),
            jam: jam_card(jam),
            on_air: None,
            library: Arc::default(),
            spotify: spotify.ready().map(Arc::clone),
            drag: None,
            width: None,
            scroll: UniformListScrollHandle::new(),
            rev: 0,
        };
        sidebar.rebuild(library);
        sidebar
    }

    fn rebuild(&mut self, view: Arc<LibraryView>) {
        self.entries = entries(&view, self.spotify.as_deref()).map(Arc::from);
        self.library = view;
        self.refilter();
    }

    fn refilter(&mut self) {
        self.shown = filtered(&self.entries[self.list_ix()], &self.filter_text).into();
        self.rev += 1;
    }

    /// A new library view; `true` if the rows changed.
    pub fn take_library(&mut self, view: Arc<LibraryView>) -> bool {
        let old = &self.library;
        let same = view.playlists.same(&old.playlists)
            && view.liked.same(&old.liked)
            && view.saved_albums.same(&old.saved_albums)
            && view.followed.same(&old.followed);
        if same {
            self.library = view;
            return false;
        }
        self.rebuild(view);
        true
    }

    /// What was found on Spotify; `true` if the rows changed. While it is read again the rows stay.
    pub fn take_spotify(&mut self, library: &Load<Arc<SpotifyLibrary>>) -> bool {
        let library = library.ready().map(Arc::clone);
        if library == self.spotify {
            return false;
        }
        self.spotify = library;
        self.rebuild(Arc::clone(&self.library));
        true
    }

    /// A new jam view; `true` if the card changed.
    pub fn take_jam(&mut self, jam: &JamView) -> bool {
        let card = jam_card(jam);
        if card == self.jam {
            return false;
        }
        self.jam = card;
        self.rev += 1;
        true
    }

    /// Which of the four lists is shown.
    pub fn list_ix(&self) -> usize {
        self.tab.map_or(3, Tab::ix)
    }

    pub fn set_tab(&mut self, tab: Option<Tab>) -> bool {
        if tab == self.tab {
            return false;
        }
        self.tab = tab;
        self.refilter();
        true
    }

    pub fn set_filter(&mut self, text: &str) -> bool {
        if text == self.filter_text {
            return false;
        }
        text.clone_into(&mut self.filter_text);
        self.refilter();
        true
    }

    pub fn layout(&self, window_w: f32) -> Layout {
        layout(window_w, self.prefs, self.overlay)
    }

    /// The width drawn now for a layout: it eases in `ms` to `flow`, at once while dragging. Second value:
    /// still moving.
    pub fn width(&mut self, flow: f32, ms: u32) -> (f32, bool) {
        let now = std::time::Instant::now();
        let ms = if self.drag.is_some() { 0 } else { ms };
        let tween = self.width.get_or_insert_with(|| crate::motion::Tween::at(flow));
        tween.set(flow, ms, now);
        (tween.value(now), tween.running(now))
    }
}

/// A library row in the sidebar: the art, the title over the kind and count (a pin on hover for the pinned
/// ones); collapsed, the art alone with a tooltip.
#[derive(IntoElement)]
pub struct LibraryItem {
    id: ElementId,
    art: RowArt,
    title: SharedString,
    meta: SharedString,
    selected: bool,
    pinned: bool,
    live: Option<PlayState>,
    rail: bool,
    preview: Preview,
    on_click: Option<OnClick>,
}

impl LibraryItem {
    pub fn new(id: impl Into<ElementId>, art: RowArt, title: SharedString, meta: SharedString) -> Self {
        Self {
            id: id.into(),
            art,
            title,
            meta,
            selected: false,
            pinned: false,
            live: None,
            rail: false,
            preview: Preview::Live,
            on_click: None,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    /// It is what plays: the live bars at its right end (D-055).
    pub fn live(mut self, live: Option<PlayState>) -> Self {
        self.live = live;
        self
    }

    pub fn rail(mut self, rail: bool) -> Self {
        self.rail = rail;
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for LibraryItem {
    /// The library row: a small sleeve (a circle for an artist) and the title over its kind and count; no rule. The
    /// open page is the chosen row, its title in medium weight; inset focus ring. The rail shows the sleeve alone,
    /// with a tooltip.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, false, self.preview, window, cx);
        let v = wired.visual;
        let fill = if v.pressed {
            Some(md::c(scheme.surface_container_highest))
        } else if self.selected {
            Some(md::c(scheme.primary_container))
        } else if v.hover_t > 0.0 {
            Some(md::alpha(scheme.surface_container_high, v.hover_t))
        } else {
            None
        };
        let mut row = wired.element.relative().flex_none().flex().items_center().rounded(r(ROW));
        if self.rail {
            row = row.size(dp(RAIL_ROW)).justify_center().child(row_art(self.art, ART, &self.title));
        } else {
            let art = div().flex_none().child(row_art(self.art, ART, &self.title));
            let mut title = div()
                .min_w_0()
                .id_type(identity::typography::BODY)
                .text_color(md::c(scheme.on_surface))
                .truncate()
                .child(self.title.clone());
            if self.selected {
                title = title.font_weight(crate::theme::geist_weight(500));
            }
            let meta = div()
                .min_w_0()
                .id_type(identity::typography::SECONDARY_BODY)
                .text_color(md::soft())
                .truncate()
                .child(self.meta.clone());
            row = row
                .h(dp(ROW_H))
                .w_full()
                .px(dp(INNER))
                .gap(dp(identity::space::S3))
                .child(art)
                .child(div().flex_1().min_w_0().flex().flex_col().child(title).child(meta));
            if let Some(state) = self.live {
                row = row.child(div().flex_none().child(Equalizer::new(state)));
            }
            // The pin shows on hover: at rest the list is covers, names and kinds only.
            if self.pinned && v.hover_t > 0.5 {
                row = row.child(Icon::new(icons::PUSH_PIN, md::soft()).size(14.0));
            }
        }
        row = row.child(inset_ring(ROW, wired.focus.clone(), v.force_ring));
        if let Some(fill) = fill {
            row = row.bg(fill);
        }
        let row = with_click(row, self.on_click);
        with_tooltip(row, format!("{} · {}", self.title, self.meta), None)
    }
}

/// A library row's height on the expanded sidebar (D-021: two lines beside a 40 dp cover).
const ROW_H: f32 = identity::space::ROW;
/// The library art, both widths.
const ART: f32 = 40.0;
/// The rail's library square and nav square.
const RAIL_ROW: f32 = 48.0;
/// The slab's side margin and the inner padding of its rows: every glyph, cover and heading starts at
/// `EDGE + INNER` from the slab's edge.
const EDGE: f32 = 10.0;
/// The height over which the last row fades into the slab.
const FADE: f32 = 22.0;
const INNER: f32 = identity::space::S3;
/// The round targets of the sidebar's icon actions.
const TARGET: f32 = 40.0;

/// The Jam card while a jam is live: a tonal card with the live badge, who is in and the avatars.
pub fn jam_card_element(card: &JamCard, on_click: OnClick, window: &mut Window, cx: &mut App) -> AnyElement {
    let scheme = md::scheme();
    let wired = wire(&ElementId::from("sidebar-jam"), false, Preview::Live, window, cx);
    let v = wired.visual;
    let extra = card.members.len().saturating_sub(JAM_AVATARS);
    let avatars = card.members.iter().take(JAM_AVATARS).enumerate().map(|(ix, name)| {
        with_tooltip(
            div()
                .id(("sidebar-jam-avatar", ix))
                .flex_none()
                .child(Cover::new(JAM_AVATAR).named(name.clone()).circle()),
            name.clone(),
            None,
        )
        .into_any_element()
    });
    let mut row = wired
        .element
        .relative()
        .h(dp(ROW_H))
        .flex_none()
        .flex()
        .items_center()
        .gap(dp(12.0))
        .px(dp(INNER))
        .rounded(r(ROW))
        .bg(md::c(scheme.primary_container))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(8.0))
                        .child(
                            div()
                                .id_type(identity::typography::TRACK_TITLE)
                                .text_color(md::title_color())
                                .child("Jam"),
                        )
                        .child(Badge::new("Live", BadgeKind::Live)),
                )
                .child(
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(md::body_color())
                        .truncate()
                        .child(card.meta.clone()),
                ),
        )
        .child(div().flex().flex_none().gap(dp(2.0)).children(avatars).when_some_extra(extra));
    if v.hover_t > 0.0 {
        row = row.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded(r(ROW))
                .bg(md::alpha(scheme.surface_container_high, v.hover_t)),
        );
    }
    with_click(row, Some(on_click)).into_any_element()
}

/// "+N" after the avatars when more people are in.
trait Extra {
    fn when_some_extra(self, extra: usize) -> Self;
}

impl Extra for gpui::Div {
    fn when_some_extra(self, extra: usize) -> Self {
        if extra == 0 {
            return self;
        }
        self.child(
            div()
                .h(dp(JAM_AVATAR))
                .flex()
                .items_center()
                .id_type(identity::typography::SECONDARY_BODY)
                .text_color(md::body_color())
                .child(format!("+{extra}")),
        )
    }
}

/// A round icon action of the sidebar (the library search and its close, the collapse toggle, Novità,
/// Impostazioni): a 20 dp glyph in a 40 dp circle, `text-secondary` at rest, `text-primary` on a soft wash
/// when `on` (its page is open).
fn side_button(
    id: &'static str,
    glyph: icons::Glyph,
    tip: &'static str,
    on: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Div {
    let scheme = md::scheme();
    let tap = Tap::new(id, glyph, if on { md::c(scheme.on_surface) } else { md::soft() })
        .sized(20.0, TARGET)
        .tip(tip)
        .on_click(on_click);
    // The open page's action sits on the same soft wash as a selected row: a shape, not colour alone.
    let mut slot = div().flex_none().rounded(r(identity::shape::ROUND));
    if on {
        slot = slot.bg(md::c(scheme.primary_container));
    }
    slot.child(tap)
}

impl Shell {
    /// A nav item of the sidebar, with its count: the soft row (D-021), a square on the rail.
    fn nav_item(&self, nav: Nav, rail: bool, cx: &mut Context<Self>) -> NavigationItem {
        let ix = Nav::ALL.iter().position(|n| *n == nav).unwrap_or(0);
        let (idle, filled) = nav.icons();
        let mut item = NavigationItem::new(("nav", ix), nav.label(), idle)
            .icon_selected(filled)
            .height(if rail { RAIL_ROW } else { identity::space::CONTROL_LARGE })
            .soft()
            .bare();
        let count = match nav {
            Nav::Downloads => self.busy_downloads,
            Nav::News => self.unread_news,
            Nav::Friends => self.incoming,
            Nav::Jam => self.invites,
            _ => 0,
        };
        if count > 0 {
            item = item.count(u32::try_from(count).unwrap_or(u32::MAX));
        }
        let on_air = self.sidebar.on_air.filter(|on_air| on_air.dj && nav == Nav::Dj);
        item.live(on_air.map(|on_air| on_air.state))
            .selected(self.history.current().nav() == nav)
            .rail(rail)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                if nav == Nav::Search {
                    this.focus_search(window, cx);
                } else {
                    this.show(nav.page(), cx);
                }
            }))
    }

    /// The library header (D-021): «La tua libreria» in the section type (a click opens the Library), the
    /// library search and the collapse toggle; while searching, the filter field and its close.
    fn library_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let side = &self.sidebar;
        let shell = cx.entity().downgrade();
        let collapse = side_button(
            "sidebar-collapse",
            icons::LEFT_PANEL_CLOSE,
            "Riduci la libreria",
            false,
            cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_sidebar(window, cx)),
        );
        let inner = if side.searching {
            let close = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                shell
                    .update(cx, |this, cx| {
                        this.sidebar.searching = false;
                        this.sidebar.filter.update(cx, |field, cx| field.set_text("", cx));
                        this.sidebar.rev += 1;
                        cx.notify();
                    })
                    .ok();
            };
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(dp(identity::space::S1))
                .child(div().flex_1().min_w_0().child(side.filter.clone()))
                .child(side_button("sidebar-search-close", icons::CLOSE, "Chiudi la ricerca", false, close))
        } else {
            let start_search = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                shell
                    .update(cx, |this, cx| {
                        this.sidebar.searching = true;
                        this.sidebar.rev += 1;
                        let handle = this.sidebar.filter.read(cx).focus_handle(cx);
                        window.focus(&handle, cx);
                        cx.notify();
                    })
                    .ok();
            };
            let title = div()
                .id("sidebar-library-title")
                .flex_1()
                .min_w_0()
                .h_full()
                .pl(dp(INNER))
                .flex()
                .items_center()
                .cursor_pointer()
                .display(CARD_TITLE)
                .text_color(md::c(scheme.on_surface))
                .hover(|style| style.underline())
                .on_press(cx.listener(|this, _: &ClickEvent, _, cx| this.show(Page::Library, cx)))
                .child(div().truncate().child("La tua libreria"));
            div().flex_1().min_w_0().h_full().flex().items_center().child(title).child(side_button(
                "sidebar-search",
                icons::SEARCH,
                "Cerca nella libreria",
                false,
                start_search,
            ))
        };
        div()
            .flex_none()
            .h(dp(identity::space::CONTROL_LARGE))
            .px(dp(EDGE))
            .flex()
            .items_center()
            .gap(dp(identity::space::S1))
            .child(inner)
            .child(collapse)
            .into_any_element()
    }

    /// The desktop sidebar (D-017, reworked by D-021), one left edge for every glyph, cover and heading:
    /// the navigation (Home, Cerca, DJ, Jam, Amici) as soft rows, the selected one filled; the Jam card while a
    /// jam is live; *La tua libreria* with its search and the collapse toggle, the kind pills, then the
    /// library rows (covers with the title over the kind), filling the column and scrolling, and *Tutta la
    /// libreria*. The rail (72 dp): the nav squares, the expand toggle, and the covers.
    /// Account, Novità and Impostazioni live in the top-right title bar cluster.
    pub(super) fn sidebar(&self, rail: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let current = self.history.current();
        const SECTIONS: [Nav; 5] = [Nav::Home, Nav::Search, Nav::Dj, Nav::Jam, Nav::Friends];
        let row = if rail { RAIL_ROW } else { identity::space::CONTROL_LARGE };
        let pill = crate::components::navigation::gliding_pill(
            if rail { "nav-pill-rail" } else { "nav-pill" },
            SECTIONS.iter().position(|nav| *nav == current.nav()),
            (rail.then_some(RAIL_ROW), row, row + identity::space::S1),
            window,
            cx,
        );
        let pill = div()
            .absolute()
            .top(dp(identity::space::S2))
            .left(dp(if rail { 0.0 } else { EDGE }))
            .right(dp(if rail { 0.0 } else { EDGE }))
            .flex()
            .justify_center()
            .child(pill);
        let items: Vec<AnyElement> = SECTIONS
            .into_iter()
            .map(|nav| {
                let item = self.nav_item(nav, rail, cx);
                if rail {
                    div().w_full().flex().justify_center().child(item).into_any_element()
                } else {
                    div().px(dp(EDGE)).child(item).into_any_element()
                }
            })
            .collect();
        let side = &self.sidebar;
        let mut column = div().size_full().overflow_hidden().flex().flex_col().child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(dp(identity::space::S1))
                .pt(dp(identity::space::S2))
                .pb(dp(identity::space::S5))
                .relative()
                .child(pill)
                .children(items),
        );
        if let Some(card) = side.jam.as_ref().filter(|_| !rail) {
            let open: OnClick =
                std::rc::Rc::new(cx.listener(|this, _: &ClickEvent, _, cx| this.show(Page::Jam, cx)));
            column = column.child(
                div()
                    .px(dp(EDGE))
                    .pb(dp(identity::space::S4))
                    .child(jam_card_element(card, open, window, cx)),
            );
        }
        let shell = cx.entity().downgrade();
        if rail {
            column = column.child(
                div().flex_none().w_full().pb(dp(identity::space::S2)).flex().justify_center().child(
                    side_button(
                        "sidebar-expand",
                        icons::LEFT_PANEL_OPEN,
                        "Espandi la libreria",
                        false,
                        cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_sidebar(window, cx)),
                    ),
                ),
            );
        } else {
            column = column.child(self.library_header(cx));
            let chips = Tab::ALL.iter().map(|tab| {
                let tab = *tab;
                let shell = shell.clone();
                crate::md::chip::Chip::new(("sidebar-chip", tab.ix()), tab.label())
                    .compact()
                    .selected(side.tab == Some(tab))
                    .on_click(move |_, _, cx| {
                        shell
                            .update(cx, |this, cx| {
                                let next = if this.sidebar.tab == Some(tab) { None } else { Some(tab) };
                                if this.sidebar.set_tab(next) {
                                    cx.notify();
                                }
                            })
                            .ok();
                    })
            });
            column = column.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .pt(dp(identity::space::S2))
                    .pb(dp(identity::space::S3))
                    .px(dp(EDGE + INNER - 2.0))
                    .gap(dp(6.0))
                    .overflow_hidden()
                    .children(chips),
            );
        }
        let list = side.list_ix();
        let entries = Arc::clone(&side.entries[list]);
        let shown: Arc<[usize]> = if rail { (0..entries.len()).collect() } else { Arc::clone(&side.shown) };
        let filtering = !side.filter_text.trim().is_empty();
        let busy = self.busy_downloads;
        let body = if shown.is_empty() {
            let text = if filtering {
                format!("Niente per «{}»", side.filter_text.trim())
            } else {
                match side.tab {
                    Some(Tab::Albums) => "Gli album che salvi compaiono qui.".to_owned(),
                    Some(Tab::Artists) => "Gli artisti che segui compaiono qui.".to_owned(),
                    _ => String::new(),
                }
            };
            div()
                .flex_1()
                .min_h_0()
                .px(dp(EDGE + INNER))
                .pt(dp(identity::space::S2))
                .id_type(identity::typography::SECONDARY_BODY)
                .text_color(md::body_color())
                .when_not_rail(rail, text)
                .into_any_element()
        } else {
            let shell = cx.entity().downgrade();
            let count = shown.len();
            let on_air = side.on_air.filter(|on_air| !on_air.dj);
            let live = on_air.and_then(|on_air| {
                on_air.row(entries.iter().map(|entry| entry.page)).map(|page| (page, on_air.state))
            });
            uniform_list(
                "sidebar-library",
                count,
                move |range: Range<usize>, _window: &mut Window, _cx: &mut App| {
                    range
                        .filter_map(|position| {
                            let shell = shell.clone();
                            let ix = shown.get(position).copied()?;
                            let entry = entries.get(ix)?;
                            let page = entry.page;
                            let pinned = matches!(entry.art, Art::Liked | Art::Downloads);
                            let meta = if entry.art == Art::Downloads && busy > 0 {
                                SharedString::from(format!("Playlist · {busy} in corso"))
                            } else {
                                entry.meta.clone()
                            };
                            let item = LibraryItem::new(
                                ("sidebar-lib", list * 1_000_000 + ix),
                                entry.art.row(),
                                entry.title.clone(),
                                meta,
                            )
                            .selected(page == current)
                            .pinned(pinned)
                            .live(live.filter(|(playing, _)| *playing == page).map(|(_, state)| state))
                            .rail(rail)
                            .on_click({
                                let sheet = entry.sheet.clone();
                                move |_, _, cx| {
                                    shell
                                        .update(cx, |shell, cx| match &sheet {
                                            Some(sheet) => shell.open_source((**sheet).clone(), cx),
                                            None => shell.show(page, cx),
                                        })
                                        .ok();
                                }
                            });
                            Some(if rail {
                                div()
                                    .w_full()
                                    .py(dp(2.0))
                                    .flex()
                                    .justify_center()
                                    .child(item)
                                    .into_any_element()
                            } else {
                                div().px(dp(EDGE)).py(dp(1.0)).child(item).into_any_element()
                            })
                        })
                        .collect()
                },
            )
            .track_scroll(&side.scroll)
            .size_full()
            .into_any_element()
        };
        // The last row goes away under the edge instead of being cut.
        let slab = md::planes().slab;
        let edge = div().absolute().left_0().bottom_0().w_full().h(dp(FADE)).bg(gpui::linear_gradient(
            0.0,
            gpui::linear_color_stop(md::c(slab), 0.0),
            gpui::linear_color_stop(md::alpha(slab, 0.0), 1.0),
        ));
        let body = div().relative().flex_1().min_h_0().child(body).child(edge);
        // A tab change cross-fades the list (one fade per tab: the id carries it).
        let body = crate::motion::Appear::new(("sidebar-list", list), MOTION_BASE, 0, body).cover();
        column = column.child(div().relative().flex_1().min_h_0().child(body));
        if !rail {
            // The whole library, one link away, under the list: a quiet control with the inset focus ring.
            let wired = wire(&ElementId::from("sidebar-all-library"), false, Preview::Live, window, cx);
            let v = wired.visual;
            let tone = if v.hover_t > 0.5 { md::c(scheme.on_surface) } else { md::soft() };
            let link = wired
                .element
                .relative()
                .flex_none()
                .mx(dp(EDGE))
                .mt(dp(identity::space::S1))
                .h(dp(TARGET))
                .px(dp(INNER))
                .flex()
                .items_center()
                .gap(dp(6.0))
                .rounded(r(ROW))
                .id_type(identity::typography::SECONDARY_BODY)
                .text_color(tone)
                .child("Tutta la libreria")
                .child(Icon::new(icons::ARROW_OUTWARD, tone).size(14.0))
                .child(inset_ring(ROW, wired.focus.clone(), v.force_ring));
            let open: OnClick =
                std::rc::Rc::new(cx.listener(|this, _: &ClickEvent, _, cx| this.show(Page::Library, cx)));
            column = column.child(with_click(link, Some(open)));
        }
        column.pb(dp(identity::space::S3)).into_any_element()
    }
}

/// The empty-tab note, only on the expanded sidebar (the rail has no room for words).
trait EmptyNote {
    fn when_not_rail(self, rail: bool, text: String) -> Self;
}

impl EmptyNote for gpui::Div {
    fn when_not_rail(self, rail: bool, text: String) -> Self {
        if rail || text.is_empty() { self } else { self.child(text) }
    }
}

#[cfg(test)]
mod tests {
    use psytify_core::api::models::fixtures;

    use super::*;

    #[test]
    fn one_row_at_most_is_on_air_and_the_album_comes_first() {
        let (album, artist) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let on_air = OnAir { state: PlayState::Playing, album: Some(album), artist, dj: false };
        let both = [Page::Artist(artist), Page::Album(album)];
        assert_eq!(on_air.row(both.iter().cloned()), Some(Page::Album(album)));
        assert_eq!(on_air.row(both[..1].iter().cloned()), Some(Page::Artist(artist)));
        assert_eq!(on_air.row([Page::Album(Uuid::from_u128(3))].into_iter()), None);
        let single = OnAir { album: None, ..on_air };
        assert_eq!(single.row(both.iter().cloned()), Some(Page::Artist(artist)));
    }

    #[test]
    fn the_preference_round_trips_and_widths_stay_in_range() {
        let prefs = Prefs { mode: Mode::Rail, width: 300.0 };
        assert_eq!(Prefs::read(&prefs.prefs()), prefs);
        assert_eq!(Prefs::read(&Map::new()), Prefs::default());
        let mut ui = Map::new();
        ui.insert(WIDTH_KEY.into(), Value::from(1000.0));
        ui.insert(MODE_KEY.into(), Value::from("wide"));
        assert_eq!(Prefs::read(&ui), Prefs { mode: Mode::Expanded, width: SIDEBAR_MAX_W });
        assert_eq!(clamp_width(100.0), SIDEBAR_MIN_W);
        assert_eq!(clamp_width(f32::NAN), SIDEBAR_DEFAULT_W);
    }

    #[test]
    fn a_narrow_window_makes_a_rail_and_the_toggle_lays_the_sidebar_over_it() {
        let prefs = Prefs { mode: Mode::Expanded, width: 300.0 };
        // The reference design's fixed widths: the saved width no longer applies.
        assert_eq!(
            layout(1600.0, prefs, false),
            Layout { flow: EXPANDED_W, rail: false, overlay: None, resizable: false }
        );
        let rail = Prefs { mode: Mode::Rail, ..prefs };
        assert_eq!(layout(1600.0, rail, false).flow, RAIL_W);
        let narrow = layout(900.0, prefs, false);
        assert!(narrow.rail && narrow.overlay.is_none() && narrow.flow == RAIL_W);
        let over = layout(900.0, prefs, true);
        assert_eq!(over.overlay, Some(EXPANDED_W));
        assert!(!over.rail, "the overlay shows the expanded sidebar");
        assert_eq!(over.flow, RAIL_W, "the canvas does not move under the overlay");
    }

    #[test]
    fn liked_songs_come_first_and_the_filter_reads_title_and_meta() {
        let view = LibraryView { liked: vec![fixtures::track(1)].into(), ..LibraryView::default() };
        let [playlists, albums, artists, all] = entries(&view, None);
        let titles: Vec<&str> = all.iter().map(|entry| entry.title.as_ref()).collect();
        assert_eq!(titles, ["Brani che ti piacciono", "Scaricati"], "no chip: the pinned rows first");
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].title, "Brani che ti piacciono");
        assert_eq!(playlists[0].meta, "Playlist · 1 brano");
        assert_eq!(playlists[0].page, Page::Liked);
        assert!(albums.is_empty() && artists.is_empty());
        assert_eq!(filtered(&playlists, "  PIACCIONO "), vec![0]);
        assert_eq!(filtered(&playlists, "playlist"), vec![0], "the meta line counts");
        assert!(filtered(&playlists, "jazz").is_empty());
        assert_eq!(filtered(&playlists, ""), vec![0]);
    }

    #[test]
    fn spotify_comes_after_what_is_here_and_only_with_what_opens() {
        let sheet = |id: &str, title: &str| SourcePlaylist {
            id: id.to_owned(),
            title: title.to_owned(),
            ..psytify_core::spotify::top_sheet()
        };
        let set = |id, title, open| SpotifySet { sheet: sheet(id, title), count: Some(3), open };
        let library = SpotifyLibrary {
            liked: 12,
            playlists: vec![set("playlist/a", "Mare", true), set("playlist/b", "Di altri", false)],
            albums: vec![set("album/c", "Disco", true)],
        };
        let [playlists, albums, _, all] = entries(&LibraryView::default(), Some(&library));
        let titles: Vec<&str> = playlists.iter().map(|entry| entry.title.as_ref()).collect();
        assert_eq!(titles, ["Brani che ti piacciono", "Brani che ti piacciono", "I più ascoltati", "Mare"]);
        assert!(playlists[0].sheet.is_none() && playlists[1].sheet.is_some());
        assert_eq!(playlists[1].meta, "Spotify · 12 brani");
        assert_eq!((albums.len(), all.len()), (1, 6));
        assert_eq!(filtered(&all, "spotify").len(), 4, "the filter finds them by where they are from");
    }

    #[test]
    fn the_jam_card_shows_only_in_an_open_room() {
        let mut jam = JamView::default();
        assert_eq!(jam_card(&jam), None);
        jam.phase = JamPhase::Connecting;
        assert_eq!(jam_card(&jam), None);
        jam.phase = JamPhase::Open;
        jam.members = Arc::from([psytify_core::jam::Member { id: uuid::Uuid::nil(), name: "ada".into() }]);
        let card = jam_card(&jam);
        assert_eq!(card.map(|c| c.meta), Some("Solo tu, per ora".into()));
    }
}
