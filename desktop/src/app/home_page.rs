//! The Home (Balanced; the Moonlit direction of D-017): airy, organic, open on the background. No boxes, no
//! hairlines, no numbered headings: plain section titles and space.
//!
//! 1. The top row: a soft search pill and a quiet mono line of counts.
//! 2. The hero: the feed's feature (`Feed::feature`): the new release that matters most to the listener, or,
//!    when nothing is new, the release chosen for them under a neutral kicker. A big cover with round corners;
//!    beside it, on one left edge, the mono kicker, the display title (smaller steps for a long title, at most
//!    three lines), the artist and the mono meta, the pill «Riproduci» and round buttons (save or like, open
//!    the album or the track's menu).
//! 3. *Riprendi*: liked tracks, the first playlists and the last listens as large tiles, each with a mono meta
//!    line and, for a set, a thin line of how much of it you have heard.
//! 4. *Creati per te*: the personal mixes (`MixCard`: the lead picture full bleed under an editorial label
//!    band; D-037), then the DJ and Wrapped spotlight.
//! 5. The shelves below the fold: *Uscite recenti*, news of your artists, the artists, your most played
//!    (rows), recent listens, the catalogue's albums, *Il tuo ascolto* (three figures) and *Dalla A alla Z*.
//!
//! When the three catalogue loads fail for the same reason, one error block under the top row says it once.
//!
//! The data: the three sections of the catalogue's Home (`CatalogView::home`, loaded by `CatalogCmd::Ensure`,
//! which on a Home already ready makes the feed be rebuilt if the listens changed) and the feed that the library
//! domain derives from it (`LibraryView::feed`: releases, news, artists, mixes, chart). The page copies them into its
//! fields when the core publishes, and prepares the texts once; `render` does not read them.

mod parts;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ListState, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
    canvas, div, list,
};
use psytify_core::api::{AlbumSummary, Track};
use psytify_core::catalog::Load;
use psytify_core::command::{CatalogCmd, Command, DjCmd, ExternalCmd, LibraryCmd, PlaybackCmd, Resource};
use psytify_core::config::taste::{self, SavedAlbum};
use psytify_core::feed::{Opens, Release};
use psytify_core::mixes::PersonalMix;
use psytify_core::snapshot::{CatalogView, DjView, DownloadsView, LibraryView, PlaybackView, WrappedReport};
use psytify_design::identity;
use psytify_design::identity::space::{S1, S2, S3, S4, S5, S6, S7};
use psytify_design::identity::typography::{BODY, DISPLAY, METADATA, PAGE_TITLE, SECTION_TITLE, TRACK_TITLE};
use psytify_design::sprite;
use psytify_design::tokens::size::TILE_GAP;
use uuid::Uuid;

use self::parts::figures;
use super::mixes_page::mix_covers;
use super::page_list::{new_list, remeasure_header, set_rows};
use super::track_list::{RowText, download_command, download_state, now_playing, plays, with_links};
use super::track_menu::TrackMenu;
use super::{ContextMenu, ContextMenuKind, Page, PageEvent};
use crate::components::badge::live_kicker;
use crate::components::button::Button;
use crate::components::card::Card;
use crate::components::frame::{Frame, TileGrid};
use crate::components::icon_button::IconButton;
use crate::components::indicators::{PlayState, Skeleton};
use crate::components::mix_card::MixCard;
use crate::components::page_header::mosaic_urls;
use crate::components::playing_spot::PlayingSpot;
use crate::components::section::{Note as StatusNote, note_at, title_at};
use crate::components::shelf::{Shelf, ShelfPage, Wheel};
use crate::components::tile::{AlbumTile, Cover, TILE_PAD};
use crate::components::tooltip::with_tooltip;
use crate::components::track_row::{ROW_PAD, TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::swatches::Swatches;
use crate::motion::{self, Enter};
use crate::theme::md;
use crate::theme::{Ap, IdText, dp, r, to_dp};

/// The *Riprendi* entries at most (two columns).
const SHORTCUTS: usize = 8;
/// Playlists among the shortcuts.
const SHORTCUT_PLAYLISTS: usize = 3;
/// News on the shelf.
const NEWS: usize = 12;
/// Rows of «Più ascoltati da te».
const TOP: usize = 10;
/// The hero's cover: at most this side.
const FEATURE_COVER_MAX: f32 = 300.0;
const FEATURE_SPLIT_MIN: f32 = 640.0;
/// The gap between the hero's cover and its text, whose every line starts on this one edge.
const FEATURE_INDENT: f32 = 32.0;
/// The gap between the *Riprendi* tiles and their largest side.
const RESUME_GAP: f32 = 32.0;
const RESUME_MAX: f32 = 176.0;

/// The page's shelves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// *Uscite recenti*: the catalogue's releases, newest first.
    Releases,
    News,
    Artists,
    Mixes,
    Listened,
    Albums,
    Alphabetical,
}

impl Kind {
    const COUNT: usize = 7;

    fn ix(self) -> usize {
        self as usize
    }
}

/// The state of a load, for the row plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Status {
    #[default]
    Loading,
    Failed,
    Ready,
}

impl Status {
    fn of<T>(load: &Load<T>) -> Self {
        match load {
            Load::Idle | Load::Loading => Self::Loading,
            Load::Failed(_) => Self::Failed,
            Load::Ready(_) => Self::Ready,
        }
    }
}

/// The headers that are not a whole shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Head {
    Resume,
    Top,
    Listening,
    /// The shelf open as a grid, or loading, failed, empty.
    Kind(Kind),
}

/// A status row under a header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    /// The three catalogue loads failed for the same reason: said once, under the top row.
    CatalogueFailed,
    RecentFailed,
    RecentEmpty,
    AlbumsFailed,
    AlbumsEmpty,
    AlphabeticalFailed,
    AlphabeticalEmpty,
}

/// A row after the top row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// The newest release, as the hero.
    Feature,
    /// Prominent Moonlit cards for Interactive DJ (`Page::Dj`) and Wrapped (`Page::Wrapped`).
    Spotlight,
    Heading(Head),
    /// The tiles of *Riprendi*.
    Resume,
    Note(Note),
    Shelf(Kind),
    SkeletonShelf(Kind),
    /// A row of the grid of an open shelf: the covers from this one.
    Grid(Kind, usize),
    Top(usize),
    Listening,
}

/// What there is to show, already counted. Pure, so that `plan` can be tested.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Shape {
    feature: bool,
    shortcuts: usize,
    recent: Status,
    releases: usize,
    news: usize,
    artists: usize,
    mixes: usize,
    top: usize,
    listened: usize,
    albums: Status,
    album_count: usize,
    alphabetical: Status,
    alphabetical_count: usize,
    /// The three catalogue loads failed with the same error.
    catalogue_failed: bool,
    listening: bool,
    columns: usize,
    open: [bool; Kind::COUNT],
}

impl Shape {
    fn count(&self, kind: Kind) -> usize {
        match kind {
            Kind::Releases => self.releases,
            Kind::News => self.news,
            Kind::Artists => self.artists,
            Kind::Mixes => self.mixes,
            Kind::Listened => self.listened,
            Kind::Albums => self.album_count,
            Kind::Alphabetical => self.alphabetical_count,
        }
    }
}

/// The rows of the Home, in display order. Pure.
fn plan(shape: Shape) -> Vec<Row> {
    let mut rows = Vec::new();
    if shape.catalogue_failed {
        rows.push(Row::Note(Note::CatalogueFailed));
    }
    if shape.feature {
        rows.push(Row::Feature);
    }
    if shape.shortcuts > 0 {
        rows.extend([Row::Heading(Head::Resume), Row::Resume]);
    }
    let shelf = |rows: &mut Vec<Row>, kind: Kind| {
        let count = shape.count(kind);
        let columns = shape.columns.max(1);
        if count == 0 {
            return;
        }
        if shape.open[kind.ix()] && count > columns {
            rows.push(Row::Heading(Head::Kind(kind)));
            rows.extend((0..count).step_by(columns).map(|start| Row::Grid(kind, start)));
        } else {
            rows.push(Row::Shelf(kind));
        }
    };
    let catalogue = |rows: &mut Vec<Row>, kind: Kind, status: Status, failed: Note, empty: Note| match status
    {
        Status::Loading => rows.push(Row::SkeletonShelf(kind)),
        Status::Failed if shape.catalogue_failed => {}
        Status::Failed => rows.extend([Row::Heading(Head::Kind(kind)), Row::Note(failed)]),
        Status::Ready if shape.count(kind) == 0 => {
            rows.extend([Row::Heading(Head::Kind(kind)), Row::Note(empty)])
        }
        Status::Ready => shelf(rows, kind),
    };
    // *Creati per te* comes right after *Riprendi*, as the Daily Mix shelf of a streaming Home does (D-037).
    shelf(&mut rows, Kind::Mixes);
    rows.push(Row::Spotlight);
    catalogue(&mut rows, Kind::Releases, shape.recent, Note::RecentFailed, Note::RecentEmpty);
    shelf(&mut rows, Kind::News);
    shelf(&mut rows, Kind::Artists);
    if shape.top > 0 {
        rows.push(Row::Heading(Head::Top));
        rows.extend((0..shape.top).map(Row::Top));
    }
    shelf(&mut rows, Kind::Listened);
    catalogue(&mut rows, Kind::Albums, shape.albums, Note::AlbumsFailed, Note::AlbumsEmpty);
    if shape.listening {
        rows.extend([Row::Heading(Head::Listening), Row::Listening]);
    }
    catalogue(
        &mut rows,
        Kind::Alphabetical,
        shape.alphabetical,
        Note::AlphabeticalFailed,
        Note::AlphabeticalEmpty,
    );
    rows
}

/// The mono line of the top row: the releases in the catalogue and those still to hear.
fn masthead_meta(ready: bool, releases: usize, unread: usize) -> String {
    if !ready {
        return String::new();
    }
    let mut meta = format!("{releases:02} {}", if releases == 1 { "uscita" } else { "uscite" });
    if unread > 0 {
        meta.push_str(&format!(" · {unread:02} da ascoltare"));
    }
    meta
}

/// «12.4 h» or «35 min»: the listening time, with the same format as the other pages.
fn listened_label(ms: u64) -> String {
    // Milliseconds to hours: the precision of an `f64` is enough and it moves on.
    #[allow(clippy::cast_precision_loss)]
    let hours = ms as f64 / 3_600_000.0;
    if hours >= 1.0 {
        format!("{hours:.1} h")
    } else {
        // Less than an hour: a small positive number of minutes.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let minutes = (hours * 60.0).round() as u64;
        format!("{minutes} min")
    }
}

/// The hero's cover side and whether the text sits beside it: about two fifths of the content, at most
/// `FEATURE_COVER_MAX`; under `FEATURE_SPLIT_MIN` of content the cover stacks above at 200.
fn feature_cover(inner: f32) -> (f32, bool) {
    if inner < FEATURE_SPLIT_MIN {
        return (200.0, false);
    }
    ((inner * 0.42).clamp(220.0, FEATURE_COVER_MAX), true)
}

/// The hero title's size and line height (D-017): the largest step of `moonlit::TITLE_STEPS` at which the
/// whole title fits in the text's width in two lines (else three): the concept's large display
/// (`moonlit::HERO_TITLE`) only on a wide page, the `display` role's top size on a narrow one, smaller steps
/// for a long title. The width is beside the cover, or the whole content when the cover stacks above. Pure.
fn feature_title_size(inner: f32, side: f32, split: bool, title: &str) -> (f32, f32) {
    use crate::md::moonlit::{HERO_TITLE_FROM, TITLE_STEPS, title_step};
    let room = if split { inner - side - FEATURE_INDENT } else { inner };
    let steps = if split && inner >= HERO_TITLE_FROM { &TITLE_STEPS[..] } else { &TITLE_STEPS[2..] };
    title_step(title, room, steps)
}

/// How many *Riprendi* tiles fit across `inner` dp: tiles of at least 120 dp with `RESUME_GAP` between,
/// two to four, never more than `items`. Pure.
fn resume_count(inner: f32, items: usize) -> usize {
    let fits = ((inner + RESUME_GAP) / (120.0 + RESUME_GAP)).floor();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let fits = if fits.is_finite() { (fits.max(0.0) as usize).clamp(2, 4) } else { 2 };
    fits.min(items)
}

/// The side of the *Riprendi* tiles: `count` across the content with `RESUME_GAP` between, at most
/// `RESUME_MAX`. Pure.
fn resume_side(inner: f32, count: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let n = count.max(1) as f32;
    ((inner - (n - 1.0) * RESUME_GAP) / n).clamp(96.0, RESUME_MAX)
}

/// How much of a set was heard: the tracks with a play over all of them, `None` for an empty set. Pure.
fn heard(tracks: &[Track], played: &HashSet<Uuid>) -> Option<(usize, usize)> {
    (!tracks.is_empty())
        .then(|| (tracks.iter().filter(|track| played.contains(&track.id)).count(), tracks.len()))
}

/// The mono meta of a set in *Riprendi*: «PLAYLIST · 4 DI 11» once some of it was heard, else the count.
fn set_meta(kind: &str, heard: Option<(usize, usize)>, len: usize) -> String {
    match heard {
        Some((some, all)) if some > 0 => format!("{kind} · {some} di {all}"),
        _ => format!("{kind} · {}", format::tracks(len)),
    }
}

/// What an entry of *Riprendi* does.
#[derive(Clone, Debug)]
enum ShortcutTarget {
    Liked,
    Playlist(Uuid),
    Track(Box<Track>),
}

struct ShortcutItem {
    cover: Option<SharedString>,
    /// The liked songs: up to four covers as a mosaic.
    mosaic: Vec<SharedString>,
    title: SharedString,
    /// The mono meta line.
    detail: SharedString,
    /// How much of the set was heard (0..=1), for a set.
    progress: Option<f32>,
    target: ShortcutTarget,
}

/// The texts of a release, ready.
struct ReleaseText {
    title: SharedString,
    /// «Album · Artista» under the cover.
    subtitle: SharedString,
    cover: Option<SharedString>,
    new: bool,
}

impl ReleaseText {
    fn of(release: &Release, new: bool) -> Self {
        Self {
            title: release.title.clone().into(),
            subtitle: format!("{} · {}", release.kind_label(), release.artist.name).into(),
            cover: release.cover_url.clone().map(SharedString::from),
            new,
        }
    }
}

/// The hero, ready: the feed's feature and its texts.
struct Feature {
    release: Release,
    kicker: SharedString,
    title: SharedString,
    artist: SharedString,
    meta: SharedString,
    cover: Option<SharedString>,
}

impl Feature {
    fn of(release: &Release) -> Self {
        // «Nuova uscita» only for a release the core calls new, with its original release date; the day it
        // entered the catalogue says nothing about when the music came out.
        let kicker = match release.new_on() {
            Some(date) => format!("NUOVA USCITA · {}", date.dotted()),
            // Not new (nothing passed the gate): the release chosen for the listener, never called new.
            None => "SCELTO PER TE".to_owned(),
        };
        let ms: u64 = release.tracks.iter().map(|track| track.duration_ms).sum();
        let count = release.track_count();
        let mut meta = release.kind_label().to_owned();
        // A release from the backend's list may not say how many tracks; the length only when all are known.
        if let Some(count) = count {
            meta.push_str(&format!(" · {}", format::tracks(count)));
        }
        if ms > 0 && count == Some(release.tracks.len()) {
            meta.push_str(&format!(" · {}", format::total(ms)));
        }
        Self {
            release: release.clone(),
            kicker: kicker.into(),
            title: release.title.trim().to_owned().into(),
            artist: release.artist.name.clone().into(),
            meta: meta.to_uppercase().into(),
            cover: release.cover_url.clone().map(SharedString::from),
        }
    }
}

/// A mix, ready: the lead picture, badge, the name and who is in it.
struct MixText {
    covers: Vec<SharedString>,
    badge: &'static str,
    title: SharedString,
    subtitle: SharedString,
}

/// One shelf: where the row starts, the wheel, whether it is open as a grid.
#[derive(Clone, Copy, Debug, Default)]
struct ShelfState {
    start: usize,
    wheel: Wheel,
    open: bool,
}

/// The three figures of *Il tuo ascolto*.
struct Listening {
    time: SharedString,
    plays: SharedString,
    plays_label: &'static str,
    artist: SharedString,
}

pub struct HomePage {
    core: Entity<CoreModel>,
    recent: Load<Arc<[Track]>>,
    alphabetical: Load<Arc<[Track]>>,
    albums: Load<Arc<[AlbumSummary]>>,
    library: Arc<LibraryView>,
    downloads: Arc<DownloadsView>,
    dj: Arc<DjView>,
    wrapped: Arc<WrappedReport>,
    personal_mixes: Arc<[PersonalMix]>,
    liked: Arc<HashSet<Uuid>>,
    now: Option<(Uuid, PlayState)>,
    /// The album of the track playing: its cover shows the equaliser.
    now_album: Option<Uuid>,
    meta: SharedString,
    feature: Option<Feature>,
    shortcuts: Vec<ShortcutItem>,
    releases: Vec<ReleaseText>,
    news: Vec<ReleaseText>,
    mixes: Vec<MixText>,
    /// The colours of the mixes' lead pictures and of the Wrapped card's (D-042).
    swatches: Swatches,
    top: Arc<[Track]>,
    top_texts: Vec<RowText>,
    listened: Arc<[Track]>,
    alphabetical_tracks: Arc<[Track]>,
    album_list: Arc<[AlbumSummary]>,
    listening: Option<Listening>,
    shelves: [ShelfState; Kind::COUNT],
    /// The layout for the page width (margins, tile grid, flowing columns).
    frame: Frame,
    /// The zoom of the last draw: a new one makes the list measure its rows again.
    zoom: f32,
    rows: Vec<Row>,
    /// The section of each row (for the staggered enter): 0 is the top row.
    sections: Vec<usize>,
    /// The page enter in progress, if any.
    enter: Option<Enter>,
    list: ListState,
    /// The equaliser spots of the playing track: `Shell` paints them (BACKLOG 23).
    spot: PlayingSpot,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for HomePage {}

/// The same data: the two `Arc`s are the same allocation (or the state has none, and they are equal).
fn same<T: ?Sized>(a: &Load<Arc<T>>, b: &Load<Arc<T>>) -> bool {
    match (a, b) {
        (Load::Ready(a), Load::Ready(b)) => Arc::ptr_eq(a, b),
        (Load::Idle, Load::Idle) | (Load::Loading, Load::Loading) => true,
        (Load::Failed(a), Load::Failed(b)) => a == b,
        _ => false,
    }
}

/// The three loads failed and say the same thing: one cause, one block.
fn one_failure<A, B, C>(a: &Load<A>, b: &Load<B>, c: &Load<C>) -> bool {
    match (a, b, c) {
        (Load::Failed(a), Load::Failed(b), Load::Failed(c)) => a == b && b == c,
        _ => false,
    }
}

fn now_album(view: &PlaybackView) -> Option<Uuid> {
    view.queue.current().and_then(|track| track.album.as_ref().map(|album| album.id))
}

impl HomePage {
    /// The equaliser spots of this view, for `Shell`'s layer.
    pub fn spot(&self) -> PlayingSpot {
        self.spot.clone()
    }

    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.refresh(&core, *changed, cx));
        let snapshot = core.read(cx).snapshot();
        let empty: Arc<[Track]> = Arc::from(Vec::new());
        let mut page = Self {
            recent: snapshot.catalog.home.recent.clone(),
            alphabetical: snapshot.catalog.home.alphabetical.clone(),
            albums: snapshot.catalog.home.albums.clone(),
            library: Arc::clone(&snapshot.library),
            downloads: Arc::clone(&snapshot.downloads),
            dj: Arc::clone(&snapshot.dj),
            wrapped: Arc::clone(&snapshot.wrapped),
            personal_mixes: Arc::clone(&snapshot.mixes),
            liked: core.read(cx).liked(),
            now: now_playing(&snapshot.playback),
            now_album: now_album(&snapshot.playback),
            meta: SharedString::default(),
            feature: None,
            shortcuts: Vec::new(),
            releases: Vec::new(),
            news: Vec::new(),
            mixes: Vec::new(),
            swatches: Swatches::new(),
            top: Arc::clone(&empty),
            top_texts: Vec::new(),
            listened: Arc::clone(&empty),
            alphabetical_tracks: empty,
            album_list: Arc::from(Vec::new()),
            listening: None,
            shelves: [ShelfState::default(); Kind::COUNT],
            frame: Frame::default(),
            zoom: crate::theme::zoom(),
            rows: Vec::new(),
            sections: Vec::new(),
            enter: None,
            list: new_list(0),
            core,
            spot: PlayingSpot::new(),
            _changes: changes,
        };
        page.rebuild();
        page.follow_colours(cx);
        page
    }

    /// The Home is in view: the core loads it if needed, and if it is ready it rebuilds the feed when the listens
    /// have changed.
    pub fn show(&mut self, cx: &mut Context<Self>) {
        self.core.read(cx).catalog(CatalogCmd::Ensure(Resource::Home));
    }

    /// The page comes into view: its sections enter, rising unless it came from Back or Forward.
    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.enter = Enter::begin(rise, cx);
        cx.notify();
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        let snapshot = core.read(cx).snapshot();
        let mut rebuild = false;
        let mut dirty = false;
        if changed.catalog {
            let skeleton = !matches!(self.recent, Load::Ready(_));
            let taken = self.take(&snapshot.catalog);
            // The content lands after the skeletons: the sections enter staggered, like a page.
            if taken && skeleton && matches!(self.recent, Load::Ready(_)) {
                self.enter = Enter::begin(true, cx);
            }
            rebuild |= taken;
        }
        if changed.library && !Arc::ptr_eq(&snapshot.library, &self.library) {
            let prev = &self.library;
            let next = &snapshot.library;
            let structural = !Arc::ptr_eq(&prev.feed, &next.feed)
                || prev.unread_news != next.unread_news
                || prev.news_seen != next.news_seen
                || !prev.recent.same(&next.recent)
                || !prev.stats.same(&next.stats)
                || !prev.liked.same(&next.liked)
                || !prev.playlists.same(&next.playlists)
                || !prev.saved_albums.same(&next.saved_albums)
                || !prev.followed.same(&next.followed)
                || (prev.listened_ms == 0) != (next.listened_ms == 0);
            if structural {
                if !prev.liked.same(&next.liked) {
                    self.liked = core.read(cx).liked();
                }
                rebuild = true;
            } else if prev.listened_ms != next.listened_ms {
                let next_label = listened_label(next.listened_ms);
                if let Some(listening) = &mut self.listening
                    && listening.time.as_ref() != next_label
                {
                    listening.time = next_label.into();
                    dirty = true;
                }
            }
            self.library = Arc::clone(next);
        }
        if !Arc::ptr_eq(&snapshot.mixes, &self.personal_mixes) {
            self.personal_mixes = Arc::clone(&snapshot.mixes);
            rebuild = true;
        }
        if !Arc::ptr_eq(&snapshot.dj, &self.dj) {
            self.dj = Arc::clone(&snapshot.dj);
            dirty = true;
        }
        let wrapped_changed = !Arc::ptr_eq(&snapshot.wrapped, &self.wrapped);
        if wrapped_changed {
            self.wrapped = Arc::clone(&snapshot.wrapped);
            dirty = true;
        }
        if changed.downloads && !Arc::ptr_eq(&snapshot.downloads, &self.downloads) {
            self.downloads = Arc::clone(&snapshot.downloads);
            // Only the track rows show the download status.
            dirty |= !self.top.is_empty() || self.feature.is_some();
        }
        if changed.playback {
            let now = now_playing(&snapshot.playback);
            let album = now_album(&snapshot.playback);
            if now != self.now || album != self.now_album {
                self.now = now;
                self.now_album = album;
                dirty = true;
            }
        }
        if rebuild {
            self.rebuild();
        }
        if rebuild || wrapped_changed {
            self.follow_colours(cx);
        }
        if rebuild || dirty {
            cx.notify();
        }
    }

    /// Asks for the colour of each mix's lead picture and of the Wrapped card's (each once).
    fn follow_colours(&mut self, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let mut urls: Vec<String> =
            self.mixes.iter().filter_map(|mix| mix.covers.first()).map(ToString::to_string).collect();
        urls.extend(
            self.wrapped
                .top_artists
                .first()
                .and_then(|artist| artist.cover_url.clone())
                .or_else(|| self.wrapped.top_tracks.first().and_then(|t| t.track.cover_url.clone())),
        );
        for url in urls {
            self.swatches.follow(&url, &core, |this: &mut Self| &mut this.swatches, cx);
        }
    }

    /// Takes the three sections of the Home from the catalogue; `true` if one has changed.
    fn take(&mut self, catalog: &CatalogView) -> bool {
        let home = &catalog.home;
        let changed = !same(&home.recent, &self.recent)
            || !same(&home.alphabetical, &self.alphabetical)
            || !same(&home.albums, &self.albums);
        if changed {
            self.recent = home.recent.clone();
            self.alphabetical = home.alphabetical.clone();
            self.albums = home.albums.clone();
        }
        changed
    }

    /// Rebuilds the texts and rows: when the data, the columns or a shelf opens, they change.
    fn rebuild(&mut self) {
        let library = Arc::clone(&self.library);
        let feed = Arc::clone(&library.feed);
        let ready = matches!(self.recent, Load::Ready(_));
        self.meta = masthead_meta(ready, feed.releases.len(), library.unread_news).into();
        self.feature = feed.feature.as_ref().filter(|_| ready).map(Feature::of);
        self.shortcuts = self.shortcut_items(&library);
        let seen = library.news_seen.as_str();
        self.releases = feed
            .releases
            .iter()
            .map(|release| {
                // «Nuovo» only for what the news of your artists has not shown yet.
                let news = feed.news.iter().any(|item| item.id == release.id);
                ReleaseText::of(release, news && release.is_unseen(seen))
            })
            .collect();
        self.news = feed
            .news
            .iter()
            .take(NEWS)
            .map(|release| ReleaseText::of(release, release.is_unseen(seen)))
            .collect();
        self.mixes = self
            .personal_mixes
            .iter()
            .map(|mix| MixText {
                covers: mix_covers(mix),
                badge: mix.kind.badge(),
                title: mix.title.clone().into(),
                subtitle: mix.subtitle.clone().into(),
            })
            .collect();
        self.top = feed.top.iter().take(TOP).map(|stat| stat.track.clone()).collect();
        self.top_texts = self.top.iter().map(RowText::of).collect();
        self.listened = library.recent.iter().cloned().collect();
        self.alphabetical_tracks =
            self.alphabetical.ready().map_or_else(|| Arc::from(Vec::new()), Arc::clone);
        self.album_list = self.albums.ready().map_or_else(|| Arc::from(Vec::new()), Arc::clone);
        self.listening = (!library.stats.is_empty() || library.listened_ms > 0).then(|| {
            let plays = taste::total_plays(&library.stats);
            Listening {
                time: listened_label(library.listened_ms).into(),
                plays: plays.to_string().into(),
                plays_label: if plays == 1 { "brano riprodotto" } else { "brani riprodotti" },
                artist: taste::top_artists(&library.stats)
                    .first()
                    .map_or_else(|| "—".to_owned(), |a| a.artist.name.clone())
                    .into(),
            }
        });
        let mut open = [false; Kind::COUNT];
        for (ix, state) in self.shelves.iter().enumerate() {
            open[ix] = state.open;
        }
        let releases = if Status::of(&self.recent) == Status::Ready { self.releases.len() } else { 0 };
        self.rows = plan(Shape {
            feature: self.feature.is_some(),
            shortcuts: self.shortcuts.len(),
            recent: Status::of(&self.recent),
            releases,
            news: self.news.len(),
            artists: feed.artists.len(),
            mixes: self.mixes.len(),
            top: self.top.len(),
            listened: self.listened.len(),
            albums: Status::of(&self.albums),
            album_count: self.album_list.len(),
            alphabetical: Status::of(&self.alphabetical),
            alphabetical_count: self.alphabetical_tracks.len(),
            catalogue_failed: one_failure(&self.recent, &self.albums, &self.alphabetical),
            listening: self.listening.is_some(),
            columns: self.frame.grid.columns,
            open,
        });
        self.sections = sections(&self.rows);
        set_rows(&self.list, self.rows.len());
        remeasure_header(&self.list);
    }

    /// *Riprendi*: the liked tracks, the first playlists, then the last listens (at most 8; the row shows the
    /// ones that fit).
    fn shortcut_items(&self, library: &LibraryView) -> Vec<ShortcutItem> {
        let played: HashSet<Uuid> =
            library.stats.iter().filter(|stat| stat.plays > 0).map(|stat| stat.track.id).collect();
        let progress = |heard: Option<(usize, usize)>| {
            #[allow(clippy::cast_precision_loss)]
            heard.filter(|(some, _)| *some > 0).map(|(some, all)| some as f32 / all as f32)
        };
        let mut items = Vec::new();
        if !library.liked.is_empty() {
            let heard = heard(&library.liked, &played);
            items.push(ShortcutItem {
                cover: None,
                mosaic: mosaic_urls(library.liked.iter().map(|t| t.cover_url.as_deref())),
                title: "Brani che ti piacciono".into(),
                detail: set_meta("Playlist", heard, library.liked.len()).into(),
                progress: progress(heard),
                target: ShortcutTarget::Liked,
            });
        }
        for playlist in library.playlists.iter().take(SHORTCUT_PLAYLISTS) {
            let heard = heard(&playlist.tracks, &played);
            items.push(ShortcutItem {
                cover: playlist.art_url().map(SharedString::from),
                mosaic: Vec::new(),
                title: playlist.name.clone().into(),
                detail: set_meta("Playlist", heard, playlist.tracks.len()).into(),
                progress: progress(heard),
                target: ShortcutTarget::Playlist(playlist.id),
            });
        }
        for track in library.recent.iter() {
            if items.len() >= SHORTCUTS {
                break;
            }
            items.push(ShortcutItem {
                cover: track.cover_url.clone().map(SharedString::from),
                mosaic: Vec::new(),
                title: track.title.clone().into(),
                detail: format!("Brano · {}", track.artist.name).into(),
                progress: None,
                target: ShortcutTarget::Track(Box::new(track.clone())),
            });
        }
        items
    }

    /// The play button of a *Riprendi* item: the liked songs, a playlist or the track.
    fn play_shortcut(&self, target: &ShortcutTarget, cx: &gpui::App) {
        let tracks: Arc<[Track]> = match target {
            ShortcutTarget::Liked => self.library.liked.iter().cloned().collect(),
            ShortcutTarget::Playlist(id) => match self.library.playlists.iter().find(|p| p.id == *id) {
                Some(playlist) => playlist.tracks.iter().cloned().collect(),
                None => return,
            },
            ShortcutTarget::Track(track) => Arc::from([(**track).clone()]),
        };
        if !tracks.is_empty() {
            self.play_tracks(&tracks, 0, cx);
        }
    }

    fn kind_count(&self, kind: Kind) -> usize {
        match kind {
            Kind::Releases => self.releases.len(),
            Kind::News => self.news.len(),
            Kind::Artists => self.library.feed.artists.len(),
            Kind::Mixes => self.mixes.len(),
            Kind::Listened => self.listened.len(),
            Kind::Albums => self.album_list.len(),
            Kind::Alphabetical => self.alphabetical_tracks.len(),
        }
    }

    fn shelf_page(&self, kind: Kind) -> ShelfPage {
        ShelfPage::new(self.shelves[kind.ix()].start, self.frame.grid.columns, self.kind_count(kind))
    }

    /// The page width changed: new column counts rebuild the rows, a new tile size only redraws.
    fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if frame == self.frame {
            return;
        }
        let rebuild = frame.columns() != self.frame.columns();
        self.frame = frame;
        if rebuild {
            for state in &mut self.shelves {
                state.wheel.reset();
            }
            self.rebuild();
        } else {
            // The feature's height follows the width: the list measures it again.
            self.list.remeasure();
        }
        cx.notify();
    }

    fn move_shelf(&mut self, kind: Kind, start: usize, cx: &mut Context<Self>) {
        let state = &mut self.shelves[kind.ix()];
        if state.start != start {
            state.start = start;
            cx.notify();
        }
    }

    fn wheel_shelf(&mut self, kind: Kind, dx: f32, cx: &mut Context<Self>) {
        let page = self.shelf_page(kind);
        let steps = self.shelves[kind.ix()].wheel.step(dx, self.frame.grid.tile + TILE_GAP);
        if steps != 0 {
            self.move_shelf(kind, page.moved(steps), cx);
        }
    }

    fn toggle_shelf(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let state = &mut self.shelves[kind.ix()];
        state.open = !state.open;
        self.rebuild();
        cx.notify();
    }

    /// Plays tracks from `start`, or pauses if it is the playing track.
    fn play_tracks(&self, tracks: &Arc<[Track]>, start: usize, cx: &gpui::App) {
        let core = self.core.read(cx);
        match (tracks.get(start), self.now) {
            (Some(track), Some((id, _))) if track.id == id => core.playback(PlaybackCmd::Toggle),
            _ => core.playback(PlaybackCmd::Play { tracks: Arc::clone(tracks), start }),
        }
    }

    /// Plays a release: the whole album (the core asks the server for it), the single, or an official album of
    /// the backend's list (opened and played through the official catalogue's resolve flow). If it already
    /// plays, pause.
    fn play_release(&self, release: &Release, cx: &gpui::App) {
        let core = self.core.read(cx);
        if self.release_playing(release).is_some() {
            core.playback(PlaybackCmd::Toggle);
            return;
        }
        match release.opens() {
            Some(Opens::Album(id)) => core.playback(PlaybackCmd::PlayAlbum(id)),
            Some(Opens::Track(single)) => {
                core.playback(PlaybackCmd::Play { tracks: Arc::from([single.clone()]), start: 0 });
            }
            Some(Opens::Official(playlist)) => {
                core.external(ExternalCmd::PlayRelease { playlist, video: false })
            }
            None => {}
        }
    }

    fn play_album(&self, id: Uuid, cx: &gpui::App) {
        let core = self.core.read(cx);
        if self.now.is_some() && self.now_album == Some(id) {
            core.playback(PlaybackCmd::Toggle);
        } else {
            core.playback(PlaybackCmd::PlayAlbum(id));
        }
    }

    /// A release of the register or of the news: an album opens (an official one on its official album page),
    /// a single plays.
    fn open_release(&self, release: &Release, cx: &mut Context<Self>) {
        match release.opens() {
            Some(Opens::Album(id)) => cx.emit(PageEvent::Open(Page::Album(id))),
            Some(Opens::Official(playlist)) => cx.emit(PageEvent::OpenSource(Box::new(playlist))),
            Some(Opens::Track(_)) | None => self.play_release(release, cx),
        }
    }

    fn track_playing(&self, track: &Track) -> Option<PlayState> {
        self.now.filter(|(id, _)| *id == track.id).map(|(_, state)| state)
    }

    fn release_playing(&self, release: &Release) -> Option<PlayState> {
        let (id, state) = self.now?;
        let inside = if release.is_album {
            self.now_album == Some(release.id)
        } else {
            release.tracks.iter().any(|t| t.id == id)
        };
        inside.then_some(state)
    }

    fn album_playing(&self, id: Uuid) -> Option<PlayState> {
        self.now.filter(|_| self.now_album == Some(id)).map(|(_, state)| state)
    }

    fn item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let element = match ix.checked_sub(1) {
            None => Some(self.top_row(cx)),
            Some(row) => self.row(row, cx),
        };
        let element = element.unwrap_or_else(|| div().into_any_element());
        match self.enter {
            Some(enter) => {
                let section = ix.checked_sub(1).and_then(|row| self.sections.get(row)).copied().unwrap_or(0);
                enter.wrap(element, section, Ap::of(window), Instant::now())
            }
            None => element,
        }
    }

    /// The top row: a soft search pill (it opens Cerca; Ctrl+K anywhere) and the mono counts at the right.
    fn top_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let pill = div()
            .id("home-search")
            .flex_none()
            .w(dp(320.0))
            .max_w_full()
            .h(dp(identity::space::CONTROL_LARGE))
            .px(dp(S4 + 2.0))
            .rounded(r(identity::shape::PILL))
            .bg(md::alpha(scheme.on_surface, 0.08))
            .hover(|style| style.bg(md::alpha(scheme.on_surface, 0.12)))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(dp(S3))
            .child(
                crate::md::icons::Icon::new(crate::md::icons::SEARCH, md::c(scheme.on_surface_variant))
                    .size(identity::space::ICON),
            )
            .child(
                div()
                    .id_type(BODY)
                    .text_color(md::c(scheme.on_surface_variant))
                    .truncate()
                    .child("Cerca brani, album, artisti"),
            )
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Search))));
        let pill = with_tooltip(pill, "Cerca", Some("Ctrl+K".into()));
        div()
            .w_full()
            .px(dp(self.frame.margin))
            .pt(dp(S6))
            .flex()
            .items_center()
            .justify_between()
            .gap(dp(S4))
            .child(pill)
            .child(
                div()
                    .min_w_0()
                    .id_type(METADATA)
                    .text_color(md::c(scheme.on_surface_variant))
                    .truncate()
                    .child(SharedString::from(self.meta.to_uppercase())),
            )
            .into_any_element()
    }

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match *self.rows.get(ix)? {
            Row::Feature => self.feature(cx)?,
            Row::Spotlight => self.spotlight(cx),
            Row::Heading(head) => self.heading(head, cx),
            Row::Resume => self.resume(cx),
            Row::Note(which) => self.note(which, cx),
            Row::Shelf(kind) => self.shelf(kind, cx),
            Row::SkeletonShelf(kind) => self.skeleton_shelf(kind),
            Row::Grid(kind, start) => {
                let end = (start + self.frame.grid.columns.max(1)).min(self.kind_count(kind));
                // The covers on the margin and the grid's gap: the tiles keep `TILE_PAD` around them.
                div()
                    .w_full()
                    .flex()
                    .gap(dp(TILE_GAP - 2.0 * TILE_PAD))
                    .px(dp(self.frame.margin - TILE_PAD))
                    .pb(dp(S6))
                    .children((start..end).filter_map(|position| self.tile(kind, position, cx)))
                    .into_any_element()
            }
            Row::Top(position) => {
                let last = position + 1 == self.top.len();
                div()
                    .px(dp(self.frame.margin - ROW_PAD))
                    .pb(dp(if last { S7 } else { 0.0 }))
                    .child(self.top_row_track(position, cx)?)
                    .into_any_element()
            }
            Row::Listening => self.listening()?,
        })
    }

    /// The hero (D-017): the feed's feature. The cover with `HERO` corners; beside it, every line on one left
    /// edge `FEATURE_INDENT` from the cover: the mono kicker, the display title (wrapped, a smaller step when
    /// long, three lines at most), the artist and the mono meta; the pill «Riproduci» and round buttons.
    /// Stacked when narrow.
    fn feature(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let feature = self.feature.as_ref()?;
        let scheme = md::scheme();
        let (side, split) = feature_cover(self.frame.inner);
        let release = &feature.release;
        let playing = self.release_playing(release);
        let (play_label, play_icon) = match playing {
            Some(PlayState::Playing) => ("Pausa", sprite::ICON_PAUSE),
            _ => ("Riproduci", sprite::ICON_PLAY),
        };
        let round = |id: &'static str, icon: &'static str| {
            IconButton::new(id, icon).soft().size(identity::space::CONTROL_LARGE + 4.0).glyph_size(20.0)
        };
        let mut buttons = div().flex().flex_wrap().items_center().gap(dp(S3)).child({
            let play = release.clone();
            Button::new("home-feature-play", play_label)
                .primary()
                .large()
                .icon(play_icon)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_release(&play, cx)))
        });
        if release.is_album {
            let saved = self.library.saved_albums.iter().any(|album| album.id == release.id);
            let album = SavedAlbum {
                id: release.id,
                title: release.title.clone(),
                artist: release.artist.clone(),
                cover_url: release.cover_url.clone(),
            };
            let id = release.id;
            buttons = buttons
                .child(
                    round("home-feature-save", sprite::ICON_HEART)
                        .icon_on(sprite::ICON_HEART_FILL)
                        .selected(saved)
                        .on_style(crate::components::icon_button::OnStyle::Active)
                        .tooltip(if saved { "Togli dalla libreria" } else { "Salva nella libreria" }, None)
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::ToggleSaveAlbum(Box::new(album.clone())));
                        })),
                )
                .child(
                    round("home-feature-open", sprite::ICON_CHEVRON_RIGHT)
                        .tooltip("Apri album", None)
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::Open(Page::Album(id)))
                        })),
                );
        } else if let Some(Opens::Official(playlist)) = release.opens() {
            buttons = buttons.child(
                round("home-feature-open", sprite::ICON_CHEVRON_RIGHT).tooltip("Apri album", None).on_click(
                    cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::OpenSource(Box::new(playlist.clone())));
                    }),
                ),
            );
        } else if let Some(track) = release.tracks.first() {
            let liked = self.liked.contains(&track.id);
            let (like, menu) = (track.clone(), track.clone());
            buttons = buttons
                .child(
                    round("home-feature-like", sprite::ICON_HEART)
                        .icon_on(sprite::ICON_HEART_FILL)
                        .selected(liked)
                        .on_style(crate::components::icon_button::OnStyle::Active)
                        .tooltip(if liked { "Togli dai preferiti" } else { "Mi piace" }, None)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.core.read(cx).library(LibraryCmd::ToggleLike(like.clone()));
                        })),
                )
                .child(round("home-feature-more", sprite::ICON_MORE).tooltip("Altro", None).on_click(
                    cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                            track: menu.clone(),
                            at: event.position(),
                            from_playlist: None,
                        })));
                    }),
                ));
        }
        let (artist, official_artist) = (release.artist.id, release.official_artist());
        let mono = |text: SharedString, color: gpui::Hsla| {
            div().id_type(METADATA).text_color(color).whitespace_nowrap().truncate().child(text)
        };
        let (title_size, title_line_h) = feature_title_size(self.frame.inner, side, split, &feature.title);
        // The title wraps on the text's own edge: it never reaches over the cover.
        let title = div()
            .w_full()
            .pt(dp(S3))
            .id_type(DISPLAY)
            .text_size(dp(title_size))
            .line_height(dp(title_line_h))
            .text_color(md::c(scheme.on_surface))
            .line_clamp(crate::md::moonlit::TITLE_MAX_LINES)
            .text_ellipsis()
            .child(feature.title.clone());
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(mono(feature.kicker.clone(), md::c(scheme.primary)))
            .child(title)
            .child(
                div().flex().pt(dp(S4)).child(
                    div()
                        .id("home-feature-artist")
                        .id_type(TRACK_TITLE)
                        .text_size(dp(SECTION_TITLE.min_size))
                        .text_color(md::c(scheme.on_surface))
                        .cursor_pointer()
                        .hover(|style| style.underline())
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| match official_artist {
                            // An artist of the official catalogue: the server brings them in and the page opens.
                            Some(id) => this.core.read(cx).catalog(CatalogCmd::OpenMetaArtist(id)),
                            None => cx.emit(PageEvent::Open(Page::Artist(artist))),
                        }))
                        .child(feature.artist.clone()),
                ),
            )
            .child(div().pt(dp(S2)).child(mono(feature.meta.clone(), md::c(scheme.on_surface_variant))))
            .child(div().pt(dp(S5 + 4.0)).child(buttons));
        let cover = {
            let open = release.clone();
            div()
                .id("home-feature-cover")
                .flex_none()
                .rounded(r(identity::shape::HERO))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_release(&open, cx)))
                .child(Cover::new(side).url(feature.cover.clone()).radius(identity::shape::HERO))
        };
        let body = if split {
            div().flex().items_start().child(cover).child(text.ml(dp(FEATURE_INDENT)).pt(dp(S5)))
        } else {
            div().flex().flex_col().gap(dp(S5)).child(cover).child(text)
        };
        Some(div().px(dp(self.frame.margin)).pt(dp(S7)).pb(dp(S7)).child(body).into_any_element())
    }

    fn head_title(&self, head: Head) -> SharedString {
        match head {
            Head::Resume => "Riprendi".into(),
            Head::Top => "Più ascoltati da te".into(),
            Head::Listening => "Il tuo ascolto".into(),
            Head::Kind(kind) => self.kind_title(kind),
        }
    }

    fn kind_title(&self, kind: Kind) -> SharedString {
        match kind {
            Kind::Releases => "Uscite recenti".into(),
            Kind::News if self.library.unread_news > 0 => "Novità dai tuoi artisti · da ascoltare".into(),
            Kind::News => "Novità dai tuoi artisti".into(),
            Kind::Artists if self.library.feed.artists_are_yours => "I tuoi artisti".into(),
            Kind::Artists => "Artisti nel catalogo".into(),
            Kind::Mixes => "Creati per te".into(),
            Kind::Listened => "Ascoltati di recente".into(),
            Kind::Albums => "Album".into(),
            Kind::Alphabetical => "Dalla A alla Z".into(),
        }
    }

    /// A plain section title (D-017): the section-title role, no number, no rule.
    fn heading(&self, head: Head, cx: &mut Context<Self>) -> AnyElement {
        let heading = title_at(self.head_title(head), self.frame.margin);
        match head {
            Head::Kind(kind)
                if self.shelves[kind.ix()].open && self.kind_count(kind) > self.frame.grid.columns =>
            {
                heading
                    .child(div().flex_1())
                    .child(Button::new(("home-less", kind.ix()), "Mostra meno").ghost().on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_shelf(kind, cx)),
                    ))
                    .into_any_element()
            }
            _ => heading.into_any_element(),
        }
    }

    /// *Riprendi*: the items that fit as large tiles (`TILE` corners), each with its mono meta and, for a set,
    /// a thin line of how much of it was heard. A click opens the set or plays the track; Enter plays.
    fn resume(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = resume_count(self.frame.inner, self.shortcuts.len());
        let side = resume_side(self.frame.inner, count);
        let tiles = self.shortcuts.iter().take(count).enumerate().map(|(position, item)| {
            let (open, play) = (item.target.clone(), item.target.clone());
            let menu_target = item.target.clone();
            let menu_title = item.title.to_string();
            let mut tile = AlbumTile::new(("home-resume", position), item.title.clone(), item.detail.clone())
                .mono_subtitle()
                .side(side)
                .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_shortcut(&play, cx)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| match &open {
                    ShortcutTarget::Liked => cx.emit(PageEvent::Open(Page::Liked)),
                    ShortcutTarget::Playlist(id) => cx.emit(PageEvent::Open(Page::Playlist(*id))),
                    ShortcutTarget::Track(track) => this.play_tracks(&Arc::from([(**track).clone()]), 0, cx),
                }))
                .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                    let at = event.position();
                    match &menu_target {
                        ShortcutTarget::Liked => cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                            kind: ContextMenuKind::LikedPlaylist,
                            at,
                        }))),
                        ShortcutTarget::Playlist(id) => {
                            cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                                kind: ContextMenuKind::LibraryPlaylist { id: *id, name: menu_title.clone() },
                                at,
                            })))
                        }
                        ShortcutTarget::Track(track) => cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                            track: (**track).clone(),
                            at,
                            from_playlist: None,
                        }))),
                    }
                }));
            tile = if item.mosaic.is_empty() {
                tile.cover_url(item.cover.clone())
            } else {
                tile.mosaic(item.mosaic.clone())
            };
            if let Some(progress) = item.progress {
                tile = tile.progress(progress);
            }
            if let ShortcutTarget::Track(track) = &item.target
                && let Some(state) = self.track_playing(track)
            {
                tile = tile.playing_at(state, &self.spot);
            }
            tile.into_any_element()
        });
        div()
            .w_full()
            .flex()
            .gap(dp(RESUME_GAP - 2.0 * TILE_PAD))
            .px(dp(self.frame.margin - TILE_PAD))
            .pb(dp(S7))
            .children(tiles)
            .into_any_element()
    }

    fn note(&self, which: Note, cx: &mut Context<Self>) -> AnyElement {
        let retry = || {
            Button::new("home-retry", "Riprova").secondary().on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).catalog(CatalogCmd::Retry(Resource::Home));
                },
            ))
        };
        // The core's error is already a sentence with what to do («Server non raggiungibile. Controlla la
        // connessione.»): it follows the page's own sentence.
        let reason = match &self.recent {
            Load::Failed(error) => format!(" {error}"),
            _ => " Riprova tra poco.".to_owned(),
        };
        let note = match which {
            Note::CatalogueFailed => {
                StatusNote::error(format!("Il catalogo non ha risposto.{reason}")).action(retry())
            }
            Note::RecentFailed => {
                StatusNote::error(format!("Le novità non sono arrivate.{reason}")).action(retry())
            }
            Note::RecentEmpty => StatusNote::empty("Il catalogo non ha ancora brani pubblicati."),
            Note::AlbumsFailed => StatusNote::error("Gli album non sono arrivati: riprova più tardi."),
            Note::AlbumsEmpty => StatusNote::empty("Nessun album nel catalogo: per ora solo singoli."),
            Note::AlphabeticalFailed => StatusNote::error("Il catalogo non è arrivato: riprova più tardi."),
            Note::AlphabeticalEmpty => StatusNote::empty("Nessun brano pubblicato."),
        };
        let row = note_at(note, self.frame.margin);
        if which == Note::CatalogueFailed {
            row.mt(dp(S4)).into_any_element()
        } else {
            row.into_any_element()
        }
    }

    fn shelf(&self, kind: Kind, cx: &mut Context<Self>) -> AnyElement {
        let page = self.shelf_page(kind);
        let tiles: Vec<AnyElement> =
            page.range().filter_map(|position| self.tile(kind, position, cx)).collect();
        let (paged, wheeled) = (cx.entity().downgrade(), cx.entity().downgrade());
        let mut shelf = Shelf::new(("home-shelf", kind.ix()), 0, self.kind_title(kind), page)
            .plain()
            .frame(self.frame.margin, TILE_GAP)
            .bleed(TILE_PAD)
            .tiles(tiles)
            .on_page(move |start, _, cx| {
                paged.update(cx, |this, cx| this.move_shelf(kind, start, cx)).ok();
            })
            .on_wheel(move |dx, _, cx| {
                wheeled.update(cx, |this, cx| this.wheel_shelf(kind, dx, cx)).ok();
            });
        if kind == Kind::News {
            shelf = shelf.action(
                Button::new("home-news", "Apri Novità")
                    .ghost()
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::News)))),
            );
        } else {
            shelf = shelf.on_show_all(
                "Mostra tutto",
                cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_shelf(kind, cx)),
            );
        }
        shelf.into_any_element()
    }

    /// The cover `position` of a shelf (or of its grid).
    fn tile(&self, kind: Kind, position: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = (SharedString::from(format!("home-{kind:?}")), position);
        let tile = match kind {
            Kind::Releases => {
                let release = self.library.feed.releases.get(position)?;
                let text = self.releases.get(position)?;
                let (open, play, menu_release) = (release.clone(), release.clone(), release.clone());
                let mut tile = AlbumTile::new(id, text.title.clone(), text.subtitle.clone())
                    .cover_url(text.cover.clone())
                    .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_release(&play, cx)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_release(&open, cx)))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        Self::release_menu(&menu_release, event.position(), cx);
                    }));
                if text.new {
                    tile = tile.meta("Nuovo");
                }
                match self.release_playing(release) {
                    Some(state) => tile.playing_at(state, &self.spot),
                    None => tile,
                }
            }
            Kind::News => {
                let release = self.library.feed.news.get(position)?;
                let text = self.news.get(position)?;
                let (open, play, menu_release) = (release.clone(), release.clone(), release.clone());
                let mut tile = AlbumTile::new(id, text.title.clone(), text.subtitle.clone())
                    .cover_url(text.cover.clone())
                    .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_release(&play, cx)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_release(&open, cx)))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        Self::release_menu(&menu_release, event.position(), cx);
                    }));
                // «Nuovo» is a mono word under the title, not an accent chip on the artwork.
                if text.new {
                    tile = tile.meta("Nuovo");
                }
                match self.release_playing(release) {
                    Some(state) => tile.playing_at(state, &self.spot),
                    None => tile,
                }
            }
            Kind::Artists => {
                let card = self.library.feed.artists.get(position)?;
                let artist = card.artist.id;
                let artist_name = card.artist.name.clone();
                let artist_cover = card.cover_url.clone();
                let following = self.library.followed.iter().any(|known| known.id == artist);
                AlbumTile::new(id, card.artist.name.clone(), if following { "Seguito" } else { "Artista" })
                    .round()
                    .cover_url(card.cover_url.clone().map(SharedString::from))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::Open(Page::Artist(artist)));
                    }))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                            kind: ContextMenuKind::ServerArtist {
                                id: artist,
                                name: artist_name.clone(),
                                cover_url: artist_cover.clone(),
                            },
                            at: event.position(),
                        })));
                    }))
            }
            Kind::Mixes => {
                let mix = self.mixes.get(position)?;
                let tracks = Arc::clone(&self.personal_mixes.get(position)?.tracks);
                let card = MixCard::new(id, position + 1, mix.badge, mix.title.clone(), mix.subtitle.clone())
                    .side(self.frame.grid.tile)
                    .covers(&mix.covers)
                    .swatch(mix.covers.first().and_then(|lead| self.swatches.get(lead)))
                    .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.play_tracks(&tracks, 0, cx);
                    }))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::Open(Page::Mix(position)));
                    }))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                            kind: ContextMenuKind::PersonalMix { ix: position },
                            at: event.position(),
                        })));
                    }));
                return Some(card.into_any_element());
            }
            Kind::Listened | Kind::Alphabetical => {
                let tracks = if kind == Kind::Listened { &self.listened } else { &self.alphabetical_tracks };
                let track = tracks.get(position)?;
                let list = Arc::clone(tracks);
                let menu_track = track.clone();
                let play = move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.play_tracks(&list, position, cx);
                };
                let tile = AlbumTile::new(id, track.title.clone(), track.artist.name.clone())
                    .cover_url(track.cover_url.clone().map(SharedString::from))
                    .on_play(cx.listener(play.clone()))
                    .on_click(cx.listener(play))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                            track: menu_track.clone(),
                            at: event.position(),
                            from_playlist: None,
                        })));
                    }));
                match self.track_playing(track) {
                    Some(state) => tile.playing_at(state, &self.spot),
                    None => tile,
                }
            }
            Kind::Albums => {
                let album = self.album_list.get(position)?;
                let album_id = album.id;
                let saved_album = SavedAlbum {
                    id: album.id,
                    title: album.title.clone(),
                    artist: album.artist.clone(),
                    cover_url: album.cover_url.clone(),
                };
                let tile = AlbumTile::new(id, album.title.clone(), album.artist.name.clone())
                    .cover_url(album.cover_url.clone().map(SharedString::from))
                    .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_album(album_id, cx)))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::Open(Page::Album(album_id)));
                    }))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                            kind: ContextMenuKind::ServerAlbum { album: saved_album.clone() },
                            at: event.position(),
                        })));
                    }));
                match self.album_playing(album_id) {
                    Some(state) => tile.playing_at(state, &self.spot),
                    None => tile,
                }
            }
        };
        Some(tile.side(self.frame.grid.tile).into_any_element())
    }

    /// A shelf that waits: the title and the empty covers at the real size.
    fn skeleton_shelf(&self, kind: Kind) -> AnyElement {
        let tile = self.frame.grid.tile;
        let tiles = (0..self.frame.grid.columns.max(1)).map(|_| {
            div()
                .flex()
                .flex_col()
                .gap(dp(S3))
                .child(Skeleton::new(tile, tile))
                .child(Skeleton::new(tile * 0.7, 12.0))
                .child(Skeleton::new(tile * 0.45, 10.0))
                .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .child(title_at(self.kind_title(kind), self.frame.margin))
            .child(TileGrid::row(self.frame.margin, tiles).pb(dp(S7)))
            .into_any_element()
    }

    /// A track row of a list (the chart, the feature's tracks): double click or Enter plays `tracks` from
    /// it; heart, download and more as everywhere.
    fn track_row(
        &self,
        id: (&'static str, usize),
        tracks: &Arc<[Track]>,
        text: &RowText,
        position: usize,
        cx: &mut Context<Self>,
    ) -> Option<TrackRow> {
        let track = tracks.get(position)?;
        let data = TrackData {
            index: u32::try_from(position + 1).unwrap_or(u32::MAX),
            title: text.title.clone(),
            artist: text.artist.clone(),
            album: text.album.clone(),
            duration: text.duration.clone(),
            liked: self.liked.contains(&track.id),
            download: download_state(&self.downloads, track),
            available: true,
            cover_url: text.cover_url.clone(),
        };
        let (liked, download, menu, list) = (track.clone(), track.clone(), track.clone(), Arc::clone(tracks));
        let mut row = TrackRow::new(id, data)
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if plays(event) {
                    this.play_tracks(&list, position, cx);
                }
            }))
            .on_like(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.core.read(cx).library(LibraryCmd::ToggleLike(liked.clone()));
            }))
            .on_download(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.core.read(cx).downloads(download_command(&this.downloads, &download));
            }))
            .on_more(cx.listener(move |_, event: &ClickEvent, _, cx| {
                cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                    track: menu.clone(),
                    at: event.position(),
                    from_playlist: None,
                })));
            }));
        row = with_links(row, track, cx);
        if let Some(state) = self.track_playing(track) {
            row = row.playing_at(state, &self.spot);
        }
        Some(row)
    }

    fn top_row_track(&self, position: usize, cx: &mut Context<Self>) -> Option<TrackRow> {
        let text = self.top_texts.get(position)?;
        self.track_row(("home-top", position), &self.top, text, position, cx)
    }

    /// Emits the right-click context menu for a Home `Release`.
    fn release_menu(release: &Release, at: gpui::Point<gpui::Pixels>, cx: &mut Context<HomePage>) {
        match release.opens() {
            Some(Opens::Album(id)) => cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                kind: ContextMenuKind::ServerAlbum {
                    album: SavedAlbum {
                        id,
                        title: release.title.clone(),
                        artist: release.artist.clone(),
                        cover_url: release.cover_url.clone(),
                    },
                },
                at,
            }))),
            Some(Opens::Official(playlist)) => cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                kind: ContextMenuKind::OfficialRelease { playlist },
                at,
            }))),
            Some(Opens::Track(track)) => {
                cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                    track: track.clone(),
                    at,
                    from_playlist: None,
                })));
            }
            None => {}
        }
    }

    /// *Il tuo ascolto*: time, tracks and the most played artist.
    fn listening(&self) -> Option<AnyElement> {
        let listening = self.listening.as_ref()?;
        Some(figures(
            [
                (listening.time.clone(), "ascoltati".into()),
                (listening.plays.clone(), listening.plays_label.into()),
                (listening.artist.clone(), "artista più ascoltato".into()),
            ],
            "Resta su questo computer: il catalogo non sa chi ascolta cosa.",
            self.frame.margin,
        ))
    }

    /// Prominent Moonlit editorial cards for Interactive DJ (`Page::Dj`) and «Il tuo Wrapped» (`Page::Wrapped`).
    fn spotlight(&self, cx: &mut Context<Self>) -> AnyElement {
        let dj_card = self.dj_card(cx);
        let wrapped_card = self.wrapped_card(cx);
        let container = if self.frame.inner >= SPOTLIGHT_SIDE_BY_SIDE {
            div()
                .w_full()
                .flex()
                .items_stretch()
                .gap(dp(S5))
                .child(div().flex_1().min_w_0().child(dj_card))
                .child(div().flex_1().min_w_0().child(wrapped_card))
        } else {
            div().w_full().flex().flex_col().gap(dp(S4)).child(dj_card).child(wrapped_card)
        };
        div().px(dp(self.frame.margin)).pb(dp(S7)).child(container).into_any_element()
    }

    /// The layout both promo cards share (D-042): the art on the left, and beside it the kicker, a bold title,
    /// two lines of what it is, its data in mono and the labelled action. Balanced, not Expressive: the art
    /// and the title carry it, the action is one clear pill.
    fn promo(
        &self,
        art: AnyElement,
        kicker: AnyElement,
        title: &'static str,
        body: SharedString,
        meta: SharedString,
        cta: Button,
    ) -> Div {
        let scheme = md::scheme();
        div().w_full().flex().items_center().gap(dp(S5)).child(art).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(dp(S1))
                .child(kicker)
                .child(
                    div()
                        .id_type(PAGE_TITLE)
                        .font_weight(FontWeight::BOLD)
                        .text_color(md::c(scheme.on_surface))
                        .truncate()
                        .child(title),
                )
                .child(
                    div()
                        .id_type(BODY)
                        .text_color(md::c(scheme.on_surface_variant))
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(body),
                )
                .child(
                    div()
                        .id_type(METADATA)
                        .text_color(md::c(scheme.on_surface_variant))
                        .truncate()
                        .child(meta),
                )
                .child(div().pt(dp(S3)).flex().child(cta)),
        )
    }

    fn dj_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let active = self.dj.is_active();
        let kicker = if active {
            live_kicker("DJ IN ONDA", true).into_any_element()
        } else {
            div()
                .id_type(METADATA)
                .text_color(md::c(scheme.primary))
                .child("RADIO AI INTERATTIVA")
                .into_any_element()
        };
        let body: SharedString = match self.dj.caption.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(caption) => caption.to_owned().into(),
            None => "Il tuo host musicale personale: commenti dal vivo e cambi di vibe.".into(),
        };
        let meta: SharedString = if active {
            format!(
                "VIBE {} · SET #{}",
                self.dj.effective_vibe.label().to_uppercase(),
                self.dj.set_number.max(1)
            )
        } else {
            "SCEGLI VIBE E VOCE PER INIZIARE UN SET".to_owned()
        }
        .into();
        // No artwork of its own: a block in the primary container with the Lucide radio mark, large.
        let art = div()
            .flex_none()
            .size(dp(PROMO_ART))
            .rounded(r(identity::shape::TILE))
            .bg(md::c(scheme.primary_container))
            .flex()
            .items_center()
            .justify_center()
            .child(
                crate::md::icons::Icon::new(crate::md::icons::SENSORS, md::c(scheme.on_primary_container))
                    .size(56.0),
            )
            .into_any_element();
        let cta_label = if active { "Apri DJ" } else { "Avvia DJ" };
        let cta = Button::new("home-dj-start", cta_label)
            .primary()
            .large()
            .icon(if active { sprite::ICON_RADIO } else { sprite::ICON_PLAY })
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if !active {
                    this.core.read(cx).send(Command::Dj(DjCmd::Start));
                }
                cx.emit(PageEvent::Open(Page::Dj));
            }));
        Card::new()
            .soft()
            .field(scheme.surface_container_high)
            .interactive("home-dj-card")
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Dj))))
            .child(self.promo(art, kicker, "DJ interattivo", body, meta, cta))
            .into_any_element()
    }

    fn wrapped_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let top_cover = self
            .wrapped
            .top_artists
            .first()
            .and_then(|a| a.cover_url.clone())
            .or_else(|| self.wrapped.top_tracks.first().and_then(|t| t.track.cover_url.clone()));
        // The card takes the colour of the top artist's picture: it is a listening surface of its own, and the
        // colour is the artwork's (D-042).
        let swatch = top_cover.as_deref().and_then(|url| self.swatches.get(url));
        let art = match top_cover {
            Some(url) => Cover::new(PROMO_ART)
                .url(Some(SharedString::from(url)))
                .radius(identity::shape::TILE)
                .into_any_element(),
            None => div()
                .flex_none()
                .size(dp(PROMO_ART))
                .rounded(r(identity::shape::TILE))
                .bg(md::c(scheme.tertiary_container))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    crate::md::icons::Icon::new(
                        crate::md::icons::INSIGHTS,
                        md::c(scheme.on_tertiary_container),
                    )
                    .size(56.0),
                )
                .into_any_element(),
        };
        let body: SharedString = if self.wrapped.is_empty() {
            "Ascolta i tuoi brani preferiti per sbloccare le statistiche e il poster dell'anno.".into()
        } else {
            let mins = format::total(self.wrapped.total_minutes.saturating_mul(60_000));
            let plays = if self.wrapped.total_plays == 1 {
                "1 ascolto".to_owned()
            } else {
                format!("{} ascolti", self.wrapped.total_plays)
            };
            format!("{mins} · {plays} · Aura: {}", self.wrapped.aura.label()).into()
        };
        let meta: SharedString = match self.wrapped.top_artists.first() {
            Some(artist) => format!("ARTISTA N.1 · {}", artist.name.to_uppercase()).into(),
            None => format!("RIEPILOGO MUSICALE {}", self.wrapped.year).into(),
        };
        let kicker_colour = swatch.map_or(md::c(scheme.tertiary), |swatch| md::c(swatch.bright));
        let kicker = div()
            .id_type(METADATA)
            .text_color(kicker_colour)
            .child(format!("PSYTIFY WRAPPED {}", self.wrapped.year))
            .into_any_element();
        let cta = Button::new("home-wrapped-open", "Scopri il tuo anno")
            .primary()
            .large()
            .icon(sprite::ICON_SPARKLE)
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Wrapped))));
        Card::new()
            .soft()
            .field(swatch.map_or(scheme.surface_container_high, |swatch| swatch.field))
            .interactive("home-wrapped-card")
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Wrapped))))
            .child(self.promo(art, kicker, "Il tuo Wrapped", body, meta, cta))
            .into_any_element()
    }
}

/// The art of a promo card.
const PROMO_ART: f32 = 128.0;
/// From this content width the two promo cards sit side by side (each keeps room for its text beside the art);
/// under it they stack.
const SPOTLIGHT_SIDE_BY_SIDE: f32 = 1000.0;

/// The section of each row, for the staggered enter: the hero, a heading, a shelf, a skeleton shelf
/// and a note at the top each start one (0 is the top row).
fn sections(rows: &[Row]) -> Vec<usize> {
    let mut section = 0;
    rows.iter()
        .enumerate()
        .map(|(ix, row)| {
            let starts = match row {
                Row::Feature | Row::Spotlight | Row::Heading(_) | Row::Shelf(_) | Row::SkeletonShelf(_) => {
                    true
                }
                Row::Note(_) => ix == 0,
                _ => false,
            };
            if starts {
                section += 1;
            }
            section
        })
        .collect()
}

impl Render for HomePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The spots are marked again in this frame's paint, if what plays is visible.
        self.spot.clear();
        // The layout comes from the real width, read at every draw: if it changes, the rows follow on the next
        // frame (one frame).
        let now = Instant::now();
        if self.enter.is_some_and(|enter| !enter.running(now)) {
            self.enter = None;
        }
        motion::keep_running(window, self.enter.is_some());
        let zoom = crate::theme::zoom();
        if (zoom - self.zoom).abs() > f32::EPSILON {
            self.zoom = zoom;
            self.list.remeasure();
        }
        let entity = cx.entity().downgrade();
        let current = self.frame;
        let measure = canvas(
            move |bounds, window, cx| {
                let frame = Frame::of(to_dp(bounds.size.width), to_dp(window.viewport_size().width));
                if frame != current {
                    cx.defer(move |cx| {
                        entity.update(cx, |this, cx| this.set_frame(frame, cx)).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        // Open on the background (D-017): no plane of its own, so the light the shell draws behind the stage
        // reaches faintly into the Home.
        div().relative().size_full().child(measure).child(
            list(
                self.list.clone(),
                cx.processor(|this: &mut Self, ix: usize, window, cx| this.item(ix, window, cx)),
            )
            .size_full(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> Shape {
        Shape {
            recent: Status::Ready,
            albums: Status::Ready,
            alphabetical: Status::Ready,
            columns: 4,
            ..Shape::default()
        }
    }

    #[test]
    fn the_sections_follow_the_moonlit_order() {
        let rows = plan(Shape {
            feature: true,
            shortcuts: 3,
            releases: 6,
            news: 1,
            artists: 2,
            mixes: 1,
            top: 2,
            listened: 1,
            album_count: 3,
            listening: true,
            alphabetical_count: 2,
            ..ready()
        });
        assert_eq!(
            rows,
            vec![
                Row::Feature,
                Row::Heading(Head::Resume),
                Row::Resume,
                Row::Shelf(Kind::Mixes),
                Row::Spotlight,
                Row::Shelf(Kind::Releases),
                Row::Shelf(Kind::News),
                Row::Shelf(Kind::Artists),
                Row::Heading(Head::Top),
                Row::Top(0),
                Row::Top(1),
                Row::Shelf(Kind::Listened),
                Row::Shelf(Kind::Albums),
                Row::Heading(Head::Listening),
                Row::Listening,
                Row::Shelf(Kind::Alphabetical),
            ]
        );
    }

    #[test]
    fn while_the_home_loads_there_are_skeletons_and_local_sections() {
        let rows = plan(Shape { top: 1, listened: 2, columns: 4, ..Shape::default() });
        assert!(!rows.contains(&Row::Feature));
        assert!(rows.contains(&Row::SkeletonShelf(Kind::Releases)));
        assert!(rows.contains(&Row::SkeletonShelf(Kind::Albums)));
        assert!(rows.contains(&Row::SkeletonShelf(Kind::Alphabetical)));
        assert!(rows.contains(&Row::Shelf(Kind::Listened)), "what is on this computer shows at once");
        assert!(rows.contains(&Row::Top(0)));
    }

    #[test]
    fn failures_and_empty_sections_say_so() {
        let rows = plan(Shape {
            recent: Status::Failed,
            albums: Status::Failed,
            alphabetical: Status::Ready,
            columns: 4,
            ..Shape::default()
        });
        assert!(rows.contains(&Row::Note(Note::RecentFailed)));
        assert!(rows.contains(&Row::Note(Note::AlbumsFailed)));
        assert!(rows.contains(&Row::Note(Note::AlphabeticalEmpty)));
        assert!(!rows.contains(&Row::Note(Note::CatalogueFailed)));
        let rows = plan(ready());
        assert!(rows.contains(&Row::Note(Note::RecentEmpty)));
        assert!(rows.contains(&Row::Note(Note::AlbumsEmpty)));
    }

    #[test]
    fn one_cause_for_the_whole_catalogue_is_said_once_at_the_top() {
        let rows = plan(Shape {
            recent: Status::Failed,
            albums: Status::Failed,
            alphabetical: Status::Failed,
            catalogue_failed: true,
            shortcuts: 2,
            top: 1,
            columns: 4,
            ..Shape::default()
        });
        assert_eq!(rows.first(), Some(&Row::Note(Note::CatalogueFailed)));
        let notes = rows.iter().filter(|row| matches!(row, Row::Note(_))).count();
        assert_eq!(notes, 1);
        assert!(rows.contains(&Row::Resume) && rows.contains(&Row::Top(0)), "local sections stay");
        let err: Load<()> = Load::Failed(psytify_core::error::AppError::Network);
        let other: Load<()> = Load::Failed(psytify_core::error::AppError::Timeout);
        assert!(one_failure(&err, &err, &err));
        assert!(!one_failure(&err, &other, &err));
        assert!(!one_failure(&err, &Load::<()>::Loading, &err));
    }

    #[test]
    fn an_open_shelf_becomes_rows_of_whole_tiles() {
        let mut open = [false; Kind::COUNT];
        open[Kind::Albums.ix()] = true;
        let rows = plan(Shape { album_count: 9, open, ..ready() });
        let grid: Vec<Row> = rows.iter().copied().filter(|row| matches!(row, Row::Grid(..))).collect();
        assert_eq!(
            grid,
            vec![Row::Grid(Kind::Albums, 0), Row::Grid(Kind::Albums, 4), Row::Grid(Kind::Albums, 8)]
        );
        assert!(rows.contains(&Row::Heading(Head::Kind(Kind::Albums))));
        // If the covers fit in one row, open or not it is a shelf.
        let rows = plan(Shape { album_count: 3, open, ..ready() });
        assert!(rows.contains(&Row::Shelf(Kind::Albums)));
    }

    #[test]
    fn resume_is_one_row_of_two_to_four_tiles() {
        let rows = plan(Shape { shortcuts: 5, ..ready() });
        assert_eq!(rows.iter().filter(|row| **row == Row::Resume).count(), 1);
        assert_eq!(resume_count(700.0, 6), 4);
        assert_eq!(resume_count(380.0, 6), 2);
        assert_eq!(resume_count(1400.0, 6), 4);
        assert_eq!(resume_count(1400.0, 3), 3);
        assert_eq!(resume_count(700.0, 0), 0);
        let side = resume_side(700.0, 4);
        assert!((side * 4.0 + 3.0 * RESUME_GAP - 700.0).abs() < 0.01);
        assert!((resume_side(2000.0, 4) - RESUME_MAX).abs() < f32::EPSILON);
    }

    #[test]
    fn resume_meta_counts_what_was_heard() {
        let mut first = psytify_core::api::models::fixtures::track(1);
        let second = psytify_core::api::models::fixtures::track(2);
        first.id = Uuid::from_u128(1);
        let played: HashSet<Uuid> = [first.id].into_iter().collect();
        assert_eq!(heard(&[first.clone(), second], &played), Some((1, 2)));
        assert_eq!(heard(&[], &played), None);
        assert_eq!(set_meta("PLAYLIST", Some((4, 11)), 11), "PLAYLIST · 4 di 11");
        assert_eq!(set_meta("PLAYLIST", Some((0, 11)), 11), format!("PLAYLIST · {}", format::tracks(11)));
    }

    #[test]
    fn each_section_enters_on_its_own_step() {
        let rows = [
            Row::Feature,
            Row::Heading(Head::Resume),
            Row::Resume,
            Row::Shelf(Kind::News),
            Row::Heading(Head::Listening),
            Row::Listening,
        ];
        assert_eq!(sections(&rows), vec![1, 2, 2, 3, 4, 4]);
    }

    #[test]
    fn the_hero_title_is_large_only_when_wide_and_steps_down_when_long() {
        use crate::md::moonlit::{HERO_TITLE, title_lines};
        let (side, split) = feature_cover(1000.0);
        assert_eq!(feature_title_size(1000.0, side, split, "Mizu").0, HERO_TITLE);
        let long = "Yoru no Naviglio (Notte Lunga)";
        let (size, _) = feature_title_size(696.0, feature_cover(696.0).0, true, long);
        assert!(size < HERO_TITLE, "{size}");
        assert!(title_lines(long, size, 696.0 - feature_cover(696.0).0 - FEATURE_INDENT) <= 2);
        let (side, split) = feature_cover(560.0);
        assert_eq!(feature_title_size(560.0, side, split, "Mizu").0, DISPLAY.max_size, "narrow: at most 40");
    }

    #[test]
    fn the_feature_cover_takes_two_fifths_up_to_its_cap_and_stacks_when_narrow() {
        let (side, split) = feature_cover(1093.0);
        assert!(split && (side - FEATURE_COVER_MAX).abs() < f32::EPSILON);
        let (side, split) = feature_cover(640.0);
        assert!(split && (220.0..FEATURE_COVER_MAX).contains(&side));
        assert_eq!(feature_cover(500.0), (200.0, false));
    }

    #[test]
    fn texts_for_the_top_row_and_the_time_listened() {
        assert_eq!(masthead_meta(true, 8, 2), "08 uscite · 02 da ascoltare");
        assert_eq!(masthead_meta(true, 1, 0), "01 uscita");
        assert_eq!(masthead_meta(false, 8, 2), "");
        assert_eq!(listened_label(35 * 60_000), "35 min");
        assert_eq!(listened_label(3 * 3_600_000 + 1_440_000), "3.4 h");
    }
}
