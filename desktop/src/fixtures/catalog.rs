//! The `catalog` test data: a filled catalogue for design screenshots, with no server and no sign-in.
//!
//! [`Data`] is an invented catalogue (6 artists, 12 albums, 40 tracks, 3 playlists, liked tracks, a queue with a
//! track playing). Names are made up (Italian and romaji flavoured) and the covers are drawn in code
//! ([`super::art`]): nothing here is a real artist, record or picture.
//!
//! [`Stage`] stands in for the core's catalogue, library and playback domains: it owns their views and
//! answers the commands the screens send (open an album or an artist, search, play, queue, like, follow), so
//! the pages can be walked as in the real app while the audio stays silent. `CoreModel` publishes those views
//! in place of the core's (see `core_model.rs`); the core's settings and downloads stay the real ones.

use std::sync::Arc;
use std::time::{Duration, Instant};

use psytify_core::Command;
use psytify_core::api::models::{
    Album, AlbumRef, AlbumSummary, ArtistAlbum, ArtistPage, ArtistRef, ArtistSummary, Licence, MetaArtist,
    SearchResults, TopHit, TopKind, Track,
};
use psytify_core::api::{
    DownloadQuality, NewReleases, Sort, SourceItem, SourceKind, SourcePlaylist, SourcePlaylistPage,
};
use psytify_core::catalog::{Load, clean_query};
use psytify_core::command::{
    CatalogCmd, DjCmd, ExternalCmd, LibraryCmd, PlaybackCmd, Resource, SocialCmd, SpotifyCmd,
};
use psytify_core::config::{FollowedArtist, PlayStat, Playlist, SavedAlbum};
use psytify_core::error::AppError;
use psytify_core::feed::Feed;
use psytify_core::player::lyrics::Text;
use psytify_core::player::queue::Advance;
use psytify_core::player::{Clock, PlaybackState, Queue};
use psytify_core::playlist_cover::PlaylistCover;
use psytify_core::shared::Shared;
use psytify_core::snapshot::{
    ArtistExtras, CatalogView, DjAsk, DjAskState, DjPhase, DjVibe, DjView, DownloadsView, ExternalView, Item,
    ItemState, LibraryView, LyricsState, LyricsView, OpenPlaylist, PlaybackView, SavedTrack, SearchView,
    SpotifyAccount, SpotifyEvent, SpotifyLibrary, SpotifyRaised, SpotifySet, SpotifyStatus, SpotifyView,
    WrappedReport,
};
use uuid::Uuid;

use super::art;
use crate::core_model::Changed;

/// Artists: name and the albums they made, as (title, tracks).
type AlbumSpec = (&'static str, &'static [&'static str]);

/// The albums in release order, newest first, as (artist index, title, track titles).
const ALBUMS: [(usize, AlbumSpec); 12] = [
    (
        0,
        (
            // A long title with parentheses: the Home hero must wrap it on one left edge, never over the cover.
            "Yoru no Naviglio (Notte Lunga)",
            &["Luci sull'acqua", "Tram di mezzanotte", "Ocha e caffè", "Ritorno a Porta Genova"],
        ),
    ),
    (1, ("Piccole Lanterne", &["Chochin", "Lanterna uno", "Lanterna due", "Spegnimento"])),
    (2, ("Haru Senza Fretta", &["Primo mattino", "Treno verso il mare", "Fiori di ciliegio"])),
    (3, ("Nebbia sul Lago", &["Kiri", "Barca ferma", "Il lago respira", "Riva nord"])),
    (4, ("Fuga in Bianco", &["Shiro", "Fuga in bianco", "Neve a Torino"])),
    (5, ("Vento di Laguna", &["Kaze", "Vela", "Laguna d'argento", "Bonaccia di mare"])),
    (0, ("Sale e Sakura", &["Petali di sale", "Hanami a Chioggia", "Marea alta"])),
    (1, ("Tetto di Carta", &["Origami sul mare", "Sul tetto", "Pioggia gentile"])),
    (2, ("Ombrelli Blu", &["Ame", "Ombrelli blu", "Pozzanghere"])),
    (3, ("Mizu e Mattoni", &["Mizu", "Mattoni rossi", "Cortile"])),
    (4, ("Tramonto a Shinjuku", &["Binari", "Tramonto a Shinjuku", "Ultimo treno"])),
    (5, ("Kaze no Canale", &["Canale uno", "Risaia", "Eco d'acqua"])),
];

const ARTISTS: [&str; 6] =
    ["Marea Kuroi", "Aoi Ferrante", "Notturno Haru", "Yuki Brandolini", "Orchestra Shiro", "Kaze & Lagune"];

const PLAYLISTS: [&str; 3] = ["Sera ai Navigli", "Treno delle sei", "Studio e pioggia"];

/// A release the backend's `GET /v1/releases/new` lists, as the production server sends it: the official
/// catalogue's numeric ids for the album and the artist.
struct Listed {
    id: u64,
    artist: usize,
    artist_id: u64,
    title: &'static str,
    tracks: &'static [&'static str],
    kind: &'static str,
    released: &'static str,
    /// The album's fans and the artist's.
    fans: u64,
    artist_fans: u64,
    /// The server matched the artist among those the client passed.
    followed: bool,
}

/// What the backend's `GET /v1/releases/new` answers ([`Data::new_releases_json`]). The first two are official
/// albums not in the catalogue yet: they open on their official album page and play through the resolve flow
/// (here the stage plays their tracks at once). The third is an old classic the list must not carry, and the
/// core's novelty gate leaves out. The fourth is a release already among the recent tracks, under another id:
/// it stays one release.
const LISTED: [Listed; 4] = [
    // A single by a followed artist, out this week.
    Listed {
        id: 1_158_900_101,
        artist: 3,
        artist_id: 9_100_003,
        title: "Lucciole sul Po",
        tracks: &["Lucciole sul Po"],
        kind: "single",
        released: "2026-12-10",
        fans: 1_200,
        artist_fans: 48_000,
        followed: true,
    },
    // An album by an artist nobody follows, with many fans.
    Listed {
        id: 1_158_900_102,
        artist: 2,
        artist_id: 9_100_002,
        title: "Stelle di Kyoto",
        tracks: &["Kyoto alle tre", "Stelle", "Gion d'inverno", "Ultimo bus", "Alba"],
        kind: "album",
        released: "2026-12-03",
        fans: 52_000,
        artist_fans: 2_400_000,
        followed: false,
    },
    // Old music: never «Nuova uscita», never on the Home.
    Listed {
        id: 1_158_900_103,
        artist: 4,
        artist_id: 9_100_004,
        title: "Concerto per la Neve",
        tracks: &["Primo movimento", "Secondo movimento"],
        kind: "album",
        released: "1984-02-10",
        fans: 9_000,
        artist_fans: 310_000,
        followed: false,
    },
    // Already among the recent tracks (the first album): one release, the catalogue's.
    Listed {
        id: 1_158_900_104,
        artist: 0,
        artist_id: 9_100_000,
        title: "Yoru no Naviglio (Notte Lunga)",
        tracks: &[],
        kind: "album",
        released: "2026-12-05",
        fans: 3_100,
        artist_fans: 95_000,
        followed: true,
    },
];

/// The lyrics of every track: invented lines, synced (LRC), long enough for a few minutes.
const LYRICS: &str = "\
[00:06.00]Luci sull'acqua, il tram passa piano
[00:14.00]Una tazza di tè tiene caldo il mattino
[00:23.00]Sul ponte di legno il vento si ferma
[00:32.00]E conta le barche una per una
[00:41.00]Yoru no naviglio, scorri con me
[00:50.00]Porta lontano quello che non serve
[01:00.00]Le lanterne si accendono a due a due
[01:10.00]Nessuno ha fretta di tornare a casa
[01:20.00]Sale sulla pelle, petali sul vetro
[01:30.00]Il treno dell'ultima sera respira
[01:41.00]Yoru no naviglio, scorri con me
[01:52.00]Restiamo ancora un minuto soltanto
[02:03.00]L'acqua conosce il nome di ogni luce
[02:14.00]E lo ripete, piano, fino a mattina
[02:26.00]Domani la città si sveglierà lenta
[02:38.00]Noi saremo già un'eco sull'acqua";

/// Where in the first track the playback starts, so the bar and the lyrics show a moment in the middle.
const START_AT: Duration = Duration::from_secs(72);

/// The catalogue: everything the screens can show.
pub struct Data {
    pub artists: Vec<ArtistPage>,
    pub albums: Vec<Album>,
    /// The official albums the backend lists as new releases ([`LISTED`]), by their official id: not in the
    /// catalogue yet, they open on the official album page; the stage plays their tracks as the resolve flow
    /// would, once imported.
    pub listed: Vec<(u64, Album)>,
    /// Every track, the newest first.
    pub tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
}

fn id(base: u128, n: usize) -> Uuid {
    Uuid::from_u128(0xCA7A_0000_0000 + base + n as u128)
}

/// `count` distinct indices in `0..len`, from `offset` by `step` (which must be coprime with `len`).
fn pick(len: usize, offset: usize, step: usize, count: usize) -> Vec<usize> {
    (0..count.min(len)).map(|k| (offset + k * step) % len).collect()
}

impl Data {
    pub fn new() -> Self {
        let artist_refs: Vec<ArtistRef> = ARTISTS
            .iter()
            .enumerate()
            .map(|(ix, name)| ArtistRef::new(id(0x1000, ix), (*name).to_owned()))
            .collect();
        let mut albums = Vec::new();
        let mut tracks = Vec::new();
        for (ix, (artist_ix, (title, names))) in ALBUMS.iter().enumerate() {
            let Some(artist) = artist_refs.get(*artist_ix) else { continue };
            let album_ref = AlbumRef { id: id(0x2000, ix), title: (*title).to_owned() };
            // Some covers are not square (wide or tall pictures, as many real ones): the core crops them.
            let seed = ix as u32 + 1;
            let cover = match ix % 4 {
                2 => art::wide_url(seed),
                3 => art::tall_url(seed),
                _ => art::url(seed),
            };
            // Newer albums have later dates: month 12 for the first, then back a month at a time.
            let month = 12 - ix;
            // The second album is a catalogue entry of old music added recently (its `created_at` is
            // fresh, its release date is not): it must never be called new.
            // The third (by an artist nobody follows) came out after the first (by a followed artist): both are
            // new, and the followed artist's must still lead the Home.
            let released = match ix {
                1 => "1997-05-21".to_owned(),
                2 => "2026-12-09".to_owned(),
                _ => format!("2026-{month:02}-05"),
            };
            let album_tracks: Vec<Track> = names
                .iter()
                .enumerate()
                .map(|(n, name)| Track {
                    id: id(0x3000, tracks.len() + n),
                    title: (*name).to_owned(),
                    track_no: u32::try_from(n + 1).ok(),
                    duration_ms: 168_000 + ((ix * 37 + n * 53) % 150) as u64 * 1_000,
                    audio_format: "flac".to_owned(),
                    downloadable: true,
                    has_video: false,
                    video_ready: false,
                    artist: artist.clone(),
                    album: Some(album_ref.clone()),
                    licence: Licence { kind: "cc-by".to_owned(), attribution: artist.name.clone() },
                    cover_url: Some(cover.clone()),
                    // Within an album the first track is the newest, as the real catalogue sorts them.
                    created_at: format!("2026-{month:02}-{:02}T10:00:00Z", 7 - n),
                    released_on: Some(released.clone()),
                    original_released_on: None,
                    popularity: None,
                })
                .collect();
            albums.push(Album {
                id: album_ref.id,
                title: album_ref.title,
                released_on: Some(released),
                artist: artist.clone(),
                cover_url: Some(cover),
                tracks: album_tracks.clone(),
            });
            tracks.extend(album_tracks);
        }
        let mut listed = Vec::new();
        for (ix, spec) in LISTED.iter().enumerate() {
            let Some(artist) = artist_refs.get(spec.artist).filter(|_| !spec.tracks.is_empty()) else {
                continue;
            };
            let album_ref = AlbumRef { id: id(0x2000, 20 + ix), title: spec.title.to_owned() };
            let cover = art::url(13 + ix as u32);
            let album_tracks: Vec<Track> = spec
                .tracks
                .iter()
                .enumerate()
                .map(|(n, name)| Track {
                    id: id(0x3000, 100 + 10 * ix + n),
                    title: (*name).to_owned(),
                    track_no: u32::try_from(n + 1).ok(),
                    duration_ms: 182_000 + ((ix * 41 + n * 29) % 120) as u64 * 1_000,
                    audio_format: "flac".to_owned(),
                    downloadable: true,
                    has_video: false,
                    video_ready: false,
                    artist: artist.clone(),
                    album: Some(album_ref.clone()),
                    licence: Licence { kind: "cc-by".to_owned(), attribution: artist.name.clone() },
                    cover_url: Some(cover.clone()),
                    created_at: "2026-09-01T10:00:00Z".to_owned(),
                    released_on: Some(spec.released.to_owned()),
                    original_released_on: None,
                    popularity: None,
                })
                .collect();
            let album = Album {
                id: album_ref.id,
                title: album_ref.title,
                released_on: Some(spec.released.to_owned()),
                artist: artist.clone(),
                cover_url: Some(cover),
                tracks: album_tracks,
            };
            listed.push((spec.id, album));
        }
        let artists = artist_refs
            .iter()
            .enumerate()
            .map(|(ix, artist)| ArtistPage {
                id: artist.id,
                name: artist.name.clone(),
                image_url: Some(art::url(100 + ix as u32)),
                albums: albums
                    .iter()
                    .filter(|album| album.artist.id == artist.id)
                    .map(|album| ArtistAlbum {
                        id: album.id,
                        title: album.title.clone(),
                        released_on: album.released_on.clone(),
                        track_count: u32::try_from(album.tracks.len()).unwrap_or(0),
                        cover_url: album.cover_url.clone(),
                    })
                    .collect(),
                tracks: tracks.iter().filter(|track| track.artist.id == artist.id).cloned().collect(),
            })
            .collect();
        let playlists = [(1, 3, 11), (4, 7, 9), (2, 11, 12)]
            .iter()
            .zip(PLAYLISTS)
            .enumerate()
            .map(|(ix, (&(offset, step, count), name))| Playlist {
                id: id(0x4000, ix),
                name: name.to_owned(),
                tracks: pick(tracks.len(), offset, step, count)
                    .into_iter()
                    .filter_map(|n| tracks.get(n).cloned())
                    .collect(),
                pending: Vec::new(),
                public: ix == 0,
                cover: None,
            })
            .collect();
        Self { artists, albums, listed, tracks, playlists }
    }

    /// An album of the catalogue, or a listed official album once imported (its tracks are the stage's).
    fn album(&self, id: Uuid) -> Option<&Album> {
        self.albums.iter().chain(self.listed.iter().map(|(_, album)| album)).find(|album| album.id == id)
    }

    /// A chart of the test songs, as the official catalogue would give it: one of every few, from `first` on.
    fn chart(&self, first: usize) -> SourcePlaylistPage {
        let songs = self.tracks.iter().skip(first).step_by(3).take(20);
        SourcePlaylistPage {
            source: SourceKind::Deezer,
            id: "playlist/1".to_owned(),
            title: "Classifica di prova".to_owned(),
            owner: "Classifica di prova".to_owned(),
            items: songs.map(source_item).collect(),
        }
    }

    /// The listed official album with this sheet id (`album/<number>`).
    fn official(&self, sheet: &str) -> Option<&Album> {
        let number: u64 = sheet.strip_prefix("album/")?.parse().ok()?;
        self.listed.iter().find(|(id, _)| *id == number).map(|(_, album)| album)
    }

    /// The body the backend answers to `GET /v1/releases/new` ([`LISTED`]), in the production server's shape
    /// (numeric official ids, `kind`, `fans`, `artist_fans`, `followed`, `track_count` null).
    pub fn new_releases_json(&self) -> String {
        let items: Vec<serde_json::Value> = LISTED
            .iter()
            .enumerate()
            .map(|(ix, spec)| {
                let name = ARTISTS.get(spec.artist).copied().unwrap_or_default();
                serde_json::json!({
                    "id": spec.id,
                    "title": spec.title,
                    "artist": {"id": spec.artist_id, "name": name},
                    "cover_url": art::url(13 + ix as u32),
                    "released_on": spec.released,
                    "kind": spec.kind,
                    "track_count": null,
                    "fans": spec.fans,
                    "artist_fans": spec.artist_fans,
                    "followed": spec.followed,
                })
            })
            .collect();
        serde_json::json!({"from": "2026-10-16", "to": "2026-12-11", "items": items}).to_string()
    }

    /// The list as the core reads it from [`Data::new_releases_json`].
    pub fn new_releases(&self) -> NewReleases {
        serde_json::from_str(&self.new_releases_json())
            .ok()
            .and_then(|body| NewReleases::parse(&body).ok())
            .unwrap_or_default()
    }

    fn tracks_at(&self, indices: Vec<usize>) -> Vec<Track> {
        indices.into_iter().filter_map(|n| self.tracks.get(n).cloned()).collect()
    }

    fn summary(album: &Album) -> AlbumSummary {
        AlbumSummary {
            id: album.id,
            title: album.title.clone(),
            released_on: album.released_on.clone(),
            artist: album.artist.clone(),
            track_count: u32::try_from(album.tracks.len()).unwrap_or(0),
            cover_url: album.cover_url.clone(),
        }
    }

    fn summaries(&self) -> Vec<AlbumSummary> {
        self.albums.iter().map(Self::summary).collect()
    }

    /// The server's search over the catalogue: tracks, artists and albums whose names contain `query`.
    fn search(&self, query: &str) -> SearchResults {
        let needle = query.to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&needle);
        let tracks: Vec<Track> = self
            .tracks
            .iter()
            .filter(|track| {
                has(&track.title)
                    || has(&track.artist.name)
                    || track.album.as_ref().is_some_and(|a| has(&a.title))
            })
            .take(20)
            .cloned()
            .collect();
        let artists: Vec<ArtistSummary> = self
            .artists
            .iter()
            .filter(|artist| has(&artist.name))
            .map(|artist| ArtistSummary {
                id: artist.id,
                name: artist.name.clone(),
                track_count: u32::try_from(artist.tracks.len()).unwrap_or(0),
                album_count: u32::try_from(artist.albums.len()).unwrap_or(0),
                cover_url: artist.image_url.clone(),
            })
            .collect();
        let albums: Vec<AlbumSummary> = self
            .albums
            .iter()
            .filter(|album| has(&album.title) || has(&album.artist.name))
            .map(Self::summary)
            .collect();
        let top = artists
            .first()
            .map(|a| TopHit { kind: TopKind::Artist, id: a.id })
            .or_else(|| albums.first().map(|a| TopHit { kind: TopKind::Album, id: a.id }))
            .or_else(|| tracks.first().map(|t| TopHit { kind: TopKind::Track, id: t.id }));
        SearchResults { top, tracks, artists, albums }
    }
}

/// The views the stage publishes in place of the core's.
pub struct Views {
    pub library: Arc<LibraryView>,
    pub playback: Arc<PlaybackView>,
    pub catalog: Arc<CatalogView>,
    pub external: Arc<ExternalView>,
    pub dj: Arc<DjView>,
    pub spotify: Arc<SpotifyView>,
    /// The year in listening, computed from the stage's own play counts (as the core does from the real ones).
    pub wrapped: Arc<WrappedReport>,
}

/// The test catalogue, library and player, answering the screens' commands.
pub struct Stage {
    data: Data,
    library: Arc<LibraryView>,
    playback: Arc<PlaybackView>,
    catalog: Arc<CatalogView>,
    /// Only the artists' «Altro di …» sheets, which stay empty (the official catalogue is not part of the data).
    external: Arc<ExternalView>,
    /// The DJ: idle, or (`--fixture catalog-dj`) already on air. Its commands are answered here, with no voice
    /// and no server (the caption is a fixed Italian line).
    dj: Arc<DjView>,
    spotify: Arc<SpotifyView>,
    /// The personal mixes of the test library (the Home's *Creati per te*), never those of the machine's own
    /// listens.
    mixes: Arc<[psytify_core::mixes::PersonalMix]>,
    wrapped: Arc<WrappedReport>,
}

/// The line the test DJ «speaks» (a fixture: the real one is generated by `psytify_core::dj`).
const DJ_CAPTION: &str = "Buonasera, sono il tuo DJ Psytify: ci immergiamo in atmosfere morbide e notturne. \
Si parte con \"Mizu\", poi un po' di Kaze e un finale lento sul lago.";

/// The query the search page starts with, so `--page search` is filled without typing.
const FIRST_SEARCH: &str = "mare";

/// A test song as the official catalogue lists it.
fn source_item(track: &Track) -> SourceItem {
    SourceItem {
        source: SourceKind::Deezer,
        id: track.id.as_u128().to_string(),
        title: track.title.clone(),
        artist: track.artist.name.clone(),
        duration_ms: Some(track.duration_ms),
        cover_url: track.cover_url.clone(),
    }
}

fn search_view(data: &Data, query: &str) -> SearchView {
    SearchView {
        submitted: query.to_owned(),
        results: Load::Ready(Arc::new(data.search(query))),
        // The other sources (Internet Archive, the official catalogue) are not part of the test data.
        discover: Load::Ready(Arc::from(Vec::new())),
        sources: Load::Ready(Arc::from(Vec::new())),
        playlists: Load::Ready(Arc::from(Vec::new())),
        ..SearchView::default()
    }
}

/// Most of the test songs were heard before, so they have their groove (D-055): a made-up shape each, with an intro,
/// verses, choruses and an ending. Every fifth one was never heard.
fn carve(tracks: &[Track]) {
    use psytify_core::player::solco::{self, Solco};
    solco::open(None);
    for (ix, track) in tracks.iter().enumerate().filter(|(ix, _)| ix % 5 != 4) {
        let seed = ix as f32;
        let turn = 0.08 + 0.05 * (seed * 1.7).sin().abs();
        let groove = Solco::sample(move |at| {
            let section = ((at / turn) as usize + ix) % 4;
            let body = [0.42, 0.62, 0.95, 0.80][section];
            let edge = (at / 0.07).min((1.0 - at) / 0.09).clamp(0.12, 1.0);
            let beat = 0.80 + 0.20 * (at * (310.0 + 17.0 * seed)).sin();
            let grain = 0.86 + 0.14 * (at * 1931.0 + seed).sin();
            body * edge * beat * grain
        });
        solco::put(track.id, groove);
    }
}

impl Stage {
    pub fn new() -> Self {
        Self::build(false)
    }

    /// As [`Stage::new`], with a music video on the tracks of the queue (`--fixture catalog-video`).
    #[cfg(feature = "video")]
    pub fn with_clips() -> Self {
        Self::build(true)
    }

    /// As [`Stage::new`], with the DJ already on air, speaking over its first set (`--fixture catalog-dj`).
    pub fn with_dj() -> Self {
        let mut stage = Self::build(false);
        stage.dj_command(DjCmd::Start);
        stage
    }

    /// With a Spotify account connected: its sets are the test albums and playlists under other names.
    pub fn with_spotify() -> Self {
        let mut stage = Self::build(false);
        let sheet =
            |id: String, title: &str, owner: &str, kind: &str, cover: Option<String>| SourcePlaylist {
                source: SourceKind::Spotify,
                id,
                title: title.to_owned(),
                owner: owner.to_owned(),
                cover_url: cover,
                kind: kind.to_owned(),
                released_on: None,
            };
        let names = ["Viaggio in macchina", "Domenica mattina", "Cena con gli amici", "Per correre"];
        let covers = stage.data.albums.iter().skip(4).map(|album| album.cover_url.clone());
        let mut playlists: Vec<SpotifySet> = names
            .iter()
            .zip(covers)
            .enumerate()
            .map(|(n, (name, cover))| SpotifySet {
                sheet: sheet(format!("playlist/prova{n}"), name, "Prova", "playlist", cover),
                count: Some(24 + 13 * n),
                open: true,
            })
            .collect();
        playlists.push(SpotifySet {
            sheet: sheet("playlist/altrui".into(), "Di qualcun altro", "Sconosciuto", "playlist", None),
            count: None,
            open: false,
        });
        let albums = stage.data.albums.iter().skip(8).take(3).enumerate();
        let albums = albums
            .map(|(n, album)| SpotifySet {
                sheet: sheet(
                    format!("album/prova{n}"),
                    &album.title,
                    &album.artist.name,
                    "album",
                    album.cover_url.clone(),
                ),
                count: Some(10),
                open: true,
            })
            .collect();
        stage.spotify = Arc::new(SpotifyView {
            status: SpotifyStatus::On,
            account: Some(SpotifyAccount { id: "prova".into(), name: "Prova".into() }),
            library: Load::Ready(Arc::new(SpotifyLibrary { liked: 132, playlists, albums })),
            ..SpotifyView::default()
        });
        stage
    }

    /// The account as the core would answer, without Spotify: connecting stops at the cookie check.
    fn spotify_command(&mut self, command: SpotifyCmd) -> Changed {
        let view = Arc::make_mut(&mut self.spotify);
        match command {
            SpotifyCmd::Login => {
                view.status = SpotifyStatus::Waiting;
            }
            SpotifyCmd::Connect { cookie } => {
                if psytify_core::spotify::clean_cookie(cookie.expose()).is_some() {
                    view.status = SpotifyStatus::Waiting;
                } else {
                    let seq = view.events.back().map_or(1, |raised| raised.seq + 1);
                    let raised = SpotifyRaised { seq, event: SpotifyEvent::InvalidCookie };
                    Arc::make_mut(&mut view.events).push_back(raised);
                }
            }
            SpotifyCmd::Cancel | SpotifyCmd::Disconnect => {
                let events = Arc::clone(&view.events);
                *view = SpotifyView { events, ..SpotifyView::default() };
            }
            SpotifyCmd::Refresh => return Changed::default(),
        }
        Changed { spotify: true, ..Changed::default() }
    }

    fn build(clips: bool) -> Self {
        let data = Data::new();
        carve(&data.tracks);
        let now = Instant::now();
        let home_recent: Vec<Track> = data.tracks.iter().take(18).cloned().collect();
        let new_releases = data.new_releases();
        let mut alphabetical = data.tracks.clone();
        alphabetical.sort_by_key(|track| track.title.to_lowercase());
        let followed: Vec<FollowedArtist> = [0, 3, 5]
            .iter()
            .filter_map(|&ix| data.artists.get(ix))
            .map(|artist| FollowedArtist {
                id: artist.id,
                name: artist.name.clone(),
                cover_url: artist.image_url.clone(),
            })
            .collect();
        let stats: Vec<PlayStat> = data
            .tracks_at(pick(data.tracks.len(), 3, 17, 12))
            .into_iter()
            .enumerate()
            .map(|(rank, track)| PlayStat {
                track,
                plays: 34 - 2 * u32::try_from(rank).unwrap_or(0),
                last_played: 1_780_000_000 - 5_400 * rank as u64,
            })
            .collect();
        let saved_albums: Vec<SavedAlbum> = [0, 3, 6, 9]
            .iter()
            .filter_map(|&ix| data.albums.get(ix))
            .map(|album| SavedAlbum {
                id: album.id,
                title: album.title.clone(),
                artist: album.artist.clone(),
                cover_url: album.cover_url.clone(),
            })
            .collect();
        let library = LibraryView {
            playlists: data.playlists.clone().into(),
            // Many liked tracks from many albums (square and non-square covers): the collage of «Brani che ti
            // piacciono» has more than four different covers to choose from.
            liked: data.tracks_at(pick(data.tracks.len(), 0, 3, 24)).into(),
            recent: data.tracks_at(pick(data.tracks.len(), 5, 13, 10)).into(),
            feed: Arc::new(Feed::merged(&home_recent, Some(&new_releases), &followed, &stats, 7)),
            followed: followed.into(),
            saved_albums: saved_albums.into(),
            stats: stats.into(),
            listened_ms: 41 * 3_600_000,
            news_seen: String::new(),
            unread_news: 2,
            search_history: Shared::from(vec!["mare".to_owned(), "lanterne".to_owned(), "kaze".to_owned()]),
            // The pool the personal mixes draw from (the Home's *Creati per te*).
            feed_source: Some(Arc::from(data.tracks.clone())),
            new_releases: Some(Arc::new(new_releases)),
            ..LibraryView::default()
        };
        let genre_covers: std::collections::HashMap<String, String> = psytify_core::catalog::EXPLORE_GENRES
            .iter()
            .enumerate()
            .filter_map(|(ix, genre)| {
                let cover = data.albums.get(ix)?.cover_url.clone()?;
                Some((genre.title.to_owned(), cover))
            })
            .collect();
        let catalog = CatalogView {
            home: psytify_core::snapshot::HomeView {
                recent: Load::Ready(home_recent.into()),
                alphabetical: Load::Ready(alphabetical.into()),
                albums: Load::Ready(data.summaries().into()),
            },
            library: psytify_core::snapshot::LibraryListing {
                tracks: Load::Ready(data.tracks.clone().into()),
                sort: Sort::Recent,
                albums: Load::Ready(data.summaries().into()),
                ..psytify_core::snapshot::LibraryListing::default()
            },
            charts: psytify_core::snapshot::ChartsView {
                own: Load::Ready(Arc::new(data.chart(0))),
                world: Load::Ready(Arc::new(data.chart(5))),
            },
            search: search_view(&data, FIRST_SEARCH),
            genre_covers: Arc::new(genre_covers),
            ..CatalogView::default()
        };
        // Nine in the queue: the one playing and the eight that follow.
        let mut queue_tracks = data.tracks_at(pick(data.tracks.len(), 31, 7, 9));
        for track in &mut queue_tracks {
            track.has_video |= clips;
        }
        let mut queue = Queue::default();
        queue.replace(queue_tracks, 0, 7);
        let mut playback = PlaybackView {
            state: PlaybackState::Playing,
            clock: Clock::running(START_AT, now),
            generation: 1,
            started: 1,
            volume: 0.72,
            autoplay: true,
            queue: Arc::new(queue),
            ..PlaybackView::default()
        };
        playback.lyrics = lyrics_for(playback.queue.current());
        let mixes: Arc<[psytify_core::mixes::PersonalMix]> =
            Arc::from(psytify_core::mixes::build_personal_mixes(&library, 7));
        let wrapped =
            Arc::new(psytify_core::wrapped::compute_wrapped(&library, &DownloadsView::default(), None));
        Self {
            data,
            mixes,
            library: Arc::new(library),
            playback: Arc::new(playback),
            catalog: Arc::new(catalog),
            external: Arc::new(ExternalView::default()),
            dj: Arc::new(DjView::default()),
            spotify: Arc::default(),
            wrapped,
        }
    }

    /// The personal mixes to publish.
    pub fn mixes(&self) -> Arc<[psytify_core::mixes::PersonalMix]> {
        Arc::clone(&self.mixes)
    }

    /// The views to publish.
    pub fn views(&self) -> Views {
        Views {
            library: Arc::clone(&self.library),
            playback: Arc::clone(&self.playback),
            catalog: Arc::clone(&self.catalog),
            external: Arc::clone(&self.external),
            dj: Arc::clone(&self.dj),
            spotify: Arc::clone(&self.spotify),
            wrapped: Arc::clone(&self.wrapped),
        }
    }

    /// The downloads page's test content, over the core's own view (its folder and quality stay): two
    /// tracks on their way (one arriving, one failed) and six on the device, so the page is photographed
    /// full. Only while the core has nothing of its own; its commands still go to the core.
    pub fn downloads(&self, core: &DownloadsView) -> Option<DownloadsView> {
        if !core.items.is_empty() || !core.saved.is_empty() {
            return None;
        }
        let item = |n: usize, state: ItemState| {
            let track = self.data.tracks.get(n)?.clone();
            Some(Item { track: Arc::new(track), quality: DownloadQuality::Lossless, state, batched: false })
        };
        let items: Shared<Item> = [
            item(11, ItemState::Downloading { received: 6_200_000, total: Some(14_800_000) }),
            item(14, ItemState::Failed(AppError::Network)),
        ]
        .into_iter()
        .flatten()
        .collect();
        let saved: Shared<SavedTrack> = [0, 3, 5, 7, 9, 12]
            .iter()
            .filter_map(|&n| self.data.tracks.get(n))
            .map(|track| SavedTrack {
                track: track.clone(),
                path: core.folder.join(format!("{}.flac", track.id)),
                format: "flac".to_owned(),
                quality: Some(DownloadQuality::Lossless),
                size: 24_000_000,
                sha256: String::new(),
            })
            .collect();
        Some(DownloadsView {
            saved_ids: Arc::new(saved.iter().map(|saved| saved.track.id).collect()),
            used_bytes: saved.iter().map(|saved| saved.size).sum(),
            items,
            saved,
            ..core.clone()
        })
    }

    /// Answers one command of the screens; the commands that are not about the catalogue, the library or
    /// the playback do nothing. Returns what changed.
    pub fn handle(&mut self, command: Command) -> Changed {
        match command {
            Command::Catalog(command) => self.catalog_command(command),
            Command::Playback(command) => self.playback_command(command),
            Command::Library(command) => self.library_command(*command),
            Command::Social(command) => self.cover_command(command),
            Command::External(command) => self.external_command(command),
            Command::Dj(command) => self.dj_command(command),
            Command::Spotify(command) => self.spotify_command(command),
            _ => Changed::default(),
        }
    }

    /// The DJ's commands as the core would answer them, without a server or a voice: a set is the first five
    /// tracks of the queue, the intro is «spoken» (the phase says so) until the voice is muted, and nothing is
    /// fetched or heard.
    fn dj_command(&mut self, command: DjCmd) -> Changed {
        let mut view = (*self.dj).clone();
        let start = |view: &mut DjView, queue: &Queue| {
            let tracks: Vec<Track> =
                queue.tracks_in_order().into_iter().skip(queue.position().unwrap_or(0)).take(5).collect();
            view.effective_vibe = if view.vibe == DjVibe::Auto { DjVibe::Notturno } else { view.vibe };
            view.set_tracks = Arc::from(tracks);
            view.set_number = view.set_number.saturating_add(1);
            view.tracks_played_in_set = 1;
            view.caption = Some(DJ_CAPTION.to_owned());
            view.error = None;
            view.phase = if view.muted { DjPhase::Playing } else { DjPhase::Speaking };
        };
        match command {
            DjCmd::Start => start(&mut view, &self.playback.queue),
            // No search here: every request is answered by the queue, as if found.
            DjCmd::Ask(text) => {
                start(&mut view, &self.playback.queue);
                view.ask = Some(DjAsk { text, state: DjAskState::Playing });
            }
            DjCmd::Stop => {
                view.phase = DjPhase::Idle;
                view.ask = None;
                view.caption = None;
                view.tracks_played_in_set = 0;
            }
            DjCmd::SwitchVibe(vibe) => {
                view.vibe = vibe.unwrap_or_else(|| view.vibe.next());
                start(&mut view, &self.playback.queue);
            }
            DjCmd::SetVoice(voice) => view.voice = voice,
            DjCmd::ToggleMute => {
                view.muted = !view.muted;
                if view.muted && view.phase == DjPhase::Speaking {
                    view.phase = DjPhase::Playing;
                }
            }
            DjCmd::NextSet => start(&mut view, &self.playback.queue),
        }
        if view == *self.dj {
            return Changed::default();
        }
        self.dj = Arc::new(view);
        Changed { dj: true, ..Changed::default() }
    }

    /// A playlist's own image, as the server would answer it, with nobody to ask: the picked bytes are
    /// kept in memory and become the playlist's cover at once. Every other social command does nothing.
    fn cover_command(&mut self, command: SocialCmd) -> Changed {
        let mut view = (*self.library).clone();
        let (id, cover) = match command {
            SocialCmd::SetPlaylistCover { id, image } => {
                let version = view
                    .playlists
                    .iter()
                    .find(|p| p.id == id)
                    .map_or(1, |p| p.cover.as_ref().map_or(0, |cover| cover.version) + 1);
                let url = art::keep_own(id, version, image.bytes().to_vec());
                (id, Some(PlaylistCover { url, version }))
            }
            SocialCmd::RemovePlaylistCover(id) => (id, None),
            _ => return Changed::default(),
        };
        match view.playlists.make_mut().iter_mut().find(|p| p.id == id) {
            Some(playlist) => playlist.cover = cover,
            None => return Changed::default(),
        }
        self.library = Arc::new(view);
        Changed { library: true, ..Changed::default() }
    }

    /// The official albums of the new releases list, as the external domain would answer: the sheet opens with
    /// its tracks, and playing it plays them (the resolve flow imports them first; here they are at hand).
    fn external_command(&mut self, command: ExternalCmd) -> Changed {
        if let ExternalCmd::PlayItems { items, start } = &command {
            let ids: Vec<&str> = items.iter().skip(*start).map(|item| item.id.as_str()).collect();
            let found =
                |id: &&str| self.data.tracks.iter().find(|t| t.id.as_u128().to_string() == **id).cloned();
            let tracks: Vec<Track> = ids.iter().filter_map(found).collect();
            return self.playback_command(PlaybackCmd::Play { tracks: tracks.into(), start: 0 });
        }
        let (playlist, start, play) = match command {
            ExternalCmd::OpenPlaylist(playlist) => (playlist, 0, false),
            ExternalCmd::PlayRelease { playlist, .. } => (playlist, 0, true),
            ExternalCmd::PlayPlaylist { start, .. } => match &self.external.open {
                Some(open) => (open.playlist.clone(), start, true),
                None => return Changed::default(),
            },
            _ => return Changed::default(),
        };
        let album = self.data.official(&playlist.id).cloned();
        let items: Vec<SourceItem> = album.iter().flat_map(|album| &album.tracks).map(source_item).collect();
        let load =
            if album.is_some() { Load::Ready(Arc::from(items)) } else { Load::Failed(AppError::Network) };
        let mut external = (*self.external).clone();
        external.open = Some(OpenPlaylist { playlist, items: load, unmatched: Arc::from(Vec::new()) });
        self.external = Arc::new(external);
        let mut changed = Changed { external: true, ..Changed::default() };
        if let Some(album) = album.filter(|_| play) {
            let mut view = (*self.playback).clone();
            let mut queue = (*view.queue).clone();
            queue.replace(album.tracks.iter().skip(start).cloned().collect(), 0, 7);
            view.queue = Arc::new(queue);
            start_current(&mut view, Instant::now());
            view.lyrics = lyrics_for(view.queue.current());
            self.playback = Arc::new(view);
            changed.playback = true;
        }
        changed
    }

    fn catalog_command(&mut self, command: CatalogCmd) -> Changed {
        let mut view = (*self.catalog).clone();
        let mut external_changed = false;
        match command {
            CatalogCmd::Ensure(resource) | CatalogCmd::Retry(resource) => match resource {
                Resource::Album(album) => {
                    if view
                        .album
                        .as_ref()
                        .is_some_and(|(open, load)| *open == album && load.ready().is_some())
                    {
                        return Changed::default();
                    }
                    let found = self.data.album(album).cloned();
                    view.album = Some((
                        album,
                        found.map_or(Load::Failed(AppError::Network), |a| Load::Ready(Arc::new(a))),
                    ));
                }
                Resource::Artist(artist) => {
                    if view
                        .artist
                        .as_ref()
                        .is_some_and(|(open, load)| *open == artist && load.ready().is_some())
                    {
                        return Changed::default();
                    }
                    let found = self.data.artists.iter().find(|a| a.id == artist).cloned();
                    if let Some(found) = &found {
                        // The sheet «Altro di …» arrives empty, so the page does not wait on it.
                        let extras = ArtistExtras {
                            artist: MetaArtist { id: 0, name: found.name.clone(), image_url: None, fans: 0 },
                            top: Arc::from(Vec::new()),
                            albums: Arc::from(Vec::new()),
                        };
                        let mut external = (*self.external).clone();
                        let mut sheets = (*external.artists).clone();
                        sheets.insert(artist, Load::Ready(extras));
                        external.artists = Arc::new(sheets);
                        self.external = Arc::new(external);
                        external_changed = true;
                    }
                    view.artist = Some((
                        artist,
                        found.map_or(Load::Failed(AppError::Network), |a| Load::Ready(Arc::new(a))),
                    ));
                }
                // Home, charts and library are ready from the start.
                Resource::Home | Resource::Charts | Resource::Library => return Changed::default(),
            },
            CatalogCmd::Search(text) | CatalogCmd::SearchInput(text) => match clean_query(&text) {
                Some(query) if query != view.search.submitted => {
                    view.search = search_view(&self.data, &query)
                }
                Some(_) => return Changed::default(),
                None => view.search = SearchView::default(),
            },
            _ => return Changed::default(),
        }
        self.catalog = Arc::new(view);
        Changed { catalog: true, external: external_changed, ..Changed::default() }
    }

    fn playback_command(&mut self, command: PlaybackCmd) -> Changed {
        let mut view = (*self.playback).clone();
        let mut queue = (*view.queue).clone();
        let before = queue.current().map(|track| track.id);
        let now = Instant::now();
        let position = view.clock.at(now);
        match command {
            PlaybackCmd::Play { tracks, start } => {
                queue.replace(tracks.to_vec(), start, 7);
                start_current(&mut view, now);
            }
            PlaybackCmd::ShufflePlay(tracks) => {
                queue.replace(tracks.to_vec(), 0, 7);
                start_current(&mut view, now);
            }
            PlaybackCmd::PlayAlbum(album) => {
                let Some(album) = self.data.album(album) else {
                    return Changed::default();
                };
                queue.replace(album.tracks.clone(), 0, 7);
                start_current(&mut view, now);
            }
            PlaybackCmd::StartRadio(track) => {
                let mut tracks = vec![*track.clone()];
                tracks.extend(
                    self.data
                        .tracks
                        .iter()
                        .filter(|t| t.artist.id == track.artist.id && t.id != track.id)
                        .cloned(),
                );
                queue.replace(tracks, 0, 7);
                start_current(&mut view, now);
            }
            PlaybackCmd::PlayAt(order) => {
                queue.jump(order);
                start_current(&mut view, now);
            }
            PlaybackCmd::Next => {
                if queue.advance(Advance::Skip).is_none() {
                    return Changed::default();
                }
                start_current(&mut view, now);
            }
            PlaybackCmd::Previous => {
                queue.previous();
                start_current(&mut view, now);
            }
            PlaybackCmd::Toggle => {
                let playing = view.state.is_playing();
                view.state = if playing { PlaybackState::Paused } else { PlaybackState::Playing };
                view.clock =
                    if playing { Clock::paused(position, now) } else { Clock::running(position, now) };
            }
            PlaybackCmd::SeekTo(to) => view.clock = moved(view.clock, to, now),
            PlaybackCmd::SeekBy(seconds) => {
                let to = position.as_secs_f64() + seconds as f64;
                view.clock = moved(view.clock, Duration::from_secs_f64(to.max(0.0)), now);
            }
            PlaybackCmd::SeekFraction(fraction) => {
                let total = queue.current().map_or(0, |track| track.duration_ms) as f64;
                let to = Duration::from_millis((total * f64::from(fraction.clamp(0.0, 1.0))) as u64);
                view.clock = moved(view.clock, to, now);
            }
            PlaybackCmd::Volume(volume) => view.volume = volume.clamp(0.0, 1.0),
            PlaybackCmd::ToggleMute => view.muted = !view.muted,
            PlaybackCmd::Enqueue(track) => queue.add(*track),
            PlaybackCmd::EnqueueNext(track) => queue.enqueue_next(*track),
            PlaybackCmd::Remove(order) => {
                queue.remove(order);
            }
            PlaybackCmd::Clear => {
                queue.clear();
                view.state = PlaybackState::Stopped;
                view.clock = Clock::default();
            }
            PlaybackCmd::Move { from, to } => {
                queue.move_entry(from, to);
            }
            PlaybackCmd::ToggleShuffle => {
                let on = !queue.shuffle();
                queue.set_shuffle(on, 7);
            }
            PlaybackCmd::CycleRepeat => queue.cycle_repeat(),
            PlaybackCmd::Autoplay(on) => view.autoplay = on,
            // The text is always there for the current track; the commands below have no effect here.
            _ => {}
        }
        let current = queue.current().map(|track| track.id);
        if current != before {
            view.lyrics = lyrics_for(queue.current());
        }
        view.queue = Arc::new(queue);
        self.playback = Arc::new(view);
        Changed { playback: true, ..Changed::default() }
    }

    fn library_command(&mut self, command: LibraryCmd) -> Changed {
        let mut view = (*self.library).clone();
        match command {
            LibraryCmd::ToggleLike(track) => {
                let liked = view.liked.make_mut();
                if let Some(at) = liked.iter().position(|known| known.id == track.id) {
                    liked.remove(at);
                } else {
                    liked.insert(0, track);
                }
            }
            LibraryCmd::ToggleFollow(artist) => {
                let followed = view.followed.make_mut();
                if let Some(at) = followed.iter().position(|known| known.id == artist.id) {
                    followed.remove(at);
                } else {
                    followed.insert(0, artist);
                }
            }
            LibraryCmd::ToggleSaveAlbum(album) => {
                let saved = view.saved_albums.make_mut();
                if let Some(at) = saved.iter().position(|known| known.id == album.id) {
                    saved.remove(at);
                } else {
                    saved.insert(0, album);
                }
            }
            LibraryCmd::AddToPlaylist { id, track } => {
                let playlists = view.playlists.make_mut();
                match playlists.iter_mut().find(|p| p.id == id) {
                    Some(playlist) if !playlist.contains(track.id) => playlist.tracks.push(track),
                    _ => return Changed::default(),
                }
            }
            LibraryCmd::RemoveFromPlaylist { id, index } => {
                let playlists = view.playlists.make_mut();
                match playlists.iter_mut().find(|p| p.id == id) {
                    Some(playlist) if index < playlist.tracks.len() => {
                        playlist.tracks.remove(index);
                    }
                    _ => return Changed::default(),
                }
            }
            _ => return Changed::default(),
        }
        self.library = Arc::new(view);
        Changed { library: true, ..Changed::default() }
    }
}

/// The track at the queue's current place starts from its beginning.
fn start_current(view: &mut PlaybackView, now: Instant) {
    view.state = PlaybackState::Playing;
    view.clock = Clock::running(Duration::ZERO, now);
    view.generation += 1;
    view.started = view.generation;
}

/// The clock moved to `to`, still running if it was.
fn moved(clock: Clock, to: Duration, now: Instant) -> Clock {
    if clock.playing { Clock::running(to, now) } else { Clock::paused(to, now) }
}

/// The text of the current track (every track sings the same invented lines).
fn lyrics_for(track: Option<&Track>) -> LyricsView {
    let Some(track) = track else { return LyricsView::default() };
    let text = Text::of(&psytify_core::api::models::Lyrics {
        track_id: track.id,
        found: true,
        synced: Some(LYRICS.to_owned()),
        plain: None,
    });
    LyricsView { track: Some(track.id), state: LyricsState::Ready(Arc::new(text)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_has_the_promised_size_and_no_two_tracks_share_an_id() {
        let data = Data::new();
        assert_eq!(
            (data.artists.len(), data.albums.len(), data.tracks.len(), data.playlists.len()),
            (6, 12, 40, 3)
        );
        let mut ids: Vec<Uuid> = data.tracks.iter().map(|track| track.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 40);
        assert!(data.tracks.iter().all(|track| track.duration_ms >= 168_000 && track.cover_url.is_some()));
        assert!(data.playlists.iter().all(|playlist| playlist.tracks.len() >= 9));
    }

    #[test]
    fn the_followed_artists_new_release_leads_and_the_old_classic_is_never_new() {
        let data = Data::new();
        let today = psytify_core::novelty::ReleaseDate::ymd(2026, 12, 11).expect("a date");
        let followed: Vec<FollowedArtist> = [0, 3, 5]
            .iter()
            .filter_map(|&ix| data.artists.get(ix))
            .map(|a| FollowedArtist { id: a.id, name: a.name.clone(), cover_url: None })
            .collect();
        let feed = Feed::build_on(today, &data.tracks, &followed, &[], 7);
        let feature = feed.feature.as_ref().expect("a feature");
        assert_eq!(feature.title, "Yoru no Naviglio (Notte Lunga)", "a followed artist's new release");
        assert!(feature.is_new());
        let unknown = feed.releases.iter().find(|r| r.title == "Haru Senza Fretta").expect("the third album");
        let day = |r: &psytify_core::feed::Release| r.new_on().map(|d| d.to_days());
        assert!(unknown.is_new() && day(unknown) > day(feature), "newer, but nobody follows it");
        let classic = feed.releases.iter().find(|r| r.title == "Piccole Lanterne").expect("the old one");
        assert!(!classic.is_new(), "old music with a fresh catalogue date");
    }

    #[test]
    fn the_listed_new_releases_reach_the_home_open_and_play_and_the_old_classic_never_shows() {
        use psytify_core::feed::Opens;
        let mut stage = Stage::new();
        let feed = Arc::clone(&stage.views().library.feed);
        let titles: Vec<&str> = feed.releases.iter().map(|r| r.title.as_str()).collect();
        let single =
            feed.releases.iter().find(|r| r.title == "Lucciole sul Po").expect("the followed single");
        assert!(single.is_new() && !single.is_album && single.kind_label() == "Singolo", "{titles:?}");
        // The feature rotates by day among the equally ranked followed new releases (`feed::lead`), so the
        // test asks what holds on every day: it is one of them.
        let feature = feed.feature.as_ref().expect("a feature");
        assert!(
            feature.is_new() && feed.news.iter().any(|r| r.id == feature.id),
            "the feature is a followed new release: {}",
            feature.title
        );
        let album = feed.releases.iter().find(|r| r.title == "Stelle di Kyoto").expect("the popular album");
        assert!(album.is_new() && album.fans() == Some(2_400_000));
        assert!(!titles.contains(&"Concerto per la Neve"), "the old classic is left out: {titles:?}");
        let yoru: Vec<_> = feed.releases.iter().filter(|r| r.title.starts_with("Yoru no Naviglio")).collect();
        assert_eq!(yoru.len(), 1, "listed under another id, still one release");
        assert!(yoru[0].is_album && yoru[0].listed.is_some(), "the catalogue's, with the list's facts");
        assert!(feed.news.iter().any(|r| r.id == single.id), "the server says its artist is followed");
        assert!(feed.hero.iter().any(|r| r.id == single.id), "it has a cover, so it can be in the hero");
        let Some(Opens::Official(sheet)) = single.opens() else { panic!("{:?}", single.opens()) };
        assert_eq!(sheet.id, "album/1158900101");
        // Opening shows its tracks; playing plays them.
        assert!(stage.handle(Command::External(ExternalCmd::OpenPlaylist(sheet.clone()))).external);
        let open = stage.views().external.open.clone().expect("open");
        assert!(open.items.ready().is_some_and(|items| items.len() == 1));
        let changed =
            stage.handle(Command::External(ExternalCmd::PlayRelease { playlist: sheet, video: false }));
        assert!(changed.playback);
        let playing = stage.views().playback.queue.current().map(|t| t.title.clone());
        assert_eq!(playing.as_deref(), Some("Lucciole sul Po"));
    }

    #[test]
    fn the_stage_starts_with_a_playing_track_and_eight_more_in_the_queue() {
        let views = Stage::new().views();
        let queue = &views.playback.queue;
        assert!(views.playback.is_playing() && queue.current().is_some());
        assert_eq!(queue.upcoming().count(), 8);
        assert!(matches!(views.playback.lyrics.state, LyricsState::Ready(_)));
        assert!(views.library.liked.len() >= 8 && views.library.playlists.len() == 3);
        assert!(views.catalog.home.recent.ready().is_some_and(|tracks| !tracks.is_empty()));
        assert!(views.catalog.home.albums.ready().is_some_and(|albums| albums.len() == 12));
        assert!(views.catalog.search.results.ready().is_some_and(|results| !results.is_empty()));
    }

    #[test]
    fn an_album_and_an_artist_open_by_command_and_an_unknown_one_fails() {
        let mut stage = Stage::new();
        let album = stage.data.albums.first().map(|album| album.id).unwrap_or_default();
        let artist = stage.data.artists.first().map(|artist| artist.id).unwrap_or_default();
        let open = |stage: &mut Stage, resource| stage.handle(Command::Catalog(CatalogCmd::Ensure(resource)));
        assert!(open(&mut stage, Resource::Album(album)).catalog);
        assert!(!open(&mut stage, Resource::Album(album)).catalog, "already open");
        assert!(open(&mut stage, Resource::Artist(artist)).catalog);
        let views = stage.views();
        assert!(views.catalog.album.as_ref().is_some_and(|(_, load)| load.ready().is_some()));
        assert!(views.catalog.artist.as_ref().is_some_and(|(_, load)| load.ready().is_some()));
        assert!(open(&mut stage, Resource::Album(Uuid::nil())).catalog);
        assert!(
            stage.views().catalog.album.as_ref().is_some_and(|(_, load)| matches!(load, Load::Failed(_)))
        );
    }

    #[test]
    fn search_finds_by_track_artist_or_album_and_an_empty_text_clears_it() {
        let mut stage = Stage::new();
        stage.handle(Command::Catalog(CatalogCmd::Search("kaze".to_owned())));
        let views = stage.views();
        let results = views.catalog.search.results.ready().cloned().unwrap_or_default();
        assert!(results.artists.iter().any(|artist| artist.name.contains("Kaze")));
        assert!(!results.tracks.is_empty() && !results.albums.is_empty() && results.top.is_some());
        stage.handle(Command::Catalog(CatalogCmd::Search("zzzz".to_owned())));
        assert!(stage.views().catalog.search.results.ready().is_some_and(|r| r.is_empty()));
        stage.handle(Command::Catalog(CatalogCmd::Search("  ".to_owned())));
        assert!(stage.views().catalog.search.submitted.is_empty());
    }

    #[test]
    fn playing_pausing_skipping_and_liking_change_the_views() {
        let mut stage = Stage::new();
        let first = stage.views().playback.queue.current().map(|track| track.id);
        assert!(stage.handle(Command::Playback(PlaybackCmd::Toggle)).playback);
        assert!(!stage.views().playback.is_playing());
        assert!(stage.handle(Command::Playback(PlaybackCmd::Next)).playback);
        let views = stage.views();
        assert_ne!(views.playback.queue.current().map(|track| track.id), first);
        assert_eq!(views.playback.lyrics.track, views.playback.queue.current().map(|track| track.id));
        let track = stage.data.tracks[0].clone();
        let liked = stage.views().library.liked.len();
        stage.handle(Command::library(LibraryCmd::ToggleLike(track.clone())));
        let after = stage.views().library.liked.len();
        assert_ne!(after, liked);
        stage.handle(Command::library(LibraryCmd::ToggleLike(track)));
        assert_eq!(stage.views().library.liked.len(), liked);
        assert_eq!(
            stage.handle(Command::Social(psytify_core::command::SocialCmd::SignOut)),
            Changed::default()
        );
    }
    #[test]
    fn the_test_dj_starts_speaks_mutes_and_stops_over_the_queue() {
        let mut stage = Stage::new();
        assert_eq!(stage.views().dj.phase, DjPhase::Idle);
        assert!(stage.handle(Command::Dj(DjCmd::Start)).dj);
        let dj = stage.views().dj;
        assert_eq!(dj.phase, DjPhase::Speaking);
        assert_eq!(dj.set_tracks.len(), 5);
        assert_eq!(dj.set_tracks.first().map(|t| t.id), stage.views().playback.queue.current().map(|t| t.id));
        assert!(dj.caption.is_some() && dj.set_number == 1 && dj.tracks_played_in_set == 1);
        assert!(stage.handle(Command::Dj(DjCmd::ToggleMute)).dj);
        assert_eq!(stage.views().dj.phase, DjPhase::Playing);
        assert!(stage.handle(Command::Dj(DjCmd::SwitchVibe(Some(DjVibe::Energia)))).dj);
        let dj = stage.views().dj;
        assert_eq!((dj.vibe, dj.effective_vibe, dj.set_number), (DjVibe::Energia, DjVibe::Energia, 2));
        assert!(stage.handle(Command::Dj(DjCmd::Stop)).dj);
        assert_eq!(stage.views().dj.phase, DjPhase::Idle);
        assert!(!stage.handle(Command::Dj(DjCmd::Stop)).dj, "nothing changed");
        assert_eq!(Stage::with_dj().views().dj.phase, DjPhase::Speaking);
    }
}
