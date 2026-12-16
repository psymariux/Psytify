//! «Cerca»: variable-height editorial search page (`ListState`), with filter chips, a hero split
//! («Risultato migliore» + top tracks), horizontal shelves / tile grids for artists, albums, and
//! playlists, and single-click track sections (official catalogue, already on server, Internet Archive).
//!
//! Typing happens in the title bar / search field (`Shell`), which sends `CatalogCmd::SearchInput` on
//! every key: the 300 ms debounce and «the last search wins» belong to the core.
//!
//! A pasted link to a YouTube video offers «Riproduci da YouTube» (`PageEvent::PlayVideoLink`).
//! A pasted playlist link of a supported service (`import_link::playlist_link`) is not searched and
//! offers «Importa questa playlist» (`PageEvent::ImportLink`).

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
use psytify_core::search::{BestCandidates, BestMatch, LocalSearchResults, local_search, pick_best_match};
use psytify_core::shared::Shared;
use psytify_core::snapshot::{CatalogView, DownloadsView, ExternalView, LibraryView, SearchView};
use psytify_design::brand;
use psytify_design::contrast::contrast_ratio;
use psytify_design::identity;
use psytify_design::identity::palette::{self, ACCENT_WARM};
use psytify_design::identity::typography::{BODY, METADATA, PAGE_TITLE, SECONDARY_BODY, SECTION_TITLE};
use psytify_design::sprite;
use psytify_design::tokens::color::{
    CONTROL_BORDER_HOVER, LINE_SUBTLE, Rgba, SURFACE_RAISED, SURFACE_SELECTED, TEXT_ERROR, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use psytify_design::tokens::size::{TILE_GAP, tile_grid};
use psytify_design::tokens::space::{SPACE_2, SPACE_3, SPACE_4, SPACE_5, SPACE_6};
use psytify_design::tokens::type_::TYPE_BODY;
use uuid::Uuid;

use super::page_frame::PageFrame;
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
use crate::components::section::{Note, note_at, title_meta_at};
use crate::components::shelf::{Shelf, ShelfPage, Wheel};
use crate::components::source_row::{SourceData, SourceRow};
use crate::components::tile::{AlbumTile, Cover, TILE_PAD};
use crate::components::tooltip::with_tooltip;
use crate::components::track_row::{TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::covers::Covers;
use crate::format;
use crate::md::icons::{self, Glyph, Icon};
use crate::md::shape::{focus_ring, hairline_border, static_ring};
use crate::md::swatches::{Swatch, Swatches};
use crate::theme::{IdText, TypeStyle, col, dp, geist_weight, hairline, md, mix, r, raw};

const SPOTIFY_GLYPH: Glyph = Glyph::from_static("brand/spotify", brand::SPOTIFY);
const YOUTUBE_GLYPH: Glyph = Glyph::from_static("brand/youtube", brand::YOUTUBE);

/// Official catalogue tracks shown below the hero/shelves: the others are found by refining the search.
const OFFICIAL_TRACKS: usize = 12;
/// Maximum artists, albums, and playlists kept per section.
const CARDS: usize = 18;
/// Top tracks shown alongside «Risultato migliore» in the hero split.
const HERO_TRACKS: usize = 5;
/// Inner width threshold (dp) where «Risultato migliore» and «Brani» sit side-by-side.
const HERO_SPLIT_MIN: f32 = 720.0;
/// Cover side (dp) inside the hero card.
const HERO_COVER_SIDE: f32 = 100.0;
/// Tile side bounds (dp) for Search artist, album, and playlist shelves/grids.
const TILE_MIN_SIDE: f32 = 152.0;
const TILE_MAX_SIDE: f32 = 164.0;
/// Overdraw margin (dp) for GPUI's variable-height `list`.
const LIST_OVERDRAW: f32 = 360.0;

/// The sections, for headers, shelves, and filter chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    OfficialArtists,
    Official,
    OfficialAlbums,
    OfficialPlaylists,
    Server,
    ServerArtists,
    ServerAlbums,
    LocalTracks,
    LocalPlaylists,
    Archive,
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Self::OfficialArtists => "Artisti",
            Self::Official => "Catalogo ufficiale",
            Self::OfficialAlbums => "Album",
            Self::OfficialPlaylists => "Playlist",
            Self::Server => "Già nel catalogo",
            Self::ServerArtists => "Artisti nel catalogo",
            Self::ServerAlbums => "Album nel catalogo",
            Self::LocalTracks => "Nella tua libreria",
            Self::LocalPlaylists => "Le tue playlist",
            Self::Archive => "Da Internet Archive",
        }
    }

    /// The count next to the title: tracks, artists, albums or playlists.
    fn count(self, count: usize) -> String {
        match self {
            Self::OfficialArtists | Self::ServerArtists if count == 1 => "1 artista".to_owned(),
            Self::OfficialArtists | Self::ServerArtists => format!("{count} artisti"),
            Self::OfficialAlbums | Self::ServerAlbums => format!("{count} album"),
            Self::OfficialPlaylists | Self::LocalPlaylists => format!("{count} playlist"),
            Self::Official | Self::Server | Self::LocalTracks | Self::Archive => format::tracks(count),
        }
    }

    fn waiting(self) -> &'static str {
        match self {
            Self::Official => "Cerco nel catalogo ufficiale…",
            Self::Archive => "Cerco su Internet Archive…",
            _ => "Cerco…",
        }
    }

    /// Index into `SearchPage::shelves` for card sections.
    fn shelf_ix(self) -> Option<usize> {
        match self {
            Self::OfficialArtists => Some(0),
            Self::ServerArtists => Some(1),
            Self::OfficialAlbums => Some(2),
            Self::ServerAlbums => Some(3),
            Self::OfficialPlaylists => Some(4),
            Self::LocalPlaylists => Some(5),
            Self::Official | Self::Server | Self::LocalTracks | Self::Archive => None,
        }
    }
}

/// A track shown in the hero «Brani» panel next to «Risultato migliore».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeroTrack {
    Server(usize),
    Official(usize),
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
    Source(usize),
    Track(usize),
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
            Self::All => true,
            Self::Songs => matches!(section, Official | Server | LocalTracks | Archive),
            Self::Artists => matches!(section, OfficialArtists | ServerArtists),
            Self::Albums => matches!(section, OfficialAlbums | ServerAlbums),
            Self::Playlists => matches!(section, OfficialPlaylists | LocalPlaylists),
            Self::Lossless => matches!(section, Server | LocalTracks | Archive),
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
        return Some((SharedString::from("LOSSLESS"), BadgeKind::Quality));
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

/// Collects up to `HERO_TRACKS` tracks for the «Brani» column beside «Risultato migliore», preferring
/// directly playable server tracks and filling remaining slots from official catalogue tracks without
/// repeating the same `(title, artist)`. Pure.
fn collect_hero_tracks(tracks: &[Track], sources: &[SourceItem]) -> Vec<HeroTrack> {
    let mut out = Vec::with_capacity(HERO_TRACKS);
    let mut seen = HashSet::new();
    for (ix, track) in tracks.iter().take(HERO_TRACKS).enumerate() {
        seen.insert((track.title.trim().to_lowercase(), track.artist.name.trim().to_lowercase()));
        out.push(HeroTrack::Server(ix));
    }
    for (ix, item) in sources.iter().enumerate() {
        if out.len() >= HERO_TRACKS {
            break;
        }
        let key = (item.title.trim().to_lowercase(), item.artist.trim().to_lowercase());
        if seen.insert(key) {
            out.push(HeroTrack::Official(ix));
        }
    }
    out
}

/// Artists, albums, playlists and local fuzzy matches besides the tracks (already capped).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cards {
    official_artists: usize,
    official_albums: usize,
    official_playlists: usize,
    server_artists: usize,
    server_albums: usize,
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

/// Pushes a track or external section header + status/rows.
fn track_section(rows: &mut Vec<Row>, which: Section, load: Counted, shown: usize, row: fn(usize) -> Row) {
    match load {
        Counted::Idle | Counted::Ready(0) => {}
        Counted::Loading => {
            rows.push(Row::Heading(which, 0));
            rows.push(Row::Waiting(which));
        }
        Counted::Failed(error) => {
            rows.push(Row::Heading(which, 0));
            rows.push(Row::Problem(which, error.to_string()));
        }
        Counted::Ready(_) => {
            rows.push(Row::Heading(which, shown));
            rows.extend((0..shown).map(row));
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
    tracks: &'a [usize],
    local_tracks: &'a [usize],
    archive: &'a [usize],
}

#[cfg(test)]
fn plan(results: Counted, sources: Counted, discover: Counted) -> Plan {
    plan_all(results, sources, discover, Cards::default(), Kind::All, 4, false, LosslessRows::default())
}

/// Which rows to show and in what order. Pure: depends only on the loads, counts, active filter,
/// grid column count, and whether a hero split exists.
#[allow(clippy::too_many_arguments)]
fn plan_all(
    results: Counted,
    sources: Counted,
    discover: Counted,
    extra: Cards,
    kind: Kind,
    grid_cols: usize,
    has_hero: bool,
    lossless: LosslessRows<'_>,
) -> Plan {
    match results {
        Counted::Idle => return Plan { screen: Screen::Idle, rows: Vec::new() },
        Counted::Loading => return Plan { screen: Screen::Loading, rows: Vec::new() },
        Counted::Ready(_) | Counted::Failed(_) => {}
    }

    let mut all_rows = Vec::new();
    if kind == Kind::All && has_hero {
        all_rows.push(Row::HeroSplit);
    }

    let official_artists = if matches!(sources, Counted::Loading) { 0 } else { extra.official_artists };
    if kind.keeps(Section::OfficialArtists) {
        card_section(&mut all_rows, Section::OfficialArtists, official_artists, kind, grid_cols);
    }
    if kind.keeps(Section::ServerArtists) {
        card_section(&mut all_rows, Section::ServerArtists, extra.server_artists, kind, grid_cols);
    }
    if kind.keeps(Section::OfficialAlbums) {
        card_section(&mut all_rows, Section::OfficialAlbums, extra.official_albums, kind, grid_cols);
    }
    if kind.keeps(Section::ServerAlbums) {
        card_section(&mut all_rows, Section::ServerAlbums, extra.server_albums, kind, grid_cols);
    }
    if kind.keeps(Section::OfficialPlaylists) {
        card_section(&mut all_rows, Section::OfficialPlaylists, extra.official_playlists, kind, grid_cols);
    }
    if kind.keeps(Section::LocalPlaylists) {
        card_section(&mut all_rows, Section::LocalPlaylists, extra.local_playlists, kind, grid_cols);
    }

    if kind.keeps(Section::Official) {
        let shown = sources.rows().min(OFFICIAL_TRACKS);
        track_section(&mut all_rows, Section::Official, sources, shown, Row::Source);
    }
    if kind.keeps(Section::Server) {
        if kind == Kind::Lossless {
            if !lossless.tracks.is_empty() {
                all_rows.push(Row::Heading(Section::Server, lossless.tracks.len()));
                all_rows.extend(lossless.tracks.iter().copied().map(Row::Track));
            }
        } else {
            let tracks = results.rows();
            if tracks > 0 {
                all_rows.push(Row::Heading(Section::Server, tracks));
                all_rows.extend((0..tracks).map(Row::Track));
            }
        }
    }
    if kind.keeps(Section::LocalTracks) {
        if kind == Kind::Lossless {
            if !lossless.local_tracks.is_empty() {
                all_rows.push(Row::Heading(Section::LocalTracks, lossless.local_tracks.len()));
                all_rows.extend(lossless.local_tracks.iter().copied().map(Row::LocalTrack));
            }
        } else if extra.local_tracks > 0 {
            all_rows.push(Row::Heading(Section::LocalTracks, extra.local_tracks));
            all_rows.extend((0..extra.local_tracks).map(Row::LocalTrack));
        }
    }
    if kind.keeps(Section::Archive) {
        if kind == Kind::Lossless {
            match discover {
                Counted::Idle | Counted::Ready(0) => {}
                Counted::Loading => {
                    all_rows.push(Row::Heading(Section::Archive, 0));
                    all_rows.push(Row::Waiting(Section::Archive));
                }
                Counted::Failed(error) => {
                    all_rows.push(Row::Heading(Section::Archive, 0));
                    all_rows.push(Row::Problem(Section::Archive, error.to_string()));
                }
                Counted::Ready(_) if !lossless.archive.is_empty() => {
                    all_rows.push(Row::Heading(Section::Archive, lossless.archive.len()));
                    all_rows.extend(lossless.archive.iter().copied().map(Row::Archive));
                }
                Counted::Ready(_) => {}
            }
        } else {
            track_section(&mut all_rows, Section::Archive, discover, discover.rows(), Row::Archive);
        }
    }

    // Determine whether *anything* exists overall (regardless of active filter chip) so switching
    // to an empty filter chip stays on `Screen::List` with `Row::EmptyFilter` rather than hiding chips.
    let any_overall = has_hero
        || official_artists > 0
        || extra.server_artists > 0
        || extra.official_albums > 0
        || extra.server_albums > 0
        || extra.official_playlists > 0
        || extra.local_playlists > 0
        || extra.local_tracks > 0
        || sources.rows() > 0
        || results.rows() > 0
        || discover.rows() > 0
        || matches!(sources, Counted::Loading | Counted::Failed(_))
        || matches!(discover, Counted::Loading | Counted::Failed(_));

    let screen = match results {
        Counted::Failed(error) if !any_overall => Screen::Failed(error.to_string()),
        _ if !any_overall => Screen::Empty,
        _ => {
            if all_rows.is_empty() && kind != Kind::All {
                all_rows.push(Row::EmptyFilter(kind));
            }
            Screen::List
        }
    };
    Plan { screen, rows: all_rows }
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
    if item.source == SourceKind::Deezer {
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
    best: Option<BestMatch>,
    hero_tracks: Vec<HeroTrack>,
    tracks: Vec<RowText>,
    sources: Vec<SourceData>,
    archive: Vec<SourceData>,
    local: LocalSearchResults,
    local_track_rows: Vec<RowText>,
    local_playlist_cards: Vec<CardMeta>,
    official_artists: Vec<CardMeta>,
    server_artists: Vec<CardMeta>,
    official_albums: Vec<SourcePlaylist>,
    official_album_cards: Vec<CardMeta>,
    server_albums: Vec<CardMeta>,
    official_playlists: Vec<SourcePlaylist>,
    official_playlist_cards: Vec<CardMeta>,
    shelves: [ShelfState; 6],
    swatches: Swatches,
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
            best: None,
            hero_tracks: Vec::new(),
            tracks: Vec::new(),
            sources: Vec::new(),
            archive: Vec::new(),
            local: LocalSearchResults::default(),
            local_track_rows: Vec::new(),
            local_playlist_cards: Vec::new(),
            official_artists: Vec::new(),
            server_artists: Vec::new(),
            official_albums: Vec::new(),
            official_album_cards: Vec::new(),
            server_albums: Vec::new(),
            official_playlists: Vec::new(),
            official_playlist_cards: Vec::new(),
            shelves: [ShelfState::default(); 6],
            swatches: Swatches::new(),
            list: ListState::new(0, ListAlignment::Top, dp(LIST_OVERDRAW)),
            frame: PageFrame::default(),
            sections: Vec::new(),
            autoplay_first,
            core,
            spot: PlayingSpot::new(),
            pasted: None,
            pasted_video: None,
            kind: Kind::All,
            _changes: changes,
        };
        page.core.read(cx).catalog(CatalogCmd::EnsureGenres);
        page.follow_genre_swatches(cx);
        page.rebuild_rows(true);
        page.autoplay(cx);
        page
    }

    /// Asks the core for each genre cover's colour swatch once per URL.
    fn follow_genre_swatches(&mut self, cx: &mut Context<Self>) {
        let urls: Vec<String> = self.catalog.genre_covers.values().cloned().collect();
        for url in urls {
            self.swatches.follow(&url, &self.core, |this| &mut this.swatches, cx);
        }
    }

    /// The page comes into view (`Shell::page_shown`).
    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.core.read(cx).catalog(CatalogCmd::EnsureGenres);
        self.follow_genre_swatches(cx);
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
                self.follow_genre_swatches(cx);
                dirty = true;
            }
            if !same {
                let empty = self.rows.is_empty();
                self.rebuild_rows(query_changed);
                if empty && !self.rows.is_empty() {
                    self.frame.land(cx);
                }
                self.autoplay(cx);
                dirty = true;
            }
        }
        if changed.external && !Arc::ptr_eq(&snapshot.external, &self.external) {
            dirty |= snapshot.external.imports != self.external.imports;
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

    /// With `--play-first-official`, the first result of the official catalogue starts as soon as it arrives.
    fn autoplay(&mut self, cx: &gpui::App) {
        if self.autoplay_first && !self.sources.is_empty() {
            self.autoplay_first = false;
            self.play_source(0, cx);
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
            self.shelves = [ShelfState::default(); 6];
        }
        let search = &self.catalog.search;
        let lists = search.playlists.ready().map_or(&[][..], |lists| &lists[..]);
        self.official_albums = lists.iter().filter(|l| l.kind != "playlist").take(CARDS).cloned().collect();
        self.official_playlists =
            lists.iter().filter(|l| l.kind == "playlist").take(CARDS).cloned().collect();

        let results = search.results.ready();
        let server_tracks = results.map_or(&[][..], |r| &r.tracks[..]);
        let server_artists = results.map_or(&[][..], |r| &r.artists[..]);
        let server_albums = results.map_or(&[][..], |r| &r.albums[..]);
        let official_sources = search.sources.ready().map_or(&[][..], |s| &s[..]);

        self.official_artists = search.artists.iter().take(CARDS).map(official_artist_card).collect();
        self.server_artists = server_artists.iter().take(CARDS).map(server_artist_card).collect();
        self.official_album_cards = self.official_albums.iter().map(release_card).collect();
        self.server_albums = server_albums.iter().take(CARDS).map(server_album_card).collect();
        self.official_playlist_cards = self.official_playlists.iter().map(release_card).collect();

        let extra_lib = self.catalog.library.tracks.ready().map_or(&[][..], |t| t.as_slice());
        let mut local = local_search(&search.submitted, &self.library, extra_lib);
        let server_ids: HashSet<Uuid> = server_tracks.iter().map(|t| t.id).collect();
        local.tracks.retain(|item| !server_ids.contains(&item.track.id));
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

        let official_album_refs: Vec<&SourcePlaylist> = self.official_albums.iter().collect();
        let official_playlist_refs: Vec<&SourcePlaylist> = self.official_playlists.iter().collect();
        self.best = pick_best_match(
            &search.submitted,
            &BestCandidates {
                official_artists: &search.artists,
                server_artists,
                tracks: server_tracks,
                sources: official_sources,
                official_albums: &official_album_refs,
                server_albums,
                official_playlists: &official_playlist_refs,
            },
        );
        self.hero_tracks = collect_hero_tracks(server_tracks, official_sources);

        let extra = Cards {
            official_artists: self.official_artists.len(),
            official_albums: self.official_album_cards.len(),
            official_playlists: self.official_playlist_cards.len(),
            server_artists: self.server_artists.len(),
            server_albums: self.server_albums.len(),
            local_tracks: self.local.tracks.len(),
            local_playlists: self.local.playlists.len(),
        };
        let (grid_cols, _) = tile_layout(self.frame.frame.inner);
        let lossless_tracks: Vec<usize> = server_tracks
            .iter()
            .enumerate()
            .filter_map(|(ix, track)| is_lossless_track(track).then_some(ix))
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
            plan_all(
                Counted::of(&search.results, |results| results.tracks.len()),
                Counted::of(&search.sources, |sources| sources.len()),
                Counted::of(&search.discover, |items| items.len()),
                extra,
                self.kind,
                grid_cols,
                self.best.is_some(),
                LosslessRows {
                    tracks: &lossless_tracks,
                    local_tracks: &lossless_local,
                    archive: &lossless_archive,
                },
            )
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
        self.tracks = server_tracks.iter().map(RowText::of).collect();
        self.sources = official_sources
            .iter()
            .take(OFFICIAL_TRACKS)
            .enumerate()
            .map(|(ix, item)| source_data(ix, item))
            .collect();
        self.archive = search.discover.ready().map_or_else(Vec::new, |items| {
            items.iter().enumerate().map(|(ix, item)| archive_data(ix, item)).collect()
        });
        self.list.reset(self.rows.len());
    }

    fn results(&self) -> Option<&Arc<SearchResults>> {
        self.catalog.search.results.ready()
    }

    /// Single-click or Enter on a server track: the queue becomes the results (or lossless subset) and `start` plays.
    fn play(&self, start: usize, cx: &gpui::App) {
        let Some(results) = self.results() else { return };
        if self.kind == Kind::Lossless {
            let lossless: Vec<Track> =
                results.tracks.iter().filter(|track| is_lossless_track(track)).cloned().collect();
            if let Some(target) = results.tracks.get(start)
                && let Some(pos) = lossless.iter().position(|track| track.id == target.id)
            {
                self.core.read(cx).playback(PlaybackCmd::Play { tracks: lossless.into(), start: pos });
                return;
            }
        }
        let tracks: Arc<[Track]> = results.tracks.as_slice().into();
        self.core.read(cx).playback(PlaybackCmd::Play { tracks, start });
    }

    /// Single-click or Enter on an official catalogue (or external source) track: imports and plays it.
    fn play_source(&self, ix: usize, cx: &gpui::App) {
        let Some(item) = self.catalog.search.sources.ready().and_then(|items| items.get(ix)) else { return };
        self.core.read(cx).external(ExternalCmd::PlaySource {
            source: item.source,
            id: item.id.clone(),
            video: false,
        });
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

    fn artist_menu_kind(&self, official: bool, position: usize) -> Option<ContextMenuKind> {
        if official {
            let artist = self.catalog.search.artists.get(position)?;
            if let Some(server) = self.matching_server_artist(&artist.name) {
                return Some(ContextMenuKind::ServerArtist {
                    id: server.id,
                    name: server.name.clone(),
                    cover_url: server.cover_url.clone().or_else(|| artist.image_url.clone()),
                });
            }
            Some(ContextMenuKind::OfficialArtist { meta_id: artist.id, name: artist.name.clone() })
        } else {
            let artist = self.results()?.artists.get(position)?;
            Some(ContextMenuKind::ServerArtist {
                id: artist.id,
                name: artist.name.clone(),
                cover_url: artist.cover_url.clone(),
            })
        }
    }

    fn section_count(&self, section: Section) -> usize {
        match section {
            Section::OfficialArtists => self.official_artists.len(),
            Section::ServerArtists => self.server_artists.len(),
            Section::OfficialAlbums => self.official_album_cards.len(),
            Section::ServerAlbums => self.server_albums.len(),
            Section::OfficialPlaylists => self.official_playlist_cards.len(),
            Section::LocalPlaylists => self.local_playlist_cards.len(),
            Section::Official => self.sources.len(),
            Section::Server => self.tracks.len(),
            Section::LocalTracks => self.local_track_rows.len(),
            Section::Archive => self.archive.len(),
        }
    }

    fn section_filter_kind(section: Section) -> Option<Kind> {
        match section {
            Section::OfficialArtists | Section::ServerArtists => Some(Kind::Artists),
            Section::OfficialAlbums | Section::ServerAlbums => Some(Kind::Albums),
            Section::OfficialPlaylists | Section::LocalPlaylists => Some(Kind::Playlists),
            Section::Official | Section::Server | Section::LocalTracks | Section::Archive => {
                Some(Kind::Songs)
            }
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

    /// Renders a server track row (used both in the hero «Brani» block and in «Già nel catalogo»).
    fn track_row(
        &self,
        id_prefix: &'static str,
        position: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let track = self.results()?.tracks.get(position)?;
        let text = self.tracks.get(position)?;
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
                    this.play(position, cx);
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

    /// Renders an official/external track row (`SourceRow`).
    fn source_row(
        &self,
        id_prefix: &'static str,
        position: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let item = self.catalog.search.sources.ready()?.get(position)?;
        let data = self.sources.get(position)?.clone();
        let busy = self.external.importing(item.source, &item.id);
        Some(
            SourceRow::new((id_prefix, position), data)
                .busy(busy)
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
                        this.play_source(position, cx);
                    }
                }))
                .into_any_element(),
        )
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
            Section::OfficialArtists => {
                let meta = self.official_artists.get(position)?;
                let artist_id = self.catalog.search.artists.get(position)?.id;
                let core = self.core.clone();
                let menu_kind = self.artist_menu_kind(true, position)?;
                AlbumTile::new(id, meta.title.clone(), meta.detail.clone())
                    .round()
                    .mono_subtitle()
                    .side(side)
                    .cover_url(meta.cover_url.clone())
                    .on_click(move |_, _, cx| core.read(cx).catalog(CatalogCmd::OpenMetaArtist(artist_id)))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                            kind: menu_kind.clone(),
                            at: event.position(),
                        })));
                    }))
            }
            Section::ServerArtists => {
                let meta = self.server_artists.get(position)?;
                let artist = self.results()?.artists.get(position)?;
                let artist_id = artist.id;
                let menu_kind = self.artist_menu_kind(false, position)?;
                AlbumTile::new(id, meta.title.clone(), meta.detail.clone())
                    .round()
                    .mono_subtitle()
                    .side(side)
                    .cover_url(meta.cover_url.clone())
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::Open(Page::Artist(artist_id)));
                    }))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                            kind: menu_kind.clone(),
                            at: event.position(),
                        })));
                    }))
            }
            Section::OfficialAlbums | Section::OfficialPlaylists => {
                let (releases, cards) = if section == Section::OfficialAlbums {
                    (&self.official_albums, &self.official_album_cards)
                } else {
                    (&self.official_playlists, &self.official_playlist_cards)
                };
                let release = releases.get(position)?;
                let meta = cards.get(position)?;
                let open_release = release.clone();
                let play_release = release.clone();
                let menu_release = release.clone();
                AlbumTile::new(id, meta.title.clone(), meta.detail.clone())
                    .side(side)
                    .cover_url(meta.cover_url.clone())
                    .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.core.read(cx).external(ExternalCmd::PlayRelease {
                            playlist: play_release.clone(),
                            video: false,
                        });
                    }))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::OpenSource(Box::new(open_release.clone())));
                    }))
                    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                            kind: ContextMenuKind::OfficialRelease { playlist: menu_release.clone() },
                            at: event.position(),
                        })));
                    }))
            }
            Section::ServerAlbums => {
                let meta = self.server_albums.get(position)?;
                let album = self.results()?.albums.get(position)?;
                let album_id = album.id;
                let saved = SavedAlbum {
                    id: album.id,
                    title: album.title.clone(),
                    artist: album.artist.clone(),
                    cover_url: album.cover_url.clone(),
                };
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
            Section::Official | Section::Server | Section::LocalTracks | Section::Archive => return None,
        };
        Some(tile.into_any_element())
    }

    fn shelf(&self, section: Section, cx: &mut Context<Self>) -> AnyElement {
        let ix = section.shelf_ix().unwrap_or(0);
        let (columns, side) = tile_layout(self.frame.frame.inner);
        let count = self.section_count(section);
        let page = ShelfPage::new(self.shelves[ix].start, columns, count);
        let tiles: Vec<AnyElement> =
            page.range().filter_map(|pos| self.tile(section, pos, side, cx)).collect();
        let (paged, wheeled) = (cx.entity().downgrade(), cx.entity().downgrade());
        let mut shelf = Shelf::new(("search-shelf", ix), 0, section.title(), page)
            .plain()
            .frame(self.frame.margin(), TILE_GAP)
            .bleed(TILE_PAD)
            .tiles(tiles)
            .on_page(move |start, _, cx| {
                paged.update(cx, |this, cx| this.move_shelf(section, start, cx)).ok();
            })
            .on_wheel(move |dx, _, cx| {
                wheeled.update(cx, |this, cx| this.wheel_shelf(section, dx, cx)).ok();
            });
        if let Some(target_kind) = Self::section_filter_kind(section) {
            shelf = shelf.on_show_all(
                "Mostra tutti",
                cx.listener(move |this, _: &ClickEvent, _, cx| this.set_kind(target_kind, cx)),
            );
        }
        shelf.into_any_element()
    }

    /// Editorial «Risultato migliore» card for `self.best`.
    fn hero_card(&self, best: BestMatch, cx: &mut Context<Self>) -> Option<AnyElement> {
        enum HeroAction {
            OpenMetaArtist(u64),
            OpenPage(Page),
            OpenSource(SourcePlaylist),
            PlayTrack(usize),
            PlaySource(usize),
        }
        enum HeroPlay {
            OpenMetaArtist(u64),
            PlayAlbum(Uuid),
            PlayRelease(SourcePlaylist),
            PlayTrack(usize),
            PlaySource(usize),
            OpenPage(Page),
        }
        enum HeroMenu {
            Context(ContextMenuKind),
            Track(Track),
            Source(SourceItem),
        }

        let (title, meta, quality_badge, cover_url, round, open_action, play_action, menu_kind) = match best {
            BestMatch::OfficialArtist(pos) => {
                let artist = self.catalog.search.artists.get(pos)?;
                let card = self.official_artists.get(pos)?;
                let menu = self.artist_menu_kind(true, pos)?;
                (
                    card.title.clone(),
                    card.detail.clone(),
                    None,
                    card.cover_url.clone(),
                    true,
                    HeroAction::OpenMetaArtist(artist.id),
                    HeroPlay::OpenMetaArtist(artist.id),
                    HeroMenu::Context(menu),
                )
            }
            BestMatch::ServerArtist(pos) => {
                let artist = self.results()?.artists.get(pos)?;
                let card = self.server_artists.get(pos)?;
                let menu = self.artist_menu_kind(false, pos)?;
                // If we have server tracks by this artist, playing starts the first one.
                let top_track =
                    self.results().and_then(|r| r.tracks.iter().position(|t| t.artist.id == artist.id));
                let play = match top_track {
                    Some(ix) => HeroPlay::PlayTrack(ix),
                    None => HeroPlay::OpenPage(Page::Artist(artist.id)),
                };
                (
                    card.title.clone(),
                    card.detail.clone(),
                    None,
                    card.cover_url.clone(),
                    true,
                    HeroAction::OpenPage(Page::Artist(artist.id)),
                    play,
                    HeroMenu::Context(menu),
                )
            }
            BestMatch::Track(pos) => {
                let track = self.results()?.tracks.get(pos)?;
                let text = self.tracks.get(pos)?;
                let detail = format!("Brano · {}", text.artist);
                (
                    text.title.clone(),
                    SharedString::from(detail),
                    track_quality_badge(track),
                    text.cover_url.clone(),
                    false,
                    HeroAction::PlayTrack(pos),
                    HeroPlay::PlayTrack(pos),
                    HeroMenu::Track(track.clone()),
                )
            }
            BestMatch::Source(pos) => {
                let item = self.catalog.search.sources.ready()?.get(pos)?;
                let data = self.sources.get(pos)?;
                let detail = format!("Brano · {}", data.detail);
                (
                    data.title.clone(),
                    SharedString::from(detail),
                    None,
                    data.cover_url.clone(),
                    false,
                    HeroAction::PlaySource(pos),
                    HeroPlay::PlaySource(pos),
                    HeroMenu::Source(item.clone()),
                )
            }
            BestMatch::ServerAlbum(pos) => {
                let album = self.results()?.albums.get(pos)?;
                let card = self.server_albums.get(pos)?;
                let saved = SavedAlbum {
                    id: album.id,
                    title: album.title.clone(),
                    artist: album.artist.clone(),
                    cover_url: album.cover_url.clone(),
                };
                let detail = format!("Album · {}", card.detail);
                let album_tracks_lossless = self.results().is_some_and(|r| {
                    let mut any = false;
                    let all =
                        r.tracks.iter().filter(|t| t.album.as_ref().is_some_and(|a| a.id == album.id)).all(
                            |t| {
                                any = true;
                                is_lossless_track(t)
                            },
                        );
                    any && all
                });
                let badge =
                    album_tracks_lossless.then(|| (SharedString::from("LOSSLESS"), BadgeKind::Quality));
                (
                    card.title.clone(),
                    SharedString::from(detail),
                    badge,
                    card.cover_url.clone(),
                    false,
                    HeroAction::OpenPage(Page::Album(album.id)),
                    HeroPlay::PlayAlbum(album.id),
                    HeroMenu::Context(ContextMenuKind::ServerAlbum { album: saved }),
                )
            }
            BestMatch::OfficialAlbum(pos) => {
                let release = self.official_albums.get(pos)?;
                let card = self.official_album_cards.get(pos)?;
                (
                    card.title.clone(),
                    card.detail.clone(),
                    None,
                    card.cover_url.clone(),
                    false,
                    HeroAction::OpenSource(release.clone()),
                    HeroPlay::PlayRelease(release.clone()),
                    HeroMenu::Context(ContextMenuKind::OfficialRelease { playlist: release.clone() }),
                )
            }
            BestMatch::OfficialPlaylist(pos) => {
                let release = self.official_playlists.get(pos)?;
                let card = self.official_playlist_cards.get(pos)?;
                (
                    card.title.clone(),
                    card.detail.clone(),
                    None,
                    card.cover_url.clone(),
                    false,
                    HeroAction::OpenSource(release.clone()),
                    HeroPlay::PlayRelease(release.clone()),
                    HeroMenu::Context(ContextMenuKind::OfficialRelease { playlist: release.clone() }),
                )
            }
        };

        let mut cover = Cover::new(HERO_COVER_SIDE).url(cover_url);
        cover = if round { cover.circle() } else { cover.radius(identity::shape::TILE) };

        let group: SharedString = "search-hero-group".into();
        let play_btn = div()
            .flex_none()
            .opacity(0.0)
            .group_hover(group.clone(), |style| style.opacity(1.0))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(Button::new("search-hero-play", "Riproduci").primary().icon(sprite::ICON_PLAY).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| match &play_action {
                    HeroPlay::OpenMetaArtist(id) => {
                        this.core.read(cx).catalog(CatalogCmd::OpenMetaArtist(*id));
                    }
                    HeroPlay::PlayAlbum(id) => {
                        this.core.read(cx).playback(PlaybackCmd::PlayAlbum(*id));
                    }
                    HeroPlay::PlayRelease(playlist) => {
                        this.core
                            .read(cx)
                            .external(ExternalCmd::PlayRelease { playlist: playlist.clone(), video: false });
                    }
                    HeroPlay::PlayTrack(ix) => this.play(*ix, cx),
                    HeroPlay::PlaySource(ix) => this.play_source(*ix, cx),
                    HeroPlay::OpenPage(page) => cx.emit(PageEvent::Open(*page)),
                }),
            ));

        let scheme = md::scheme();
        let mut meta_row = div().flex().items_center().gap(dp(SPACE_2)).min_w_0().child(
            div()
                .min_w_0()
                .id_type(METADATA)
                .text_color(md::c(scheme.on_surface_variant))
                .truncate()
                .child(SharedString::from(meta.to_uppercase())),
        );
        if let Some((badge_label, badge_kind)) = quality_badge {
            meta_row = meta_row.child(div().flex_none().child(Badge::new(badge_label, badge_kind)));
        }

        let card = Card::new()
            .soft()
            .interactive("search-hero-card")
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| match &open_action {
                HeroAction::OpenMetaArtist(id) => {
                    this.core.read(cx).catalog(CatalogCmd::OpenMetaArtist(*id));
                }
                HeroAction::OpenPage(page) => cx.emit(PageEvent::Open(*page)),
                HeroAction::OpenSource(playlist) => {
                    cx.emit(PageEvent::OpenSource(Box::new(playlist.clone())));
                }
                HeroAction::PlayTrack(ix) => this.play(*ix, cx),
                HeroAction::PlaySource(ix) => this.play_source(*ix, cx),
            }))
            .on_menu(cx.listener(move |this, event: &ClickEvent, _, cx| {
                let at = event.position();
                match &menu_kind {
                    HeroMenu::Context(kind) => {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu { kind: kind.clone(), at })))
                    }
                    HeroMenu::Track(track) => cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                        track: track.clone(),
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
                    .group(group)
                    .flex()
                    .flex_col()
                    .gap(dp(SPACE_5))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .justify_between()
                            .gap(dp(SPACE_4))
                            .child(cover)
                            .child(play_btn),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(dp(SPACE_2))
                            .min_w_0()
                            .child(
                                div()
                                    .id_type(PAGE_TITLE)
                                    .text_size(dp(PAGE_TITLE.min_size))
                                    .text_color(md::c(scheme.on_surface))
                                    .line_clamp(2)
                                    .text_ellipsis()
                                    .child(title),
                            )
                            .child(meta_row),
                    ),
            );
        Some(card.into_any_element())
    }

    /// Two-column split (or stacked on narrow windows): «Risultato migliore» (~40%) and «Brani» (~60%).
    fn hero_split(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let best = self.best?;
        let margin = self.frame.margin();
        let split = self.frame.frame.inner >= HERO_SPLIT_MIN;
        let hero_card = self.hero_card(best, cx)?;
        let left_heading = div()
            .pb(dp(SPACE_3))
            .id_type(SECTION_TITLE)
            .text_size(dp(SECTION_TITLE.max_size))
            .text_color(col(TEXT_PRIMARY))
            .child("Risultato migliore");
        let left = div().flex().flex_col().min_w_0().child(left_heading).child(hero_card);

        let tracks: Vec<AnyElement> = self
            .hero_tracks
            .iter()
            .filter_map(|item| match *item {
                HeroTrack::Server(pos) => self.track_row("hero-track", pos, cx),
                HeroTrack::Official(pos) => self.source_row("hero-source", pos, cx),
            })
            .collect();

        if tracks.is_empty() {
            return Some(
                div()
                    .w_full()
                    .px(dp(margin))
                    .pt(dp(SPACE_3))
                    .pb(dp(SPACE_6))
                    .child(if split { left.w(gpui::relative(0.45)) } else { left.w_full() })
                    .into_any_element(),
            );
        }

        let right_heading = div()
            .pb(dp(SPACE_3))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .id_type(SECTION_TITLE)
                    .text_size(dp(SECTION_TITLE.max_size))
                    .text_color(col(TEXT_PRIMARY))
                    .child("Brani"),
            )
            .child(
                Button::new("hero-songs-all", "Mostra tutti")
                    .ghost()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_kind(Kind::Songs, cx))),
            );
        let right = div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(right_heading)
            .child(div().mx(dp(-SPACE_3)).flex().flex_col().children(tracks));

        let body = if split {
            div()
                .w_full()
                .flex()
                .items_start()
                .gap(dp(SPACE_6))
                .child(left.w(gpui::relative(0.40)))
                .child(right.flex_1())
        } else {
            div().w_full().flex().flex_col().gap(dp(SPACE_6)).child(left).child(right)
        };
        Some(div().w_full().px(dp(margin)).pt(dp(SPACE_3)).pb(dp(SPACE_6)).child(body).into_any_element())
    }

    fn item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let element = self.row_at(ix, cx).unwrap_or_else(|| div().into_any_element());
        let section = self.sections.get(ix).copied().unwrap_or(0);
        let wrapped = self.frame.wrap(element, section, window);
        self.frame.fade(wrapped, ix)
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
                self.frame.row(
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
                self.frame.row(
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
            Row::Source(position) => self.frame.row(self.source_row("source-row", *position, cx)?),
            Row::Archive(position) => {
                let position = *position;
                let item = self.catalog.search.discover.ready()?.get(position)?;
                let busy = self.external.importing_archive(&item.identifier);
                self.frame.row(
                    SourceRow::new(("archive-row", position), self.archive.get(position)?.clone())
                        .busy(busy)
                        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                            if super::track_list::plays(event) {
                                this.play_archive(position, cx);
                            }
                        })),
                )
            }
            Row::Track(position) => self.frame.row(self.track_row("search-row", *position, cx)?),
            Row::LocalTrack(position) => self.frame.row(self.local_track_row(*position, cx)?),
            Row::EmptyFilter(kind) => centered(
                EmptyState::crate_(kind.empty_label(), "Prova un altro filtro o torna a tutti i risultati.")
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

/// Filter chip styled with `SURFACE_RAISED` / `SURFACE_SELECTED` and `ACCENT_WARM` active cue.
fn filter_chip(
    kind: Kind,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    window: &mut Window,
    cx: &mut gpui::App,
) -> AnyElement {
    let id = gpui::ElementId::from(("search-kind", kind as usize));
    let wired = wire(&id, false, Preview::Live, window, cx);
    let v = wired.visual;
    let accent = raw(ACCENT_WARM);
    let (fill, text, border) = if selected {
        (col(SURFACE_SELECTED), col(TEXT_PRIMARY), accent.opacity(0.65))
    } else if v.pressed {
        (col(SURFACE_SELECTED), col(TEXT_PRIMARY), col(CONTROL_BORDER_HOVER))
    } else {
        let hover_text = mix(TEXT_SECONDARY, TEXT_PRIMARY, v.hover_t);
        let hover_border = mix(LINE_SUBTLE, CONTROL_BORDER_HOVER, v.hover_t);
        (col(SURFACE_RAISED), hover_text, hover_border)
    };

    let mut chip = wired
        .element
        .relative()
        .flex_none()
        .h(dp(32.0))
        .px(dp(14.0))
        .rounded(r(identity::shape::PILL))
        .bg(fill)
        .flex()
        .items_center()
        .gap(dp(SPACE_2 + 2.0))
        .text_color(text)
        .whitespace_nowrap()
        .id_type(SECONDARY_BODY);
    if selected {
        chip = chip
            .font_weight(geist_weight(500))
            .child(div().flex_none().size(dp(6.0)).rounded(r(identity::shape::ROUND)).bg(accent));
    }
    chip = hairline_border(chip, hairline(window)).border_color(border);
    let ring = if v.force_ring {
        static_ring(identity::shape::PILL)
    } else {
        focus_ring(identity::shape::PILL, wired.focus.clone())
    };
    let chip = chip.child(div().relative().child(kind.label())).child(ring);
    with_click(chip, Some(std::rc::Rc::new(on_click))).into_any_element()
}

/// Height (dp) of each Apple Music / Spotify-style «Esplora generi e mood» visual card.
const GENRE_CARD_H: f32 = 114.0;
/// Square side (dp) of the cover in the bottom-right corner of a genre card. The deposit's covers are
/// already the centred square of their source, so a source that is not square fills it all the same.
const GENRE_COVER_SIDE: f32 = 64.0;
/// Minimum WCAG AA contrast for genre card subtitles over artwork-derived fields.
const GENRE_SUBTITLE_CONTRAST: f64 = 4.5;

/// Side (dp) of the Spotify and YouTube marks: Spotify's guidelines ask for 21 px at least. The marks stay
/// monochrome `on-surface`, which both brands allow.
const BRAND_MARK_DP: f32 = 22.0;
const _: () = assert!(BRAND_MARK_DP >= 21.0, "Spotify's mark is not drawn under 21 px");

/// «10 GENERI E MOOD»: the metadata beside the Esplora title, counted from the tiles shown. Pure.
fn genre_count_label(count: usize) -> String {
    format!("{count} GENERI E MOOD")
}

fn playlist_brand_glyph(service: &str) -> Glyph {
    match service {
        "Spotify" => SPOTIFY_GLYPH,
        "YouTube" | "YouTube Music" => YOUTUBE_GLYPH,
        _ => icons::FORMAT_LIST_BULLETED,
    }
}

fn genre_icon(title: &str) -> Glyph {
    match title {
        "Hip-Hop" => icons::GRAPHIC_EQ,
        "Rock" => icons::MUSIC_NOTE,
        "Pop" => icons::TRENDING_UP,
        "Elettronica" => icons::SENSORS,
        "Indie" => icons::ALBUM,
        "Jazz" => icons::HEADPHONES,
        "Classica" => icons::LYRICS,
        "Italiano" => icons::FAVORITE_BORDER,
        "Lo-Fi" => icons::AV_TIMER,
        "J-Pop" => icons::INSIGHTS,
        _ => icons::MUSIC_NOTE,
    }
}

/// Subtitle colour over a genre card's artwork-derived `field`, ensuring >= 4.5:1 AA contrast. Pure.
fn legible_genre_subtitle(field: Option<Rgba>) -> Rgba {
    let Some(field) = field else {
        return md::scheme().on_surface_variant;
    };
    let text = palette::TEXT_PRIMARY;
    let base = palette::TEXT_SECONDARY;
    for step in 0..=10u8 {
        let candidate = md::lerp(base, text, f32::from(step) * 0.10);
        if contrast_ratio(candidate, field) >= GENRE_SUBTITLE_CONTRAST {
            return candidate;
        }
    }
    text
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
    fn genre_card(
        &self,
        ix: usize,
        genre: &ExploreGenre,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scheme = md::scheme();
        let accent = raw(ACCENT_WARM);
        let wired = wire(&("search-genre", ix).into(), false, Preview::Live, window, cx);
        let v = wired.visual;
        let cover_url = self.catalog.genre_covers.get(genre.title).cloned();
        let swatch: Option<Swatch> = cover_url.as_deref().and_then(|url| self.swatches.get(url));

        let fill = match swatch {
            Some(swatch) if v.pressed => md::c(swatch.field_towards(scheme.on_surface, 0.14)),
            Some(swatch) if v.hover_t > 0.0 => {
                md::c(swatch.field_towards(scheme.on_surface, 0.08 * v.hover_t))
            }
            Some(swatch) => md::c(swatch.field),
            None if v.pressed => md::c(scheme.surface_container_highest),
            None if v.hover_t > 0.0 => {
                md::c(md::lerp(scheme.surface_container_high, scheme.surface_container_highest, v.hover_t))
            }
            None => md::c(scheme.surface_container_high),
        };
        let border = match swatch {
            Some(swatch) => md::alpha(swatch.bright, if v.hovered || v.pressed { 0.55 } else { 0.24 }),
            None if v.hovered || v.pressed => accent.opacity(0.45),
            None => md::c(scheme.outline_variant),
        };
        let num_color = match swatch {
            Some(swatch) => md::c(swatch.bright),
            None if v.hovered || v.pressed => accent,
            None => md::c(scheme.on_surface_variant),
        };
        let subtitle_color = md::c(legible_genre_subtitle(swatch.map(|s| s.field)));
        let icon_color =
            if v.hovered || v.pressed { md::c(scheme.on_surface) } else { md::c(scheme.on_surface_variant) };
        let ring = if v.force_ring {
            static_ring(identity::shape::TILE)
        } else {
            focus_ring(identity::shape::TILE, wired.focus.clone())
        };

        let has_ready_art = cover_url.as_deref().is_some_and(|url| Covers::art(url, cx).is_some());

        let art_layer: AnyElement = if let Some(url) = cover_url.filter(|_| has_ready_art) {
            div()
                .absolute()
                .bottom(dp(SPACE_3))
                .right(dp(SPACE_3))
                .child(Cover::new(GENRE_COVER_SIDE).radius(identity::shape::XS * 2.0).url(Some(url.into())))
                .into_any_element()
        } else {
            // Refined typographic + icon fallback while artwork is loading or offline.
            let badge_bg = match swatch {
                Some(s) => md::alpha(s.bright, 0.16),
                None => md::alpha(scheme.on_surface, 0.06),
            };
            let badge_icon = match swatch {
                Some(s) => md::c(s.bright),
                None => icon_color,
            };
            div()
                .absolute()
                .top(dp(SPACE_3))
                .right(dp(SPACE_3))
                .size(dp(32.0))
                .rounded(r(identity::shape::ROUND))
                .bg(badge_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(genre_icon(genre.title), badge_icon).size(16.0))
                .into_any_element()
        };

        let text_pad_r = if has_ready_art { GENRE_COVER_SIDE + SPACE_2 } else { 36.0 };
        let card = wired
            .element
            .relative()
            .flex_1()
            .min_w_0()
            .h(dp(GENRE_CARD_H))
            .p(dp(SPACE_4))
            .rounded(r(identity::shape::TILE))
            .overflow_hidden()
            .bg(fill)
            .child(art_layer)
            .child(
                div()
                    .relative()
                    .h_full()
                    .pr(dp(text_pad_r))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(div().id_type(METADATA).text_color(num_color).child(genre.num))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(dp(2.0))
                            .min_w_0()
                            .child(
                                div()
                                    .id_type(SECTION_TITLE)
                                    .text_size(dp(SECTION_TITLE.min_size))
                                    .font_weight(geist_weight(600))
                                    .text_color(md::c(scheme.on_surface))
                                    .truncate()
                                    .child(genre.title),
                            )
                            .child(
                                div()
                                    .id_type(METADATA)
                                    .text_color(subtitle_color)
                                    .line_clamp(2)
                                    .child(genre.subtitle),
                            ),
                    ),
            )
            .child(ring);
        let card = hairline_border(card, hairline(window)).border_color(border);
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

    /// Rich editorial Esplora idle view: recent searches (with clear/remove) + visual genre/mood cards.
    fn idle_view(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let margin = self.frame.margin();
        let accent = raw(ACCENT_WARM);

        let header = div()
            .flex()
            .flex_col()
            .gap(dp(SPACE_2))
            .child(div().id_type(METADATA).text_color(accent).child("ESPLORA"))
            .child(div().id_type(PAGE_TITLE).text_color(md::c(scheme.on_surface)).child("Cerca nel catalogo"))
            .child(
                div().id_type(BODY).text_color(md::c(scheme.on_surface_variant)).child(
                    "Trova brani, artisti, album e playlist, oppure incolla un link YouTube o Spotify.",
                ),
            );

        let mut column = div()
            .w_full()
            .px(dp(margin))
            .pt(dp(SPACE_6))
            .pb(dp(SPACE_6))
            .flex()
            .flex_col()
            .gap(dp(SPACE_6))
            .child(header);

        if !self.search_history.is_empty() {
            let pills: Vec<AnyElement> = self
                .search_history
                .iter()
                .enumerate()
                .map(|(ix, query)| {
                    let wired = wire(&("search-recent", ix).into(), false, Preview::Live, window, cx);
                    let v = wired.visual;
                    let fill = if v.pressed {
                        md::c(scheme.surface_container_highest)
                    } else if v.hover_t > 0.0 {
                        md::c(md::lerp(scheme.surface, scheme.surface_container_high, v.hover_t))
                    } else {
                        md::alpha(scheme.on_surface, 0.045)
                    };
                    let border = if v.hovered || v.pressed {
                        md::c(scheme.outline)
                    } else {
                        md::c(scheme.outline_variant)
                    };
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
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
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
                    let pill = hairline_border(pill, hairline(window)).border_color(border);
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
                                div()
                                    .id_type(SECTION_TITLE)
                                    .text_size(dp(SECTION_TITLE.max_size))
                                    .text_color(md::c(scheme.on_surface))
                                    .child("Ricerche recenti"),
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
                div().w_full().flex().gap(dp(SPACE_3)).children(cards).into_any_element()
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
                        .items_baseline()
                        .gap(dp(SPACE_3))
                        .child(
                            div()
                                .id_type(SECTION_TITLE)
                                .text_size(dp(SECTION_TITLE.max_size))
                                .text_color(md::c(scheme.on_surface))
                                .child("Esplora generi e mood"),
                        )
                        .child(
                            div()
                                .id_type(METADATA)
                                .text_color(md::c(scheme.on_surface_variant))
                                .child(genre_count_label(EXPLORE_GENRES.len())),
                        ),
                )
                .child(div().w_full().flex().flex_col().gap(dp(SPACE_3)).children(genre_rows)),
        );

        let hint = |icons_row: AnyElement, title: &'static str, detail: &'static str| {
            div()
                .flex_1()
                .min_w(dp(220.0))
                .flex()
                .items_start()
                .gap(dp(SPACE_3))
                .px(dp(SPACE_4))
                .py(dp(SPACE_3))
                .rounded(r(identity::shape::TILE))
                .bg(md::alpha(scheme.on_surface, 0.03))
                .border_1()
                .border_color(md::c(scheme.outline_variant))
                .child(div().pt(dp(2.0)).flex().items_center().gap(dp(6.0)).child(icons_row))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(dp(2.0))
                        .child(
                            div().id_type(SECONDARY_BODY).text_color(md::c(scheme.on_surface)).child(title),
                        )
                        .child(
                            div()
                                .id_type(METADATA)
                                .text_color(md::c(scheme.on_surface_variant))
                                .child(detail),
                        ),
                )
        };

        let brand_tint = md::c(scheme.on_surface);
        column = column.child(
            div()
                .flex()
                .flex_wrap()
                .gap(dp(SPACE_3))
                .child(hint(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(6.0))
                        .child(Icon::new(SPOTIFY_GLYPH, brand_tint).size(BRAND_MARK_DP))
                        .child(Icon::new(YOUTUBE_GLYPH, brand_tint).size(BRAND_MARK_DP))
                        .into_any_element(),
                    "Link playlist Spotify o YouTube",
                    "Incolla l'URL per importare i brani in una playlist",
                ))
                .child(hint(
                    Icon::new(YOUTUBE_GLYPH, brand_tint).size(BRAND_MARK_DP).into_any_element(),
                    "Link video YouTube",
                    "Incolla l'URL di un video per riprodurlo subito",
                )),
        );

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
                        .child(Button::new("search-retry", "Riprova").secondary().on_click(
                            move |_, _, cx| {
                                core.read(cx).catalog(CatalogCmd::Search(query.clone()));
                            },
                        )),
                )
                .into_any_element()
            }
            Screen::Empty => centered(EmptyState::crate_(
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
                            filter_chip(
                                kind,
                                self.kind == kind,
                                cx.listener(move |this, _: &ClickEvent, _, cx| this.set_kind(kind, cx)),
                                window,
                                cx,
                            )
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
            .bg(crate::theme::md::window())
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

    fn meta_artist(id: u64, name: &str, fans: u64) -> MetaArtist {
        MetaArtist { id, name: name.into(), image_url: Some("https://img/a.jpg".into()), fans }
    }

    fn source_item(id: &str, title: &str, artist: &str) -> SourceItem {
        SourceItem {
            source: SourceKind::Deezer,
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            duration_ms: Some(180_000),
            cover_url: None,
        }
    }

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

    #[test]
    fn nothing_searched_is_the_idle_page_and_the_server_loading_hides_the_rest() {
        let idle = plan(Counted::Idle, Counted::Ready(3), Counted::Idle);
        assert_eq!((idle.screen, idle.rows), (Screen::Idle, Vec::new()));
        let loading = plan(Counted::Loading, Counted::Ready(3), Counted::Ready(2));
        assert_eq!((loading.screen, loading.rows), (Screen::Loading, Vec::new()));
    }

    #[test]
    fn the_official_catalogue_comes_first_then_the_server_then_archive() {
        let plan = plan(Counted::Ready(2), Counted::Ready(3), Counted::Ready(1));
        assert_eq!(plan.screen, Screen::List);
        assert_eq!(
            plan.rows,
            vec![
                Row::Heading(Section::Official, 3),
                Row::Source(0),
                Row::Source(1),
                Row::Source(2),
                Row::Heading(Section::Server, 2),
                Row::Track(0),
                Row::Track(1),
                Row::Heading(Section::Archive, 1),
                Row::Archive(0),
            ]
        );
    }

    #[test]
    fn kind_all_places_hero_and_shelves_while_filtered_tabs_use_grids() {
        let extra = Cards {
            official_artists: 5,
            official_albums: 4,
            official_playlists: 2,
            server_artists: 2,
            server_albums: 3,
            ..Cards::default()
        };
        let all = plan_all(
            Counted::Ready(2),
            Counted::Ready(2),
            Counted::Idle,
            extra,
            Kind::All,
            4,
            true,
            LosslessRows::default(),
        );
        assert_eq!(all.rows[0], Row::HeroSplit);
        assert!(all.rows.contains(&Row::Shelf(Section::OfficialArtists)));
        assert!(all.rows.contains(&Row::Shelf(Section::OfficialAlbums)));
        assert!(all.rows.contains(&Row::Shelf(Section::OfficialPlaylists)));
        assert!(all.rows.contains(&Row::Shelf(Section::ServerArtists)));
        assert!(all.rows.contains(&Row::Shelf(Section::ServerAlbums)));

        let artists = plan_all(
            Counted::Ready(2),
            Counted::Ready(2),
            Counted::Idle,
            extra,
            Kind::Artists,
            4,
            true,
            LosslessRows::default(),
        );
        assert_eq!(
            artists.rows,
            vec![
                Row::Heading(Section::OfficialArtists, 5),
                Row::Grid(Section::OfficialArtists, 0),
                Row::Grid(Section::OfficialArtists, 4),
                Row::Heading(Section::ServerArtists, 2),
                Row::Grid(Section::ServerArtists, 0),
            ]
        );

        let playlists = plan_all(
            Counted::Ready(2),
            Counted::Ready(2),
            Counted::Idle,
            extra,
            Kind::Playlists,
            4,
            true,
            LosslessRows::default(),
        );
        assert_eq!(
            playlists.rows,
            vec![Row::Heading(Section::OfficialPlaylists, 2), Row::Grid(Section::OfficialPlaylists, 0)]
        );

        let empty_playlists = plan_all(
            Counted::Ready(2),
            Counted::Ready(2),
            Counted::Idle,
            Cards::default(),
            Kind::Playlists,
            4,
            true,
            LosslessRows::default(),
        );
        assert_eq!(empty_playlists.screen, Screen::List);
        assert_eq!(empty_playlists.rows, vec![Row::EmptyFilter(Kind::Playlists)]);
    }

    #[test]
    fn pick_best_match_prefers_exact_artist_or_exact_track() {
        let artists = vec![meta_artist(1, "Linkin Park", 497_185)];
        let track = fixtures::track(1);
        let tracks = vec![Track { title: "Numb".into(), ..track }];
        let sources = vec![source_item("1", "In the End", "Linkin Park")];

        assert_eq!(
            pick_best_match(
                "linkin park",
                &BestCandidates {
                    official_artists: &artists,
                    server_artists: &[],
                    tracks: &tracks,
                    sources: &sources,
                    official_albums: &[],
                    server_albums: &[],
                    official_playlists: &[],
                }
            ),
            Some(BestMatch::OfficialArtist(0))
        );
        assert_eq!(
            pick_best_match(
                "numb",
                &BestCandidates {
                    official_artists: &artists,
                    server_artists: &[],
                    tracks: &tracks,
                    sources: &sources,
                    official_albums: &[],
                    server_albums: &[],
                    official_playlists: &[],
                }
            ),
            Some(BestMatch::Track(0))
        );
        assert_eq!(
            pick_best_match(
                "in the end",
                &BestCandidates {
                    official_artists: &artists,
                    server_artists: &[],
                    tracks: &tracks,
                    sources: &sources,
                    official_albums: &[],
                    server_albums: &[],
                    official_playlists: &[],
                }
            ),
            Some(BestMatch::Source(0))
        );
        assert_eq!(
            pick_best_match(
                "none",
                &BestCandidates {
                    official_artists: &[],
                    server_artists: &[],
                    tracks: &[],
                    sources: &[],
                    official_albums: &[],
                    server_albums: &[],
                    official_playlists: &[],
                }
            ),
            None
        );
    }

    #[test]
    fn hero_tracks_prefers_server_and_deduplicates_official() {
        let mut t = fixtures::track(1);
        t.title = "Numb".into();
        t.artist.name = "Linkin Park".into();
        let sources = vec![
            source_item("1", "Numb", "Linkin Park"),
            source_item("2", "Faint", "Linkin Park"),
            source_item("3", "Crawling", "Linkin Park"),
        ];
        let picked = collect_hero_tracks(&[t], &sources);
        assert_eq!(picked, vec![HeroTrack::Server(0), HeroTrack::Official(1), HeroTrack::Official(2)]);
    }

    #[test]
    fn only_twelve_official_tracks_are_listed() {
        let plan = plan(Counted::Ready(0), Counted::Ready(40), Counted::Idle);
        assert_eq!(plan.rows.len(), 1 + OFFICIAL_TRACKS);
        assert_eq!(plan.rows[0], Row::Heading(Section::Official, OFFICIAL_TRACKS));
        assert_eq!(plan.rows.last(), Some(&Row::Source(OFFICIAL_TRACKS - 1)));
    }

    #[test]
    fn official_results_show_even_when_the_server_has_no_tracks() {
        let plan = plan(Counted::Ready(0), Counted::Ready(2), Counted::Ready(0));
        assert_eq!(plan.screen, Screen::List);
        assert!(plan.rows.contains(&Row::Heading(Section::Official, 2)));
    }

    #[test]
    fn a_section_still_searching_says_so_and_a_failed_one_says_why() {
        let plan = plan(Counted::Ready(1), Counted::Loading, Counted::Failed(&AppError::Network));
        assert_eq!(plan.rows[0], Row::Heading(Section::Official, 0));
        assert_eq!(plan.rows[1], Row::Waiting(Section::Official));
        assert_eq!(plan.rows.last(), Some(&Row::Problem(Section::Archive, AppError::Network.to_string())));
    }

    #[test]
    fn nothing_anywhere_is_empty_unless_something_is_still_coming() {
        let nothing = plan(Counted::Ready(0), Counted::Ready(0), Counted::Idle);
        assert_eq!((nothing.screen, nothing.rows), (Screen::Empty, Vec::new()));
        let coming = plan(Counted::Ready(0), Counted::Loading, Counted::Ready(0));
        assert_eq!(coming.screen, Screen::List, "il catalogo ufficiale sta ancora cercando");
    }

    #[test]
    fn a_failed_server_search_shows_the_other_sections_or_the_error() {
        let alone = plan(Counted::Failed(&AppError::Timeout), Counted::Idle, Counted::Idle);
        assert_eq!(alone.screen, Screen::Failed(AppError::Timeout.to_string()));
        let with_official = plan(Counted::Failed(&AppError::Timeout), Counted::Ready(1), Counted::Idle);
        assert_eq!(with_official.screen, Screen::List);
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

        let filtered = plan_all(
            Counted::Ready(3),
            Counted::Ready(5),
            Counted::Ready(4),
            Cards::default(),
            Kind::Lossless,
            4,
            true,
            LosslessRows { tracks: &[1], archive: &[0, 3], ..LosslessRows::default() },
        );
        assert_eq!(filtered.screen, Screen::List);
        assert_eq!(
            filtered.rows,
            vec![
                Row::Heading(Section::Server, 1),
                Row::Track(1),
                Row::Heading(Section::Archive, 2),
                Row::Archive(0),
                Row::Archive(3),
            ]
        );

        let none_lossless = plan_all(
            Counted::Ready(2),
            Counted::Ready(2),
            Counted::Ready(1),
            Cards::default(),
            Kind::Lossless,
            4,
            true,
            LosslessRows::default(),
        );
        assert_eq!(none_lossless.screen, Screen::List);
        assert_eq!(none_lossless.rows, vec![Row::EmptyFilter(Kind::Lossless)]);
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
    fn the_genre_label_counts_the_tiles() {
        assert_eq!(genre_count_label(EXPLORE_GENRES.len()), "10 GENERI E MOOD");
        assert_eq!(genre_count_label(3), "3 GENERI E MOOD");
    }

    #[test]
    fn genre_subtitle_keeps_aa_contrast_over_every_swatch_field() {
        for field in
            [Rgba::rgb(12, 18, 28), Rgba::rgb(42, 24, 18), Rgba::rgb(18, 44, 32), Rgba::rgb(64, 58, 30)]
        {
            let sub = legible_genre_subtitle(Some(field));
            assert!(contrast_ratio(sub, field) >= GENRE_SUBTITLE_CONTRAST, "{field:?} -> {sub:?}");
        }
    }

    #[test]
    fn local_fuzzy_matches_surface_even_when_server_fails_or_returns_empty() {
        let extra = Cards { local_tracks: 2, local_playlists: 1, ..Cards::default() };
        let offline = plan_all(
            Counted::Failed(&AppError::Network),
            Counted::Idle,
            Counted::Idle,
            extra,
            Kind::All,
            4,
            false,
            LosslessRows::default(),
        );
        assert_eq!(offline.screen, Screen::List);
        assert!(offline.rows.contains(&Row::Shelf(Section::LocalPlaylists)));
        assert!(offline.rows.contains(&Row::Heading(Section::LocalTracks, 2)));
        assert!(offline.rows.contains(&Row::LocalTrack(0)));
        assert!(offline.rows.contains(&Row::LocalTrack(1)));
    }
}
