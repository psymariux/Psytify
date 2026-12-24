//! The Home (Balanced; the Moonlit direction of D-017): airy, organic, open on the background. No boxes, no
//! hairlines, no numbered headings: plain section titles and space.
//!
//! 1. The head (D-055): the feed's feature (`Feed::feature`), the new release that matters most to the listener
//!    or, when nothing is new, the release chosen for them under a neutral kicker, in the cover head every
//!    collection has. Its side follows the height too, so that *Riprendi* is always in view. The greeting sits in
//!    its corner; without a feature the greeting is the head.
//! 2. *Riprendi*: liked tracks, the first playlists and the last listens as one row of tiles.
//! 3. *Creati per te*: the personal mixes (`MixCard`: the name over a whole cover).
//! 4. The DJ and, in its season, Wrapped.
//! 5. The shelves below the fold: *Uscite recenti*, news of your artists, the artists, your most played
//!    (rows), recent listens, the catalogue's albums, *Il tuo ascolto* (three figures) and *Dalla A alla Z*.
//!
//! When the three catalogue loads fail for the same reason, one error block under the head says it once.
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
    AnyElement, ClickEvent, Context, Div, Entity, EventEmitter, FontWeight, IntoElement, ListState,
    ParentElement, Render, SharedString, Styled, Subscription, Window, canvas, div, list,
};
use psytify_core::api::{AlbumSummary, Track};
use psytify_core::catalog::Load;
use psytify_core::command::{CatalogCmd, Command, DjCmd, ExternalCmd, LibraryCmd, PlaybackCmd, Resource};
use psytify_core::config::taste::{self, SavedAlbum};
use psytify_core::feed::{Opens, Release};
use psytify_core::mixes::PersonalMix;
use psytify_core::snapshot::{CatalogView, DjView, DownloadsView, LibraryView, PlaybackView, WrappedReport};
use psytify_design::identity;
use psytify_design::identity::space::{S1, S3, S4, S5, S6, S7};
use psytify_design::identity::typography::{BODY, METADATA, PAGE_TITLE, SECTION_TITLE};
use psytify_design::sprite;
use psytify_design::tokens::size::TILE_GAP;
use uuid::Uuid;

use self::parts::figures;
use super::mixes_page::mix_covers;
use super::page_list::{new_list, remeasure_header, set_rows};
use super::track_list::{RowText, download_command, download_state, now_playing, plays, with_links};
use super::track_menu::TrackMenu;
use super::{ContextMenu, ContextMenuKind, Page, PageEvent};
use crate::components::button::Button;
use crate::components::card::Card;
use crate::components::frame::{Frame, TileGrid};
use crate::components::indicators::{PlayState, Skeleton};
use crate::components::mix_card::MixCard;
use crate::components::page_header::{HeaderArt, PageHeader, hero_button};
use crate::components::playing_spot::PlayingSpot;
use crate::components::poster::{Cast, Poster, PosterChip};
use crate::components::quick_tile::{QUICK_ART, QuickTile};
use crate::components::section::{Note as StatusNote, note_at, title_at};
use crate::components::shelf::{Shelf, ShelfPage, Wheel};
use crate::components::tile::{AlbumTile, Cover, TILE_PAD};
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
/// The head's cover leaves this much of the page's height to what follows it, within these sides and this share
/// of the page's width.
const HEAD_BELOW: f32 = 352.0;
const HEAD_MIN: f32 = 240.0;
const HEAD_MAX: f32 = 400.0;
const HEAD_SHARE: f32 = 0.42;
/// The head's cover from which the greeting has room over the text.
const GREETING_FROM: f32 = 300.0;
/// The gap between the *Riprendi* tiles, the page widths for two and for three of them, and the tile that has
/// room for a groove.
const RESUME_GAP: f32 = 12.0;
const RESUME_TWO_FROM: f32 = 480.0;
const RESUME_THREE_FROM: f32 = 880.0;
const RESUME_GROOVE_FROM: f32 = 300.0;
/// The mixes' own columns: the narrowest cover, and the gap.
const MIX_MIN: f32 = 160.0;
const MIX_GAP: f32 = 16.0;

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
    Top,
    Listening,
    /// The shelf open as a grid, or loading, failed, empty.
    Kind(Kind),
}

/// A status row under a header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    /// The three catalogue loads failed for the same reason: said once, under the head.
    CatalogueFailed,
    RecentFailed,
    RecentEmpty,
    AlbumsFailed,
    AlbumsEmpty,
    AlphabeticalFailed,
    AlphabeticalEmpty,
}

/// A row after the head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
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
    /// The mixes have their own columns.
    mix_columns: usize,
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
    // What one was listening to comes straight under the head (D-050): the day's quickest click.
    if shape.shortcuts > 0 {
        rows.push(Row::Resume);
    }
    let shelf = |rows: &mut Vec<Row>, kind: Kind| {
        let count = shape.count(kind);
        let columns = if kind == Kind::Mixes { shape.mix_columns } else { shape.columns }.max(1);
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

/// The Home's greeting at a local hour. Pure.
fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=12 => "Buongiorno",
        13..=17 => "Buon pomeriggio",
        18..=22 => "Buonasera",
        _ => "Buonanotte",
    }
}

/// The side of the head's cover on a page `w` by `h` dp: what the height leaves after *Riprendi* and the first
/// mixes, never more than `HEAD_SHARE` of the width. Pure.
fn head_side(w: f32, h: f32) -> f32 {
    (h - HEAD_BELOW).clamp(HEAD_MIN, HEAD_MAX).min(HEAD_SHARE * w)
}

/// The tiles of *Riprendi* across a page `w` dp wide: one row, three at the most. Pure.
fn resume_columns(w: f32) -> usize {
    match w {
        w if w >= RESUME_THREE_FROM => 3,
        w if w >= RESUME_TWO_FROM => 2,
        _ => 1,
    }
}

/// The mixes' columns across `inner` dp and the side of their covers. Pure.
fn mix_grid(inner: f32) -> (usize, f32) {
    // A small positive count: the truncation is intended.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let columns = (((inner + MIX_GAP) / (MIX_MIN + MIX_GAP)).floor().max(1.0)) as usize;
    let gaps = MIX_GAP * columns.saturating_sub(1) as f32;
    (columns, ((inner - gaps) / columns as f32).max(0.0))
}

/// How much of a set was heard: the tracks with a play over all of them, `None` for an empty set. Pure.
fn heard(tracks: &[Track], played: &HashSet<Uuid>) -> Option<(usize, usize)> {
    (!tracks.is_empty())
        .then(|| (tracks.iter().filter(|track| played.contains(&track.id)).count(), tracks.len()))
}

/// The meta of a set in *Riprendi*: «Playlist · 4 di 11» once some of it was heard, else the count.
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
    title: SharedString,
    /// The meta line.
    detail: SharedString,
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
            Some(date) => format!("Nuova uscita · {}", date.dotted()),
            // Not new (nothing passed the gate): the release chosen for the listener, never called new.
            None => "Scelto per te".to_owned(),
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
            meta: meta.into(),
            cover: release.cover_url.clone().map(SharedString::from),
        }
    }
}

/// A mix, ready: its pictures, the name and who is in it.
struct MixText {
    covers: Vec<SharedString>,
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
    feature: Option<Feature>,
    shortcuts: Vec<ShortcutItem>,
    releases: Vec<ReleaseText>,
    news: Vec<ReleaseText>,
    mixes: Vec<MixText>,
    /// The colour of the Wrapped card's picture (D-042).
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
    /// The page's height, in dp: the head's cover follows it.
    height: f32,
    /// The zoom of the last draw: a new one makes the list measure its rows again.
    zoom: f32,
    rows: Vec<Row>,
    /// The section of each row (for the staggered enter): 0 is the head.
    sections: Vec<usize>,
    /// The page enter in progress, if any.
    enter: Option<Enter>,
    list: ListState,
    /// The equaliser spots of the playing track: `Shell` paints them (BACKLOG 23).
    spot: PlayingSpot,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for HomePage {}

/// Puts `new` in the place of `old`, unless it is only the wait for a fresher answer; `true` if it did. Pure.
fn replace_section<T: ?Sized>(old: &mut Load<Arc<T>>, new: &Load<Arc<T>>) -> bool {
    let waiting = matches!(new, Load::Idle | Load::Loading) && matches!(old, Load::Ready(_));
    if waiting || same(new, old) {
        return false;
    }
    *old = new.clone();
    true
}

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
            height: 0.0,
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
                || !prev.excluded_taste_tracks.same(&next.excluded_taste_tracks)
                || !prev.excluded_taste_playlists.same(&next.excluded_taste_playlists)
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

    /// Asks for the colour of the Wrapped card's picture.
    fn follow_colours(&mut self, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let lead = self
            .wrapped
            .top_artists
            .first()
            .and_then(|artist| artist.cover_url.clone())
            .or_else(|| self.wrapped.top_tracks.first().and_then(|t| t.track.cover_url.clone()));
        if let Some(url) = lead {
            self.swatches.follow(&url, &core, |this: &mut Self| &mut this.swatches, cx);
        }
    }

    /// Takes the three sections of the Home from the catalogue; `true` if one has changed. A section asked again (a
    /// play may bring new songs into the catalogue) stays on the page until its answer: only the first load is a skeleton.
    fn take(&mut self, catalog: &CatalogView) -> bool {
        let home = &catalog.home;
        let mut changed = replace_section(&mut self.recent, &home.recent);
        changed |= replace_section(&mut self.alphabetical, &home.alphabetical);
        changed |= replace_section(&mut self.albums, &home.albums);
        changed
    }

    /// Rebuilds the texts and rows: when the data, the columns or a shelf opens, they change.
    fn rebuild(&mut self) {
        let library = Arc::clone(&self.library);
        let feed = Arc::clone(&library.feed);
        let ready = matches!(self.recent, Load::Ready(_));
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
        let excluded = library.excluded_taste_ids();
        let plays = taste::total_plays_excluding(&library.stats, &excluded);
        let has_active_stats = plays > 0;
        self.listening = (has_active_stats || library.listened_ms > 0).then(|| Listening {
            time: listened_label(library.listened_ms).into(),
            plays: plays.to_string().into(),
            plays_label: if plays == 1 { "brano riprodotto" } else { "brani riprodotti" },
            artist: taste::top_artists_excluding(&library.stats, &excluded)
                .first()
                .map_or_else(|| "—".to_owned(), |a| a.artist.name.clone())
                .into(),
        });
        let mut open = [false; Kind::COUNT];
        for (ix, state) in self.shelves.iter().enumerate() {
            open[ix] = state.open;
        }
        let releases = if Status::of(&self.recent) == Status::Ready { self.releases.len() } else { 0 };
        self.rows = plan(Shape {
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
            mix_columns: mix_grid(self.frame.inner).0,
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
        let mut items = Vec::new();
        if !library.liked.is_empty() {
            let heard = heard(&library.liked, &played);
            items.push(ShortcutItem {
                cover: None,
                title: "Brani che ti piacciono".into(),
                detail: set_meta("Playlist", heard, library.liked.len()).into(),
                target: ShortcutTarget::Liked,
            });
        }
        for playlist in library.playlists.iter().take(SHORTCUT_PLAYLISTS) {
            let heard = heard(&playlist.tracks, &played);
            items.push(ShortcutItem {
                cover: playlist.art_url().map(SharedString::from),
                title: playlist.name.clone().into(),
                detail: set_meta("Playlist", heard, playlist.tracks.len()).into(),
                target: ShortcutTarget::Playlist(playlist.id),
            });
        }
        for track in library.recent.iter() {
            if items.len() >= SHORTCUTS {
                break;
            }
            items.push(ShortcutItem {
                cover: track.cover_url.clone().map(SharedString::from),
                title: track.title.clone().into(),
                detail: format!("Brano · {}", track.artist.name).into(),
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
        ShelfPage::new(self.shelves[kind.ix()].start, self.grid_of(kind).0, self.kind_count(kind))
    }

    /// The columns of a shelf and the side of its covers.
    fn grid_of(&self, kind: Kind) -> (usize, f32) {
        match kind {
            Kind::Mixes => mix_grid(self.frame.inner),
            _ => (self.frame.grid.columns, self.frame.grid.tile),
        }
    }

    /// The gap between the covers of a shelf.
    fn gap_of(kind: Kind) -> f32 {
        if kind == Kind::Mixes { MIX_GAP } else { TILE_GAP }
    }

    /// The page's width, in dp.
    fn width(&self) -> f32 {
        self.frame.inner + 2.0 * self.frame.margin
    }

    /// The page's size changed: new column counts rebuild the rows, a new tile size only redraws.
    fn set_frame(&mut self, frame: Frame, height: f32, cx: &mut Context<Self>) {
        if frame == self.frame && (height - self.height).abs() < 0.5 {
            return;
        }
        let rebuild = frame.columns() != self.frame.columns()
            || mix_grid(frame.inner).0 != mix_grid(self.frame.inner).0;
        self.frame = frame;
        self.height = height;
        if rebuild {
            for state in &mut self.shelves {
                state.wheel.reset();
            }
            self.rebuild();
        } else {
            // The head's height follows the page's size: the list measures it again.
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
        let steps = self.shelves[kind.ix()].wheel.step(dx, self.grid_of(kind).1 + Self::gap_of(kind));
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
            None => Some(self.head(cx)),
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

    /// The head: the feature in the cover head, or the greeting alone when there is none.
    fn head(&self, cx: &mut Context<Self>) -> AnyElement {
        let side = head_side(self.width(), self.height);
        if let Some(header) = self.feature(side, cx) {
            return header.into_any_element();
        }
        if matches!(self.recent, Load::Idle | Load::Loading) {
            return PageHeader::loading_cover_head_at(side, self.frame.margin).into_any_element();
        }
        div()
            .w_full()
            .px(dp(self.frame.margin))
            .pt(dp(S6))
            .pb(dp(S4))
            .id_type(PAGE_TITLE)
            .font_weight(FontWeight::BOLD)
            .text_color(md::c(md::scheme().on_surface))
            .truncate()
            .child(greeting(psytify_core::config::taste::local_hour()))
            .into_any_element()
    }

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match *self.rows.get(ix)? {
            Row::Spotlight => self.spotlight(cx),
            Row::Heading(head) => self.heading(head, cx),
            Row::Resume => self.resume(cx),
            Row::Note(which) => self.note(which, cx),
            Row::Shelf(kind) => self.shelf(kind, cx),
            Row::SkeletonShelf(kind) => self.skeleton_shelf(kind),
            Row::Grid(kind, start) => {
                let end = (start + self.grid_of(kind).0.max(1)).min(self.kind_count(kind));
                // The covers on the margin and the grid's gap: the tiles keep `TILE_PAD` around them.
                div()
                    .w_full()
                    .flex()
                    .gap(dp(Self::gap_of(kind) - 2.0 * TILE_PAD))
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

    /// The feed's feature in the cover head (D-055): the kicker, the title, the artist, the meta and its actions.
    /// A click on the cover opens it.
    fn feature(&self, side: f32, cx: &mut Context<Self>) -> Option<PageHeader> {
        let feature = self.feature.as_ref()?;
        let release = &feature.release;
        let playing = self.release_playing(release);
        let (artist, official_artist) = (release.artist.id, release.official_artist());
        let (play, open) = (release.clone(), release.clone());
        let mut header = PageHeader::new(
            HeaderArt::Cover(feature.cover.clone()),
            feature.kicker.clone(),
            feature.title.clone(),
        )
        .cover_head()
        .side(side)
        .room(self.frame.inner)
        .margin(self.frame.margin)
        .meta(feature.meta.clone())
        .playing(is_on(playing))
        .art_click(
            "home-feature-cover",
            cx.listener(move |this, _: &ClickEvent, _, cx| this.open_release(&open, cx)),
        )
        .link(
            "home-feature-artist",
            feature.artist.clone(),
            cx.listener(move |this, _: &ClickEvent, _, cx| match official_artist {
                // An artist of the official catalogue: the server brings them in and the page opens.
                Some(id) => this.core.read(cx).catalog(CatalogCmd::OpenMetaArtist(id)),
                None => cx.emit(PageEvent::Open(Page::Artist(artist))),
            }),
        )
        .play(
            "home-feature-play",
            cx.listener(move |this, _: &ClickEvent, _, cx| this.play_release(&play, cx)),
        );
        if side >= GREETING_FROM {
            header = header.over(
                div()
                    .id_type(SECTION_TITLE)
                    .text_size(dp(18.0))
                    .line_height(dp(24.0))
                    .text_color(md::c(md::scheme().on_surface))
                    .truncate()
                    .child(greeting(psytify_core::config::taste::local_hour())),
            );
        }
        if release.is_album {
            let saved = self.library.saved_albums.iter().any(|album| album.id == release.id);
            let album = SavedAlbum {
                id: release.id,
                title: release.title.clone(),
                artist: release.artist.clone(),
                cover_url: release.cover_url.clone(),
            };
            let id = release.id;
            header = header
                .action(
                    hero_button("home-feature-save", sprite::ICON_HEART)
                        .icon_on(sprite::ICON_HEART_FILL)
                        .selected(saved)
                        .on_style(crate::components::icon_button::OnStyle::Active)
                        .tooltip(if saved { "Togli dalla libreria" } else { "Salva nella libreria" }, None)
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::ToggleSaveAlbum(Box::new(album.clone())));
                        })),
                )
                .action(
                    hero_button("home-feature-open", sprite::ICON_CHEVRON_RIGHT)
                        .tooltip("Apri album", None)
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::Open(Page::Album(id)))
                        })),
                );
        } else if let Some(Opens::Official(playlist)) = release.opens() {
            header = header.action(
                hero_button("home-feature-open", sprite::ICON_CHEVRON_RIGHT)
                    .tooltip("Apri album", None)
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::OpenSource(Box::new(playlist.clone())));
                    })),
            );
        } else if let Some(track) = release.tracks.first() {
            let liked = self.liked.contains(&track.id);
            let (like, menu) = (track.clone(), track.clone());
            header = header
                .action(
                    hero_button("home-feature-like", sprite::ICON_HEART)
                        .icon_on(sprite::ICON_HEART_FILL)
                        .selected(liked)
                        .on_style(crate::components::icon_button::OnStyle::Active)
                        .tooltip(if liked { "Togli dai preferiti" } else { "Mi piace" }, None)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.core.read(cx).library(LibraryCmd::ToggleLike(like.clone()));
                        })),
                )
                .action(hero_button("home-feature-more", sprite::ICON_MORE).tooltip("Altro", None).on_click(
                    cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                            track: menu.clone(),
                            at: event.position(),
                            from_playlist: None,
                        })));
                    }),
                ));
        }
        Some(header)
    }

    fn head_title(&self, head: Head) -> SharedString {
        match head {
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
                if self.shelves[kind.ix()].open && self.kind_count(kind) > self.grid_of(kind).0 =>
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

    /// *Riprendi*: one row of tiles, a song already heard with its groove. A click opens the set or plays the
    /// track; Enter plays.
    fn resume(&self, cx: &mut Context<Self>) -> AnyElement {
        let columns = resume_columns(self.width());
        let tile = (self.frame.inner - RESUME_GAP * (columns - 1) as f32) / columns as f32;
        let tiles: Vec<AnyElement> = self
            .shortcuts
            .iter()
            .take(columns)
            .enumerate()
            .map(|(position, item)| {
                let (open, play) = (item.target.clone(), item.target.clone());
                let menu_target = item.target.clone();
                let menu_title = item.title.to_string();
                let liked = matches!(item.target, ShortcutTarget::Liked);
                let art = if liked {
                    div()
                        .flex_none()
                        .size(dp(QUICK_ART))
                        .rounded_l(dp(identity::shape::TILE))
                        .bg(md::c(md::scheme().primary))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            crate::md::icons::Icon::new(
                                crate::md::icons::FAVORITE,
                                md::c(md::scheme().on_primary),
                            )
                            .size(28.0),
                        )
                        .into_any_element()
                } else {
                    Cover::new(QUICK_ART)
                        .url(item.cover.clone())
                        .corners([identity::shape::TILE, 0.0, 0.0, identity::shape::TILE])
                        .into_any_element()
                };
                let groove = match &item.target {
                    ShortcutTarget::Track(track) if tile >= RESUME_GROOVE_FROM => Some(track.id),
                    _ => None,
                };
                let playing = match &item.target {
                    ShortcutTarget::Track(track) => is_on(self.track_playing(track)),
                    _ => false,
                };
                QuickTile::new(
                    ("home-resume", position),
                    art,
                    item.title.clone(),
                    item.detail.clone(),
                    cx.listener(move |this, _: &ClickEvent, _, cx| match &open {
                        ShortcutTarget::Liked => cx.emit(PageEvent::Open(Page::Liked)),
                        ShortcutTarget::Playlist(id) => cx.emit(PageEvent::Open(Page::Playlist(*id))),
                        ShortcutTarget::Track(track) => {
                            this.play_tracks(&Arc::from([(**track).clone()]), 0, cx)
                        }
                    }),
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.play_shortcut(&play, cx)),
                )
                .groove(groove)
                .playing(playing)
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
                }))
                .into_any_element()
            })
            .collect();
        let blanks = columns - tiles.len();
        div()
            .w_full()
            .flex()
            .gap(dp(RESUME_GAP))
            .px(dp(self.frame.margin))
            .pb(dp(S1))
            .children(tiles)
            .children((0..blanks).map(|_| div().flex_1()))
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
            // Padding, not a margin: the list measures a row without its margins, and the cards would touch it.
            div().w_full().flex_none().pt(dp(S4)).pb(dp(S5)).child(row).into_any_element()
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
            .frame(self.frame.margin, Self::gap_of(kind))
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
                let card = MixCard::new(id, mix.title.clone(), mix.subtitle.clone())
                    .side(self.grid_of(kind).1)
                    .covers(&mix.covers)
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
        let dj_card = self.dj_card(self.frame.inner, cx);
        let mut column = div().w_full().flex().flex_col().gap(dp(S4)).child(dj_card);
        // The Wrapped's card is there only in its season (28 November to 15 January).
        if psytify_core::wrapped::wrapped_available() {
            column = column.child(self.wrapped_card(cx));
        }
        div().px(dp(self.frame.margin)).pb(dp(S7)).child(column).into_any_element()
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
                        .child(title),
                )
                .child(div().id_type(BODY).text_color(md::alpha(scheme.on_surface, 0.82)).child(body))
                .child(div().id_type(METADATA).text_color(md::alpha(scheme.on_surface, 0.78)).child(meta))
                .child(div().pt(dp(S3)).flex().child(cta)),
        )
    }

    /// The DJ's poster (D-050): what it does, the button, and three things to ask it for in one click.
    fn dj_card(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let active = self.dj.is_active();
        let speaking = self.dj.phase == psytify_core::snapshot::DjPhase::Speaking;
        let caption = self.dj.caption.as_deref().filter(|text| active && !text.trim().is_empty());
        let (title, body): (&'static str, SharedString) = if active {
            (
                "Il DJ è in onda",
                caption.map_or_else(
                    || "Il set va avanti da solo: aprilo per cambiarlo.".into(),
                    |text| text.to_owned().into(),
                ),
            )
        } else {
            ("Metti su il DJ", "Digli cosa vuoi ascoltare: sceglie i brani e te li presenta a voce.".into())
        };
        let mut poster = Poster::new("home-dj-card", width, Cast::Dj { speaking }, title, body)
            .action(
                Button::new("home-dj-start", if active { "Apri DJ" } else { "Avvia DJ" })
                    .primary()
                    .large()
                    .icon(if active { sprite::ICON_RADIO } else { sprite::ICON_PLAY })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if !active {
                            this.core.read(cx).send(Command::Dj(DjCmd::Start));
                        }
                        cx.emit(PageEvent::Open(Page::Dj));
                    })),
            )
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Dj))));
        if !active {
            for (ix, ask) in super::dj_page::SUGGESTIONS.iter().take(3).enumerate() {
                poster = poster.foot(PosterChip::new(
                    ("home-dj-ask", ix),
                    *ask,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.core.read(cx).send(Command::Dj(DjCmd::Ask((*ask).to_owned())));
                        cx.emit(PageEvent::Open(Page::Dj));
                    }),
                ));
            }
        }
        poster.into_any_element()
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
            Some(artist) => format!("Artista n. 1 · {}", artist.name).into(),
            None => format!("Riepilogo musicale {}", self.wrapped.year).into(),
        };
        let kicker_colour = swatch.map_or(md::c(scheme.tertiary), |swatch| md::c(swatch.bright));
        let kicker = div()
            .id_type(METADATA)
            .text_color(kicker_colour)
            .child(format!("Psytify Wrapped {}", self.wrapped.year))
            .into_any_element();
        let cta = Button::new("home-wrapped-open", "Scopri il tuo anno")
            .primary()
            .large()
            .icon(sprite::ICON_SPARKLE)
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Wrapped))));
        Card::new()
            .soft()
            .field(
                swatch
                    .map_or(scheme.surface_container_high, |swatch| crate::md::swatches::card(swatch.field)),
            )
            .interactive("home-wrapped-card")
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Wrapped))))
            .child(self.promo(art, kicker, "Il tuo Wrapped", body, meta, cta))
            .into_any_element()
    }
}

/// The art of a promo card.
const PROMO_ART: f32 = 152.0;

/// The section of each row, for the staggered enter: a heading, a shelf, a skeleton shelf
/// and a note at the top each start one (0 is the head).
fn sections(rows: &[Row]) -> Vec<usize> {
    let mut section = 0;
    rows.iter()
        .enumerate()
        .map(|(ix, row)| {
            let starts = match row {
                Row::Resume | Row::Spotlight | Row::Heading(_) | Row::Shelf(_) | Row::SkeletonShelf(_) => {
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
        let (current, current_height) = (self.frame, self.height);
        let measure = canvas(
            move |bounds, window, cx| {
                let frame = Frame::of(to_dp(bounds.size.width), to_dp(window.viewport_size().width));
                let height = to_dp(bounds.size.height);
                if frame != current || (height - current_height).abs() >= 0.5 {
                    cx.defer(move |cx| {
                        entity.update(cx, |this, cx| this.set_frame(frame, height, cx)).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        div().relative().size_full().overflow_hidden().child(measure).child(
            list(
                self.list.clone(),
                cx.processor(|this: &mut Self, ix: usize, window, cx| this.item(ix, window, cx)),
            )
            .size_full(),
        )
    }
}

/// Whether a play button shows «Pausa»: also while the song is still loading, so it does not flip back for a moment.
fn is_on(state: Option<PlayState>) -> bool {
    matches!(state, Some(PlayState::Playing | PlayState::Buffering))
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
    fn resume_is_one_row_under_the_head() {
        let rows = plan(Shape { shortcuts: 5, ..ready() });
        assert_eq!(rows.first(), Some(&Row::Resume));
        assert_eq!(resume_columns(1080.0), 3);
        assert_eq!(resume_columns(820.0), 2);
        assert_eq!(resume_columns(400.0), 1);
    }

    #[test]
    fn a_section_asked_again_stays_until_its_answer() {
        let mut section = Load::Loading;
        let first = Load::Ready(Arc::new(1));
        assert!(replace_section(&mut section, &first));
        assert!(!replace_section(&mut section, &Load::Loading), "no skeleton over what is there");
        assert!(matches!(&section, Load::Ready(n) if **n == 1));
        assert!(replace_section(&mut section, &Load::Ready(Arc::new(2))));
    }

    #[test]
    fn the_head_leaves_room_for_what_follows() {
        assert!((head_side(1080.0, 752.0) - 400.0).abs() < 0.01);
        assert!((head_side(700.0, 452.0) - HEAD_MIN).abs() < 0.01, "a low window");
        assert!((head_side(500.0, 900.0) - 210.0).abs() < 0.01, "a narrow page");
        // Head, Riprendi and a mix's name fit in the smallest window.
        const { assert!(HEAD_MIN + S4 + QUICK_ART + S1 + S6 + 20.0 < 452.0) };
    }

    #[test]
    fn the_mixes_fill_the_row_with_whole_covers() {
        for inner in [320.0, 496.0, 756.0, 1016.0] {
            let (columns, side) = mix_grid(inner);
            assert!(side >= MIX_MIN, "{inner}: {side}");
            assert!((side * columns as f32 + MIX_GAP * (columns - 1) as f32 - inner).abs() < 0.01);
        }
        assert_eq!(mix_grid(100.0).0, 1);
    }

    #[test]
    fn resume_meta_counts_what_was_heard() {
        let mut first = psytify_core::api::models::fixtures::track(1);
        let second = psytify_core::api::models::fixtures::track(2);
        first.id = Uuid::from_u128(1);
        let played: HashSet<Uuid> = [first.id].into_iter().collect();
        assert_eq!(heard(&[first.clone(), second], &played), Some((1, 2)));
        assert_eq!(heard(&[], &played), None);
        assert_eq!(set_meta("Playlist", Some((4, 11)), 11), "Playlist · 4 di 11");
        assert_eq!(set_meta("Playlist", Some((0, 11)), 11), format!("Playlist · {}", format::tracks(11)));
    }

    #[test]
    fn each_section_enters_on_its_own_step() {
        let rows = [Row::Resume, Row::Shelf(Kind::News), Row::Heading(Head::Listening), Row::Listening];
        assert_eq!(sections(&rows), vec![1, 2, 3, 3]);
    }

    #[test]
    fn the_greeting_follows_the_hour() {
        assert_eq!(greeting(8), "Buongiorno");
        assert_eq!(greeting(15), "Buon pomeriggio");
        assert_eq!(greeting(21), "Buonasera");
        assert_eq!(greeting(23), "Buonanotte");
        assert_eq!(greeting(3), "Buonanotte");
    }

    #[test]
    fn the_time_listened_reads_as_hours_or_minutes() {
        assert_eq!(listened_label(35 * 60_000), "35 min");
        assert_eq!(listened_label(3 * 3_600_000 + 1_440_000), "3.4 h");
    }

    #[test]
    fn a_loading_song_keeps_the_pause_on_its_button() {
        assert!(is_on(Some(PlayState::Playing)) && is_on(Some(PlayState::Buffering)));
        assert!(!is_on(Some(PlayState::Paused)) && !is_on(None));
    }
}
