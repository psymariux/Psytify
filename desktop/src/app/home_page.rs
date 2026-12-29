//! The Home (D-057): one record to put on, big, then what the listener left halfway, then rhythms that change on the
//! way down: printed sleeves, Kaki, sleeves with their records, faces, a list, three figures.
//!
//! 1. The head: the record to put on. A new release of an artist the listener knows, or, when there is none, one of
//!    their own records, a different one each day; for who is new here, the song at the top of their country's chart. The
//!    title on the left, on the right its sleeve with the record out, and one key. Its side follows the height too, so
//!    that *Riprendi* and the first mixes are always in view. Without any of them the greeting is the head.
//! 2. *Riprendi*: liked tracks, the first playlists and the last listens as one row of tiles, each kind its own.
//! 3. *Creati per te*: the personal mixes, sleeves printed in one colour with their name on them.
//! 4. The DJ, presented by Kaki, and Wrapped in its season.
//! 5. *Le più ascoltate*: the official chart of the listener's country, or the world's, ten places on one slab.
//! 6. Below: *Nuove uscite*, *Scelte a mano* (the playlists the catalogue's editors keep), news of your artists, your
//!    artists, your most played (rows), recent listens and *Il tuo ascolto* (three figures).
//!
//! What the server's users have imported last is not shown as such: with a few users it is one person's listening, and
//! everybody would find it on their Home. It only takes part where it is the listener's own ([`Theirs`]).
//!
//! The page never moves under the hand that uses it: a play or a like changes what its rows say, not which record leads or
//! which rows there are for who is new here. That waits for the next visit (`enter`).
//!
//! When the catalogue does not answer at all, one error block under the head says it once.
//!
//! The data: the three sections of the catalogue's Home (`CatalogView::home`, loaded by `CatalogCmd::Ensure`,
//! which on a Home already ready makes the feed be rebuilt if the listens changed) and the feed that the library
//! domain derives from it (`LibraryView::feed`: releases, news, artists, mixes, chart). The page copies them into its
//! fields when the core publishes, and prepares the texts once; `render` does not read them.

mod parts;

use crate::components::press::Press as _;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, ClickEvent, Context, Entity, EventEmitter, IntoElement, ListState, ParentElement, Render,
    SharedString, Styled, Subscription, Window, canvas, div, list,
};
use psytify_core::api::{SourceItem, SourcePlaylistPage, Track};
use psytify_core::catalog::Load;
use psytify_core::command::{CatalogCmd, Command, DjCmd, ExternalCmd, LibraryCmd, PlaybackCmd, Resource};
use psytify_core::config::taste::{self, SavedAlbum};
use psytify_core::editorial::{self, Chart, PICKS};
use psytify_core::feed::{ArtistCard, Feed, Opens, Release};
use psytify_core::mixes::PersonalMix;
use psytify_core::search::normalize_text;
use psytify_core::snapshot::{
    CatalogView, DjView, DownloadsView, ExternalView, LibraryView, PlaybackView, WrappedReport,
};
use psytify_design::identity::lacquer::{LIP, PAGE, POSTER, SLAB, THROW_SLAB};
use psytify_design::identity::space::{S1, S2, S3, S4, S5, S6, S7};
use psytify_design::identity::typography::BODY;
use psytify_design::sprite;
use psytify_design::tokens::size::TILE_GAP;
use uuid::Uuid;

use self::parts::figures;
use super::mixes_page::mix_covers;
use super::page_list::{new_list, remeasure_header, set_rows};
use super::release_tile::{Label, release_tile};
use super::search_page::source_data;
use super::track_list::{
    RowText, SourceMenu, download_command, download_state, item_playing, now_playing, plays, prefetch,
    with_links,
};
use super::track_menu::TrackMenu;
use super::{ContextMenu, ContextMenuKind, Page, PageEvent};
use crate::components::button::Button;
use crate::components::card::Card;
use crate::components::frame::Frame;
use crate::components::indicators::{PlayState, Skeleton};
use crate::components::page_header::{HeaderArt, PageHeader, hero_button_in, mosaic_urls};
use crate::components::playing_spot::PlayingSpot;
use crate::components::poster::{Cast, Poster, PosterChip};
use crate::components::quick_tile::{QuickArt, QuickTile};
use crate::components::record::{Cut, SleeveAndRecord};
use crate::components::section::title_at;
use crate::components::segments::Segments;
use crate::components::shelf::{Shelf, ShelfPage, Wheel};
use crate::components::source_row::{SourceData, SourceRow};
use crate::components::tile::{AlbumTile, Printed, TILE_PAD};
use crate::components::track_row::{TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::lacquer::{Place, SLAB_PAD, slice, standing};
use crate::motion::{self, Enter};
use crate::theme::md;
use crate::theme::{Ap, DisplayText, IdText, dp, to_dp};

/// The *Riprendi* entries at most (two columns).
const SHORTCUTS: usize = 8;
/// Playlists among the shortcuts.
const SHORTCUT_PLAYLISTS: usize = 3;
/// News on the shelf, and new releases.
const NEWS: usize = 12;
const NEW: usize = 18;
/// The listener's own records the head turns among when nothing is new.
const LEADS: usize = 7;
/// Places of the chart shown, and the page from which they stand in two columns.
const CHART: usize = 10;
const CHART_TWO_FROM: f32 = 760.0;
/// Rows of «Più ascoltati da te».
const TOP: usize = 10;
/// The head's sleeve leaves this much of the page's height to what follows it, within these sides and this share
/// of the page's width: its record needs as much again as it is out.
const HEAD_BELOW: f32 = 468.0;
const HEAD_MIN: f32 = 190.0;
const HEAD_MAX: f32 = 372.0;
const HEAD_SHARE: f32 = 0.32;
/// The gap between the *Riprendi* tiles, the page widths for two and for three of them, and the tile that has
/// room for a groove.
const RESUME_GAP: f32 = 12.0;
const RESUME_TWO_FROM: f32 = 480.0;
const RESUME_THREE_FROM: f32 = 880.0;
const RESUME_GROOVE_FROM: f32 = 300.0;
/// The mixes' own columns: the narrowest sleeve, and the gap.
const MIX_MIN: f32 = 164.0;
const MIX_GAP: f32 = 26.0;

/// The page's shelves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// *Nuove uscite*: what really came out in the last weeks, by artists the listener knows or that are in the charts.
    Releases,
    /// *Scelte a mano*: the playlists the catalogue's editors keep.
    Picks,
    News,
    Artists,
    Mixes,
    Listened,
}

impl Kind {
    const COUNT: usize = 6;

    fn ix(self) -> usize {
        self as usize
    }

    /// Its sleeves are printed with a name: larger, in columns of their own.
    fn is_printed(self) -> bool {
        matches!(self, Self::Mixes | Self::Picks)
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

/// A row after the head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// The catalogue does not answer: said once, under the head.
    Unreachable,
    /// The DJ's card, and the Wrapped's in its season.
    Spotlight,
    Heading(Head),
    /// The tiles of *Riprendi*.
    Resume,
    /// *Le più ascoltate*, with its title.
    Chart,
    Shelf(Kind),
    /// A row of the grid of an open shelf: the covers from this one.
    Grid(Kind, usize),
    Top(usize),
    Listening,
}

/// Whether nobody has listened to anything here yet, nor kept anything. Pure.
fn is_newcomer(library: &LibraryView) -> bool {
    library.recent.is_empty()
        && library.stats.is_empty()
        && library.liked.is_empty()
        && library.followed.is_empty()
        && library.playlists.is_empty()
        && library.saved_albums.is_empty()
}

/// What there is to show, already counted. Pure, so that `plan` can be tested.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Shape {
    shortcuts: usize,
    /// The chart shown.
    chart: Status,
    releases: usize,
    news: usize,
    artists: usize,
    mixes: usize,
    top: usize,
    listened: usize,
    /// Nothing of the catalogue arrived, for the same reason.
    unreachable: bool,
    listening: bool,
    columns: usize,
    /// The mixes and the editors' playlists have their own columns.
    mix_columns: usize,
    open: [bool; Kind::COUNT],
}

impl Shape {
    fn count(&self, kind: Kind) -> usize {
        match kind {
            Kind::Releases => self.releases,
            Kind::Picks => PICKS.len(),
            Kind::News => self.news,
            Kind::Artists => self.artists,
            Kind::Mixes => self.mixes,
            Kind::Listened => self.listened,
        }
    }
}

/// The rows of the Home, in display order. Pure.
fn plan(shape: Shape) -> Vec<Row> {
    let mut rows = Vec::new();
    if shape.unreachable {
        rows.push(Row::Unreachable);
    }
    // What one was listening to comes straight under the head (D-050): the day's quickest click.
    if shape.shortcuts > 0 {
        rows.push(Row::Resume);
    }
    let shelf = |rows: &mut Vec<Row>, kind: Kind| {
        let count = shape.count(kind);
        let columns = if kind.is_printed() { shape.mix_columns } else { shape.columns }.max(1);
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
    // *Creati per te* comes right after *Riprendi*, as the Daily Mix shelf of a streaming Home does (D-037).
    shelf(&mut rows, Kind::Mixes);
    if !shape.unreachable {
        let chart = (shape.chart != Status::Failed).then_some(Row::Chart);
        // Who has nothing of their own yet starts from what everyone listens to; the DJ knows no more of them than that.
        if shape.shortcuts + shape.mixes == 0 {
            rows.extend(chart);
            rows.push(Row::Spotlight);
        } else {
            rows.push(Row::Spotlight);
            rows.extend(chart);
        }
        shelf(&mut rows, Kind::Releases);
        shelf(&mut rows, Kind::Picks);
    }
    shelf(&mut rows, Kind::News);
    shelf(&mut rows, Kind::Artists);
    if shape.top > 0 {
        rows.push(Row::Heading(Head::Top));
        rows.extend((0..shape.top).map(Row::Top));
    }
    shelf(&mut rows, Kind::Listened);
    if shape.listening {
        rows.extend([Row::Heading(Head::Listening), Row::Listening]);
    }
    rows
}

/// Whose music it is: the names (normalised) of the artists the listener follows, plays, likes or played last.
#[derive(Debug, Default)]
struct Theirs(HashSet<String>);

impl Theirs {
    fn of(library: &LibraryView) -> Self {
        let excluded = library.excluded_taste_ids();
        let songs = library
            .stats
            .iter()
            .filter(|stat| stat.plays > 0)
            .map(|stat| &stat.track)
            .chain(library.liked.iter())
            .chain(library.recent.iter())
            .filter(|track| !excluded.contains(&track.id));
        let names = songs.map(|track| track.artist.name.as_str());
        let followed = library.followed.iter().map(|artist| artist.name.as_str());
        Self(names.chain(followed).map(normalize_text).collect())
    }

    fn know(&self, artist: &str) -> bool {
        self.0.contains(&normalize_text(artist))
    }
}

/// The new releases worth a place: those of the listener's artists, then those of whoever is in the charts. The server
/// lists what came out everywhere: the rest would be strangers. `releases` come in the feed's order. Pure.
fn worth_showing<'a>(
    releases: &'a [Release],
    theirs: &Theirs,
    charted: &HashSet<String>,
) -> Vec<&'a Release> {
    let fresh = || releases.iter().filter(|release| release.is_new());
    let known = |release: &&Release| theirs.know(&release.artist.name);
    fresh()
        .filter(known)
        .chain(fresh().filter(|r| !known(r) && charted.contains(&normalize_text(&r.artist.name))))
        .take(NEW)
        .collect()
}

/// The release the head puts forward: the feed's own when it is by an artist the listener knows; else one of their
/// records, another each `day`. Pure.
fn lead_release<'a>(feed: &'a Feed, theirs: &Theirs, day: usize) -> Option<&'a Release> {
    let known = |release: &&Release| theirs.know(&release.artist.name) && release.cover_url.is_some();
    feed.feature.as_ref().filter(known).or_else(|| {
        let own: Vec<&Release> = feed.releases.iter().filter(known).take(LEADS).collect();
        own.get(day % own.len().max(1)).copied()
    })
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

/// The day as a number, to turn what the head shows.
fn day_number() -> usize {
    usize::try_from(psytify_core::novelty::ReleaseDate::today().to_days()).unwrap_or(0)
}

/// «in Italia» on a key is «In Italia». Pure.
fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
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
    /// The first covers of a playlist.
    covers: Vec<SharedString>,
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

/// What the head puts forward.
enum Lead {
    Release(Box<Feature>),
    /// The song at the top of a chart, and whose chart it is («in Italia»).
    First(SourceItem, &'static str),
}

impl Lead {
    /// The title and the artist, normalised.
    fn name(&self) -> (String, String) {
        let (title, artist) = match self {
            Self::Release(feature) => (feature.title.as_ref(), feature.artist.as_ref()),
            Self::First(item, _) => (item.title.as_str(), item.artist.as_str()),
        };
        (normalize_text(title), normalize_text(artist))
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
    /// The catalogue's last tracks: the feed is made from them, so the head waits for them.
    recent: Load<Arc<[Track]>>,
    /// The chart of the listener's country and the world's, and which of the two is on the page.
    own_chart: Load<Arc<SourcePlaylistPage>>,
    world_chart: Load<Arc<SourcePlaylistPage>>,
    whole_world: bool,
    chart_rows: Vec<SourceData>,
    external: Arc<ExternalView>,
    /// A right click on a song of the chart waiting for its track to open the menu.
    source_menu: SourceMenu,
    library: Arc<LibraryView>,
    /// Nobody had listened to anything here when the page opened: its order is the newcomer's until the next visit.
    newcomer: bool,
    downloads: Arc<DownloadsView>,
    dj: Arc<DjView>,
    wrapped: Arc<WrappedReport>,
    personal_mixes: Arc<[PersonalMix]>,
    liked: Arc<HashSet<Uuid>>,
    now: Option<(Uuid, PlayState)>,
    /// The album of the track playing: its cover shows the equaliser.
    now_album: Option<Uuid>,
    lead: Option<Lead>,
    shortcuts: Vec<ShortcutItem>,
    releases: Vec<(Release, ReleaseText)>,
    news: Vec<ReleaseText>,
    mixes: Vec<MixText>,
    top: Arc<[Track]>,
    top_texts: Vec<RowText>,
    /// The listener's own artists, without those the server only suggests.
    artists: Vec<ArtistCard>,
    listened: Arc<[Track]>,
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
            own_chart: snapshot.catalog.charts.own.clone(),
            world_chart: snapshot.catalog.charts.world.clone(),
            whole_world: false,
            chart_rows: Vec::new(),
            external: Arc::clone(&snapshot.external),
            source_menu: SourceMenu::default(),
            library: Arc::clone(&snapshot.library),
            newcomer: is_newcomer(&snapshot.library),
            downloads: Arc::clone(&snapshot.downloads),
            dj: Arc::clone(&snapshot.dj),
            wrapped: Arc::clone(&snapshot.wrapped),
            personal_mixes: Arc::clone(&snapshot.mixes),
            liked: core.read(cx).liked(),
            now: now_playing(&snapshot.playback),
            now_album: now_album(&snapshot.playback),
            lead: None,
            shortcuts: Vec::new(),
            releases: Vec::new(),
            news: Vec::new(),
            mixes: Vec::new(),
            top: Arc::clone(&empty),
            top_texts: Vec::new(),
            artists: Vec::new(),
            listened: empty,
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
        page.rebuild(false);
        page
    }

    /// The Home is in view: the core loads it if needed, and if it is ready it rebuilds the feed when the listens
    /// have changed.
    pub fn show(&mut self, cx: &mut Context<Self>) {
        let core = self.core.read(cx);
        core.catalog(CatalogCmd::Ensure(Resource::Home));
        core.catalog(CatalogCmd::Ensure(Resource::Charts));
    }

    /// The page comes into view: its sections enter, rising unless it came from Back or Forward.
    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.newcomer = is_newcomer(&self.library);
        self.rebuild(false);
        self.enter = Enter::begin(rise, cx);
        cx.notify();
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        let snapshot = core.read(cx).snapshot();
        let mut rebuild = false;
        let mut dirty = false;
        // The listener played, liked or followed something: the record at the head stays.
        let mut acted = false;
        if changed.catalog {
            let skeleton = self.waiting();
            let taken = self.take(&snapshot.catalog);
            // The content lands after the skeletons: the sections enter staggered, like a page.
            if taken && skeleton && !self.waiting() {
                self.enter = Enter::begin(true, cx);
            }
            rebuild |= taken;
        }
        if changed.library && !Arc::ptr_eq(&snapshot.library, &self.library) {
            let prev = &self.library;
            let next = &snapshot.library;
            acted = !prev.recent.same(&next.recent)
                || !prev.stats.same(&next.stats)
                || !prev.liked.same(&next.liked)
                || !prev.playlists.same(&next.playlists)
                || !prev.saved_albums.same(&next.saved_albums)
                || !prev.followed.same(&next.followed);
            let structural = acted
                || !Arc::ptr_eq(&prev.feed, &next.feed)
                || prev.unread_news != next.unread_news
                || prev.news_seen != next.news_seen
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
        if changed.external && !Arc::ptr_eq(&snapshot.external, &self.external) {
            // The rows of the chart say which of its songs is on its way.
            dirty |= snapshot.external.imports != self.external.imports;
            dirty |= snapshot.external.missing != self.external.missing;
            self.external = Arc::clone(&snapshot.external);
            if let Some(menu) = self.source_menu.arrived(&self.external.links) {
                cx.emit(PageEvent::TrackMenu(Box::new(menu)));
            }
        }
        if !Arc::ptr_eq(&snapshot.mixes, &self.personal_mixes) {
            self.personal_mixes = Arc::clone(&snapshot.mixes);
            rebuild = true;
        }
        if !Arc::ptr_eq(&snapshot.dj, &self.dj) {
            self.dj = Arc::clone(&snapshot.dj);
            dirty = true;
        }
        if !Arc::ptr_eq(&snapshot.wrapped, &self.wrapped) {
            self.wrapped = Arc::clone(&snapshot.wrapped);
            dirty = true;
        }
        if changed.downloads && !Arc::ptr_eq(&snapshot.downloads, &self.downloads) {
            self.downloads = Arc::clone(&snapshot.downloads);
            // Only the track rows show the download status.
            dirty |= !self.top.is_empty() || self.lead.is_some();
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
            self.rebuild(acted);
        }
        if rebuild || dirty {
            cx.notify();
        }
    }

    /// The head cannot say yet what it puts forward.
    fn waiting(&self) -> bool {
        let coming = |status| status == Status::Loading;
        coming(Status::of(&self.recent)) || (self.lead.is_none() && coming(Status::of(&self.own_chart)))
    }

    /// Takes the catalogue's sections; `true` if one has changed. A section asked again (a play may bring new songs into
    /// the catalogue) stays on the page until its answer: only the first load is a skeleton.
    fn take(&mut self, catalog: &CatalogView) -> bool {
        let mut changed = replace_section(&mut self.recent, &catalog.home.recent);
        changed |= replace_section(&mut self.own_chart, &catalog.charts.own);
        changed |= replace_section(&mut self.world_chart, &catalog.charts.world);
        changed
    }

    /// The chart on the page.
    fn chart_load(&self) -> &Load<Arc<SourcePlaylistPage>> {
        if self.whole_world { &self.world_chart } else { &self.own_chart }
    }

    fn chart_kind(&self) -> Chart {
        if self.whole_world { editorial::WORLD } else { editorial::own_chart() }
    }

    /// Rebuilds the texts and rows: when the data, the columns or a shelf opens, they change.
    /// The rows and their texts again. With `keep_lead` the record at the head stays, if there is one.
    fn rebuild(&mut self, keep_lead: bool) {
        let library = Arc::clone(&self.library);
        let feed = Arc::clone(&library.feed);
        let theirs = Theirs::of(&library);
        if !(keep_lead && self.lead.is_some()) {
            self.lead = lead_release(&feed, &theirs, day_number())
                .map(|release| Lead::Release(Box::new(Feature::of(release))))
                .or_else(|| {
                    let first = self.own_chart.ready()?.items.first()?.clone();
                    Some(Lead::First(first, editorial::own_chart().place))
                });
        }
        let charted: HashSet<String> = [&self.own_chart, &self.world_chart]
            .into_iter()
            .filter_map(|chart| chart.ready())
            .flat_map(|chart| &chart.items)
            .map(|item| normalize_text(&item.artist))
            .collect();
        self.chart_rows = self.chart_load().ready().map_or_else(Vec::new, |chart| {
            chart.items.iter().take(CHART).enumerate().map(|(ix, item)| source_data(ix, item)).collect()
        });
        // The feed's artists end with some of the server's, to fill the row (they come with their songs): not here.
        self.artists = feed.artists.iter().filter(|card| card.tracks == 0).cloned().collect();
        self.shortcuts = self.shortcut_items(&library);
        let seen = library.news_seen.as_str();
        self.releases = worth_showing(&feed.releases, &theirs, &charted)
            .into_iter()
            .map(|release| {
                // «Nuovo» only for what the news of your artists has not shown yet.
                let news = feed.news.iter().any(|item| item.id == release.id);
                (release.clone(), ReleaseText::of(release, news && release.is_unseen(seen)))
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
        let own = |count: usize| if self.newcomer { 0 } else { count };
        self.rows = plan(Shape {
            shortcuts: own(self.shortcuts.len()),
            chart: Status::of(self.chart_load()),
            releases: self.releases.len(),
            news: own(self.news.len()),
            artists: own(self.artists.len()),
            mixes: own(self.mixes.len()),
            top: own(self.top.len()),
            listened: own(self.listened.len()),
            unreachable: one_failure(&self.recent, &self.own_chart, &self.world_chart),
            listening: self.listening.is_some() && !self.newcomer,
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
                covers: Vec::new(),
                title: "Brani che ti piacciono".into(),
                detail: set_meta("Playlist", heard, library.liked.len()).into(),
                target: ShortcutTarget::Liked,
            });
        }
        for playlist in library.playlists.iter().take(SHORTCUT_PLAYLISTS) {
            let heard = heard(&playlist.tracks, &played);
            items.push(ShortcutItem {
                cover: playlist.art_url().map(SharedString::from),
                covers: mosaic_urls(
                    std::iter::once(playlist.art_url().as_deref())
                        .chain(playlist.tracks.iter().map(|track| track.cover_url.as_deref())),
                ),
                title: playlist.name.clone().into(),
                detail: set_meta("Playlist", heard, playlist.tracks.len()).into(),
                target: ShortcutTarget::Playlist(playlist.id),
            });
        }
        // What the head already offers is not offered again under it.
        let head = self.lead.as_ref().map(Lead::name);
        let recent = library.recent.iter().filter(|track| {
            head.as_ref() != Some(&(normalize_text(&track.title), normalize_text(&track.artist.name)))
        });
        for track in recent {
            if items.len() >= SHORTCUTS {
                break;
            }
            items.push(ShortcutItem {
                cover: track.cover_url.clone().map(SharedString::from),
                covers: Vec::new(),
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
            Kind::Artists => self.artists.len(),
            Kind::Mixes => self.mixes.len(),
            Kind::Listened => self.listened.len(),
            Kind::Picks => PICKS.len(),
        }
    }

    fn shelf_page(&self, kind: Kind) -> ShelfPage {
        ShelfPage::new(self.shelves[kind.ix()].start, self.grid_of(kind).0, self.kind_count(kind))
    }

    /// The columns of a shelf and the side of its covers.
    fn grid_of(&self, kind: Kind) -> (usize, f32) {
        if kind.is_printed() {
            mix_grid(self.frame.inner)
        } else {
            (self.frame.grid.columns, self.frame.grid.tile)
        }
    }

    /// The gap between the covers of a shelf.
    fn gap_of(kind: Kind) -> f32 {
        if kind.is_printed() { MIX_GAP } else { TILE_GAP }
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
            self.rebuild(true);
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
        self.rebuild(true);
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

    /// Plays the chart from `start` on, or pauses if that song is the one playing.
    fn play_chart(&self, start: usize, cx: &gpui::App) {
        let Some(chart) = self.chart_load().ready() else { return };
        self.play_items(&chart.items, start, cx);
    }

    fn play_items(&self, items: &[SourceItem], start: usize, cx: &gpui::App) {
        let core = self.core.read(cx);
        let playing = items.get(start).and_then(|item| item_playing(&self.external.links, item, self.now));
        if playing.is_some() {
            core.playback(PlaybackCmd::Toggle);
        } else {
            core.external(ExternalCmd::PlayItems { items: Arc::from(items), start });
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

    /// The head: the feature, or the greeting alone when there is none.
    fn head(&self, cx: &mut Context<Self>) -> AnyElement {
        // By night the head is a slab: its own air comes out of the same height.
        let slab = crate::components::page_header::stand_inset();
        let side = head_side(self.width() - slab, self.height - slab);
        let lead = match &self.lead {
            Some(Lead::Release(feature)) => Some(self.feature(feature, side, cx)),
            // Not the chart's song and then a record of theirs a moment later.
            Some(Lead::First(item, place)) if !matches!(self.recent, Load::Idle | Load::Loading) => {
                Some(self.chart_first(item, place, side, cx))
            }
            _ => None,
        };
        if let Some(header) = lead {
            return header.into_any_element();
        }
        if self.waiting() || matches!(self.recent, Load::Idle | Load::Loading) {
            return PageHeader::loading_first_words(side, self.frame.inner, self.frame.margin)
                .into_any_element();
        }
        div()
            .w_full()
            .px(dp(self.frame.margin))
            .pt(dp(S6))
            .pb(dp(S4))
            .display(POSTER.at(72.0))
            .text_color(md::on_surface())
            .child(greeting(psytify_core::config::taste::local_hour()))
            .into_any_element()
    }

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match *self.rows.get(ix)? {
            Row::Spotlight => self.spotlight(cx),
            Row::Heading(head) => self.heading(head, cx),
            Row::Resume => self.resume(cx),
            Row::Unreachable => self.unreachable_poster(cx),
            Row::Chart => self.chart(cx),
            Row::Shelf(kind) => self.shelf(kind, cx),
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
                let place = Place::of(position, self.top.len());
                div()
                    .px(dp(self.frame.margin))
                    .pb(dp(if place.last { S7 } else { 0.0 }))
                    .child(slice(place, self.top_row_track(position, cx)?))
                    .into_any_element()
            }
            Row::Listening => self.listening()?,
        })
    }

    /// The song at the top of the chart, for who has no music of their own here yet.
    fn chart_first(
        &self,
        item: &SourceItem,
        place: &'static str,
        side: f32,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        let cover = item.cover_url.clone().map(SharedString::from);
        let world = cover.as_ref().and_then(|url| crate::covers::Covers::world(url, cx));
        let look = crate::world::lit_of(world.unwrap_or_else(crate::world::current_ix));
        let playing = item_playing(&self.external.links, item, self.now);
        let hello = greeting(psytify_core::config::taste::local_hour());
        let length = item.duration_ms.map(format::clock_ms).unwrap_or_default();
        PageHeader::new(HeaderArt::Cover(cover), format!("{hello} · Numero 1 {place}"), item.title.clone())
            .first_words(side)
            .look(look)
            .room(self.frame.inner)
            .margin(self.frame.margin)
            .meta(format!("{} · {length}", item.artist))
            .playing(is_on(playing))
            .play(
                "home-first-play",
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    let Some(chart) = this.own_chart.ready() else { return };
                    this.play_items(&chart.items, 0, cx);
                }),
            )
            .action(
                hero_button_in(look, "home-first-open", sprite::ICON_CHEVRON_RIGHT)
                    .tooltip("Apri la classifica", None)
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::OpenSource(Box::new(editorial::own_chart().sheet())));
                    })),
            )
    }

    /// *Le più ascoltate*: the title with its two charts, then the first places on one slab, read down the columns.
    fn chart(&self, cx: &mut Context<Self>) -> AnyElement {
        let margin = self.frame.margin;
        let own = editorial::own_chart();
        let mut head = title_at("Le più ascoltate".into(), margin);
        if own != editorial::WORLD {
            let places = [own.place, editorial::WORLD.place].map(upper_first);
            head = head.child(
                Segments::new("home-chart", places, usize::from(self.whole_world))
                    .table()
                    .waiting(Status::of(self.chart_load()) == Status::Loading)
                    .on_select({
                        let page = cx.entity().downgrade();
                        move |ix, _, cx| {
                            page.update(cx, |this, cx| {
                                this.whole_world = ix == 1;
                                this.rebuild(true);
                                cx.notify();
                            })
                            .ok();
                        }
                    }),
            );
        }
        let head =
            head.child(div().flex_1()).child(Button::new("home-chart-all", "Mostra tutta").ghost().on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    cx.emit(PageEvent::OpenSource(Box::new(this.chart_kind().sheet())));
                }),
            ));
        let columns = if self.frame.inner >= CHART_TWO_FROM { 2 } else { 1 };
        let each = CHART / columns;
        let columns = (0..columns).map(|column| {
            let rows = (column * each..(column + 1) * each).filter_map(|place| self.chart_row(place, cx));
            div().flex_1().min_w_0().flex().flex_col().children(rows.collect::<Vec<_>>())
        });
        let slab = Card::new()
            .flush()
            .child(div().w_full().flex().gap(dp(S5)).p(dp(SLAB_PAD)).children(columns.collect::<Vec<_>>()));
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(head)
            .child(div().px(dp(margin)).pb(dp(S7)).child(slab))
            .into_any_element()
    }

    /// The song at a place of the chart, or its empty place while the chart is on its way.
    fn chart_row(&self, place: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(chart) = self.chart_load().ready() else {
            let line = |w: f32, h: f32| Skeleton::new(w, h);
            return Some(
                div()
                    .h(dp(crate::md::ROW_H))
                    .flex()
                    .items_center()
                    .gap(dp(S4))
                    .pl(dp(S6 + S4))
                    .child(line(40.0, 40.0))
                    .child(
                        div().flex().flex_col().gap(dp(S2)).child(line(150.0, 12.0)).child(line(90.0, 10.0)),
                    )
                    .into_any_element(),
            );
        };
        let item = chart.items.get(place)?;
        let row = SourceRow::new(("home-chart-row", place), self.chart_rows.get(place)?.clone())
            .place()
            .busy(self.external.opening(item.source, &item.id))
            .missing(self.external.is_missing(item.source, &item.id))
            .playing(item_playing(&self.external.links, item, self.now), &self.spot)
            .on_rest(prefetch(&self.core, item))
            .on_menu(cx.listener({
                let item = item.clone();
                move |this, event: &ClickEvent, _, cx| {
                    let links = Arc::clone(&this.external.links);
                    if let Some(menu) = this.source_menu.ask(&this.core, &item, event.position(), &links, cx)
                    {
                        cx.emit(PageEvent::TrackMenu(Box::new(menu)));
                    }
                }
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if plays(event) {
                    this.play_chart(place, cx);
                }
            }));
        Some(row.into_any_element())
    }

    /// The feed's feature: what it is, who plays it, the title, the key and the actions. A click on the sleeve opens it.
    fn feature(&self, feature: &Feature, side: f32, cx: &mut Context<Self>) -> PageHeader {
        let release = &feature.release;
        // The head is a slab in the record's own world.
        let world = feature.cover.as_ref().and_then(|url| crate::covers::Covers::world(url, cx));
        let look = crate::world::lit_of(world.unwrap_or_else(crate::world::current_ix));
        let hero_button = |id: &'static str, icon: &'static str| hero_button_in(look, id, icon);
        let playing = self.release_playing(release);
        let (artist, official_artist) = (release.artist.id, release.official_artist());
        let (play, open) = (release.clone(), release.clone());
        let mut header = PageHeader::new(
            HeaderArt::Cover(feature.cover.clone()),
            SharedString::from(format!(
                "{} · {}",
                greeting(psytify_core::config::taste::local_hour()),
                feature.kicker
            )),
            feature.title.clone(),
        )
        .first_words(side)
        .look(look)
        .room(self.frame.inner)
        .margin(self.frame.margin)
        .meta(feature.meta.clone())
        .playing(is_on(playing))
        .art_click(
            "home-feature-cover",
            cx.listener(move |this, _: &ClickEvent, _, cx| this.open_release(&open, cx)),
        )
        .cut(Cut::album(&release.tracks.iter().map(Track::duration).collect::<Vec<_>>()))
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
        header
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
            Kind::Releases => "Nuove uscite".into(),
            Kind::Picks => "Scelte a mano".into(),
            Kind::News if self.library.unread_news > 0 => "Novità dai tuoi artisti · da ascoltare".into(),
            Kind::News => "Novità dai tuoi artisti".into(),
            Kind::Artists => "I tuoi artisti".into(),
            Kind::Mixes => "Creati per te".into(),
            Kind::Listened => "Ascoltati di recente".into(),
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
                let art = match &item.target {
                    // Three kinds of thing, three shapes: a heart, a crate, a record on its way out.
                    ShortcutTarget::Liked => QuickArt::Heart,
                    ShortcutTarget::Playlist(_) => QuickArt::Crate(item.covers.clone()),
                    ShortcutTarget::Track(_) => QuickArt::Record(item.cover.clone()),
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

    /// No answer from the catalogue: Kaki says it, with the two things that can be done.
    fn unreachable_poster(&self, cx: &mut Context<Self>) -> AnyElement {
        let reason = match &self.recent {
            Load::Failed(error) => error.to_string(),
            _ => "Riprova tra poco.".to_owned(),
        };
        let poster = Poster::new(
            "home-unreachable",
            self.frame.inner,
            Cast::Dj { speaking: false },
            "Il catalogo non risponde",
            reason,
        )
        .action(
            Button::new("home-retry", "Riprova")
                .primary()
                .large()
                .icon(crate::md::icons::ICON_RESTART)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    let core = this.core.read(cx);
                    core.catalog(CatalogCmd::Retry(Resource::Home));
                    core.catalog(CatalogCmd::Retry(Resource::Charts));
                })),
        )
        .foot(PosterChip::new(
            "home-offline-downloads",
            "Ascolta i brani scaricati",
            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Downloads))),
        ));
        // Padding, not a margin: the list measures a row without its margins, and what follows would touch it.
        div()
            .w_full()
            .flex_none()
            .px(dp(self.frame.margin))
            .pt(dp(S4))
            .pb(dp(S7))
            .child(poster)
            .into_any_element()
    }

    fn shelf(&self, kind: Kind, cx: &mut Context<Self>) -> AnyElement {
        let page = self.shelf_page(kind);
        let tiles: Vec<AnyElement> =
            page.range().filter_map(|position| self.tile(kind, position, cx)).collect();
        let (paged, wheeled) = (cx.entity().downgrade(), cx.entity().downgrade());
        let mut shelf = Shelf::new(("home-shelf", kind.ix()), self.kind_title(kind), page)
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
                let (release, text) = self.releases.get(position)?;
                let (open, play, menu_release) = (release.clone(), release.clone(), release.clone());
                let mut tile = AlbumTile::new(id, text.title.clone(), text.subtitle.clone())
                    .cover_url(text.cover.clone())
                    .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_release(&play, cx)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_release(&open, cx)))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        Self::release_menu(&menu_release, event.position(), cx);
                    }));
                if text.new {
                    tile = tile.badge("Nuovo");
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
                    tile = tile.badge("Nuovo");
                }
                match self.release_playing(release) {
                    Some(state) => tile.playing_at(state, &self.spot),
                    None => tile,
                }
            }
            Kind::Artists => {
                let card = self.artists.get(position)?;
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
                let worlds = super::mixes_page::mix_worlds(&self.personal_mixes, cx);
                let printed = Printed {
                    world: worlds.get(position).copied().unwrap_or(position),
                    title: mix.title.clone(),
                    faces: mix.covers.clone(),
                };
                let tile = AlbumTile::new(id, mix.title.clone(), mix.subtitle.clone())
                    .side(self.grid_of(kind).1)
                    .printed(printed)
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
                return Some(tile.into_any_element());
            }
            Kind::Picks => {
                let pick = PICKS.get(position)?;
                let label = Label { title: pick.name.into(), detail: pick.owner.into(), cover_url: None };
                let place = (position, self.grid_of(kind).1);
                let tile = release_tile(id, &pick.sheet(), label, place, &self.core, cx);
                return Some(tile.into_any_element());
            }
            Kind::Listened => {
                let tracks = &self.listened;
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
        };
        Some(tile.side(self.frame.grid.tile).into_any_element())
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

    /// The DJ, presented by Kaki, and the Wrapped in its season.
    fn spotlight(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut column =
            div().w_full().flex().flex_col().gap(dp(S6)).child(self.dj_card(self.frame.inner, cx));
        // The Wrapped's card is there only in its season (28 November to 15 January), and once there is a year to tell.
        if psytify_core::wrapped::wrapped_available() && !self.wrapped.is_empty() {
            column = column.child(self.wrapped_card(cx));
        }
        div().px(dp(self.frame.margin)).pt(dp(S4)).pb(dp(S7)).child(column).into_any_element()
    }

    /// The DJ's card: what it does, the key, and three things to ask it for in one click.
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

    /// The Wrapped's card: a slab in the world of the year's first artist.
    fn wrapped_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let first = self
            .wrapped
            .top_artists
            .first()
            .and_then(|a| a.cover_url.clone())
            .or_else(|| self.wrapped.top_tracks.first().and_then(|t| t.track.cover_url.clone()))
            .map(SharedString::from);
        let world = first.as_ref().and_then(|url| crate::covers::Covers::world(url, cx));
        // In the colour of the table the card would not be seen.
        let table = crate::world::current_ix();
        let world = super::mixes_page::round_the_wheel(world.unwrap_or(table)).find(|world| *world != table);
        let look = crate::world::lit_of(world.unwrap_or(table));
        let planes = &look.planes;
        let mins = format::total(self.wrapped.total_minutes.saturating_mul(60_000));
        let plays = match self.wrapped.total_plays {
            1 => "1 ascolto".to_owned(),
            plays => format!("{plays} ascolti"),
        };
        let body = SharedString::from(format!("{mins} · {plays} · Aura: {}", self.wrapped.aura.label()));
        let meta: SharedString = match self.wrapped.top_artists.first() {
            Some(artist) => format!("Artista n. 1: {}", artist.name).into(),
            None => format!("Riepilogo musicale {}", self.wrapped.year).into(),
        };
        let line =
            |text: SharedString, color| div().id_type(BODY).text_color(md::c(color)).truncate().child(text);
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(dp(S1))
            .child(
                div()
                    .display(PAGE)
                    .text_color(md::c(planes.text))
                    .child(format!("Il tuo {}", self.wrapped.year)),
            )
            .child(line(body, planes.text))
            .child(line(meta, planes.soft))
            .child(
                div().pt(dp(S3)).flex().child(
                    Button::new("home-wrapped-open", "Scopri il tuo anno")
                        .primary()
                        .large()
                        .look(look)
                        .icon(sprite::ICON_SPARKLE)
                        .on_click(
                            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Wrapped))),
                        ),
                ),
            );
        // Lit in its own colour on the table: its lip is that colour in the shade.
        let lip = md::c(md::lerp(planes.room, planes.text, 0.42));
        let art = SleeveAndRecord::new(PROMO_ART, first).out(0.34).look(look);
        gpui::InteractiveElement::id(div(), "home-wrapped-card")
            .w_full()
            .rounded(dp(SLAB))
            .bg(md::c(planes.room))
            .shadow(standing(THROW_SLAB, LIP, lip, md::c(md::planes().shadow)))
            .p(dp(S5))
            .flex()
            .items_center()
            .gap(dp(S6))
            .child(words)
            .child(div().flex_none().pr(dp(S3)).child(art))
            .cursor_pointer()
            .on_press(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Wrapped))))
            .into_any_element()
    }
}

/// The sleeve on the Wrapped's card.
const PROMO_ART: f32 = 148.0;

/// The section of each row, for the staggered enter: a heading, a shelf, a card and the chart each start one (0 is the
/// head).
fn sections(rows: &[Row]) -> Vec<usize> {
    let mut section = 0;
    rows.iter()
        .map(|row| {
            section += usize::from(matches!(
                row,
                Row::Unreachable
                    | Row::Resume
                    | Row::Spotlight
                    | Row::Chart
                    | Row::Heading(_)
                    | Row::Shelf(_)
            ));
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
    use crate::components::quick_tile::QUICK_H;

    fn ready() -> Shape {
        Shape { chart: Status::Ready, columns: 4, mix_columns: 4, ..Shape::default() }
    }

    #[test]
    fn who_listens_here_already_finds_their_own_music_first() {
        let rows = plan(Shape {
            shortcuts: 3,
            releases: 6,
            news: 1,
            artists: 2,
            mixes: 1,
            top: 2,
            listened: 1,
            listening: true,
            ..ready()
        });
        assert_eq!(
            rows,
            vec![
                Row::Resume,
                Row::Shelf(Kind::Mixes),
                Row::Spotlight,
                Row::Chart,
                Row::Shelf(Kind::Releases),
                Row::Shelf(Kind::Picks),
                Row::Shelf(Kind::News),
                Row::Shelf(Kind::Artists),
                Row::Heading(Head::Top),
                Row::Top(0),
                Row::Top(1),
                Row::Shelf(Kind::Listened),
                Row::Heading(Head::Listening),
                Row::Listening,
            ]
        );
    }

    #[test]
    fn who_is_new_starts_from_what_everyone_listens_to() {
        let rows = plan(ready());
        assert_eq!(rows, vec![Row::Chart, Row::Spotlight, Row::Shelf(Kind::Picks)]);
        // While the chart is on its way its place is kept; without it the rest closes up.
        assert_eq!(plan(Shape { chart: Status::Loading, ..ready() })[0], Row::Chart);
        assert!(!plan(Shape { chart: Status::Failed, ..ready() }).contains(&Row::Chart));
    }

    #[test]
    fn a_catalogue_that_does_not_answer_is_said_once_at_the_top() {
        let rows = plan(Shape {
            chart: Status::Failed,
            unreachable: true,
            shortcuts: 2,
            top: 1,
            releases: 3,
            columns: 4,
            ..Shape::default()
        });
        assert_eq!(rows.first(), Some(&Row::Unreachable));
        assert!(rows.contains(&Row::Resume) && rows.contains(&Row::Top(0)), "what is on this computer stays");
        let gone = [Row::Chart, Row::Spotlight, Row::Shelf(Kind::Picks), Row::Shelf(Kind::Releases)];
        assert!(!rows.iter().any(|row| gone.contains(row)), "{rows:?}");
        let err: Load<()> = Load::Failed(psytify_core::error::AppError::Network);
        let other: Load<()> = Load::Failed(psytify_core::error::AppError::Timeout);
        assert!(one_failure(&err, &err, &err));
        assert!(!one_failure(&err, &other, &err));
        assert!(!one_failure(&err, &Load::<()>::Loading, &err));
    }

    /// A single by `artist` that came out today, or that is only in the catalogue.
    fn release(n: u128, artist: &str, new: bool) -> Release {
        let today = psytify_core::novelty::ReleaseDate::today();
        let mut track = psytify_core::api::models::fixtures::track(n);
        track.artist.name = artist.to_owned();
        track.album = None;
        track.cover_url = Some(format!("https://cdn.example/{n}.jpg"));
        track.released_on = Some(if new { today.iso() } else { "1980-07-25".to_owned() });
        psytify_core::feed::releases(&[track], today).remove(0)
    }

    #[test]
    fn a_strangers_release_has_no_place_on_the_home() {
        let theirs = Theirs(HashSet::from(["geolier".to_owned()]));
        let charted = HashSet::from(["sfera ebbasta".to_owned()]);
        let all = [
            release(1, "Di passaggio", true),
            release(2, "Sfera Ebbasta", true),
            release(3, "Geolier", true),
            release(4, "Geolier", false),
        ];
        let names: Vec<&str> =
            worth_showing(&all, &theirs, &charted).iter().map(|r| r.artist.name.as_str()).collect();
        assert_eq!(
            names,
            ["Geolier", "Sfera Ebbasta"],
            "theirs first, then the charts', and only what is new"
        );
    }

    #[test]
    fn the_head_never_puts_forward_what_somebody_else_listened_to() {
        let mine = Theirs(HashSet::from(["geolier".to_owned()]));
        let feed = Feed {
            feature: Some(release(1, "AC/DC", true)),
            releases: vec![
                release(1, "AC/DC", true),
                release(2, "Geolier", false),
                release(3, "Geolier", false),
            ],
            ..Feed::default()
        };
        let lead = |day| lead_release(&feed, &mine, day).map(|r| r.tracks[0].id);
        assert_ne!(lead(0), lead(1), "one of theirs a day");
        assert_eq!(lead(0), lead(2));
        assert!(lead_release(&feed, &Theirs::default(), 0).is_none(), "the chart leads for who is new");
        let own = Feed { feature: Some(release(4, "Geolier", true)), ..Feed::default() };
        assert!(lead_release(&own, &mine, 5).is_some_and(Release::is_new));
    }

    #[test]
    fn a_place_reads_as_a_key() {
        assert_eq!(upper_first("in Italia"), "In Italia");
        assert_eq!(upper_first(""), "");
    }

    #[test]
    fn an_open_shelf_becomes_rows_of_whole_tiles() {
        let mut open = [false; Kind::COUNT];
        open[Kind::News.ix()] = true;
        let rows = plan(Shape { news: 9, open, ..ready() });
        let grid: Vec<Row> = rows.iter().copied().filter(|row| matches!(row, Row::Grid(..))).collect();
        assert_eq!(grid, vec![Row::Grid(Kind::News, 0), Row::Grid(Kind::News, 4), Row::Grid(Kind::News, 8)]);
        assert!(rows.contains(&Row::Heading(Head::Kind(Kind::News))));
        // If the covers fit in one row, open or not it is a shelf.
        let rows = plan(Shape { news: 3, open, ..ready() });
        assert!(rows.contains(&Row::Shelf(Kind::News)));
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
        assert!((head_side(1100.0, 734.0) - 266.0).abs() < 0.01);
        assert!((head_side(700.0, 452.0) - HEAD_MIN).abs() < 0.01, "a low window");
        assert!((head_side(500.0, 900.0) - 160.0).abs() < 0.01, "a narrow page");
        assert!((head_side(2000.0, 1300.0) - HEAD_MAX).abs() < 0.01, "a large window");
        // Head, Riprendi and a mix's name fit in the smallest window.
        const { assert!(HEAD_MIN + S7 + QUICK_H < 452.0) };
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
