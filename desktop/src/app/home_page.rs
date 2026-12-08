//! The Home (Balanced, the signature screen of D-013): an editorial spread, flat on the background.
//!
//! 1. The masthead: «01 — HOME» with the search hint, the headline (whether your artists have something
//!    new), a mono line of counts and a hairline.
//! 2. The feature: the newest release as a split, its cover on the left five columns of the grid and, on
//!    the right, the mono kicker with its date, the title in display type, the artist, the mono meta, the
//!    play and save buttons and its first tracks as compact rows.
//! 3. *Registro*: the Home's gesture. The catalogue's releases kept as a printed ledger: a mono date
//!    column («07.12»), then cover, title, artist, kind and count in columns, rows ruled with hairlines and
//!    each day closed by a rule that crosses the date column too.
//! 4. *Riprendi*: liked tracks, the first playlists and the last listens as two columns of list rows.
//! 5. The shelves, numbered on: news of your artists, the artists, mixes, your most played (rows), recent
//!    listens, the catalogue's albums, *Il tuo ascolto* (three figures) and *Dalla A alla Z*.
//!
//! Section numbers come from the row plan, in order, whatever is missing. When the three catalogue loads
//! fail for the same reason, one error block under the masthead says it once.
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
    AnyElement, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ListState,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, canvas,
    div, list,
};
use psytify_core::api::{AlbumSummary, Track};
use psytify_core::catalog::Load;
use psytify_core::command::{CatalogCmd, LibraryCmd, PlaybackCmd, Resource};
use psytify_core::config::taste::{self, SavedAlbum};
use psytify_core::feed::Release;
use psytify_core::snapshot::{CatalogView, DownloadsView, LibraryView, PlaybackView};
use psytify_design::identity;
use psytify_design::identity::space::{GRID_COLUMNS, GRID_GUTTER, S1, S2, S3, S4, S5, S6, S7};
use psytify_design::identity::typography::{DISPLAY, METADATA, TRACK_TITLE};
use psytify_design::sprite;
use psytify_design::tokens::size::TILE_GAP;
use uuid::Uuid;

use self::parts::{LedgerRow, dotted_date, figures, ledger_columns, ledger_skeleton, masthead};
use super::page_list::{new_list, remeasure_header, set_rows};
use super::track_list::{RowText, download_command, download_state, now_playing, plays, with_links};
use super::track_menu::TrackMenu;
use super::{Page, PageEvent};
use crate::components::button::Button;
use crate::components::frame::{Flow, Frame, TileGrid};
use crate::components::icon_button::IconButton;
use crate::components::indicators::{PlayState, Skeleton};
use crate::components::list_row::{ListRow, RowArt};
use crate::components::page_header::mosaic_urls;
use crate::components::playing_spot::PlayingSpot;
use crate::components::section::{Note as StatusNote, note_at, section_heading_at};
use crate::components::shelf::{Shelf, ShelfPage, Wheel};
use crate::components::tile::{AlbumTile, Cover, TILE_PAD};
use crate::components::track_row::{ROW_PAD, TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::motion::{self, Enter};
use crate::theme::md;
use crate::theme::{Ap, IdText, dp, to_dp};

/// The *Riprendi* entries at most (two columns).
const SHORTCUTS: usize = 8;
/// The playlists in *Riprendi*, after the liked tracks.
const SHORTCUT_PLAYLISTS: usize = 3;
/// The releases of the register before «Mostra tutte».
const LOG: usize = 8;
/// The news of your artists on the shelf.
const NEWS: usize = 12;
/// The chart tracks.
const TOP: usize = 10;
/// Skeleton rows of the register while the Home arrives.
const LOG_SKELETON: usize = 6;
/// The tracks of the feature, under its buttons.
const FEATURE_TRACKS: usize = 4;
/// The feature's cover at most, and the width under which it stacks above the text.
const FEATURE_COVER_MAX: f32 = 320.0;
const FEATURE_SPLIT_MIN: f32 = 640.0;
/// The search hint at the right of the masthead (`actions.rs`: ctrl-k focuses the search).
const SEARCH_HINT: &str = "CTRL K  CERCA";

/// The page's shelves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    News,
    Artists,
    Mixes,
    Listened,
    Albums,
    Alphabetical,
}

impl Kind {
    const COUNT: usize = 6;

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
    /// *Registro*, the dated releases.
    Ledger,
    Resume,
    Top,
    Listening,
    /// The shelf open as a grid, or loading, failed, empty.
    Kind(Kind),
}

/// A status row under a header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    /// The three catalogue loads failed for the same reason: said once, under the masthead.
    CatalogueFailed,
    RecentFailed,
    RecentEmpty,
    AlbumsFailed,
    AlbumsEmpty,
    AlphabeticalFailed,
    AlphabeticalEmpty,
}

/// A row after the masthead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// The newest release, as a split.
    Feature,
    Heading(Head),
    /// The column heads of the register.
    LedgerColumns,
    /// A line of the register.
    Log(usize),
    LogSkeleton,
    /// A line of *Riprendi* (its index; the columns are filled top to bottom).
    Shortcuts(usize),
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
    shortcut_columns: usize,
    recent: Status,
    /// The lines of the register, already cut.
    log: usize,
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
    match shape.recent {
        Status::Loading => {
            rows.extend([Row::Heading(Head::Ledger), Row::LedgerColumns]);
            rows.extend((0..LOG_SKELETON).map(|_| Row::LogSkeleton));
        }
        Status::Failed if shape.catalogue_failed => {}
        Status::Failed => rows.extend([Row::Heading(Head::Ledger), Row::Note(Note::RecentFailed)]),
        Status::Ready if shape.log == 0 => {
            rows.extend([Row::Heading(Head::Ledger), Row::Note(Note::RecentEmpty)]);
        }
        Status::Ready => {
            rows.extend([Row::Heading(Head::Ledger), Row::LedgerColumns]);
            rows.extend((0..shape.log).map(Row::Log));
        }
    }
    if shape.shortcuts > 0 {
        rows.push(Row::Heading(Head::Resume));
        let lines = shape.shortcuts.div_ceil(shape.shortcut_columns.max(1));
        rows.extend((0..lines).map(Row::Shortcuts));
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
    shelf(&mut rows, Kind::News);
    shelf(&mut rows, Kind::Artists);
    shelf(&mut rows, Kind::Mixes);
    if shape.top > 0 {
        rows.push(Row::Heading(Head::Top));
        rows.extend((0..shape.top).map(Row::Top));
    }
    shelf(&mut rows, Kind::Listened);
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

/// A line of the register: which release, its date if it opens a day, and whether it closes one.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LedgerLine {
    release: usize,
    date: Option<SharedString>,
    end_of_day: bool,
}

/// The register: the first `limit` releases (newest first). The first release of each day carries the date
/// («07.12», with the year when it is not the newest release's year); the last one closes the day.
fn ledger(releases: &[Release], limit: usize) -> Vec<LedgerLine> {
    let day = |release: &Release| release.created_at.get(0..10).unwrap_or_default().to_owned();
    let year_now = releases.first().and_then(|release| release.created_at.get(0..4)).unwrap_or_default();
    let shown = &releases[..limit.min(releases.len())];
    shown
        .iter()
        .enumerate()
        .map(|(ix, release)| {
            let opens = ix == 0 || day(&shown[ix - 1]) != day(release);
            let closes = shown.get(ix + 1).is_none_or(|next| day(next) != day(release));
            let date = opens.then(|| match dotted_date(&release.created_at) {
                Some((short, full)) => {
                    let this_year = release.created_at.get(0..4) == Some(year_now);
                    SharedString::from(if this_year { short } else { full })
                }
                None => SharedString::from("—"),
            });
            LedgerLine { release: ix, date, end_of_day: closes }
        })
        .collect()
}

/// The headline of the masthead. Until the releases have arrived (`ready` false) it is not known whether
/// there are new ones: the neutral phrase stays.
fn headline(ready: bool, unread: usize, following: usize) -> &'static str {
    match (ready, unread, following) {
        (false, ..) | (_, 0, 0) => "Le ultime uscite",
        (_, 0, _) => "In pari con i tuoi artisti",
        _ => "Uscite nuove dai tuoi artisti",
    }
}

/// The mono line under the headline: the releases in the catalogue and those still to hear.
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

/// The feature's cover side and whether the text sits beside it: five of the twelve columns, at most
/// `FEATURE_COVER_MAX`; under `FEATURE_SPLIT_MIN` of content the cover stacks above at 160.
fn feature_cover(inner: f32) -> (f32, bool) {
    if inner < FEATURE_SPLIT_MIN {
        return (160.0, false);
    }
    #[allow(clippy::cast_precision_loss)]
    let columns = GRID_COLUMNS as f32;
    let column = (inner - (columns - 1.0) * GRID_GUTTER) / columns;
    ((5.0 * column + 4.0 * GRID_GUTTER).min(FEATURE_COVER_MAX), true)
}

/// What an entry of *Riprendi* does.
#[derive(Clone, Debug)]
enum ShortcutTarget {
    Liked,
    Playlist(Uuid),
    Track(Box<Track>),
}

struct ShortcutItem {
    art: RowArt,
    title: SharedString,
    detail: SharedString,
    target: ShortcutTarget,
}

/// The texts of a release, ready.
struct ReleaseText {
    title: SharedString,
    artist: SharedString,
    /// «Album · Artista» under the cover.
    subtitle: SharedString,
    /// «ALBUM» and «04»: the register's mono columns.
    kind: SharedString,
    count: SharedString,
    cover: Option<SharedString>,
    new: bool,
}

impl ReleaseText {
    fn of(release: &Release, new: bool) -> Self {
        Self {
            title: release.title.clone().into(),
            artist: release.artist.name.clone().into(),
            subtitle: format!("{} · {}", release.kind_label(), release.artist.name).into(),
            kind: release.kind_label().to_uppercase().into(),
            count: format!("{:02}", release.tracks.len().max(1)).into(),
            cover: release.cover_url.clone().map(SharedString::from),
            new,
        }
    }
}

/// The feature, ready: the newest release and the texts of its split.
struct Feature {
    release: Release,
    kicker: SharedString,
    title: SharedString,
    artist: SharedString,
    meta: SharedString,
    cover: Option<SharedString>,
    tracks: Arc<[Track]>,
    texts: Vec<RowText>,
}

impl Feature {
    fn of(release: &Release) -> Self {
        let date = dotted_date(&release.created_at).map(|(_, full)| full);
        let kicker = match date {
            Some(date) => format!("NUOVA USCITA · {date}"),
            None => "NUOVA USCITA".to_owned(),
        };
        let ms: u64 = release.tracks.iter().map(|track| track.duration_ms).sum();
        let mut meta = format!("{} · {}", release.kind_label(), format::tracks(release.tracks.len().max(1)));
        if ms > 0 {
            meta.push_str(&format!(" · {}", format::total(ms)));
        }
        let tracks: Arc<[Track]> = release.tracks.iter().cloned().collect();
        Self {
            release: release.clone(),
            kicker: kicker.into(),
            title: release.title.clone().into(),
            artist: release.artist.name.clone().into(),
            meta: meta.to_uppercase().into(),
            cover: release.cover_url.clone().map(SharedString::from),
            texts: tracks.iter().take(FEATURE_TRACKS).map(RowText::of).collect(),
            tracks,
        }
    }
}

/// A mix, ready: the mosaic, the name and who is in it.
struct MixText {
    mosaic: Vec<SharedString>,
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
    liked: Arc<HashSet<Uuid>>,
    now: Option<(Uuid, PlayState)>,
    /// The album of the track playing: its cover shows the equaliser.
    now_album: Option<Uuid>,
    headline: SharedString,
    meta: SharedString,
    feature: Option<Feature>,
    shortcuts: Vec<ShortcutItem>,
    log: Vec<LedgerLine>,
    releases: Vec<ReleaseText>,
    news: Vec<ReleaseText>,
    mixes: Vec<MixText>,
    top: Arc<[Track]>,
    top_texts: Vec<RowText>,
    listened: Arc<[Track]>,
    alphabetical_tracks: Arc<[Track]>,
    album_list: Arc<[AlbumSummary]>,
    listening: Option<Listening>,
    shelves: [ShelfState; Kind::COUNT],
    log_open: bool,
    /// The layout for the page width (margins, tile grid, flowing columns).
    frame: Frame,
    /// The zoom of the last draw: a new one makes the list measure its rows again.
    zoom: f32,
    rows: Vec<Row>,
    /// The section of each row (for the staggered enter): 0 is the masthead.
    sections: Vec<usize>,
    /// The printed number of the section each row belongs to («02»).
    numbers: Vec<u32>,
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
            liked: core.read(cx).liked(),
            now: now_playing(&snapshot.playback),
            now_album: now_album(&snapshot.playback),
            headline: SharedString::default(),
            meta: SharedString::default(),
            feature: None,
            shortcuts: Vec::new(),
            log: Vec::new(),
            releases: Vec::new(),
            news: Vec::new(),
            mixes: Vec::new(),
            top: Arc::clone(&empty),
            top_texts: Vec::new(),
            listened: Arc::clone(&empty),
            alphabetical_tracks: empty,
            album_list: Arc::from(Vec::new()),
            listening: None,
            shelves: [ShelfState::default(); Kind::COUNT],
            log_open: false,
            frame: Frame::default(),
            zoom: crate::theme::zoom(),
            rows: Vec::new(),
            sections: Vec::new(),
            numbers: Vec::new(),
            enter: None,
            list: new_list(0),
            core,
            spot: PlayingSpot::new(),
            _changes: changes,
        };
        page.rebuild();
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
            self.library = Arc::clone(&snapshot.library);
            self.liked = core.read(cx).liked();
            rebuild = true;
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
        if rebuild || dirty {
            cx.notify();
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
        self.headline = headline(ready, library.unread_news, library.followed.len()).into();
        self.meta = masthead_meta(ready, feed.releases.len(), library.unread_news).into();
        self.feature = feed.releases.first().filter(|_| ready).map(Feature::of);
        self.shortcuts = self.shortcut_items(&library);
        let seen = library.news_seen.as_str();
        self.releases = feed
            .releases
            .iter()
            .map(|release| {
                // «Nuovo» only for what the news of your artists has not shown yet.
                let news = feed.news.iter().any(|item| item.id == release.id);
                ReleaseText::of(release, news && release.created_at.as_str() > seen)
            })
            .collect();
        let limit = if self.log_open { feed.releases.len() } else { LOG };
        self.log = ledger(&feed.releases, limit);
        self.news = feed
            .news
            .iter()
            .take(NEWS)
            .map(|release| ReleaseText::of(release, release.created_at.as_str() > seen))
            .collect();
        self.mixes = feed
            .mixes
            .iter()
            .map(|mix| MixText {
                mosaic: mosaic_urls(mix.tracks.iter().map(|t| t.cover_url.as_deref())),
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
        let log = if Status::of(&self.recent) == Status::Ready { self.log.len() } else { 0 };
        self.rows = plan(Shape {
            feature: self.feature.is_some(),
            shortcuts: self.shortcuts.len(),
            shortcut_columns: self.shortcut_columns(),
            recent: Status::of(&self.recent),
            log,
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
        self.numbers = numbers(&self.rows);
        set_rows(&self.list, self.rows.len());
        remeasure_header(&self.list);
    }

    /// *Riprendi* runs in two columns where two list rows fit, one otherwise.
    fn shortcut_columns(&self) -> usize {
        self.frame.flow.columns.clamp(1, 2)
    }

    /// *Riprendi*: the liked tracks, the first playlists, then the last listens (at most 8).
    fn shortcut_items(&self, library: &LibraryView) -> Vec<ShortcutItem> {
        let mut items = Vec::new();
        if !library.liked.is_empty() {
            items.push(ShortcutItem {
                art: RowArt::Sprite(sprite::ICON_HEART_FILL),
                title: "Brani che ti piacciono".into(),
                detail: format!("Playlist · {}", format::tracks(library.liked.len())).into(),
                target: ShortcutTarget::Liked,
            });
        }
        for playlist in library.playlists.iter().take(SHORTCUT_PLAYLISTS) {
            items.push(ShortcutItem {
                art: RowArt::Cover(
                    playlist.tracks.first().and_then(|t| t.cover_url.clone()).map(SharedString::from),
                ),
                title: playlist.name.clone().into(),
                detail: format!("Playlist · {}", format::tracks(playlist.tracks.len())).into(),
                target: ShortcutTarget::Playlist(playlist.id),
            });
        }
        for track in library.recent.iter() {
            if items.len() >= SHORTCUTS {
                break;
            }
            items.push(ShortcutItem {
                art: RowArt::Cover(track.cover_url.clone().map(SharedString::from)),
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

    fn toggle_log(&mut self, cx: &mut Context<Self>) {
        self.log_open = !self.log_open;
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

    /// Plays a release: the whole album (the core asks the server for it) or the single. If it already plays, pause.
    fn play_release(&self, release: &Release, cx: &gpui::App) {
        let core = self.core.read(cx);
        if self.release_playing(release).is_some() {
            core.playback(PlaybackCmd::Toggle);
        } else if let (false, Some(single)) = (release.is_album, release.tracks.first()) {
            core.playback(PlaybackCmd::Play { tracks: Arc::from([single.clone()]), start: 0 });
        } else {
            core.playback(PlaybackCmd::PlayAlbum(release.id));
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

    /// A release of the register or of the news: an album opens, a single plays.
    fn open_release(&self, release: &Release, cx: &mut Context<Self>) {
        if release.is_album {
            cx.emit(PageEvent::Open(Page::Album(release.id)));
        } else {
            self.play_release(release, cx);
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
            None => Some(masthead(self.headline.clone(), self.meta.clone(), SEARCH_HINT, self.frame.margin)),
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

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match *self.rows.get(ix)? {
            Row::Feature => self.feature(cx)?,
            Row::Heading(head) => self.heading(head, self.number(ix), cx),
            Row::LedgerColumns => ledger_columns(self.frame.margin),
            Row::Log(position) => self.log_row(position, cx)?,
            Row::LogSkeleton => ledger_skeleton(self.frame.margin),
            Row::Shortcuts(line) => self.shortcut_line(line, cx),
            Row::Note(which) => self.note(which, cx),
            Row::Shelf(kind) => self.shelf(kind, self.number(ix), cx),
            Row::SkeletonShelf(kind) => self.skeleton_shelf(kind, self.number(ix)),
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
                    .pb(dp(if last { S5 } else { 0.0 }))
                    .child(self.top_row(position, cx)?)
                    .into_any_element()
            }
            Row::Listening => self.listening()?,
        })
    }

    /// The feature: the newest release as a split (cover left, text right), or stacked when narrow.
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
        let mut buttons = div().flex().flex_wrap().items_center().gap(dp(S2)).child({
            let play = release.clone();
            Button::new("home-feature-play", play_label)
                .primary()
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
                    Button::new("home-feature-save", if saved { "Salvato" } else { "Salva" })
                        .secondary()
                        .selected(saved)
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::ToggleSaveAlbum(Box::new(album.clone())));
                        })),
                )
                .child(Button::new("home-feature-open", "Apri album").ghost().on_click(
                    cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Album(id)))),
                ));
        } else if let Some(track) = release.tracks.first() {
            let liked = self.liked.contains(&track.id);
            let track = track.clone();
            buttons = buttons.child(
                Button::new("home-feature-like", if liked { "Ti piace" } else { "Mi piace" })
                    .secondary()
                    .selected(liked)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.core.read(cx).library(LibraryCmd::ToggleLike(track.clone()));
                    })),
            );
        }
        let artist = release.artist.id;
        let mono = |text: SharedString| {
            div()
                .id_type(METADATA)
                .text_color(md::c(scheme.on_surface_variant))
                .whitespace_nowrap()
                .truncate()
                .child(text)
        };
        let text =
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(mono(feature.kicker.clone()))
                .child(
                    div()
                        .pt(dp(S3))
                        .id_type(DISPLAY)
                        .text_color(md::c(scheme.on_surface))
                        .line_clamp(2)
                        .child(feature.title.clone()),
                )
                .child(
                    div().flex().pt(dp(S1)).child(
                        div()
                            .id("home-feature-artist")
                            .id_type(TRACK_TITLE)
                            .text_size(dp(identity::typography::TRACK_TITLE.max_size))
                            .text_color(md::c(scheme.on_surface_variant))
                            .cursor_pointer()
                            .hover(|style| style.underline())
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                cx.emit(PageEvent::Open(Page::Artist(artist)))
                            }))
                            .child(feature.artist.clone()),
                    ),
                )
                .child(mono(feature.meta.clone()).pt(dp(S3)))
                .child(buttons.pt(dp(S5)))
                .child(div().pt(dp(S5)).ml(dp(-ROW_PAD)).flex().flex_col().children(
                    (0..feature.texts.len()).filter_map(|position| self.feature_row(position, cx)),
                ));
        let cover = {
            let open = release.clone();
            div()
                .id("home-feature-cover")
                .flex_none()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_release(&open, cx)))
                .child(Cover::new(side).url(feature.cover.clone()))
        };
        let body = if split {
            div().flex().items_start().gap(dp(S7)).child(cover).child(text)
        } else {
            div().flex().flex_col().gap(dp(S5)).child(cover).child(text)
        };
        Some(div().px(dp(self.frame.margin)).pt(dp(S6)).pb(dp(S2)).child(body).into_any_element())
    }

    fn head_title(&self, head: Head) -> SharedString {
        match head {
            Head::Ledger => "Registro".into(),
            Head::Resume => "Riprendi".into(),
            Head::Top => "Più ascoltati da te".into(),
            Head::Listening => "Il tuo ascolto".into(),
            Head::Kind(kind) => self.kind_title(kind),
        }
    }

    fn kind_title(&self, kind: Kind) -> SharedString {
        match kind {
            Kind::News if self.library.unread_news > 0 => "Novità dai tuoi artisti · da ascoltare".into(),
            Kind::News => "Novità dai tuoi artisti".into(),
            Kind::Artists if self.library.feed.artists_are_yours => "I tuoi artisti".into(),
            Kind::Artists => "Artisti nel catalogo".into(),
            Kind::Mixes => "Mix per te".into(),
            Kind::Listened => "Ascoltati di recente".into(),
            Kind::Albums => "Album".into(),
            Kind::Alphabetical => "Dalla A alla Z".into(),
        }
    }

    /// The printed number of the section a row belongs to.
    fn number(&self, ix: usize) -> u32 {
        self.numbers.get(ix).copied().unwrap_or(2)
    }

    fn heading(&self, head: Head, number: u32, cx: &mut Context<Self>) -> AnyElement {
        let meta: SharedString = match head {
            Head::Ledger if self.log_open || self.library.feed.releases.len() <= LOG => {
                format!("· {:02}", self.library.feed.releases.len()).into()
            }
            Head::Ledger => {
                format!("· {:02} di {:02}", self.log.len(), self.library.feed.releases.len()).into()
            }
            Head::Top => format!("· {:02}", self.top.len()).into(),
            _ => SharedString::default(),
        };
        let heading = section_heading_at(number, self.head_title(head), meta, self.frame.margin);
        match head {
            Head::Ledger if self.library.feed.releases.len() > LOG => {
                let label = if self.log_open { "Mostra meno" } else { "Mostra tutte" };
                heading
                    .child(div().flex_1())
                    .child(
                        Button::new("home-log-more", label)
                            .ghost()
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_log(cx))),
                    )
                    .into_any_element()
            }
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

    /// A line of the register (an album opens, a single plays; the action plays either).
    fn log_row(&self, position: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let line = self.log.get(position)?;
        let release = self.library.feed.releases.get(line.release)?;
        let text = self.releases.get(line.release)?;
        let (open, play) = (release.clone(), release.clone());
        let mut row = LedgerRow::new(("home-log", line.release), text.title.clone(), text.artist.clone())
            .date(line.date.clone())
            .cover(text.cover.clone())
            .kind(text.kind.clone(), text.count.clone())
            .new_release(text.new)
            .end_of_day(line.end_of_day)
            .play(
                IconButton::new(("home-log-play", line.release), sprite::ICON_PLAY)
                    .size(identity::space::CONTROL - 8.0)
                    .tooltip("Riproduci", None)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_release(&play, cx))),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_release(&open, cx)));
        if let Some(state) = self.release_playing(release) {
            row = row.playing_at(state, &self.spot);
        }
        Some(div().px(dp(self.frame.margin - ROW_PAD)).child(row).into_any_element())
    }

    /// A line of *Riprendi*: one list row per column, the columns filled top to bottom.
    fn shortcut_line(&self, line: usize, cx: &mut Context<Self>) -> AnyElement {
        let flow = Flow { columns: self.shortcut_columns() };
        let count = self.shortcuts.len();
        let last = line + 1 >= flow.rows(count);
        let cells = flow.cells(line, count).filter_map(|position| {
            let item = self.shortcuts.get(position)?;
            let target = item.target.clone();
            let row = ListRow::new(("home-shortcut", position), item.art.clone(), item.title.clone())
                .detail(item.detail.clone())
                .hover_action({
                    let target = item.target.clone();
                    IconButton::new(("home-shortcut-play", position), sprite::ICON_PLAY)
                        .size(identity::space::CONTROL - 8.0)
                        .tooltip("Riproduci", None)
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.play_shortcut(&target, cx)),
                        )
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| match &target {
                    ShortcutTarget::Liked => cx.emit(PageEvent::Open(Page::Liked)),
                    ShortcutTarget::Playlist(id) => cx.emit(PageEvent::Open(Page::Playlist(*id))),
                    ShortcutTarget::Track(track) => this.play_tracks(&Arc::from([(**track).clone()]), 0, cx),
                }));
            Some(row.into_any_element())
        });
        flow.row(self.frame.margin - ROW_PAD, cells).pb(dp(if last { S5 } else { 0.0 })).into_any_element()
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

    fn shelf(&self, kind: Kind, number: u32, cx: &mut Context<Self>) -> AnyElement {
        let page = self.shelf_page(kind);
        let tiles: Vec<AnyElement> =
            page.range().filter_map(|position| self.tile(kind, position, cx)).collect();
        let (paged, wheeled) = (cx.entity().downgrade(), cx.entity().downgrade());
        let mut shelf = Shelf::new(("home-shelf", kind.ix()), number, self.kind_title(kind), page)
            .frame(self.frame.margin, TILE_GAP)
            .bleed(TILE_PAD)
            .meta(format!("· {:02}", self.kind_count(kind)))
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
            Kind::News => {
                let release = self.library.feed.news.get(position)?;
                let text = self.news.get(position)?;
                let (open, play) = (release.clone(), release.clone());
                let mut tile = AlbumTile::new(id, text.title.clone(), text.subtitle.clone())
                    .cover_url(text.cover.clone())
                    .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_release(&play, cx)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_release(&open, cx)));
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
                let following = self.library.followed.iter().any(|known| known.id == artist);
                AlbumTile::new(id, card.artist.name.clone(), if following { "Seguito" } else { "Artista" })
                    .round()
                    .cover_url(card.cover_url.clone().map(SharedString::from))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::Open(Page::Artist(artist)));
                    }))
            }
            Kind::Mixes => {
                let mix = self.mixes.get(position)?;
                let play = move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.core.read(cx).playback(PlaybackCmd::PlayMix(position));
                };
                AlbumTile::new(id, mix.title.clone(), mix.subtitle.clone())
                    .mosaic(mix.mosaic.clone())
                    .on_play(cx.listener(play))
                    .on_click(cx.listener(play))
            }
            Kind::Listened | Kind::Alphabetical => {
                let tracks = if kind == Kind::Listened { &self.listened } else { &self.alphabetical_tracks };
                let track = tracks.get(position)?;
                let list = Arc::clone(tracks);
                let play = move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.play_tracks(&list, position, cx);
                };
                let tile = AlbumTile::new(id, track.title.clone(), track.artist.name.clone())
                    .cover_url(track.cover_url.clone().map(SharedString::from))
                    .on_play(cx.listener(play.clone()))
                    .on_click(cx.listener(play));
                match self.track_playing(track) {
                    Some(state) => tile.playing_at(state, &self.spot),
                    None => tile,
                }
            }
            Kind::Albums => {
                let album = self.album_list.get(position)?;
                let album_id = album.id;
                let tile = AlbumTile::new(id, album.title.clone(), album.artist.name.clone())
                    .cover_url(album.cover_url.clone().map(SharedString::from))
                    .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_album(album_id, cx)))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::Open(Page::Album(album_id)));
                    }));
                match self.album_playing(album_id) {
                    Some(state) => tile.playing_at(state, &self.spot),
                    None => tile,
                }
            }
        };
        Some(tile.side(self.frame.grid.tile).into_any_element())
    }

    /// A shelf that waits: the header and the empty covers at the real size.
    fn skeleton_shelf(&self, kind: Kind, number: u32) -> AnyElement {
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
            .child(section_heading_at(
                number,
                self.kind_title(kind),
                SharedString::default(),
                self.frame.margin,
            ))
            .child(TileGrid::row(self.frame.margin, tiles).pb(dp(S6)))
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

    fn top_row(&self, position: usize, cx: &mut Context<Self>) -> Option<TrackRow> {
        let text = self.top_texts.get(position)?;
        self.track_row(("home-top", position), &self.top, text, position, cx)
    }

    /// A track of the feature: compact (no cover, no album column), on the text column.
    fn feature_row(&self, position: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let feature = self.feature.as_ref()?;
        let text = feature.texts.get(position)?;
        let row = self.track_row(("home-feature-track", position), &feature.tracks, text, position, cx)?;
        Some(row.cover(false).show_album(false).into_any_element())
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
}

/// The section of each row, for the staggered enter: the feature, a heading, a shelf, a skeleton shelf
/// and a note at the top each start one (0 is the masthead).
fn sections(rows: &[Row]) -> Vec<usize> {
    let mut section = 0;
    rows.iter()
        .enumerate()
        .map(|(ix, row)| {
            let starts = match row {
                Row::Feature | Row::Heading(_) | Row::Shelf(_) | Row::SkeletonShelf(_) => true,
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

/// The printed number of each row's section: the masthead is 01, every heading or shelf after it takes the
/// next number, whatever sections are missing.
fn numbers(rows: &[Row]) -> Vec<u32> {
    let mut number = 1;
    rows.iter()
        .map(|row| {
            if matches!(row, Row::Heading(_) | Row::Shelf(_) | Row::SkeletonShelf(_)) {
                number += 1;
            }
            number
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
        // Flat on the background: no glow, no cover colour (D-013, D-015).
        let page_bg = md::window();
        div().relative().size_full().bg(page_bg).child(measure).child(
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
    use psytify_core::api::models::fixtures;
    use psytify_core::feed;

    use super::*;

    fn ready() -> Shape {
        Shape {
            recent: Status::Ready,
            albums: Status::Ready,
            alphabetical: Status::Ready,
            columns: 4,
            shortcut_columns: 2,
            ..Shape::default()
        }
    }

    #[test]
    fn the_sections_follow_the_editorial_order() {
        let rows = plan(Shape {
            feature: true,
            shortcuts: 3,
            log: 2,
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
                Row::Heading(Head::Ledger),
                Row::LedgerColumns,
                Row::Log(0),
                Row::Log(1),
                Row::Heading(Head::Resume),
                Row::Shortcuts(0),
                Row::Shortcuts(1),
                Row::Shelf(Kind::News),
                Row::Shelf(Kind::Artists),
                Row::Shelf(Kind::Mixes),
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
        // The masthead is 01; the register 02, then one number per section in order.
        let printed: Vec<u32> = numbers(&rows)
            .into_iter()
            .zip(&rows)
            .filter(|(_, row)| matches!(row, Row::Heading(_) | Row::Shelf(_)))
            .map(|(number, _)| number)
            .collect();
        assert_eq!(printed, (2..=11).collect::<Vec<_>>());
    }

    #[test]
    fn while_the_home_loads_there_are_skeletons_and_local_sections() {
        let rows = plan(Shape { top: 1, listened: 2, columns: 4, ..Shape::default() });
        assert_eq!(rows.iter().filter(|row| **row == Row::LogSkeleton).count(), LOG_SKELETON);
        assert!(!rows.contains(&Row::Feature));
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
    fn one_cause_for_the_whole_catalogue_is_said_once_under_the_masthead() {
        let rows = plan(Shape {
            recent: Status::Failed,
            albums: Status::Failed,
            alphabetical: Status::Failed,
            catalogue_failed: true,
            shortcuts: 2,
            top: 1,
            columns: 4,
            shortcut_columns: 2,
            ..Shape::default()
        });
        assert_eq!(rows.first(), Some(&Row::Note(Note::CatalogueFailed)));
        let notes = rows.iter().filter(|row| matches!(row, Row::Note(_))).count();
        assert_eq!(notes, 1);
        assert!(!rows.contains(&Row::Heading(Head::Ledger)));
        assert!(rows.contains(&Row::Shortcuts(0)) && rows.contains(&Row::Top(0)), "local sections stay");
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
    fn resume_lines_hold_two_columns() {
        let rows = plan(Shape { shortcuts: 5, ..ready() });
        let lines = rows.iter().filter(|row| matches!(row, Row::Shortcuts(_))).count();
        assert_eq!(lines, 3);
        let rows = plan(Shape { shortcuts: 5, shortcut_columns: 1, ..ready() });
        assert_eq!(rows.iter().filter(|row| matches!(row, Row::Shortcuts(_))).count(), 5);
    }

    fn release(n: u128, date: &str) -> Release {
        let mut track = fixtures::track(n);
        track.created_at = format!("{date}T10:00:00Z");
        feed::releases(&[track]).remove(0)
    }

    #[test]
    fn the_register_dates_the_first_release_of_each_day_and_closes_the_day() {
        let releases = [
            release(1, "2026-11-21"),
            release(2, "2026-11-21"),
            release(3, "2026-11-20"),
            release(4, "2025-12-31"),
        ];
        let line = |release, date: Option<&str>, end_of_day| LedgerLine {
            release,
            date: date.map(SharedString::from),
            end_of_day,
        };
        assert_eq!(
            ledger(&releases, 10),
            vec![
                line(0, Some("21.11"), false),
                line(1, None, true),
                line(2, Some("20.11"), true),
                line(3, Some("31.12.2025"), true),
            ]
        );
        assert_eq!(ledger(&releases, 1), vec![line(0, Some("21.11"), true)]);
    }

    #[test]
    fn each_section_enters_on_its_own_step() {
        let rows = [
            Row::Feature,
            Row::Heading(Head::Ledger),
            Row::Log(0),
            Row::Shelf(Kind::News),
            Row::Heading(Head::Listening),
            Row::Listening,
        ];
        assert_eq!(sections(&rows), vec![1, 2, 2, 3, 4, 4]);
    }

    #[test]
    fn the_feature_cover_takes_five_columns_up_to_its_cap_and_stacks_when_narrow() {
        let (side, split) = feature_cover(1093.0);
        assert!(split && (side - FEATURE_COVER_MAX).abs() < f32::EPSILON);
        let (side, split) = feature_cover(700.0);
        assert!(split && side < FEATURE_COVER_MAX && side > 200.0);
        assert_eq!(feature_cover(500.0), (160.0, false));
    }

    #[test]
    fn texts_for_the_masthead_and_the_time_listened() {
        assert_eq!(headline(true, 2, 1), "Uscite nuove dai tuoi artisti");
        assert_eq!(headline(true, 0, 1), "In pari con i tuoi artisti");
        assert_eq!(headline(false, 0, 1), "Le ultime uscite");
        assert_eq!(masthead_meta(true, 8, 2), "08 uscite · 02 da ascoltare");
        assert_eq!(masthead_meta(true, 1, 0), "01 uscita");
        assert_eq!(masthead_meta(false, 8, 2), "");
        assert_eq!(listened_label(35 * 60_000), "35 min");
        assert_eq!(listened_label(3 * 3_600_000 + 1_440_000), "3.4 h");
    }
}
