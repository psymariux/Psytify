//! «Cerca»: variable-height editorial search page (`ListState`), with filter chips, a hero split («Risultato migliore» +
//! the first songs), horizontal shelves / tile grids for artists, albums and playlists, and the lists of songs.
//!
//! The server's answer and the official catalogue's are one ([`Answers`]): a song, an artist or an album is there once,
//! and what only shares a word with the query is left out. The page waits for both, a moment at the most
//! ([`PATIENCE`]), so that what is shown does not move. The playlists of other listeners are under their chip only.
//!
//! Typing happens in the title bar / search field (`Shell`), which sends `CatalogCmd::SearchInput` on
//! every key: the 300 ms debounce and «the last search wins» belong to the core.
//!
//! A pasted link to a YouTube video offers «Riproduci da YouTube» (`PageEvent::PlayVideoLink`).
//! A pasted playlist link of a supported service (`import_link::playlist_link`) is not searched and
//! offers «Importa questa playlist» (`PageEvent::ImportLink`).

use crate::components::press::Press as _;
use std::collections::HashSet;
use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, Entity, InteractiveElement, IntoElement, ListAlignment, ListState,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, list,
};
use psytify_core::api::{
    AlbumSummary, ArtistSummary, DiscoverItem, MetaArtist, SearchResults, SourceItem, SourceKind,
    SourcePlaylist, Track,
};
use psytify_core::catalog::{EXPLORE_GENRES, ExploreGenre, Load};
use psytify_core::command::{CatalogCmd, ExternalCmd, LibraryCmd, PlaybackCmd};
use psytify_core::config::taste::SavedAlbum;
use psytify_core::import_link::{extract_playlist_link, extract_video_link};
use psytify_core::search::{
    Answers, Best, FoundAlbum, FoundArtist, LocalSearchResults, Official, Song, local_search,
};
use psytify_core::shared::Shared;
use psytify_core::snapshot::{CatalogView, DownloadsView, ExternalView, LibraryView, SearchView};
use psytify_design::brand;
use psytify_design::identity;
use psytify_design::identity::lacquer::{CARD, GAP, PAGE, POSTER, SECTION, THROW_CARD};
use psytify_design::identity::typography::{BODY, METADATA, SECONDARY_BODY};
use psytify_design::sprite;
use psytify_design::tokens::color::TEXT_ERROR;
use psytify_design::tokens::motion::MOTION_LIFT;
use psytify_design::tokens::size::{TILE_GAP, tile_grid};
use psytify_design::tokens::space::{SPACE_2, SPACE_3, SPACE_4, SPACE_5, SPACE_6};
use psytify_design::tokens::type_::TYPE_BODY;
use uuid::Uuid;

use super::page_frame::PageFrame;
use super::release_tile::{Label, pick_world, printed_world, release_tile};
use super::track_list::{download_command, download_state, with_links};
use super::track_menu::TrackMenu;
use super::{ContextMenu, ContextMenuKind, Page, PageEvent, play_state};
use crate::components::badge::{Badge, BadgeKind};
use crate::components::button::Button;
use crate::components::card::Card;
use crate::components::control::{Preview, wire, with_click};
use crate::components::frame::Frame;
use crate::components::indicators::{LoadingIndicator, PlayState};
use crate::components::list_row::{ListRow, RowArt};
use crate::components::overlay::EmptyState;
use crate::components::playing_spot::PlayingSpot;
use crate::components::record::{Record, SleeveAndRecord};
use crate::components::section::{Note, note_at, title_meta_at};
use crate::components::shelf::{Shelf, ShelfPage, Wheel};
use crate::components::source_row::{SourceData, SourceRow};
use crate::components::tile::{AlbumTile, Cover, Printed, TILE_PAD};
use crate::components::tooltip::with_tooltip;
use crate::components::track_row::{TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::chip::Chip;
use crate::md::icons::{self, Glyph, Icon};
use crate::md::lacquer::{Place, SLAB_PAD, slice, sun};
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::{DisplayText as _, IdText, TitleRoom, TypeStyle, col, dp, fit_title, md, r, title_block};

const SPOTIFY_GLYPH: Glyph = Glyph::from_static("brand/spotify", brand::SPOTIFY);
const YOUTUBE_GLYPH: Glyph = Glyph::from_static("brand/youtube", brand::YOUTUBE);

/// Songs listed in «Tutto» after those beside the best result: the others are under «Brani».
const MORE_SONGS: usize = 10;
/// How long the page waits for the slower of the two answers before showing the first.
const PATIENCE: std::time::Duration = std::time::Duration::from_millis(1400);
/// Maximum artists, albums, and playlists kept per section.
const CARDS: usize = 18;
/// Top tracks shown alongside «Risultato migliore» in the hero split.
const HERO_TRACKS: usize = 5;
/// Inner width threshold (dp) where «Risultato migliore» and «Brani» sit side-by-side.
const HERO_SPLIT_MIN: f32 = 880.0;
/// The best result's card: as tall as the five songs beside it, the side of its sleeve, how far its record is out, and
/// the title's largest size and height.
const HERO_CARD_H: f32 = HERO_TRACKS as f32 * crate::md::ROW_H + 2.0 * SLAB_PAD;
const HERO_COVER_SIDE: f32 = 156.0;
/// The same card over the songs, in a narrow window: only as tall as its sleeve asks.
const HERO_LOW_H: f32 = HERO_COVER_SIDE + 2.0 * SPACE_4;
/// What the line under the title and the key take of the card's height, margins included.
const HERO_FOOT_H: f32 = 108.0;
const HERO_OUT: f32 = 0.34;
const HERO_TITLE: (f32, f32) = (52.0, 128.0);
/// The best result's card beside the songs: its share of the row and the least it takes.
const HERO_CARD_SHARE: f32 = 0.42;
const HERO_CARD_MIN: f32 = 440.0;
/// Alone on the page it stops here.
const HERO_CARD_MAX: f32 = 620.0;
/// Tile side bounds (dp) for Search artist, album, and playlist shelves/grids.
const TILE_MIN_SIDE: f32 = 152.0;
const TILE_MAX_SIDE: f32 = 164.0;
/// Overdraw margin (dp) for GPUI's variable-height `list`.
const LIST_OVERDRAW: f32 = 360.0;

/// The sections, for headers, shelves, and filter chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Songs,
    /// The songs after those beside the best result.
    MoreSongs,
    Artists,
    Albums,
    /// The playlists an editor keeps.
    Playlists,
    /// The other listeners' playlists.
    Shared,
    LocalTracks,
    LocalPlaylists,
    Archive,
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Self::Songs => "Brani",
            Self::MoreSongs => "Altri brani",
            Self::Artists => "Artisti",
            Self::Albums => "Album",
            Self::Playlists => "Playlist",
            Self::Shared => "Di altri ascoltatori",
            Self::LocalTracks => "Nella tua libreria",
            Self::LocalPlaylists => "Le tue playlist",
            Self::Archive => "Da Internet Archive",
        }
    }

    /// The count next to the title: tracks, artists, albums or playlists.
    fn count(self, count: usize) -> String {
        match self {
            Self::Artists if count == 1 => "1 artista".to_owned(),
            Self::Artists => format!("{count} artisti"),
            Self::Albums => format!("{count} album"),
            Self::Playlists | Self::Shared | Self::LocalPlaylists => format!("{count} playlist"),
            Self::Songs | Self::MoreSongs | Self::LocalTracks | Self::Archive => format::tracks(count),
        }
    }

    fn waiting(self) -> &'static str {
        match self {
            Self::Songs => "Cerco nel catalogo…",
            Self::Archive => "Cerco su Internet Archive…",
            _ => "Cerco…",
        }
    }

    /// Index into `SearchPage::shelves` for card sections.
    fn shelf_ix(self) -> Option<usize> {
        match self {
            Self::Artists => Some(0),
            Self::Albums => Some(1),
            Self::Playlists => Some(2),
            Self::LocalPlaylists => Some(3),
            Self::Shared | Self::Songs | Self::MoreSongs | Self::LocalTracks | Self::Archive => None,
        }
    }
}

/// A variable-height item in the search results list.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    /// Two-column split (wide) or stacked (narrow): «Risultato migliore» + top tracks.
    HeroSplit,
    /// Horizontal shelf of circular artist tiles or square album/playlist tiles (in `Kind::All`).
    Shelf(Section),
    /// A row of `TileGrid` cards starting at `start` (in `Kind::Artists` / `Albums` / `Playlists`).
    Grid(Section, usize),
    Heading(Section, usize),
    /// The section is still searching.
    Waiting(Section),
    /// The section did not arrive: the error text.
    Problem(Section, String),
    /// A song of [`Answers::songs`].
    Song(usize),
    LocalTrack(usize),
    Archive(usize),
    /// Empty filter state when a specific chip has zero matches.
    EmptyFilter(Kind),
    /// «Importa questa playlist»: the text in the field is a playlist link.
    ImportLink,
    /// «Riproduci da YouTube»: the text in the field is a link to a video.
    PlayVideo,
}

/// The result-type filter chips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    All,
    Songs,
    Artists,
    Albums,
    Playlists,
    Lossless,
}

impl Kind {
    pub const ALL: [Self; 6] =
        [Self::All, Self::Songs, Self::Artists, Self::Albums, Self::Playlists, Self::Lossless];

    fn label(self) -> &'static str {
        match self {
            Self::All => "Tutto",
            Self::Songs => "Brani",
            Self::Artists => "Artisti",
            Self::Albums => "Album",
            Self::Playlists => "Playlist",
            Self::Lossless => "Lossless",
        }
    }

    fn empty_label(self) -> &'static str {
        match self {
            Self::All => "Nessun risultato",
            Self::Songs => "Nessun brano trovato",
            Self::Artists => "Nessun artista trovato",
            Self::Albums => "Nessun album trovato",
            Self::Playlists => "Nessuna playlist trovata",
            Self::Lossless => "Nessun brano lossless trovato",
        }
    }

    fn keeps(self, section: Section) -> bool {
        use Section::*;
        match self {
            Self::All => section != Shared,
            Self::Songs => matches!(section, Songs | LocalTracks | Archive),
            Self::Artists => section == Artists,
            Self::Albums => section == Albums,
            Self::Playlists => matches!(section, Playlists | LocalPlaylists | Shared),
            Self::Lossless => matches!(section, Songs | LocalTracks | Archive),
        }
    }
}

/// Whether a catalogue track is in a lossless format (`FLAC`, `WAV`, `ALAC`, `AIFF`). Pure.
pub fn is_lossless_track(track: &Track) -> bool {
    matches!(track.audio_format.to_ascii_lowercase().as_str(), "flac" | "wav" | "alac" | "aiff")
}

/// Quality badge label and kind for a catalogue track (`LOSSLESS` or lossy format tag).
fn track_quality_badge(track: &Track) -> Option<(SharedString, BadgeKind)> {
    if is_lossless_track(track) {
        return Some((SharedString::from("Lossless"), BadgeKind::Quality));
    }
    let fmt = track.audio_format.trim();
    if fmt.is_empty() {
        None
    } else {
        let label = if fmt.eq_ignore_ascii_case("m4a") { "AAC".to_owned() } else { fmt.to_uppercase() };
        Some((SharedString::from(label), BadgeKind::Neutral))
    }
}

/// Horizontal scroll state of a shelf in `Kind::All`.
#[derive(Clone, Copy, Debug, Default)]
struct ShelfState {
    start: usize,
    wheel: Wheel,
}

/// Responsive columns and tile side (152-164 dp) for Search shelves and grids. Pure.
fn tile_layout(inner: f32) -> (usize, f32) {
    let (columns, tile) = tile_grid(inner, TILE_MIN_SIDE, TILE_GAP);
    (columns.max(1), tile.clamp(TILE_MIN_SIDE, TILE_MAX_SIDE))
}

/// What there is besides the songs (already capped).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cards {
    artists: usize,
    albums: usize,
    playlists: usize,
    shared: usize,
    local_tracks: usize,
    local_playlists: usize,
}

/// What the page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Screen {
    /// No search.
    Idle,
    /// The server's tracks are arriving (the other sections wait).
    Loading,
    /// No row and the server gave an error.
    Failed(String),
    /// No result anywhere.
    Empty,
    List,
}

/// The state of a load, reduced to what the plan needs: how many items there are.
#[derive(Clone, Copy, Debug)]
enum Counted<'a> {
    Idle,
    Loading,
    Ready(usize),
    Failed(&'a psytify_core::error::AppError),
}

impl<'a> Counted<'a> {
    fn of<T>(load: &'a Load<T>, len: impl FnOnce(&T) -> usize) -> Self {
        match load {
            Load::Idle => Self::Idle,
            Load::Loading => Self::Loading,
            Load::Ready(value) => Self::Ready(len(value)),
            Load::Failed(error) => Self::Failed(error),
        }
    }

    fn rows(self) -> usize {
        match self {
            Self::Ready(count) => count,
            _ => 0,
        }
    }
}

struct Plan {
    screen: Screen,
    rows: Vec<Row>,
}

/// Pushes the section of a source on its own: its header with the rows, the wait or the reason it has none.
fn track_section(rows: &mut Vec<Row>, which: Section, load: Counted, row: fn(usize) -> Row) {
    match load {
        Counted::Idle | Counted::Ready(0) => {}
        Counted::Loading => rows.extend([Row::Heading(which, 0), Row::Waiting(which)]),
        Counted::Failed(error) => {
            rows.extend([Row::Heading(which, 0), Row::Problem(which, error.to_string())])
        }
        Counted::Ready(count) => {
            rows.push(Row::Heading(which, count));
            rows.extend((0..count).map(row));
        }
    }
}

/// Pushes a visual card section either as a single `Shelf` (in `Kind::All`) or as a multi-row `TileGrid`.
fn card_section(rows: &mut Vec<Row>, which: Section, count: usize, kind: Kind, grid_cols: usize) {
    if count == 0 {
        return;
    }
    if kind == Kind::All {
        rows.push(Row::Shelf(which));
    } else {
        rows.push(Row::Heading(which, count));
        let cols = grid_cols.max(1);
        rows.extend((0..count).step_by(cols).map(|start| Row::Grid(which, start)));
    }
}

/// Filter indices when `Kind::Lossless` is active.
#[derive(Clone, Copy, Debug, Default)]
struct LosslessRows<'a> {
    songs: &'a [usize],
    local_tracks: &'a [usize],
    archive: &'a [usize],
}

/// What a search found, counted: what [`plan`] needs.
#[derive(Clone, Copy, Debug)]
struct Found<'a> {
    /// How the server and the official catalogue answered.
    server: Counted<'a>,
    official: Counted<'a>,
    archive: Counted<'a>,
    /// The songs of the two, as one list.
    songs: usize,
    cards: Cards,
    /// There is a best result, with the first songs beside it.
    hero: bool,
    lossless: LosslessRows<'a>,
    /// The page no longer waits for the slower of the two.
    impatient: bool,
}

/// Which rows to show and in what order. Pure: depends only on the loads, the counts, the active filter and the grid's
/// columns.
fn plan(found: Found<'_>, kind: Kind, grid_cols: usize) -> Plan {
    let empty = |screen| Plan { screen, rows: Vec::new() };
    let loading = |load| matches!(load, Counted::Loading);
    if matches!(found.server, Counted::Idle) {
        return empty(Screen::Idle);
    }
    let both = loading(found.server) && loading(found.official);
    if both || (!found.impatient && (loading(found.server) || loading(found.official))) {
        return empty(Screen::Loading);
    }

    let Cards { artists, albums, playlists, shared, local_tracks, local_playlists } = found.cards;
    let mut rows = Vec::new();
    // The songs the page opens with: those beside the best result, or a list of them where there is none.
    let first = found.songs.min(HERO_TRACKS);
    match kind {
        Kind::All if found.hero => rows.push(Row::HeroSplit),
        Kind::All if first > 0 => {
            rows.push(Row::Heading(Section::Songs, 0));
            rows.extend((0..first).map(Row::Song));
        }
        Kind::Songs if found.songs > 0 => {
            rows.push(Row::Heading(Section::Songs, found.songs));
            rows.extend((0..found.songs).map(Row::Song));
        }
        Kind::Lossless if !found.lossless.songs.is_empty() => {
            rows.push(Row::Heading(Section::Songs, found.lossless.songs.len()));
            rows.extend(found.lossless.songs.iter().copied().map(Row::Song));
        }
        _ => {}
    }
    // The catalogue is late, or did not answer: said where its songs would be.
    if matches!(kind, Kind::All | Kind::Songs) {
        match found.official {
            Counted::Loading => rows.push(Row::Waiting(Section::Songs)),
            Counted::Failed(error) => rows.push(Row::Problem(Section::Songs, error.to_string())),
            _ => {}
        }
    }
    for (section, count) in [
        (Section::Artists, artists),
        (Section::Albums, albums),
        (Section::Playlists, playlists),
        (Section::LocalPlaylists, local_playlists),
        (Section::Shared, shared),
    ] {
        if kind.keeps(section) {
            card_section(&mut rows, section, count, kind, grid_cols);
        }
    }
    if kind == Kind::All {
        let more = found.songs.saturating_sub(first).min(MORE_SONGS);
        if more > 0 {
            rows.push(Row::Heading(Section::MoreSongs, 0));
            rows.extend((first..first + more).map(Row::Song));
        }
    }
    if kind.keeps(Section::LocalTracks) {
        let all: Vec<usize>;
        let own = if kind == Kind::Lossless {
            found.lossless.local_tracks
        } else {
            all = (0..local_tracks).collect();
            &all
        };
        if !own.is_empty() {
            rows.push(Row::Heading(Section::LocalTracks, own.len()));
            rows.extend(own.iter().copied().map(Row::LocalTrack));
        }
    }
    if kind.keeps(Section::Archive) {
        match found.archive {
            Counted::Ready(_) if kind == Kind::Lossless => {
                if !found.lossless.archive.is_empty() {
                    rows.push(Row::Heading(Section::Archive, found.lossless.archive.len()));
                    rows.extend(found.lossless.archive.iter().copied().map(Row::Archive));
                }
            }
            archive => track_section(&mut rows, Section::Archive, archive, Row::Archive),
        }
    }

    // Whether there is anything at all, whatever the chip: an empty chip keeps the chips and says so.
    let coming = |load| matches!(load, Counted::Loading | Counted::Failed(_));
    let any = found.songs + artists + albums + playlists + shared + local_playlists + local_tracks > 0
        || found.archive.rows() > 0
        || coming(found.official)
        || coming(found.archive);
    let screen = match found.server {
        Counted::Failed(error) if !any => Screen::Failed(error.to_string()),
        _ if !any => Screen::Empty,
        _ => {
            if rows.is_empty() {
                rows.push(Row::EmptyFilter(kind));
            }
            Screen::List
        }
    };
    Plan { screen, rows }
}

/// The plan when the field holds a link: the video to play first, then the playlist to import.
fn link_plan(video: bool, playlist: bool) -> Plan {
    let rows = [(video, Row::PlayVideo), (playlist, Row::ImportLink)]
        .into_iter()
        .filter_map(|(shown, row)| shown.then_some(row))
        .collect();
    Plan { screen: Screen::List, rows }
}

/// The text of the field as a link to a YouTube video to play: the extracted link.
pub fn pasted_video(text: &str) -> Option<String> {
    extract_video_link(text).map(|(url, _)| url)
}

/// The text of the field as a playlist link to import: the extracted link and the service's name.
pub fn pasted_link(text: &str) -> Option<(String, &'static str)> {
    extract_playlist_link(text)
}

/// The texts of a track row, ready: the view does not format or allocate strings per row at every draw.
struct RowText {
    title: SharedString,
    artist: SharedString,
    duration: SharedString,
    cover_url: Option<SharedString>,
}

impl RowText {
    fn of(track: &Track) -> Self {
        Self {
            title: track.title.clone().into(),
            artist: track.artist.name.clone().into(),
            duration: format::clock_ms(track.duration_ms).into(),
            cover_url: track.cover_url.clone().map(SharedString::from),
        }
    }
}

/// «Artista» for the official catalogue, «YouTube · Artista» for the other sources.
fn source_detail(item: &SourceItem) -> String {
    // On a page of the listener's Spotify library its name on every row would say nothing.
    if matches!(item.source, SourceKind::Deezer | SourceKind::Spotify) {
        item.artist.clone()
    } else {
        format!("{} · {}", item.source.label(), item.artist)
    }
}

pub(super) fn source_data(position: usize, item: &SourceItem) -> SourceData {
    SourceData {
        index: u32::try_from(position + 1).unwrap_or(u32::MAX),
        title: item.title.clone().into(),
        detail: source_detail(item).into(),
        duration: item.duration_ms.map(format::clock_ms).unwrap_or_default().into(),
        cover_url: item.cover_url.clone().map(SharedString::from),
    }
}

/// «Autore · CC BY · 2019 · Lossless».
fn archive_data(position: usize, item: &DiscoverItem) -> SourceData {
    let mut detail: Vec<&str> = Vec::new();
    if let Some(creator) = &item.creator {
        detail.push(creator);
    }
    detail.push(format::licence_label(&item.licence));
    if let Some(year) = &item.year {
        detail.push(year);
    }
    if item.lossless {
        detail.push("Lossless");
    }
    SourceData {
        index: u32::try_from(position + 1).unwrap_or(u32::MAX),
        title: item.title.clone().into(),
        detail: detail.join(" · ").into(),
        duration: SharedString::default(),
        cover_url: item.cover_url.clone().map(SharedString::from),
    }
}

/// The texts of an artist, album or playlist tile, ready.
#[derive(Clone, Debug, PartialEq)]
struct CardMeta {
    title: SharedString,
    detail: SharedString,
    cover_url: Option<SharedString>,
}

fn card_meta(title: &str, detail: String, cover_url: Option<&str>) -> CardMeta {
    CardMeta {
        title: title.to_owned().into(),
        detail: detail.into(),
        cover_url: cover_url.map(|u| u.to_owned().into()),
    }
}

/// «Artista · 12 brani».
fn server_artist_card(artist: &ArtistSummary) -> CardMeta {
    let mut detail = vec!["Artista".to_owned(), format::tracks(artist.track_count as usize)];
    if artist.album_count > 0 {
        detail.push(format!("{} album", artist.album_count));
    }
    card_meta(&artist.name, detail.join(" · "), artist.cover_url.as_deref())
}

/// «Album · Artista · 10 brani».
fn server_album_card(album: &AlbumSummary) -> CardMeta {
    let detail = format!("{} · {}", album.artist.name, format::tracks(album.track_count as usize));
    card_meta(&album.title, detail, album.cover_url.as_deref())
}

/// «Artista · 12.400 fan».
fn official_artist_card(artist: &MetaArtist) -> CardMeta {
    let detail = if artist.fans > 0 {
        format!("Artista · {}", format::fans(artist.fans))
    } else {
        "Artista".to_owned()
    };
    card_meta(&artist.name, detail, artist.image_url.as_deref())
}

/// An artist of the answer, whoever knows them.
fn artist_card(artist: &FoundArtist) -> CardMeta {
    match artist {
        FoundArtist::Official(artist) => official_artist_card(artist),
        FoundArtist::Server(artist) => server_artist_card(artist),
    }
}

/// An album of the answer.
fn album_card(album: &FoundAlbum) -> CardMeta {
    match album {
        FoundAlbum::Official(release) => release_card(release),
        FoundAlbum::Server(album) => server_album_card(album),
    }
}

/// The texts of a song, as its row wants them.
enum SongText {
    Server(RowText),
    Official(SourceData),
}

/// «Album · Autore · 2021».
fn release_card(release: &SourcePlaylist) -> CardMeta {
    let mut detail = vec![release.kind_label(), release.owner.as_str()];
    if let Some(year) = release.year() {
        detail.push(year);
    }
    detail.retain(|part| !part.is_empty());
    card_meta(&release.title, detail.join(" · "), release.cover_url.as_deref())
}

pub struct SearchPage {
    core: Entity<CoreModel>,
    catalog: Arc<CatalogView>,
    library: Arc<LibraryView>,
    downloads: Arc<DownloadsView>,
    external: Arc<ExternalView>,
    /// A right click on a result waiting for its track to open the menu.
    source_menu: super::track_list::SourceMenu,
    liked: Arc<HashSet<Uuid>>,
    search_history: Shared<String>,
    /// The playing track and how to show it, for the equaliser on its row.
    now: Option<(Uuid, PlayState)>,
    screen: Screen,
    rows: Vec<Row>,
    /// What was found, the server's answer and the catalogue's as one.
    answers: Answers,
    /// The texts of `answers.songs`, artists, albums and playlists, in the same order.
    songs: Vec<SongText>,
    artists: Vec<CardMeta>,
    albums: Vec<CardMeta>,
    playlists: Vec<CardMeta>,
    shared: Vec<CardMeta>,
    archive: Vec<SourceData>,
    local: LocalSearchResults,
    local_track_rows: Vec<RowText>,
    local_playlist_cards: Vec<CardMeta>,
    shelves: [ShelfState; 4],
    list: ListState,
    frame: PageFrame,
    /// The enter step of each row (a heading or shelf starts one).
    sections: Vec<usize>,
    /// `--play-first-official`: plays the first track of the official catalogue as soon as it is there, once only.
    autoplay_first: bool,
    /// The equaliser spot of the playing track: `Shell` paints it (BACKLOG 23).
    spot: PlayingSpot,
    /// The playlist link pasted in the field, and its service.
    pasted: Option<(String, &'static str)>,
    /// The video link pasted in the field.
    pasted_video: Option<String>,
    /// The result-type chip on.
    kind: Kind,
    /// The slower of the two answers has had its time ([`PATIENCE`]).
    impatient: bool,
    /// The wait in progress.
    _patience: Option<gpui::Task<()>>,
    _changes: Subscription,
}

impl gpui::EventEmitter<PageEvent> for SearchPage {}

impl SearchPage {
    /// The equaliser spot of this view, for `Shell`'s layer.
    pub fn spot(&self) -> PlayingSpot {
        self.spot.clone()
    }

    pub fn new(core: Entity<CoreModel>, autoplay_first: bool, cx: &mut Context<Self>) -> Self {
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.refresh(&core, *changed, cx));
        let snapshot = core.read(cx).snapshot();
        let mut page = Self {
            catalog: Arc::clone(&snapshot.catalog),
            library: Arc::clone(&snapshot.library),
            downloads: Arc::clone(&snapshot.downloads),
            external: Arc::clone(&snapshot.external),
            source_menu: Default::default(),
            liked: core.read(cx).liked(),
            search_history: snapshot.library.search_history.clone(),
            now: play_state(&snapshot.playback)
                .and_then(|state| snapshot.playback.queue.current().map(|track| (track.id, state))),
            screen: Screen::Idle,
            rows: Vec::new(),
            answers: Answers::default(),
            songs: Vec::new(),
            artists: Vec::new(),
            albums: Vec::new(),
            playlists: Vec::new(),
            shared: Vec::new(),
            archive: Vec::new(),
            local: LocalSearchResults::default(),
            local_track_rows: Vec::new(),
            local_playlist_cards: Vec::new(),
            shelves: [ShelfState::default(); 4],
            list: ListState::new(0, ListAlignment::Top, dp(LIST_OVERDRAW)),
            frame: PageFrame::default(),
            sections: Vec::new(),
            autoplay_first,
            core,
            spot: PlayingSpot::new(),
            pasted: None,
            pasted_video: None,
            kind: Kind::All,
            impatient: false,
            _patience: None,
            _changes: changes,
        };
        page.core.read(cx).catalog(CatalogCmd::EnsureGenres);
        page.rebuild_rows(true);
        page.autoplay(cx);
        page
    }

    /// The page comes into view (`Shell::page_shown`).
    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.core.read(cx).catalog(CatalogCmd::EnsureGenres);
        self.frame.enter(rise, cx);
        cx.notify();
    }

    /// The text of the title bar field changed (`Shell`): a playlist link shows only the import row.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let pasted = pasted_link(text);
        let video = pasted_video(text);
        if pasted != self.pasted || video != self.pasted_video {
            self.pasted = pasted;
            self.pasted_video = video;
            self.rebuild_rows(true);
            cx.notify();
        }
    }

    /// A new width: a new tile column count or crossing the hero split threshold rebuilds the rows.
    fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if frame == self.frame.frame {
            return;
        }
        let old_cols = tile_layout(self.frame.frame.inner).0;
        let new_cols = tile_layout(frame.inner).0;
        let split_changed = (self.frame.frame.inner >= HERO_SPLIT_MIN) != (frame.inner >= HERO_SPLIT_MIN);
        self.frame.frame = frame;
        if old_cols != new_cols || split_changed {
            self.rebuild_rows(false);
        }
        cx.notify();
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        let snapshot = core.read(cx).snapshot();
        let mut dirty = false;
        if changed.catalog && !Arc::ptr_eq(&snapshot.catalog, &self.catalog) {
            let same = same_search(&snapshot.catalog.search, &self.catalog.search);
            let genres_changed = !Arc::ptr_eq(&snapshot.catalog.genre_covers, &self.catalog.genre_covers);
            let query_changed = snapshot.catalog.search.submitted != self.catalog.search.submitted;
            self.catalog = Arc::clone(&snapshot.catalog);
            if genres_changed {
                dirty = true;
            }
            if !same {
                let empty = self.rows.is_empty();
                if query_changed {
                    self.wait_for_both(cx);
                }
                self.rebuild_rows(query_changed);
                if empty && !self.rows.is_empty() {
                    self.frame.land(cx);
                }
                self.autoplay(cx);
                self.prefetch_top_official(cx);
                dirty = true;
            }
        }
        if changed.external && !Arc::ptr_eq(&snapshot.external, &self.external) {
            dirty |= snapshot.external.imports != self.external.imports;
            dirty |= snapshot.external.missing != self.external.missing;
            self.external = Arc::clone(&snapshot.external);
            if let Some(menu) = self.source_menu.arrived(&self.external.links) {
                cx.emit(PageEvent::TrackMenu(Box::new(menu)));
            }
        }
        if changed.playback {
            let now = play_state(&snapshot.playback)
                .and_then(|state| snapshot.playback.queue.current().map(|track| (track.id, state)));
            if now != self.now {
                self.now = now;
                dirty = true;
            }
        }
        if changed.library {
            // The local matches read these three lists; a library change that leaves them alone (the listening
            // clock, the stats) neither rebuilds the rows nor repaints.
            let rows_stale = !snapshot.library.liked.same(&self.library.liked)
                || !snapshot.library.recent.same(&self.library.recent)
                || !snapshot.library.playlists.same(&self.library.playlists);
            self.library = Arc::clone(&snapshot.library);
            let liked = core.read(cx).liked();
            if !Arc::ptr_eq(&self.liked, &liked) {
                self.liked = liked;
                dirty = true;
            }
            if !snapshot.library.search_history.same(&self.search_history) {
                self.search_history = snapshot.library.search_history.clone();
                dirty = true;
            }
            if rows_stale {
                if !self.catalog.search.submitted.is_empty() {
                    self.rebuild_rows(false);
                }
                dirty = true;
            }
        }
        if changed.downloads {
            self.downloads = Arc::clone(&snapshot.downloads);
            dirty = true;
        }
        if dirty {
            cx.notify();
        }
    }

    /// Gives the slower of the two answers its time, then shows what there is.
    fn wait_for_both(&mut self, cx: &mut Context<Self>) {
        self.impatient = false;
        self._patience = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            this.update(cx, |this, cx| {
                this.impatient = true;
                if this.screen == Screen::Loading {
                    this.rebuild_rows(false);
                    this.frame.land(cx);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// With `--play-first-official`, the first song found starts as soon as the answers are there.
    fn autoplay(&mut self, cx: &gpui::App) {
        if self.autoplay_first && self.screen == Screen::List && !self.answers.songs.is_empty() {
            self.autoplay_first = false;
            self.play_song(0, cx);
        }
    }

    /// Pre-resolves and warms the top search results so pressing Play starts almost at once.
    fn prefetch_top_official(&self, cx: &gpui::App) {
        if self.screen != Screen::List {
            return;
        }
        let core = self.core.read(cx);
        if let Some(Song::Server(track)) = self.answers.songs.first() {
            core.playback(PlaybackCmd::Warm(track.id));
        }
        for song in self.answers.songs.iter().take(2) {
            if let Song::Official(item) = song
                && !self.external.is_missing(item.source, &item.id)
            {
                core.external(ExternalCmd::Prefetch { source: item.source, id: item.id.clone() });
            }
        }
    }

    fn set_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.kind != kind {
            self.kind = kind;
            self.rebuild_rows(true);
            self.frame.swapped(cx);
            cx.notify();
        }
    }

    fn rebuild_rows(&mut self, reset_shelves: bool) {
        if reset_shelves {
            self.shelves = [ShelfState::default(); 4];
        }
        let search = &self.catalog.search;
        // Both answers, or neither: the best result of half of them would be another one a moment later.
        let waiting = search.results.is_loading() || search.sources.is_loading();
        let mut answers = if waiting && !self.impatient {
            Answers::default()
        } else {
            let official = Official {
                songs: search.sources.ready().map_or(&[][..], |songs| &songs[..]),
                artists: &search.artists,
                lists: search.playlists.ready().map_or(&[][..], |lists| &lists[..]),
            };
            Answers::of(&search.submitted, search.results.ready().map(|found| &**found), official)
        };
        answers.artists.truncate(CARDS);
        answers.albums.truncate(CARDS);
        answers.shared.truncate(CARDS);
        self.artists = answers.artists.iter().map(artist_card).collect();
        self.albums = answers.albums.iter().map(album_card).collect();
        self.playlists = answers.editorial.iter().map(release_card).collect();
        self.shared = answers.shared.iter().map(release_card).collect();
        self.songs = answers
            .songs
            .iter()
            .enumerate()
            .map(|(ix, song)| match song {
                Song::Server(track) => SongText::Server(RowText::of(track)),
                Song::Official(item) => SongText::Official(source_data(ix, item)),
            })
            .collect();

        let extra_lib = self.catalog.library.tracks.ready().map_or(&[][..], |t| t.as_slice());
        let mut local = local_search(&search.submitted, &self.library, extra_lib);
        // What is above already is not repeated here.
        let shown: HashSet<Uuid> = answers
            .songs
            .iter()
            .filter_map(|song| match song {
                Song::Server(track) => Some(track.id),
                Song::Official(_) => None,
            })
            .collect();
        local.tracks.retain(|item| !shown.contains(&item.track.id));
        self.local_track_rows = local
            .tracks
            .iter()
            .map(|item| {
                let mut row = RowText::of(&item.track);
                row.artist = format!("{} · {}", item.track.artist.name, item.source.label()).into();
                row
            })
            .collect();
        self.local_playlist_cards = local
            .playlists
            .iter()
            .map(|item| {
                let count = format::tracks(item.playlist.tracks.len());
                let cover = item
                    .playlist
                    .art_url()
                    .or_else(|| item.playlist.tracks.iter().find_map(|t| t.cover_url.clone()));
                card_meta(&item.playlist.name, format!("Playlist · {count}"), cover.as_deref())
            })
            .collect();
        self.local = local;

        let (grid_cols, _) = tile_layout(self.frame.frame.inner);
        let lossless_songs: Vec<usize> = answers
            .songs
            .iter()
            .enumerate()
            .filter_map(|(ix, song)| {
                matches!(song, Song::Server(track) if is_lossless_track(track)).then_some(ix)
            })
            .collect();
        let lossless_local: Vec<usize> = self
            .local
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(ix, item)| is_lossless_track(&item.track).then_some(ix))
            .collect();
        let lossless_archive: Vec<usize> = search.discover.ready().map_or_else(Vec::new, |items| {
            items.iter().enumerate().filter_map(|(ix, item)| item.lossless.then_some(ix)).collect()
        });
        let Plan { screen, rows } = if self.pasted.is_some() || self.pasted_video.is_some() {
            link_plan(self.pasted_video.is_some(), self.pasted.is_some())
        } else {
            let found = Found {
                server: Counted::of(&search.results, |results| results.tracks.len()),
                official: Counted::of(&search.sources, |sources| sources.len()),
                archive: Counted::of(&search.discover, |items| items.len()),
                songs: answers.songs.len(),
                cards: Cards {
                    artists: self.artists.len(),
                    albums: self.albums.len(),
                    playlists: self.playlists.len(),
                    shared: self.shared.len(),
                    local_tracks: self.local.tracks.len(),
                    local_playlists: self.local.playlists.len(),
                },
                hero: answers.best.is_some(),
                lossless: LosslessRows {
                    songs: &lossless_songs,
                    local_tracks: &lossless_local,
                    archive: &lossless_archive,
                },
                impatient: self.impatient,
            };
            plan(found, self.kind, grid_cols)
        };
        self.screen = screen;
        self.rows = rows;
        let mut section = 0;
        self.sections = self
            .rows
            .iter()
            .map(|row| {
                section += usize::from(matches!(row, Row::Heading(..) | Row::Shelf(_) | Row::HeroSplit));
                section
            })
            .collect();
        self.archive = search.discover.ready().map_or_else(Vec::new, |items| {
            items.iter().enumerate().map(|(ix, item)| archive_data(ix, item)).collect()
        });
        self.answers = answers;
        self.list.reset(self.rows.len());
    }

    fn results(&self) -> Option<&Arc<SearchResults>> {
        self.catalog.search.results.ready()
    }

    /// A click or Enter on a song. One the server has plays now, with the others it has behind it; one of the official
    /// catalogue comes in and plays.
    fn play_song(&self, at: usize, cx: &gpui::App) {
        match self.answers.songs.get(at) {
            Some(Song::Official(item)) => self.core.read(cx).external(ExternalCmd::PlaySource {
                source: item.source,
                id: item.id.clone(),
                video: false,
            }),
            Some(Song::Server(pressed)) => {
                let lossless = self.kind == Kind::Lossless;
                let tracks: Arc<[Track]> = self
                    .answers
                    .songs
                    .iter()
                    .filter_map(|song| match song {
                        Song::Server(track) if !lossless || is_lossless_track(track) => {
                            Some((**track).clone())
                        }
                        _ => None,
                    })
                    .collect();
                let start = tracks.iter().position(|track| track.id == pressed.id).unwrap_or(0);
                self.core.read(cx).playback(PlaybackCmd::Play { tracks, start });
            }
            None => {}
        }
    }

    fn play_archive(&self, ix: usize, cx: &gpui::App) {
        let Some(item) = self.catalog.search.discover.ready().and_then(|items| items.get(ix)) else { return };
        self.core.read(cx).external(ExternalCmd::PlayArchive { identifier: item.identifier.clone() });
    }

    fn play_local(&self, start: usize, cx: &gpui::App) {
        if self.kind == Kind::Lossless {
            let lossless: Vec<Track> = self
                .local
                .tracks
                .iter()
                .map(|item| &item.track)
                .filter(|track| is_lossless_track(track))
                .cloned()
                .collect();
            if let Some(target) = self.local.tracks.get(start)
                && let Some(pos) = lossless.iter().position(|track| track.id == target.track.id)
            {
                self.core.read(cx).playback(PlaybackCmd::Play { tracks: lossless.into(), start: pos });
                return;
            }
        }
        let tracks: Arc<[Track]> = self.local.tracks.iter().map(|item| item.track.clone()).collect();
        if start < tracks.len() {
            self.core.read(cx).playback(PlaybackCmd::Play { tracks, start });
        }
    }

    /// If an official artist name matches a server artist already in search results, return its server record
    /// so the artist context menu can offer «Segui l'artista» / «Smetti di seguire».
    fn matching_server_artist(&self, name: &str) -> Option<&ArtistSummary> {
        let needle = name.trim();
        self.results()?.artists.iter().find(|artist| artist.name.trim().eq_ignore_ascii_case(needle))
    }

    fn artist_menu_kind(&self, position: usize) -> Option<ContextMenuKind> {
        let server = |artist: &ArtistSummary, portrait: Option<&String>| ContextMenuKind::ServerArtist {
            id: artist.id,
            name: artist.name.clone(),
            cover_url: artist.cover_url.clone().or_else(|| portrait.cloned()),
        };
        Some(match self.answers.artists.get(position)? {
            FoundArtist::Official(artist) => match self.matching_server_artist(&artist.name) {
                Some(known) => server(known, artist.image_url.as_ref()),
                None => ContextMenuKind::OfficialArtist { meta_id: artist.id, name: artist.name.clone() },
            },
            FoundArtist::Server(artist) => server(artist, None),
        })
    }

    fn section_count(&self, section: Section) -> usize {
        match section {
            Section::Songs | Section::MoreSongs => self.songs.len(),
            Section::Artists => self.artists.len(),
            Section::Albums => self.albums.len(),
            Section::Playlists => self.playlists.len(),
            Section::Shared => self.shared.len(),
            Section::LocalPlaylists => self.local_playlist_cards.len(),
            Section::LocalTracks => self.local_track_rows.len(),
            Section::Archive => self.archive.len(),
        }
    }

    fn section_filter_kind(section: Section) -> Kind {
        match section {
            Section::Artists => Kind::Artists,
            Section::Albums => Kind::Albums,
            Section::Playlists | Section::Shared | Section::LocalPlaylists => Kind::Playlists,
            Section::Songs | Section::MoreSongs | Section::LocalTracks | Section::Archive => Kind::Songs,
        }
    }

    fn move_shelf(&mut self, section: Section, start: usize, cx: &mut Context<Self>) {
        let Some(ix) = section.shelf_ix() else { return };
        let (columns, _) = tile_layout(self.frame.frame.inner);
        let page = ShelfPage::new(start, columns, self.section_count(section));
        if self.shelves[ix].start != page.start {
            self.shelves[ix].start = page.start;
            self.shelves[ix].wheel.reset();
            cx.notify();
        }
    }

    fn wheel_shelf(&mut self, section: Section, dx: f32, cx: &mut Context<Self>) {
        let Some(ix) = section.shelf_ix() else { return };
        let (columns, side) = tile_layout(self.frame.frame.inner);
        let steps = self.shelves[ix].wheel.step(dx, side + TILE_GAP);
        if steps == 0 {
            return;
        }
        let page = ShelfPage::new(self.shelves[ix].start, columns, self.section_count(section));
        let start = page.moved(steps);
        if start != self.shelves[ix].start {
            self.shelves[ix].start = start;
            cx.notify();
        }
    }

    /// A song of the answer, the server's or the catalogue's: the two rows share the grid.
    fn song_row(&self, id: &'static str, position: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        match (self.answers.songs.get(position)?, self.songs.get(position)?) {
            (Song::Server(track), SongText::Server(text)) => {
                Some(self.track_row(id, position, track, text, cx))
            }
            (Song::Official(item), SongText::Official(data)) => {
                Some(self.source_row(id, position, item, data.clone(), cx))
            }
            _ => None,
        }
    }

    fn track_row(
        &self,
        id_prefix: &'static str,
        position: usize,
        track: &Track,
        text: &RowText,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let data = TrackData {
            index: u32::try_from(position + 1).unwrap_or(u32::MAX),
            title: text.title.clone(),
            artist: text.artist.clone(),
            album: SharedString::default(),
            duration: text.duration.clone(),
            liked: self.liked.contains(&track.id),
            download: download_state(&self.downloads, track),
            available: true,
            cover_url: text.cover_url.clone(),
        };
        let liked_track = track.clone();
        let download_track = track.clone();
        let menu_track = track.clone();
        let mut row = TrackRow::new((id_prefix, position), data)
            .soft()
            .show_album(false)
            .on_more(cx.listener(move |_, event: &ClickEvent, _, cx| {
                cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                    track: menu_track.clone(),
                    at: event.position(),
                    from_playlist: None,
                })));
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if super::track_list::plays(event) {
                    this.play_song(position, cx);
                }
            }))
            .on_like(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.core.read(cx).library(LibraryCmd::ToggleLike(liked_track.clone()));
            }))
            .on_download(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.core.read(cx).downloads(download_command(&this.downloads, &download_track));
            }));
        row = with_links(row, track, cx);
        if let Some((id, state)) = self.now
            && id == track.id
        {
            row = row.playing_at(state, &self.spot);
        }
        row.into_any_element()
    }

    /// Renders a track row from the local fuzzy matches (liked, recent, playlists, library).
    fn local_track_row(&self, position: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let local = self.local.tracks.get(position)?;
        let track = &local.track;
        let text = self.local_track_rows.get(position)?;
        let data = TrackData {
            index: u32::try_from(position + 1).unwrap_or(u32::MAX),
            title: text.title.clone(),
            artist: text.artist.clone(),
            album: SharedString::default(),
            duration: text.duration.clone(),
            liked: self.liked.contains(&track.id),
            download: download_state(&self.downloads, track),
            available: true,
            cover_url: text.cover_url.clone(),
        };
        let liked_track = track.clone();
        let download_track = track.clone();
        let menu_track = track.clone();
        let mut row = TrackRow::new(("search-local-track", position), data)
            .soft()
            .show_album(false)
            .on_more(cx.listener(move |_, event: &ClickEvent, _, cx| {
                cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                    track: menu_track.clone(),
                    at: event.position(),
                    from_playlist: None,
                })));
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if super::track_list::plays(event) {
                    this.play_local(position, cx);
                }
            }))
            .on_like(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.core.read(cx).library(LibraryCmd::ToggleLike(liked_track.clone()));
            }))
            .on_download(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.core.read(cx).downloads(download_command(&this.downloads, &download_track));
            }));
        row = with_links(row, track, cx);
        if let Some((id, state)) = self.now
            && id == track.id
        {
            row = row.playing_at(state, &self.spot);
        }
        Some(row.into_any_element())
    }

    /// A song of the official catalogue, not on the server yet.
    fn source_row(
        &self,
        id_prefix: &'static str,
        position: usize,
        item: &SourceItem,
        data: SourceData,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = self.external.opening(item.source, &item.id);
        let playing = super::track_list::item_playing(&self.external.links, item, self.now);
        SourceRow::new((id_prefix, position), data)
            .busy(busy)
            .playing(playing, &self.spot)
            .missing(self.external.is_missing(item.source, &item.id))
            .on_rest(super::track_list::prefetch(&self.core, item))
            .on_menu(cx.listener({
                let item = item.clone();
                move |this, event: &ClickEvent, _, cx| {
                    let at = event.position();
                    let links = Arc::clone(&this.external.links);
                    if let Some(menu) = this.source_menu.ask(&this.core, &item, at, &links, cx) {
                        cx.emit(PageEvent::TrackMenu(Box::new(menu)));
                    }
                }
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if super::track_list::plays(event) {
                    this.play_song(position, cx);
                }
            }))
            .into_any_element()
    }

    /// Renders an artist, album, or playlist `AlbumTile` with click, keyboard-play, and right-click menu.
    fn tile(
        &self,
        section: Section,
        position: usize,
        side: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = (SharedString::from(format!("search-{section:?}")), position);
        let tile = match section {
            Section::Artists => {
                let meta = self.artists.get(position)?;
                let menu_kind = self.artist_menu_kind(position)?;
                let artist = self.answers.artists.get(position)?.clone();
                AlbumTile::new(id, meta.title.clone(), meta.detail.clone())
                    .round()
                    .mono_subtitle()
                    .side(side)
                    .cover_url(meta.cover_url.clone())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_artist(&artist, cx)))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                            kind: menu_kind.clone(),
                            at: event.position(),
                        })));
                    }))
            }
            Section::Albums => {
                let meta = self.albums.get(position)?;
                match self.answers.albums.get(position)? {
                    FoundAlbum::Official(release) => {
                        self.release_tile(id, release, meta, (position, side), cx)
                    }
                    FoundAlbum::Server(album) => {
                        let album_id = album.id;
                        let saved = saved_album(album);
                        AlbumTile::new(id, meta.title.clone(), meta.detail.clone())
                            .side(side)
                            .cover_url(meta.cover_url.clone())
                            .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.core.read(cx).playback(PlaybackCmd::PlayAlbum(album_id));
                            }))
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                cx.emit(PageEvent::Open(Page::Album(album_id)));
                            }))
                            .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                                cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                                    kind: ContextMenuKind::ServerAlbum { album: saved.clone() },
                                    at: event.position(),
                                })));
                            }))
                    }
                }
            }
            Section::Playlists => {
                let release = self.answers.editorial.get(position)?;
                self.release_tile(id, release, self.playlists.get(position)?, (position, side), cx)
            }
            Section::Shared => {
                let release = self.answers.shared.get(position)?;
                self.release_tile(id, release, self.shared.get(position)?, (position, side), cx)
            }
            Section::LocalPlaylists => {
                let local = self.local.playlists.get(position)?;
                let meta = self.local_playlist_cards.get(position)?;
                let playlist_id = local.playlist.id;
                let playlist_name = local.playlist.name.clone();
                let tracks: Arc<[Track]> = local.playlist.tracks.clone().into();
                let mut tile = AlbumTile::new(id, meta.title.clone(), meta.detail.clone())
                    .side(side)
                    .cover_url(meta.cover_url.clone())
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::Open(Page::Playlist(playlist_id)));
                    }))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                            kind: ContextMenuKind::LibraryPlaylist {
                                id: playlist_id,
                                name: playlist_name.clone(),
                            },
                            at: event.position(),
                        })));
                    }));
                if !tracks.is_empty() {
                    tile = tile.on_play(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.core
                            .read(cx)
                            .playback(PlaybackCmd::Play { tracks: Arc::clone(&tracks), start: 0 });
                    }));
                }
                tile
            }
            Section::Songs | Section::MoreSongs | Section::LocalTracks | Section::Archive => return None,
        };
        Some(tile.into_any_element())
    }

    fn release_tile(
        &self,
        id: (SharedString, usize),
        release: &SourcePlaylist,
        meta: &CardMeta,
        place: (usize, f32),
        cx: &mut Context<Self>,
    ) -> AlbumTile {
        let label = Label {
            title: meta.title.clone(),
            detail: meta.detail.clone(),
            cover_url: meta.cover_url.clone(),
        };
        release_tile(id, release, label, place, &self.core, cx)
    }

    /// Opens the page of an artist of the answer: the catalogue's is brought into the server first.
    fn open_artist(&self, artist: &FoundArtist, cx: &mut Context<Self>) {
        match artist {
            FoundArtist::Official(artist) => {
                self.core.read(cx).catalog(CatalogCmd::OpenMetaArtist(artist.id));
            }
            FoundArtist::Server(artist) => cx.emit(PageEvent::Open(Page::Artist(artist.id))),
        }
    }

    fn shelf(&self, section: Section, cx: &mut Context<Self>) -> AnyElement {
        let ix = section.shelf_ix().unwrap_or(0);
        let (columns, side) = tile_layout(self.frame.frame.inner);
        let count = self.section_count(section);
        let page = ShelfPage::new(self.shelves[ix].start, columns, count);
        let tiles: Vec<AnyElement> =
            page.range().filter_map(|pos| self.tile(section, pos, side, cx)).collect();
        let (paged, wheeled) = (cx.entity().downgrade(), cx.entity().downgrade());
        let mut shelf = Shelf::new(("search-shelf", ix), section.title(), page)
            .frame(self.frame.margin(), TILE_GAP)
            .bleed(TILE_PAD)
            .tiles(tiles)
            .on_page(move |start, _, cx| {
                paged.update(cx, |this, cx| this.move_shelf(section, start, cx)).ok();
            })
            .on_wheel(move |dx, _, cx| {
                wheeled.update(cx, |this, cx| this.wheel_shelf(section, dx, cx)).ok();
            });
        if count > columns {
            let kind = Self::section_filter_kind(section);
            shelf = shelf.on_show_all(
                "Mostra tutti",
                cx.listener(move |this, _: &ClickEvent, _, cx| this.set_kind(kind, cx)),
            );
        }
        shelf.into_any_element()
    }

    /// Editorial «Risultato migliore» card for the best answer.
    fn hero_card(
        &self,
        best: Best,
        (width, height): (f32, f32),
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        /// What a click on the card, or on its key, does.
        #[derive(Clone)]
        enum Act {
            Artist(FoundArtist),
            Album(Uuid),
            PlayAlbum(Uuid),
            Release(SourcePlaylist),
            PlayRelease(SourcePlaylist),
            Song(usize),
        }
        enum HeroMenu {
            Context(ContextMenuKind),
            Track(Box<Track>),
            Source(SourceItem),
        }
        let release = |release: &SourcePlaylist, card: &CardMeta| {
            (
                card.clone(),
                None,
                Act::Release(release.clone()),
                Act::PlayRelease(release.clone()),
                HeroMenu::Context(ContextMenuKind::OfficialRelease { playlist: release.clone() }),
            )
        };
        let (card, quality_badge, open, play, menu_kind) = match best {
            Best::Artist(pos) => {
                let artist = self.answers.artists.get(pos)?;
                // Their first song starts, and the rest of their music follows it; with none here, the page opens.
                let theirs = self.answers.songs.iter().position(|song| {
                    psytify_core::search::normalize_text(song.artist())
                        == psytify_core::search::normalize_text(artist.name())
                });
                let open = Act::Artist(artist.clone());
                let menu = HeroMenu::Context(self.artist_menu_kind(pos)?);
                (self.artists.get(pos)?.clone(), None, open.clone(), theirs.map_or(open, Act::Song), menu)
            }
            Best::Song(pos) => match (self.answers.songs.get(pos)?, self.songs.get(pos)?) {
                (Song::Server(track), SongText::Server(text)) => (
                    CardMeta {
                        title: text.title.clone(),
                        detail: format!("Brano · {}", text.artist).into(),
                        cover_url: text.cover_url.clone(),
                    },
                    track_quality_badge(track),
                    Act::Song(pos),
                    Act::Song(pos),
                    HeroMenu::Track(track.clone()),
                ),
                (Song::Official(item), SongText::Official(data)) => (
                    CardMeta {
                        title: data.title.clone(),
                        detail: format!("Brano · {}", data.detail).into(),
                        cover_url: data.cover_url.clone(),
                    },
                    None,
                    Act::Song(pos),
                    Act::Song(pos),
                    HeroMenu::Source(item.clone()),
                ),
                _ => return None,
            },
            Best::Album(pos) => {
                let card = self.albums.get(pos)?;
                match self.answers.albums.get(pos)? {
                    FoundAlbum::Official(found) => release(found, card),
                    FoundAlbum::Server(album) => (
                        CardMeta { detail: format!("Album · {}", card.detail).into(), ..card.clone() },
                        None,
                        Act::Album(album.id),
                        Act::PlayAlbum(album.id),
                        HeroMenu::Context(ContextMenuKind::ServerAlbum { album: saved_album(album) }),
                    ),
                }
            }
            Best::Playlist(pos) => release(self.answers.editorial.get(pos)?, self.playlists.get(pos)?),
        };
        let CardMeta { title, detail: meta, cover_url } = card;
        let act = |this: &mut Self, act: &Act, cx: &mut Context<Self>| match act {
            Act::Artist(artist) => this.open_artist(artist, cx),
            Act::Album(id) => cx.emit(PageEvent::Open(Page::Album(*id))),
            Act::PlayAlbum(id) => this.core.read(cx).playback(PlaybackCmd::PlayAlbum(*id)),
            Act::Release(release) => cx.emit(PageEvent::OpenSource(Box::new(release.clone()))),
            Act::PlayRelease(release) => this
                .core
                .read(cx)
                .external(ExternalCmd::PlayRelease { playlist: release.clone(), video: false }),
            Act::Song(at) => this.play_song(*at, cx),
        };

        // The best result lies on its card as things do in the app: a sleeve with its record, or a face.
        let round = matches!(best, Best::Artist(_));
        let art: AnyElement = if round {
            Cover::new(HERO_COVER_SIDE).url(cover_url).circle().into_any_element()
        } else if cover_url.is_none() && matches!(best, Best::Playlist(_)) {
            let world =
                self.answers.editorial.first().and_then(pick_world).unwrap_or_else(|| printed_world(0));
            let printed = Printed { world, title: title.clone(), faces: Vec::new() };
            SleeveAndRecord::new(HERO_COVER_SIDE, None)
                .out(HERO_OUT)
                .front(printed.draw(HERO_COVER_SIDE, cx))
                .shade(md::c(md::planes().lip))
                .into_any_element()
        } else {
            SleeveAndRecord::new(HERO_COVER_SIDE, cover_url)
                .out(HERO_OUT)
                .shade(md::c(md::planes().lip))
                .into_any_element()
        };

        // An artist with nothing to play here opens: the button says so.
        let play_button = match play {
            Act::Artist(_) => Button::new("search-hero-play", "Apri"),
            _ => Button::new("search-hero-play", "Riproduci").icon(sprite::ICON_PLAY),
        }
        .primary()
        .large();
        // As large as its key: a press beside it is the card's.
        let play_btn = div()
            .self_start()
            .mt(dp(SPACE_4))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                play_button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| act(this, &play, cx))),
            );

        let art_w = if round { HERO_COVER_SIDE } else { SleeveAndRecord::width(HERO_COVER_SIDE, HERO_OUT) };
        let words_w = (width - art_w - 3.0 * SPACE_6).max(120.0);
        let title_h = HERO_TITLE.1.min(height - HERO_FOOT_H);
        let room = TitleRoom { width: words_w, height: title_h, lines: 3, least: 24.0 };
        let (lines, size) = fit_title(&title, POSTER.at(HERO_TITLE.0), room, cx);
        let mut meta_row = div()
            .flex()
            .items_center()
            .gap(dp(SPACE_2))
            .min_w_0()
            .child(div().min_w_0().id_type(METADATA).text_color(md::soft()).truncate().child(meta));
        if let Some((badge_label, badge_kind)) = quality_badge {
            meta_row = meta_row.child(div().flex_none().child(Badge::new(badge_label, badge_kind)));
        }

        let card = Card::new()
            .flush()
            .interactive("search-hero-card")
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| act(this, &open, cx)))
            .on_menu(cx.listener(move |this, event: &ClickEvent, _, cx| {
                let at = event.position();
                match &menu_kind {
                    HeroMenu::Context(kind) => {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu { kind: kind.clone(), at })))
                    }
                    HeroMenu::Track(track) => cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                        track: (**track).clone(),
                        at,
                        from_playlist: None,
                    }))),
                    HeroMenu::Source(item) => {
                        let links = Arc::clone(&this.external.links);
                        if let Some(menu) = this.source_menu.ask(&this.core, item, at, &links, cx) {
                            cx.emit(PageEvent::TrackMenu(Box::new(menu)));
                        }
                    }
                }
            }))
            .child(
                div()
                    .w_full()
                    .h(dp(height))
                    .flex()
                    .items_center()
                    .gap(dp(SPACE_6))
                    .px(dp(SPACE_6))
                    .child(div().flex_none().child(art))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(dp(SPACE_2))
                            .child(title_block(lines, size, words_w, md::on_surface(), cx))
                            .child(meta_row)
                            .child(play_btn),
                    ),
            );
        Some(card.into_any_element())
    }

    /// Two-column split (or stacked on narrow windows): «Risultato migliore» (~40%) and «Brani» (~60%).
    fn hero_split(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let best = self.answers.best?;
        let margin = self.frame.margin();
        let inner = self.frame.frame.inner;
        let split = inner >= HERO_SPLIT_MIN && !self.songs.is_empty();
        let (card_w, card_h) = match (split, self.songs.is_empty()) {
            (true, _) => ((inner * HERO_CARD_SHARE).max(HERO_CARD_MIN), HERO_CARD_H),
            (false, false) => (inner, HERO_LOW_H),
            (false, true) => (inner.min(HERO_CARD_MAX), HERO_LOW_H),
        };
        let hero_card = self.hero_card(best, (card_w, card_h), cx)?;
        let heading = |text: &'static str| {
            div()
                .h(dp(44.0))
                .flex()
                .items_center()
                .justify_between()
                .child(div().display(SECTION).text_color(md::on_surface()).child(text))
        };
        let left = div().flex().flex_col().min_w_0().child(heading("Risultato migliore")).child(hero_card);
        let page =
            |body: AnyElement| div().w_full().px(dp(margin)).pb(dp(SPACE_6)).child(body).into_any_element();

        let tracks: Vec<AnyElement> = (0..self.songs.len().min(HERO_TRACKS))
            .filter_map(|at| self.song_row("hero-song", at, cx))
            .collect();
        if tracks.is_empty() {
            return Some(page(left.w(dp(card_w)).into_any_element()));
        }
        let count = tracks.len();
        let rows = tracks.into_iter().enumerate().map(|(ix, row)| slice(Place::of(ix, count), row));
        let right = div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(
                heading("Brani").child(
                    Button::new("hero-songs-all", "Mostra tutti")
                        .ghost()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_kind(Kind::Songs, cx))),
                ),
            )
            .children(rows);
        let body = if split {
            div()
                .w_full()
                .flex()
                .items_start()
                .gap(dp(SPACE_6))
                .child(left.flex_none().w(dp(card_w)))
                .child(right.flex_1())
        } else {
            div().w_full().flex().flex_col().gap(dp(SPACE_5)).child(left.w(dp(card_w))).child(right)
        };
        Some(page(body.into_any_element()))
    }

    fn item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let element = self.row_at(ix, cx).unwrap_or_else(|| div().into_any_element());
        let section = self.sections.get(ix).copied().unwrap_or(0);
        let wrapped = self.frame.wrap(element, section, window);
        self.frame.fade(wrapped, ix)
    }

    /// Row `ix` on its slab: the songs, the results of the web and the links share one while they follow each other.
    fn on_slab(&self, ix: usize, row: impl IntoElement) -> AnyElement {
        let on_slab = |row: &Row| {
            matches!(
                row,
                Row::PlayVideo | Row::ImportLink | Row::Song(_) | Row::Archive(_) | Row::LocalTrack(_)
            )
        };
        self.frame.slab_row(&self.rows, ix, on_slab, row)
    }

    fn row_at(&self, ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let margin = self.frame.margin();
        Some(match self.rows.get(ix)? {
            Row::HeroSplit => self.hero_split(cx)?,
            Row::Shelf(section) => self.shelf(*section, cx),
            Row::Grid(section, start) => {
                let (columns, side) = tile_layout(self.frame.frame.inner);
                let end = (start + columns).min(self.section_count(*section));
                let tiles = (*start..end).filter_map(|pos| self.tile(*section, pos, side, cx));
                div()
                    .w_full()
                    .flex()
                    .gap(dp(TILE_GAP - 2.0 * TILE_PAD))
                    .px(dp(margin - TILE_PAD))
                    .pb(dp(SPACE_5))
                    .children(tiles)
                    .into_any_element()
            }
            Row::Heading(section, count) => {
                let meta: SharedString = if *count > 0 { section.count(*count).into() } else { "".into() };
                title_meta_at(section.title().into(), meta, margin).into_any_element()
            }
            Row::Waiting(section) => {
                note_at(LoadingIndicator::new().caption(section.waiting()), margin).into_any_element()
            }
            Row::Problem(section, text) => {
                note_at(Note::error(format!("{}: {text}", section.title())), margin).into_any_element()
            }
            Row::PlayVideo => {
                let url = self.pasted_video.clone()?;
                self.on_slab(
                    ix,
                    ListRow::new("search-play-video", RowArt::Glyph(YOUTUBE_GLYPH), "Riproduci da YouTube")
                        .soft()
                        .detail("Il video del link diventa un brano del catalogo e parte subito")
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::PlayVideoLink(url.clone()))
                        })),
                )
            }
            Row::ImportLink => {
                let (url, service) = self.pasted.clone()?;
                self.on_slab(
                    ix,
                    ListRow::new(
                        "search-import-link",
                        RowArt::Glyph(playlist_brand_glyph(service)),
                        "Importa questa playlist",
                    )
                    .soft()
                    .detail(format!(
                        "Playlist di {service} · i brani trovati nel catalogo entrano in una nuova playlist"
                    ))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::ImportLink(url.clone()))
                    })),
                )
            }
            Row::Song(position) => self.on_slab(ix, self.song_row("search-song", *position, cx)?),
            Row::Archive(position) => {
                let position = *position;
                let item = self.catalog.search.discover.ready()?.get(position)?;
                let busy = self.external.importing_archive(&item.identifier);
                self.on_slab(
                    ix,
                    SourceRow::new(("archive-row", position), self.archive.get(position)?.clone())
                        .busy(busy)
                        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                            if super::track_list::plays(event) {
                                this.play_archive(position, cx);
                            }
                        })),
                )
            }
            Row::LocalTrack(position) => self.on_slab(ix, self.local_track_row(*position, cx)?),
            Row::EmptyFilter(kind) => centered(
                EmptyState::lost(kind.empty_label(), "Prova un altro filtro o torna a tutti i risultati.")
                    .action(
                        Button::new("search-reset-kind", "Mostra tutto").secondary().on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.set_kind(Kind::All, cx)),
                        ),
                    ),
            )
            .into_any_element(),
        })
    }
}

/// An album of the server as the library keeps it.
fn saved_album(album: &AlbumSummary) -> SavedAlbum {
    SavedAlbum {
        id: album.id,
        title: album.title.clone(),
        artist: album.artist.clone(),
        cover_url: album.cover_url.clone(),
    }
}

/// Height (dp) of a genre's card, the side of the record that comes out of its corner and how much of it shows.
const GENRE_CARD_H: f32 = 128.0;
const GENRE_DISC: f32 = 112.0;
const GENRE_DISC_OUT: f32 = 0.62;

fn playlist_brand_glyph(service: &str) -> Glyph {
    match service {
        "Spotify" => SPOTIFY_GLYPH,
        "YouTube" | "YouTube Music" => YOUTUBE_GLYPH,
        _ => icons::FORMAT_LIST_BULLETED,
    }
}

/// Responsive columns for the Esplora genre/mood grid. Pure.
fn explore_columns(inner: f32) -> usize {
    if inner >= 960.0 {
        5
    } else if inner >= 680.0 {
        4
    } else if inner >= 460.0 {
        3
    } else {
        2
    }
}

impl SearchPage {
    /// A genre printed in its own colour, with a record coming out of its corner. A click searches its words.
    fn genre_card(
        &self,
        ix: usize,
        genre: &ExploreGenre,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = gpui::ElementId::from(("search-genre", ix));
        let wired = wire(&id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let look = crate::world::lit_of(printed_world(ix));
        let planes = &look.planes;
        let ink = md::c(planes.text);
        let label = self.catalog.genre_covers.get(genre.title).map(|url| SharedString::from(url.clone()));
        let lift = crate::motion::follow(
            gpui::ElementId::from((id, "lift")),
            if v.hovered { 1.0 } else { 0.0 },
            MOTION_LIFT,
            window,
            cx,
        );
        // The record comes out a little more under the pointer.
        let hidden = GENRE_DISC * (1.0 - GENRE_DISC_OUT - 0.14 * lift);
        let disc = div()
            .absolute()
            .right(dp(-hidden * 0.62))
            .bottom(dp(-hidden))
            .child(Record::new(GENRE_DISC).label(label).rim(md::c(planes.mark)));
        let ring = if v.force_ring { static_ring(CARD) } else { focus_ring(CARD, wired.focus.clone()) };
        let face = div()
            .relative()
            .size_full()
            .rounded(dp(CARD))
            .overflow_hidden()
            .bg(md::c(md::lerp(planes.room, planes.pool, if v.pressed { 0.7 } else { 0.35 * lift })))
            .child(disc)
            .child(
                div()
                    .relative()
                    .p(dp(SPACE_4))
                    .flex()
                    .flex_col()
                    .gap(dp(2.0))
                    .child(div().display(SECTION).text_color(ink).truncate().child(genre.title))
                    .child(
                        div()
                            .max_w(gpui::relative(0.68))
                            .id_type(SECONDARY_BODY)
                            .text_color(md::c(planes.soft))
                            .line_clamp(2)
                            .child(genre.subtitle),
                    ),
            );
        let card = wired
            .element
            .relative()
            .flex_1()
            .min_w_0()
            .h(dp(GENRE_CARD_H))
            .rounded(dp(CARD))
            .shadow(sun(THROW_CARD, md::c(md::planes().shadow)))
            .child(face)
            .child(ring);
        // The cover was found with the genre's search query: the tap searches the same words.
        let query = SharedString::from(genre.search_query);
        with_click(
            card,
            Some(std::rc::Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.kind = Kind::All;
                cx.emit(PageEvent::Search(query.clone()));
            }))),
        )
        .into_any_element()
    }

    /// Esplora idle view: the genre/mood cards first, then the search prompt and the recent searches (with
    /// clear/remove).
    fn idle_view(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let margin = self.frame.margin();

        let cols = explore_columns(self.frame.frame.inner);
        let genre_rows: Vec<AnyElement> = EXPLORE_GENRES
            .chunks(cols)
            .enumerate()
            .map(|(row_ix, chunk)| {
                let mut cards: Vec<AnyElement> = chunk
                    .iter()
                    .enumerate()
                    .map(|(col_ix, genre)| self.genre_card(row_ix * cols + col_ix, genre, window, cx))
                    .collect();
                while cards.len() < cols {
                    cards.push(div().flex_1().min_w_0().into_any_element());
                }
                div().w_full().flex().gap(dp(GAP)).children(cards).into_any_element()
            })
            .collect();

        let explore = div()
            .flex()
            .flex_col()
            .gap(dp(SPACE_3))
            .child(div().display(PAGE).text_color(md::on_surface()).child("Cosa cerchi?"))
            .child(div().pb(dp(SPACE_3)).id_type(BODY).text_color(md::soft()).child(
                "Un brano, un artista, un album, una playlist. Oppure incolla un link di YouTube o Spotify.",
            ))
            .child(div().w_full().flex().flex_col().gap(dp(GAP)).children(genre_rows));

        let mut column = div()
            .w_full()
            .px(dp(margin))
            .pt(dp(SPACE_6))
            .pb(dp(SPACE_6))
            .flex()
            .flex_col()
            .gap(dp(SPACE_6))
            .child(explore);

        if !self.search_history.is_empty() {
            let pills: Vec<AnyElement> = self
                .search_history
                .iter()
                .enumerate()
                .map(|(ix, query)| {
                    let wired = wire(&("search-recent", ix).into(), false, Preview::Live, window, cx);
                    let v = wired.visual;
                    let t = if v.pressed { 1.0 } else { v.hover_t };
                    let fill =
                        md::c(md::lerp(scheme.surface_container_high, scheme.surface_container_highest, t));
                    let ring = if v.force_ring {
                        static_ring(identity::shape::PILL)
                    } else {
                        focus_ring(identity::shape::PILL, wired.focus.clone())
                    };
                    let search_query = SharedString::from(query.clone());
                    let remove_query = query.clone();
                    let remove_btn = with_tooltip(
                        div()
                            .id(("search-recent-remove", ix))
                            .flex_none()
                            .size(dp(20.0))
                            .rounded(r(identity::shape::ROUND))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(md::alpha(scheme.on_surface, 0.10)))
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_press(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.core
                                    .read(cx)
                                    .library(LibraryCmd::ForgetSearch(Some(remove_query.clone())));
                            }))
                            .child(Icon::new(icons::CLOSE, md::c(scheme.on_surface_variant)).size(14.0)),
                        "Rimuovi dalla cronologia",
                        None,
                    );
                    let pill = wired
                        .element
                        .relative()
                        .flex_none()
                        .h(dp(34.0))
                        .pl(dp(SPACE_3))
                        .pr(dp(SPACE_2))
                        .rounded(r(identity::shape::PILL))
                        .bg(fill)
                        .flex()
                        .items_center()
                        .gap(dp(SPACE_2))
                        .child(Icon::new(icons::HISTORY, md::c(scheme.on_surface_variant)).size(14.0))
                        .child(
                            div()
                                .id_type(SECONDARY_BODY)
                                .text_color(md::c(scheme.on_surface))
                                .whitespace_nowrap()
                                .child(query.clone()),
                        )
                        .child(remove_btn)
                        .child(ring);
                    with_click(
                        pill,
                        Some(std::rc::Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.kind = Kind::All;
                            cx.emit(PageEvent::Search(search_query.clone()));
                        }))),
                    )
                    .into_any_element()
                })
                .collect();

            column = column.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(dp(SPACE_3))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(dp(SPACE_3))
                            .child(
                                div().display(SECTION).text_color(md::on_surface()).child("Ricerche recenti"),
                            )
                            .child(Button::new("search-clear-history", "Cancella tutto").ghost().on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.core.read(cx).library(LibraryCmd::ForgetSearch(None));
                                }),
                            )),
                    )
                    .child(div().flex().flex_wrap().gap(dp(SPACE_2)).children(pills)),
            );
        }

        div()
            .id("search-idle-scroll")
            .relative()
            .size_full()
            .overflow_y_scroll()
            .child(column)
            .into_any_element()
    }
}

/// The two views have the same results (the same `Arc`s): a change elsewhere in the catalogue does not
/// redraw the page.
fn same_search(a: &SearchView, b: &SearchView) -> bool {
    same_load(&a.results, &b.results)
        && same_load(&a.sources, &b.sources)
        && same_load(&a.discover, &b.discover)
        && same_load(&a.playlists, &b.playlists)
        && Arc::ptr_eq(&a.artists, &b.artists)
        && a.submitted == b.submitted
}

fn same_load<T: ?Sized>(a: &Load<Arc<T>>, b: &Load<Arc<T>>) -> bool {
    match (a, b) {
        (Load::Ready(x), Load::Ready(y)) => Arc::ptr_eq(x, y),
        (Load::Idle, Load::Idle) | (Load::Loading, Load::Loading) => true,
        (Load::Failed(x), Load::Failed(y)) => x == y,
        _ => false,
    }
}

impl Render for SearchPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The spot is marked again in this frame's paint, if the playing row is visible.
        self.spot.clear();
        self.frame.begin(window, Some(&self.list));
        let content: AnyElement = match &self.screen {
            Screen::Idle => self.idle_view(window, cx),
            Screen::Loading => centered(LoadingIndicator::new().caption("Cerco…")).into_any_element(),
            Screen::Failed(error) => {
                let core = self.core.clone();
                let query = self.catalog.search.submitted.clone();
                centered(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(dp(SPACE_5))
                        .child(div().type_role(TYPE_BODY).text_color(col(TEXT_ERROR)).child(error.clone()))
                        .child(Button::new("search-retry", "Riprova").table().on_click(move |_, _, cx| {
                            core.read(cx).catalog(CatalogCmd::Search(query.clone()));
                        })),
                )
                .into_any_element()
            }
            Screen::Empty => centered(EmptyState::lost(
                "Nessun risultato",
                "Prova con un altro titolo, un artista o un link.",
            ))
            .into_any_element(),
            Screen::List => {
                let show_chips = self.pasted.is_none() && self.pasted_video.is_none();
                let list_el = list(
                    self.list.clone(),
                    cx.processor(|this: &mut Self, ix: usize, window, cx| this.item(ix, window, cx)),
                )
                .flex_1()
                .min_h_0();
                let mut column = div().size_full().flex().flex_col();
                if show_chips {
                    let chips: Vec<AnyElement> = Kind::ALL
                        .iter()
                        .map(|kind| {
                            let kind = *kind;
                            Chip::new(("search-kind", kind as usize), kind.label())
                                .selected(self.kind == kind)
                                .on_click(
                                    cx.listener(move |this, _: &ClickEvent, _, cx| this.set_kind(kind, cx)),
                                )
                                .into_any_element()
                        })
                        .collect();
                    column = column.child(
                        div()
                            .flex_none()
                            .flex()
                            .flex_wrap()
                            .gap(dp(SPACE_2 + 2.0))
                            .px(dp(self.frame.margin()))
                            .pt(dp(SPACE_3))
                            .pb(dp(SPACE_4))
                            .children(chips),
                    );
                }
                column.child(list_el).into_any_element()
            }
        };
        div()
            .relative()
            .size_full()
            .child(self.frame.measure(cx.entity().downgrade(), Self::set_frame))
            .child(content)
    }
}

/// Content in the middle, a third from the top, like the guidelines' empty states.
fn centered(content: impl IntoElement) -> gpui::Div {
    div().size_full().flex().justify_center().pt(dp(80.0)).child(content)
}

#[cfg(test)]
mod tests {
    use psytify_core::api::models::fixtures;
    use psytify_core::error::AppError;

    use super::*;

    #[test]
    fn a_pasted_playlist_link_offers_only_the_import() {
        let link = " https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=1 ";
        assert_eq!(
            pasted_link(link),
            Some(("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=1".to_owned(), "Spotify"))
        );
        assert_eq!(pasted_link("linkin park"), None);
        assert_eq!(pasted_link("https://music.apple.com/it/playlist/x/pl.u-1"), None);
        let plan = link_plan(false, true);
        assert_eq!((plan.screen, plan.rows), (Screen::List, vec![Row::ImportLink]));
    }

    #[test]
    fn a_pasted_video_link_offers_the_play_first() {
        let link = " https://youtu.be/oWfGOVWrueo ";
        assert_eq!(pasted_video(link).as_deref(), Some("https://youtu.be/oWfGOVWrueo"));
        assert_eq!(pasted_video("linkin park"), None);
        let both = "https://www.youtube.com/watch?v=oWfGOVWrueo&list=PLabc";
        assert!(pasted_video(both).is_some() && pasted_link(both).is_some());
        let plan = link_plan(true, true);
        assert_eq!(plan.rows, vec![Row::PlayVideo, Row::ImportLink]);
        assert_eq!(link_plan(true, false).rows, vec![Row::PlayVideo]);
    }

    /// A search where both sides have answered, with `songs` in the merged list.
    fn found(songs: usize) -> Found<'static> {
        Found {
            server: Counted::Ready(songs),
            official: Counted::Ready(songs),
            archive: Counted::Idle,
            songs,
            cards: Cards::default(),
            hero: songs > 0,
            lossless: LosslessRows::default(),
            impatient: false,
        }
    }

    #[test]
    fn the_page_waits_for_both_answers_but_not_forever() {
        let idle = plan(Found { server: Counted::Idle, ..found(3) }, Kind::All, 4);
        assert_eq!((idle.screen, idle.rows), (Screen::Idle, Vec::new()));
        let half = Found { official: Counted::Loading, hero: false, ..found(2) };
        assert_eq!(plan(half, Kind::All, 4).screen, Screen::Loading);
        // Its time is up: what the server has, and where the rest will be.
        let late = plan(Found { impatient: true, ..half }, Kind::All, 4);
        assert_eq!(late.screen, Screen::List);
        assert_eq!(late.rows[..3], [Row::Heading(Section::Songs, 0), Row::Song(0), Row::Song(1)]);
        assert!(late.rows.contains(&Row::Waiting(Section::Songs)));
        let neither = Found { server: Counted::Loading, impatient: true, ..half };
        assert_eq!(plan(neither, Kind::All, 4).screen, Screen::Loading);
    }

    #[test]
    fn everything_starts_with_the_best_result_and_keeps_the_rest_of_the_songs_for_the_end() {
        let cards = Cards { artists: 5, albums: 4, playlists: 1, shared: 6, ..Cards::default() };
        let all = plan(Found { cards, archive: Counted::Ready(1), ..found(30) }, Kind::All, 4);
        assert_eq!(all.rows[0], Row::HeroSplit);
        assert_eq!(
            all.rows[1..5],
            [
                Row::Shelf(Section::Artists),
                Row::Shelf(Section::Albums),
                Row::Shelf(Section::Playlists),
                Row::Heading(Section::MoreSongs, 0),
            ]
        );
        let songs: Vec<&Row> = all.rows.iter().filter(|row| matches!(row, Row::Song(_))).collect();
        assert_eq!(songs.len(), MORE_SONGS);
        assert_eq!(songs[0], &Row::Song(HERO_TRACKS), "after those beside the best result");
        assert_eq!(all.rows.last(), Some(&Row::Archive(0)));
        assert!(!all.rows.contains(&Row::Shelf(Section::Shared)), "strangers' playlists are for who asks");
        assert_eq!(plan(found(30), Kind::Songs, 4).rows.len(), 31, "all of them under their chip");
    }

    #[test]
    fn words_that_are_nobodys_name_show_their_songs_without_a_card() {
        let plain = plan(Found { hero: false, ..found(12) }, Kind::All, 4);
        assert_eq!(plain.rows[0], Row::Heading(Section::Songs, 0));
        assert_eq!(plain.rows.iter().filter(|row| matches!(row, Row::Song(_))).count(), 12);
        let mut seen: Vec<&Row> = plain.rows.iter().filter(|row| matches!(row, Row::Song(_))).collect();
        seen.dedup();
        assert_eq!(seen.len(), 12, "none of them twice");
    }

    #[test]
    fn a_chip_shows_its_own_kind_as_a_grid_or_says_there_is_none() {
        let cards = Cards { artists: 5, playlists: 1, shared: 2, local_playlists: 1, ..Cards::default() };
        let artists = plan(Found { cards, ..found(2) }, Kind::Artists, 4);
        assert_eq!(
            artists.rows,
            [
                Row::Heading(Section::Artists, 5),
                Row::Grid(Section::Artists, 0),
                Row::Grid(Section::Artists, 4)
            ]
        );
        let playlists = plan(Found { cards, ..found(2) }, Kind::Playlists, 4);
        assert_eq!(
            playlists.rows,
            [
                Row::Heading(Section::Playlists, 1),
                Row::Grid(Section::Playlists, 0),
                Row::Heading(Section::LocalPlaylists, 1),
                Row::Grid(Section::LocalPlaylists, 0),
                Row::Heading(Section::Shared, 2),
                Row::Grid(Section::Shared, 0),
            ]
        );
        let none = plan(found(2), Kind::Albums, 4);
        assert_eq!((none.screen, none.rows), (Screen::List, vec![Row::EmptyFilter(Kind::Albums)]));
    }

    #[test]
    fn a_source_that_did_not_answer_says_why_and_the_others_stay() {
        let without = Found { official: Counted::Failed(&AppError::Network), ..found(1) };
        let rows = plan(without, Kind::All, 4).rows;
        assert_eq!(rows[..2], [Row::HeroSplit, Row::Problem(Section::Songs, AppError::Network.to_string())]);
        let archive = Found { archive: Counted::Failed(&AppError::Network), ..found(1) };
        assert_eq!(
            plan(archive, Kind::All, 4).rows.last(),
            Some(&Row::Problem(Section::Archive, AppError::Network.to_string()))
        );
        let server = Found { server: Counted::Failed(&AppError::Timeout), ..found(1) };
        assert_eq!(plan(server, Kind::All, 4).screen, Screen::List);
        let alone = Found { server: Counted::Failed(&AppError::Timeout), ..found(0) };
        assert_eq!(plan(alone, Kind::All, 4).screen, Screen::Failed(AppError::Timeout.to_string()));
    }

    #[test]
    fn nothing_anywhere_is_empty() {
        let nothing = plan(found(0), Kind::All, 4);
        assert_eq!((nothing.screen, nothing.rows), (Screen::Empty, Vec::new()));
        let coming = Found { archive: Counted::Loading, ..found(0) };
        assert_eq!(plan(coming, Kind::All, 4).screen, Screen::List, "the Archive is still searching");
    }

    #[test]
    fn other_sources_are_named_in_the_detail_and_the_official_one_is_not() {
        let item = |source| SourceItem {
            source,
            id: "1".into(),
            title: "Sera".into(),
            artist: "Marea".into(),
            duration_ms: Some(61_000),
            cover_url: None,
        };
        assert_eq!(source_detail(&item(SourceKind::Deezer)), "Marea");
        assert_eq!(source_detail(&item(SourceKind::YouTube)), "YouTube · Marea");
        assert_eq!(source_detail(&item(SourceKind::Spotify)), "Marea", "its whole page is from there");
        assert_eq!(source_data(0, &item(SourceKind::Deezer)).duration, SharedString::from("1:01"));
        let no_length = SourceItem { duration_ms: None, ..item(SourceKind::Bandcamp) };
        assert_eq!(source_data(4, &no_length).duration, SharedString::default());
        assert_eq!(source_data(4, &no_length).index, 5);
    }

    #[test]
    fn archive_rows_say_who_the_licence_and_the_quality() {
        let item = DiscoverItem {
            identifier: "marea-live".into(),
            title: "Live".into(),
            creator: Some("Marea".into()),
            licence: "cc-by".into(),
            year: Some("2019".into()),
            cover_url: None,
            lossless: true,
        };
        assert_eq!(archive_data(0, &item).detail, SharedString::from("Marea · CC BY · 2019 · Lossless"));
        let bare = DiscoverItem { creator: None, year: None, lossless: false, ..item };
        assert_eq!(archive_data(0, &bare).detail, SharedString::from("CC BY"));
    }

    #[test]
    fn lossless_filter_keeps_only_lossless_server_and_archive_tracks() {
        let mut flac = fixtures::track(1);
        flac.audio_format = "FLAC".into();
        let mut mp3 = fixtures::track(2);
        mp3.audio_format = "mp3".into();
        assert!(is_lossless_track(&flac));
        assert!(!is_lossless_track(&mp3));

        let archive = Counted::Ready(4);
        let lossless = LosslessRows { songs: &[1], archive: &[0, 3], ..LosslessRows::default() };
        let filtered = plan(Found { lossless, archive, ..found(3) }, Kind::Lossless, 4);
        assert_eq!(filtered.screen, Screen::List);
        assert_eq!(
            filtered.rows,
            [
                Row::Heading(Section::Songs, 1),
                Row::Song(1),
                Row::Heading(Section::Archive, 2),
                Row::Archive(0),
                Row::Archive(3),
            ]
        );
        let none = plan(Found { archive, ..found(2) }, Kind::Lossless, 4);
        assert_eq!((none.screen, none.rows), (Screen::List, vec![Row::EmptyFilter(Kind::Lossless)]));
    }

    #[test]
    fn explore_genres_and_columns_cover_all_required_moods() {
        assert_eq!(EXPLORE_GENRES.len(), 10);
        let titles: Vec<&str> = EXPLORE_GENRES.iter().map(|g| g.title).collect();
        assert_eq!(
            titles,
            [
                "Hip-Hop",
                "Rock",
                "Pop",
                "Elettronica",
                "Indie",
                "Jazz",
                "Classica",
                "Italiano",
                "Lo-Fi",
                "J-Pop"
            ]
        );
        assert_eq!(explore_columns(1000.0), 5);
        assert_eq!(explore_columns(720.0), 4);
        assert_eq!(explore_columns(500.0), 3);
        assert_eq!(explore_columns(360.0), 2);
    }

    #[test]
    fn embedded_links_in_search_text_are_detected_and_mapped_to_brand_logos() {
        assert_eq!(
            pasted_link("ascolta https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=1 oggi"),
            Some(("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=1".to_owned(), "Spotify"))
        );
        assert_eq!(
            pasted_video("video Live https://music.youtube.com/watch?v=oWfGOVWrueo&si=1").as_deref(),
            Some("https://music.youtube.com/watch?v=oWfGOVWrueo&si=1")
        );
        assert_eq!(playlist_brand_glyph("Spotify"), SPOTIFY_GLYPH);
        assert_eq!(playlist_brand_glyph("YouTube"), YOUTUBE_GLYPH);
        assert_eq!(playlist_brand_glyph("YouTube Music"), YOUTUBE_GLYPH);
        assert_eq!(playlist_brand_glyph("Deezer"), icons::FORMAT_LIST_BULLETED);
    }

    #[test]
    fn local_fuzzy_matches_surface_even_when_server_fails_or_returns_empty() {
        let cards = Cards { local_tracks: 2, local_playlists: 1, ..Cards::default() };
        let failed = Counted::Failed(&AppError::Network);
        let offline = plan(Found { server: failed, official: failed, cards, ..found(0) }, Kind::All, 4);
        assert_eq!(offline.screen, Screen::List);
        assert!(offline.rows.contains(&Row::Shelf(Section::LocalPlaylists)));
        assert!(offline.rows.contains(&Row::Heading(Section::LocalTracks, 2)));
        assert!(offline.rows.contains(&Row::LocalTrack(0)));
        assert!(offline.rows.contains(&Row::LocalTrack(1)));
    }
}
