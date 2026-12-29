//! External sources (step 4.5): YouTube playlists and Bandcamp albums are opened, listened to
//! and saved; the official catalog (Deezer) gives each artist the popular tracks and the discography,
//! and a track found by the search is imported and played with a single command. The audio does not come
//! from the source: when play is pressed the server finds it and brings it into the catalog, and the core plays
//! what the server returns to it.
//!
//! Saving a playlist creates the local playlist at once with the tracks "in arrivo" (`Playlist::pending`,
//! saved in the configuration by the library): the domain imports them one at a time, and whoever closes
//! the app finds the import again where it left it (it restarts from the core's first start). Listening to
//! a playlist without saving it imports the first track at once, without waiting for the imports in the
//! background, plays it and then queues the others. After a "troppe richieste" the queue waits twenty
//! seconds, with a core timer, and resumes from the same track.
//!
//! The next step of a saved playlist does not wait for the frontend to reread the view: the
//! domain reads the library in the passing that the core does after each input (`settle`, then `pace`),
//! when the imported track is already in its place in the playlist. Like the other domains, it never calls
//! the library, playback or the catalog: it asks (an imported track, a `Play`, "the catalog has
//! changed") with three stores that the passing empties in the same round, so the track, the queue and the
//! view are a single snapshot.
//!
//! Change the view only if something really changes: a command equal to the previous one, or a reply
//! superseded (an opening, a choice or an import more recent), publishes nothing.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::api::client::is_rate_limited;
use crate::api::{
    ApiClient, ArtistPage, DiscoverImport, ImportedPlaylist, MetaArtist, MetaArtistPage, SourceItem,
    SourceKind, SourcePlaylist, SourcePlaylistPage, Track, UnmatchedItem,
};
use crate::catalog::Load;
use crate::config::{self, MAX_PLAYLISTS};
use crate::effect::{self, Effect, TimerKey};
use crate::error::AppError;
use crate::spotify::{self, matching};
use crate::state::catalog::{CatalogCmd, CatalogView};
use crate::state::library::{LibraryCmd, LibraryView};
use crate::state::playback::{PlaybackCmd, PlaybackView};

/// After a "troppe richieste" the import resumes on its own after this pause.
pub const RATE_LIMIT_PAUSE: Duration = Duration::from_secs(20);
/// "Altro di …" tabs kept in memory: beyond that, the least used goes out.
pub const ARTIST_EXTRAS: usize = 64;
/// Events kept in the view: a frontend that reads at each publish does not lose any.
const EVENTS: usize = 32;
/// Followed artists already asked for in this session: if the list grows beyond, it starts again.
const ASKED: usize = 512;
/// Imports remembered with the server track they became: the oldest go first.
pub const LINKS: usize = 128;
/// Songs remembered as missing, and for how long: the server too searches for them again after this.
const MISSING: usize = 128;
const MISSING_FOR: Duration = Duration::from_secs(10 * 60);
/// Tracks of a list on screen that a press on one of them brings in ([`ExternalCmd::PlayItems`]).
pub const LISTED: usize = 30;
/// Playlists imported from a link whose link is remembered, to open them again: the oldest go first.
const LINK_URLS: usize = 16;
/// Songs of a list kept ready after the one that plays. Each one the server does not have yet is a download for it, and the
/// sources refuse a server that asks for too many: a list is brought in as it is listened to, not all at once.
pub const AHEAD: usize = 4;
/// After this many songs in a row that no source had, the next is asked for only when another track starts, as long as
/// there is something to go on with.
const REFUSED: usize = 3;
/// With nothing playing, a list is given up after this many songs in a row that no source had.
const REFUSED_AT_START: usize = 6;
/// A saved playlist says how far its import is every this many tracks.
pub const PROGRESS_EVERY: usize = 10;

/// The domain's commands.
#[derive(Debug, Clone)]
pub enum ExternalCmd {
    /// Opens an external playlist or album and loads its tracks. If it is already open and ready it does
    /// nothing.
    OpenPlaylist(SourcePlaylist),
    /// "Riprova": reloads the tracks of the open playlist.
    RetryPlaylist,
    /// Saves the open playlist into the library as playlist `id` (chosen by whoever asks, who opens it
    /// when it appears in the view): the tracks arrive one at a time. With a full library, or if the
    /// playlist is not ready, it does nothing.
    SavePlaylist { id: Uuid },
    /// Listens to the open playlist from `start`: the first track plays as soon as it is imported. `video` asks
    /// also for the music video, for whoever shows it.
    PlayPlaylist { start: usize, video: bool },
    /// Listens to an official album from its first track, as `PlayPlaylist` does: it opens the album if it is
    /// not the open one, and plays it as soon as its tracks arrive (the Home's new releases from the backend's
    /// list, which carry the official catalogue's ids). A failed opening is a notice.
    PlayRelease { playlist: SourcePlaylist, video: bool },
    /// Listens to tracks of the catalogue the frontend already has (the Home's chart), from `start` on. No more than
    /// [`LISTED`] come in: a chart of a hundred is not brought to the server because its third song was pressed.
    PlayItems { items: Arc<[SourceItem]>, start: usize },
    /// Listens to the artist's popular tracks, from `start` on.
    PlayArtistTop { artist: Uuid, start: usize, video: bool },
    /// Imports a search result (from the official catalog or an external source) and plays it.
    /// The last press wins: an earlier one still on its way does not hold the new one back, its song
    /// is linked when it comes, and pressing it again waits for that reply.
    PlaySource { source: SourceKind, id: String, video: bool },
    /// Imports an Internet Archive result and plays it. As [`ExternalCmd::PlaySource`].
    PlayArchive { identifier: String },
    /// The playlist of a streaming service link (Spotify, YouTube, Deezer, SoundCloud): the server
    /// matches its tracks to the catalogue and it opens like an external playlist. With `save_as` it is
    /// also saved at once as playlist `save_as` (the tracks the catalogue does not have stay out).
    ImportLink { url: String, save_as: Option<Uuid> },
    /// Plays the YouTube video of a pasted link (`import_link::video_link`): the server imports it
    /// (`POST /v1/sources/youtube/{id}`) and it plays. A text that is not a video link, a video that is
    /// not available and a server without the route are notices. As [`ExternalCmd::PlaySource`].
    PlayVideoLink { url: String },
    /// Resolves an official-catalogue (or external) result in the background, before it is pressed: the row
    /// under the pointer. The server needs seconds to turn a catalogue track into a playable one; done
    /// ahead, the press plays at once (the track is in [`ImportLinks`]) or waits only for what is left of
    /// this request. Ignored when already linked or on its way; at most [`PREFETCH_MAX`] at a time.
    Prefetch { source: SourceKind, id: String },
}

/// An external playlist open: its sheet from the search and the tracks, when they arrive.
#[derive(Debug, Clone)]
pub struct OpenPlaylist {
    pub playlist: SourcePlaylist,
    pub items: Load<Arc<[SourceItem]>>,
    /// A playlist imported from a link: the tracks the catalogue does not have (shown, not saved).
    pub unmatched: Arc<[UnmatchedItem]>,
}

/// The artist from the official catalog: the most played tracks and the whole discography.
#[derive(Debug, Clone)]
pub struct ArtistExtras {
    pub artist: MetaArtist,
    pub top: Arc<[SourceItem]>,
    pub albums: Arc<[SourcePlaylist]>,
}

/// What is being imported: an Archive item (by identifier) or a track of a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Importing {
    Archive(String),
    Source(SourceKind, String),
}

/// The imports in progress, for "Apro…" on the rows and for the "in arrivo" row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportsView {
    /// "Riproduci" tracks still to be imported.
    pub queued: usize,
    /// The track pressed in the search: if there is one, the other choices of this kind wait.
    pub play: Option<Importing>,
    /// The first track of "Riproduci": it is imported separately, at once.
    pub start: Option<Importing>,
    /// The background import, one at a time: the queue of "Riproduci" or a saved playlist.
    pub step: Option<Importing>,
    /// Paused after a "troppe richieste".
    pub paused: bool,
}

/// The server track each external item became in this session, newest last, at most [`LINKS`]: a
/// row of the official catalogue knows from it that the current track is its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportLinks(VecDeque<(Importing, Track)>);

impl ImportLinks {
    /// The server track that `key` became, if it was imported in this session.
    pub fn track(&self, key: &Importing) -> Option<&Track> {
        self.0.iter().rev().find(|(known, _)| known == key).map(|(_, track)| track)
    }

    fn put(&mut self, key: Importing, track: &Track) {
        self.0.retain(|(known, _)| *known != key);
        self.0.push_back((key, track.clone()));
        while self.0.len() > LINKS {
            self.0.pop_front();
        }
    }
}

/// The songs that no source had when they were asked for, newest last: a row says so before it is pressed. It is about
/// now, not for ever: the sources refuse a song for a while and then give it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Missing(VecDeque<(Importing, Instant)>);

impl Missing {
    fn has(&self, key: &Importing, now: Instant) -> bool {
        self.0.iter().any(|(known, at)| known == key && now.saturating_duration_since(*at) < MISSING_FOR)
    }

    fn put(&mut self, key: Importing, now: Instant) {
        self.forget(&key);
        self.0.push_back((key, now));
        while self.0.len() > MISSING {
            self.0.pop_front();
        }
    }

    fn forget(&mut self, key: &Importing) {
        self.0.retain(|(known, _)| known != key);
    }
}

/// Something the frontend must make known or do.
#[derive(Debug, Clone, PartialEq)]
pub enum ExternalEvent {
    /// Some tracks have entered the catalog, in the queue or in a playlist: their covers can be
    /// downloaded.
    Imported(Arc<[Track]>),
    /// A playlist is in the library: its `count` tracks arrive one at a time.
    PlaylistSaved { name: String, count: usize },
    /// A saved playlist has finished importing: `count` tracks, `failed` not available, `unmatched`
    /// not in the catalogue (a playlist from a link).
    PlaylistReady { name: String, count: usize, failed: usize, unmatched: usize },
    /// A saved playlist is importing: `done` tracks of `total`, every [`PROGRESS_EVERY`].
    PlaylistProgress { name: String, done: usize, total: usize },
    /// A playlist link has been read: `found` playable tracks of `total`. A notice only if nothing was
    /// found or the service showed only part of it.
    LinkResolved { name: String, found: usize, total: usize, partial: bool },
    /// A playlist link could not be imported.
    LinkFailed(AppError),
    /// The track pressed could not be imported.
    PlayFailed(AppError),
    /// The song pressed in a list is not to be found now: the next one starts.
    Skipped { title: String },
    /// The server brought the item into the catalog, but with no tracks to listen to.
    NothingToPlay,
}

impl ExternalEvent {
    /// The notice to show, if the event has one (`Imported` does not: it carries only data).
    pub fn message(&self) -> Option<String> {
        match self {
            Self::Imported(_) => None,
            Self::PlaylistSaved { name, count } => Some(saved_message(name, *count)),
            Self::PlaylistReady { name, count, failed, unmatched } => {
                Some(ready_message(name, *count, *failed, *unmatched))
            }
            Self::PlaylistProgress { name, done, total } => {
                Some(format!("Importo {done} di {total} in «{name}»…"))
            }
            Self::LinkResolved { name, found, total, partial } => {
                link_message(name, *found, *total, *partial)
            }
            Self::LinkFailed(err) => Some(link_failure(err)),
            Self::PlayFailed(err) => Some(err.to_string()),
            Self::Skipped { title } => Some(format!("«{title}» non si trova adesso: parte la prossima.")),
            Self::NothingToPlay => Some("Questo contenuto non ha brani da ascoltare.".to_owned()),
        }
    }

    /// The notice is an error, not information.
    pub fn is_error(&self) -> bool {
        matches!(
            self,
            Self::PlayFailed(_)
                | Self::NothingToPlay
                | Self::LinkFailed(_)
                | Self::LinkResolved { found: 0, .. }
        )
    }
}

/// "1 brano", "2 brani".
fn tracks_label(count: usize) -> String {
    if count == 1 { "1 brano".to_owned() } else { format!("{count} brani") }
}

/// How far a saved playlist's import is when one more track lands: `(done, total)` from the tracks
/// already in it, those that failed before and those still pending (this one included).
pub fn progress(tracks: usize, failed: usize, pending: usize) -> (usize, usize) {
    (tracks + failed + 1, tracks + failed + pending)
}

/// The notice of a saved playlist: the number of tracks agrees ("il brano arriva", "i 3 brani
/// arrivano").
pub fn saved_message(name: &str, count: usize) -> String {
    if count == 1 {
        format!("«{name}» è nella libreria: il brano arriva a breve.")
    } else {
        format!("«{name}» è nella libreria: i {count} brani arrivano uno alla volta.")
    }
}

/// The notice at the end of an import, with the numbers agreeing: "1 brano", "1 non disponibile",
/// "1 non trovato nel catalogo".
pub fn ready_message(name: &str, count: usize, failed: usize, unmatched: usize) -> String {
    let mut text = format!("«{name}» è pronta: {}", tracks_label(count));
    match failed {
        0 => {}
        1 => text.push_str(", 1 non disponibile"),
        n => text.push_str(&format!(", {n} non disponibili")),
    }
    match unmatched {
        0 => {}
        1 => text.push_str(", 1 non trovato nel catalogo"),
        n => text.push_str(&format!(", {n} non trovati nel catalogo")),
    }
    text.push('.');
    text
}

/// The notice of a playlist link just read: only when nothing was found or the service showed
/// only part of the playlist.
pub fn link_message(name: &str, found: usize, total: usize, partial: bool) -> Option<String> {
    match (found, partial) {
        (0, _) => Some(format!("Nessun brano di «{name}» è nel catalogo.")),
        (_, true) => {
            Some(format!("Il servizio mostra solo i primi {total} brani di «{name}»: importo quelli."))
        }
        _ => None,
    }
}

/// Why a video link did not play: the video is gone or cannot be heard (`404`, or the server refuses it), or
/// the server has no route for it yet (a `404` without a code of the API).
pub fn video_link_failure(err: AppError) -> AppError {
    let message = match &err {
        AppError::Api { status: 404, code, .. } if code.is_empty() || code == "bad_request" => {
            "Il server non supporta ancora questo link"
        }
        AppError::Api { code, .. } if matches!(code.as_str(), "not_found" | "validation_failed") => {
            "Video non disponibile"
        }
        _ => return err,
    };
    let (status, code) = match &err {
        AppError::Api { status, code, .. } => (*status, code.clone()),
        _ => return err,
    };
    AppError::Api { status, code, message: message.to_owned() }
}

/// Why a song of the official catalogue did not play, in words about songs: what the server says of any content (its
/// licence, its audio) would only mislead.
fn song_failure(err: AppError) -> AppError {
    match err {
        AppError::Api { status, code, .. } if is_missing_code(&code) => AppError::Api {
            status,
            code,
            message: "Nessuna fonte ha questo brano adesso. Riprova tra qualche minuto.".to_owned(),
        },
        err => err,
    }
}

/// The codes with which the server says that no source has the song.
fn is_missing_code(code: &str) -> bool {
    matches!(code, "validation_failed" | "not_found")
}

/// Why a playlist link was not imported.
pub fn link_failure(err: &AppError) -> String {
    match err {
        AppError::Api { code, .. } if code == "not_found" => {
            "Playlist non trovata: forse è privata o è stata eliminata.".to_owned()
        }
        other => other.to_string(),
    }
}

/// An [`ExternalEvent`] with its sequence number, which grows with each event.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternalRaised {
    pub seq: u64,
    pub event: ExternalEvent,
}

/// What the frontends see of the domain.
#[derive(Debug, Clone, Default)]
pub struct ExternalView {
    /// The open external playlist and its loading.
    pub open: Option<OpenPlaylist>,
    /// Per artist: `Loading` until both searches arrive. The oldest go out beyond
    /// [`ARTIST_EXTRAS`].
    pub artists: Arc<HashMap<Uuid, Load<ArtistExtras>>>,
    pub imports: ImportsView,
    /// What the imports of this session became on the server.
    pub links: Arc<ImportLinks>,
    /// The songs that were not to be found ([`ExternalView::is_missing`]).
    pub missing: Arc<Missing>,
    /// The latest events, from the oldest: a frontend shows those with a new `seq`, in order.
    pub events: Arc<VecDeque<ExternalRaised>>,
}

/// The slot holds this track.
fn is_track(slot: &Option<Importing>, source: SourceKind, id: &str) -> bool {
    matches!(slot, Some(Importing::Source(s, i)) if *s == source && i == id)
}

impl ExternalView {
    /// The track is being imported right now, pressed or ahead of its turn.
    pub fn importing(&self, source: SourceKind, id: &str) -> bool {
        self.opening(source, id) || is_track(&self.imports.step, source, id)
    }

    /// The track the listener pressed is on its way (for "Apro…" on its row). Those the queue brings in ahead of time are
    /// not: nobody waits for them, and a row that says "Apro…" by itself looks like a mistake.
    pub fn opening(&self, source: SourceKind, id: &str) -> bool {
        is_track(&self.imports.play, source, id) || is_track(&self.imports.start, source, id)
    }

    /// No source had the song a moment ago: its row says so, and a press tries again.
    pub fn is_missing(&self, source: SourceKind, id: &str) -> bool {
        !self.missing.0.is_empty()
            && self.missing.has(&Importing::Source(source, id.to_owned()), Instant::now())
    }

    /// The Archive item is being imported right now.
    pub fn importing_archive(&self, identifier: &str) -> bool {
        matches!(&self.imports.play, Some(Importing::Archive(i)) if i == identifier)
    }

    /// "Riproduci" tracks still to be imported.
    pub fn queued(&self) -> usize {
        self.imports.queued
    }

    /// The artist's "Altro di …" sheet, if it has been asked for.
    pub fn artist(&self, id: Uuid) -> Option<&Load<ArtistExtras>> {
        self.artists.get(&id)
    }
}

/// The domain's timers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Timer {
    /// Expires [`RATE_LIMIT_PAUSE`] after a "troppe richieste": the import resumes.
    Resume,
}

/// Where an imported track goes. A reply for a superseded choice is discarded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportTarget {
    /// At the end of a local playlist (and outside its "in arrivo" tracks).
    Playlist(Uuid),
    /// In the queue, after the track that is starting.
    Queue,
    /// The first track of "Riproduci", with the number of the choice.
    Start(u64),
    /// The track pressed in the search, with the number of the choice.
    Click(u64),
    /// A result resolved ahead of a press ([`ExternalCmd::Prefetch`]), with its number.
    Prefetch(u64),
}

/// The domain's async jobs (network), which the host runs on the runtime.
#[derive(Debug)]
pub(crate) enum Job {
    /// The tracks of an external playlist; `ticket` is the number of the opening.
    Playlist { api: Result<ApiClient, AppError>, ticket: u64, source: SourceKind, id: String },
    /// Brings a track (or an Archive item) into the catalog.
    Import { api: Result<ApiClient, AppError>, target: ImportTarget, key: Importing, video: bool },
    /// The popular tracks and the discography of an artist from the official catalog.
    Artist { api: Result<ApiClient, AppError>, id: Uuid, name: String },
    /// The playlist of a streaming service link, matched to the catalogue by the server.
    Link { api: Result<ApiClient, AppError>, ticket: u64, url: String, save_as: Option<Uuid> },
    /// The tracks of a set of the listener's Spotify library, read from Spotify.
    SpotifySet { client: spotify::Client, ticket: u64, id: String, fresh: bool },
    /// A Spotify track: found in the official catalog, then imported.
    Match {
        api: Result<ApiClient, AppError>,
        target: ImportTarget,
        item: Box<SourceItem>,
        matches: Matches,
        video: bool,
    },
}

/// The catalogue track each Spotify track was matched to in this session, `None` for those without one:
/// a track is searched once.
pub(crate) type Matches = Arc<Mutex<HashMap<String, Option<String>>>>;

/// Imports the catalogue track that is `item`. First checks the server's own catalog in parallel
/// with `/v1/meta/search`: if the server already has a 100% lossless exact match (FLAC/WAV), plays
/// it immediately without waiting for `/resolve`; otherwise resolves the matched official track.
async fn import_matched(
    api: &ApiClient,
    matches: &Matches,
    item: &SourceItem,
    video: bool,
) -> Result<DiscoverImport, AppError> {
    let known = matches.lock().ok().and_then(|matches| matches.get(&item.id).cloned());
    let found = match known {
        Some(found) => found,
        None => {
            let query = matching::search_query(item);
            if video {
                let results = api.meta_search(&query).await?;
                let found = matching::best(item, &results.tracks).map(|track| track.id.clone());
                if let Ok(mut matches) = matches.lock() {
                    matches.insert(item.id.clone(), found.clone());
                }
                found
            } else {
                // Race fast local catalog DB against external `/v1/meta/search`: if the server
                // already holds a 100% lossless copy (FLAC/WAV), return it immediately without
                // waiting for `meta_search` or `/resolve`.
                let catalog_fut = api.search(&query);
                let meta_fut = api.meta_search(&query);
                tokio::pin!(catalog_fut, meta_fut);
                let mut catalog_done = false;
                let mut meta_result: Option<Result<crate::api::MetaSearch, AppError>> = None;
                while !catalog_done || meta_result.is_none() {
                    tokio::select! {
                        res = &mut catalog_fut, if !catalog_done => {
                            catalog_done = true;
                            if let Ok(catalog) = res
                                && let Some(track) = matching::best_track(item, &catalog.tracks)
                            {
                                return Ok(DiscoverImport { album: None, tracks: vec![track.clone()] });
                            }
                        }
                        res = &mut meta_fut, if meta_result.is_none() => {
                            meta_result = Some(res);
                        }
                    }
                }
                let results = meta_result.unwrap_or(Err(AppError::Network))?;
                let found = matching::best(item, &results.tracks).map(|track| track.id.clone());
                if let Ok(mut matches) = matches.lock() {
                    matches.insert(item.id.clone(), found.clone());
                }
                found
            }
        }
    };
    let Some(id) = found else {
        return Err(spotify::error(404, "not_found", "Questo brano non è nel catalogo."));
    };
    api.import_source(SourceKind::Deezer, &id, video).await
}

/// The outcome of a [`Job`], which goes back to the domain.
#[derive(Debug)]
pub(crate) enum Done {
    Playlist { ticket: u64, source: SourceKind, result: Result<Box<SourcePlaylistPage>, AppError> },
    Imported { target: ImportTarget, result: Result<Box<DiscoverImport>, AppError> },
    Artist { id: Uuid, result: Result<Box<MetaArtistPage>, AppError> },
    Link { ticket: u64, url: String, save_as: Option<Uuid>, result: Result<Box<ImportedPlaylist>, AppError> },
}

/// The outcome of a job that was lost.
fn lost<T>() -> Result<T, AppError> {
    Err(AppError::Network)
}

/// The first track the server has imported.
fn first_track(result: Result<Box<DiscoverImport>, AppError>) -> Option<Track> {
    result.ok().and_then(|imported| imported.tracks.into_iter().next())
}

/// The import stopped for too many requests.
fn rate_limited(result: &Result<Box<DiscoverImport>, AppError>) -> bool {
    result.as_ref().is_err_and(is_rate_limited)
}

/// A track of a saved playlist, imported (or not): it waits for the passing, which reads the library
/// to know whether the playlist has finished.
#[derive(Debug)]
struct Landed {
    playlist: Uuid,
    source: SourceKind,
    id: String,
    track: Option<Track>,
}

/// A playlist to save: the passing creates it if the library has room.
#[derive(Debug)]
struct Save {
    id: Uuid,
    name: String,
    items: Arc<[SourceItem]>,
}

/// The imports: one request at a time (the server handles few).
#[derive(Debug, Default)]
struct Imports {
    /// Tracks to listen to of an unsaved playlist.
    queue: VecDeque<SourceItem>,
    /// The next track of the queue replaces the current one (the first of "Riproduci" that could
    /// not be imported).
    start_queue: bool,
    /// The queue's imports carry the music video.
    video: bool,
    /// The background import.
    in_flight: Option<(ImportTarget, SourceKind, String)>,
    /// The first track of "Riproduci", with the number of the choice.
    starting: Option<(u64, SourceItem)>,
    /// The track pressed in the search and waited for, with the number of the choice.
    clicking: Option<(u64, Importing)>,
    /// Presses whose reply has not come yet, the current one and those it replaced ([`PRESSED`]).
    on_the_way: VecDeque<(u64, Importing)>,
    /// The choice that comes from a pasted video link: its failure has its own words.
    link_pick: Option<u64>,
    /// The number of the last choice ("Riproduci" or a track pressed): the last one wins.
    picks: u64,
    /// Paused after a "troppe richieste".
    paused: bool,
    /// Songs of the queue in a row that no source had ([`REFUSED`]).
    refused: usize,
    /// Tracks not imported for each playlist, for the final notice.
    failed: HashMap<Uuid, usize>,
    /// Tracks of a playlist from a link that the catalogue does not have, for the final notice.
    unmatched: HashMap<Uuid, usize>,
    /// Results being resolved ahead of a press, with their numbers.
    prefetching: Vec<(u64, Importing)>,
    /// The number of the last prefetch.
    prefetches: u64,
    /// Sliding window timestamps of recent prefetch requests to prevent sweep bursts.
    prefetch_recent: VecDeque<Instant>,
    /// Recently attempted/failed prefetch keys kept on cooldown.
    prefetch_seen: VecDeque<(Importing, Instant)>,
    /// Cooldown deadline after a `429` on prefetch.
    prefetch_cooldown_until: Option<Instant>,
}

/// Results resolved ahead of a press at the same time: the server handles few requests, and a pointer
/// sweeping a list must not start a resolve per row.
pub const PREFETCH_MAX: usize = 2;
/// Presses followed while their replies have not come; the reply of an older one is ignored.
const PRESSED: usize = 8;
/// Sliding window and maximum resolve prefetches allowed per window while sweeping over rows.
pub const PREFETCH_WINDOW: Duration = Duration::from_secs(2);
pub const PREFETCH_PER_WINDOW: usize = 3;
/// Cooldown before re-prefetching a key that was already attempted or failed.
pub const PREFETCH_KEY_COOLDOWN: Duration = Duration::from_secs(30);
const PREFETCH_COOLDOWN_ENTRIES: usize = 64;

/// The domain's state: the published view and what stays inside the core.
#[derive(Debug)]
pub(crate) struct External {
    pub(crate) view: Arc<ExternalView>,
    api: Result<ApiClient, AppError>,
    server: Option<String>,
    /// The connected Spotify account, which the passing keeps current.
    spotify: Option<spotify::Client>,
    /// Public Spotify client (signed-in or anonymous) for opening public Spotify albums/playlists.
    public_spotify: Option<spotify::Client>,
    matches: Matches,
    /// The Spotify tracks read in this session, by id: what a press on one of them is matched by.
    spotify_items: HashMap<String, SourceItem>,
    /// The last search results whose Spotify items were already recorded in `spotify_items`.
    seen_search_sources: Option<Arc<[SourceItem]>>,
    /// The number of the last opening of a playlist: the replies of an earlier one are discarded.
    ticket: u64,
    /// The link of the playlists imported from a link (`link/…` → link), newest last, at most
    /// [`LINK_URLS`]: reopening one asks the server again.
    link_urls: VecDeque<(String, String)>,
    /// The order of use of the artists' sheets, the least used at the head.
    recency: VecDeque<Uuid>,
    /// The followed artists whose photo has already been looked for in this session.
    asked: HashSet<Uuid>,
    imports: Imports,
    landed: Vec<Landed>,
    saves: Vec<Save>,
    /// The number of the last event.
    events: u64,
    /// The open artist page that has already started its sheet.
    seen_artist: Option<(Uuid, Arc<ArtistPage>)>,
    /// The last track start seen: a new one starts, and its artist's photo is looked for.
    seen_started: u64,
    /// The core has just started: the photos of the followed artists are looked for at the first chance.
    startup: bool,
    /// `PlayRelease` waits for the opening number `.0` to arrive, to play it (`.1`: with the music video).
    play_on_open: Option<(u64, bool)>,
    /// What the domain asks of the others, waiting for the passing.
    library: Vec<LibraryCmd>,
    playback: Vec<PlaybackCmd>,
    catalog: Vec<CatalogCmd>,
}

impl Default for External {
    fn default() -> Self {
        Self::new(None)
    }
}

impl External {
    /// The domain with the backend chosen in the settings.
    pub(crate) fn new(server: Option<String>) -> Self {
        Self {
            view: Arc::default(),
            api: ApiClient::new(&config::api_url(server.as_deref())),
            server,
            spotify: None,
            public_spotify: None,
            matches: Matches::default(),
            spotify_items: HashMap::new(),
            seen_search_sources: None,
            ticket: 0,
            play_on_open: None,
            link_urls: VecDeque::new(),
            recency: VecDeque::new(),
            asked: HashSet::new(),
            imports: Imports::default(),
            landed: Vec::new(),
            saves: Vec::new(),
            events: 0,
            seen_artist: None,
            seen_started: 0,
            startup: false,
            library: Vec::new(),
            playback: Vec::new(),
            catalog: Vec::new(),
        }
    }

    fn view_mut(&mut self) -> &mut ExternalView {
        Arc::make_mut(&mut self.view)
    }

    /// Remembers that `key` became `track` on the server.
    fn link(&mut self, key: Importing, track: &Track) {
        if self.view.missing.0.iter().any(|(known, _)| *known == key) {
            Arc::make_mut(&mut self.view_mut().missing).forget(&key);
        }
        Arc::make_mut(&mut self.view_mut().links).put(key, track);
    }

    fn api(&self) -> Result<ApiClient, AppError> {
        self.api.clone()
    }

    fn run(effects: &mut Vec<Effect>, job: Job) {
        effects.push(Effect::Run(effect::Job::External(job)));
    }

    // ---------- Passing between domains ----------

    /// What the domain asks of the library, and empties it.
    pub(crate) fn take_library(&mut self) -> Vec<LibraryCmd> {
        std::mem::take(&mut self.library)
    }

    /// What the domain asks of playback, and empties it.
    pub(crate) fn take_playback(&mut self) -> Vec<PlaybackCmd> {
        std::mem::take(&mut self.playback)
    }

    /// What the domain asks of the catalog, and empties it.
    pub(crate) fn take_catalog(&mut self) -> Vec<CatalogCmd> {
        std::mem::take(&mut self.catalog)
    }

    /// The core has just started: the artists' photos are looked for at the first chance.
    pub(crate) fn start(&mut self) {
        self.startup = true;
    }

    /// The backend chosen in the settings has changed: the HTTP client is made again and the artists'
    /// sheets, which belong to another server, are thrown away.
    pub(crate) fn set_server(&mut self, server: &Option<String>) {
        if self.server == *server {
            return;
        }
        self.server.clone_from(server);
        self.api = ApiClient::new(&config::api_url(server.as_deref()));
        self.recency.clear();
        self.asked.clear();
        self.seen_artist = None;
        if !self.view.artists.is_empty() {
            self.view_mut().artists = Arc::default();
        }
    }

    /// The Spotify account connected now. With a new one, the set open from the previous one is to be
    /// read again.
    pub(crate) fn set_public_spotify(&mut self, client: Option<spotify::Client>) {
        self.public_spotify = client;
    }

    pub(crate) fn set_spotify(&mut self, client: Option<spotify::Client>) {
        if self.spotify == client {
            return;
        }
        let connected = client.is_some();
        self.spotify = client;
        let open = self.view.open.as_ref();
        if connected
            && open.is_some_and(|open| {
                open.playlist.source == SourceKind::Spotify && !matches!(open.items, Load::Idle)
            })
        {
            self.ticket += 1;
            if let Some(open) = &mut self.view_mut().open {
                open.items = Load::Idle;
            }
        }
    }

    /// The passing after each input, before the others see what the domain asks: it saves the
    /// playlists asked for, sorts out the tracks that arrived in a playlist (which need the library
    /// to say whether it has finished) and starts the artists' sheets that are needed.
    pub(crate) fn settle(
        &mut self,
        library: &LibraryView,
        catalog: &CatalogView,
        playback: &PlaybackView,
        effects: &mut Vec<Effect>,
    ) {
        self.create_playlists(library);
        self.land(library);
        if let Load::Ready(items) = &catalog.search.sources {
            let seen = self.seen_search_sources.as_ref().is_some_and(|last| Arc::ptr_eq(last, items));
            if !seen {
                self.seen_search_sources = Some(Arc::clone(items));
                for item in items.iter().filter(|item| item.source == SourceKind::Spotify) {
                    self.spotify_items.insert(item.id.clone(), item.clone());
                }
            }
        }
        // The open artist page: its "Altro di …" sheet is asked once, and again if
        // the page comes back (a new page, or the same one after having been elsewhere).
        match &catalog.artist {
            Some((id, Load::Ready(page))) => {
                let known =
                    matches!(&self.seen_artist, Some((seen, last)) if seen == id && Arc::ptr_eq(last, page));
                if !known {
                    self.seen_artist = Some((*id, Arc::clone(page)));
                    self.ensure_artist(*id, page.name.clone(), effects);
                }
            }
            _ => self.seen_artist = None,
        }
        // Another track plays, or the core has just started: the current artist and the followed artists
        // without a photo take theirs from the official catalog.
        let started = playback.started != self.seen_started;
        self.seen_started = playback.started;
        if started {
            self.imports.refused = 0;
        }
        if started || std::mem::take(&mut self.startup) {
            self.photos(library, playback, effects);
        }
    }

    /// Creates the saved playlists from the open playlist, if the library still has room.
    fn create_playlists(&mut self, library: &LibraryView) {
        let mut created = 0;
        for Save { id, name, items } in std::mem::take(&mut self.saves) {
            if library.playlists.len() + created >= MAX_PLAYLISTS {
                continue;
            }
            created += 1;
            let count = items.len();
            self.library.push(LibraryCmd::CreatePlaylist {
                id,
                name: name.clone(),
                tracks: Vec::new(),
                pending: items.to_vec(),
            });
            self.raise(ExternalEvent::PlaylistSaved { name, count });
        }
    }

    /// The tracks that arrived for a saved playlist go to the library; if it was the last, the playlist is
    /// ready and the catalog has changed.
    fn land(&mut self, library: &LibraryView) {
        for Landed { playlist, source, id, track } in std::mem::take(&mut self.landed) {
            let waiting = |item: &SourceItem| item.source == source && item.id == id;
            // The playlist may have vanished, or the track no longer to be imported: nothing to do.
            let found = library.playlists.iter().find(|p| p.id == playlist);
            let Some(found) = found.filter(|p| p.pending.iter().any(waiting)) else {
                self.imports.failed.remove(&playlist);
                self.imports.unmatched.remove(&playlist);
                continue;
            };
            // What the playlist is like after the command: needed for the end-of-import notice.
            let added = track.as_ref().is_some_and(|t| !found.contains(t.id));
            let finished = found.pending.iter().all(waiting);
            let summary = finished.then(|| (found.name.clone(), found.tracks.len() + usize::from(added)));
            let failed_before = self.imports.failed.get(&playlist).copied().unwrap_or(0);
            let (done, total) = progress(found.tracks.len(), failed_before, found.pending.len());
            if !finished && done % PROGRESS_EVERY == 0 {
                self.raise(ExternalEvent::PlaylistProgress { name: found.name.clone(), done, total });
            }
            if track.is_none() {
                *self.imports.failed.entry(playlist).or_default() += 1;
            }
            if let Some(track) = &track {
                self.link(Importing::Source(source, id.clone()), track);
                self.raise(ExternalEvent::Imported(Arc::from(vec![track.clone()])));
            }
            self.library.push(LibraryCmd::ImportedToPlaylist { id: playlist, source, item: id, track });
            if let Some((name, count)) = summary {
                let failed = self.imports.failed.remove(&playlist).unwrap_or(0);
                let unmatched = self.imports.unmatched.remove(&playlist).unwrap_or(0);
                self.catalog.push(CatalogCmd::Changed);
                self.raise(ExternalEvent::PlaylistReady { name, count, failed, unmatched });
            }
        }
    }

    /// The artist of the track playing and the followed ones without a photo: the sheet from the official catalog
    /// also says the photo, which goes to the followed artist. A followed artist is asked once per
    /// session.
    fn photos(&mut self, library: &LibraryView, playback: &PlaybackView, effects: &mut Vec<Effect>) {
        if let Some(track) = playback.queue.current() {
            self.ensure_artist(track.artist.id, track.artist.name.clone(), effects);
        }
        let wanted: Vec<(Uuid, String)> = library
            .followed
            .iter()
            .filter(|f| f.cover_url.is_none() && !self.asked.contains(&f.id))
            .map(|f| (f.id, f.name.clone()))
            .collect();
        if self.asked.len() + wanted.len() > ASKED {
            self.asked.clear();
        }
        for (id, name) in wanted {
            self.asked.insert(id);
            self.ensure_artist(id, name, effects);
        }
    }

    /// Starts, if needed, the next import: first the tracks to listen to, a few ahead of the one that
    /// plays ([`AHEAD`]), then the saved playlists. One at a time, and never when paused. The passing
    /// calls it after giving the library and playback what the domain had asked, so it does not reread
    /// a track just imported.
    pub(crate) fn pace(&mut self, library: &LibraryView, playback: &PlaybackView, effects: &mut Vec<Effect>) {
        if self.imports.in_flight.is_some() || self.imports.starting.is_some() || self.imports.paused {
            return;
        }
        let ready = playback.queue.upcoming().take(AHEAD).count();
        let wanted =
            self.imports.start_queue || ready == 0 || (ready < AHEAD && self.imports.refused < REFUSED);
        if wanted && playback.queue.shuffle() {
            // The songs to come are not in the queue yet for it to shuffle them: any of them is next.
            let left = self.imports.queue.len();
            if left > 1 {
                #[allow(clippy::cast_possible_truncation)]
                let any = RandomState::new().hash_one(left) as usize % left;
                self.imports.queue.swap(0, any);
            }
        }
        let listening = self.imports.queue.front().filter(|_| wanted);
        let next = listening.map(|item| (ImportTarget::Queue, item.clone())).or_else(|| {
            let mut playlists = library.playlists.iter();
            playlists.find_map(|p| p.pending.first().map(|item| (ImportTarget::Playlist(p.id), item.clone())))
        });
        let Some((target, item)) = next else { return };
        self.imports.in_flight = Some((target, item.source, item.id.clone()));
        // The tracks to listen to arrive with the music video, if whoever listens shows it.
        let video = self.imports.video && target == ImportTarget::Queue;
        let key = Importing::Source(item.source, item.id.clone());
        Self::run(effects, self.import_job(target, key, Some(&item), video));
        self.publish_imports();
    }

    // ---------- Commands ----------

    pub(crate) fn apply(&mut self, command: ExternalCmd, now: Instant, effects: &mut Vec<Effect>) {
        match command {
            ExternalCmd::OpenPlaylist(playlist) => self.open_playlist(playlist, false, effects),
            ExternalCmd::RetryPlaylist => {
                if let Some(open) = &self.view.open {
                    let playlist = open.playlist.clone();
                    self.open_playlist(playlist, true, effects);
                }
            }
            ExternalCmd::SavePlaylist { id } => {
                let Some(open) = &self.view.open else { return };
                let Load::Ready(items) = &open.items else { return };
                if items.is_empty() {
                    return;
                }
                let name = config::clean_name(&open.playlist.title);
                self.saves.push(Save { id, name, items: Arc::clone(items) });
            }
            ExternalCmd::PlayPlaylist { start, video } => {
                let Some(Load::Ready(items)) = self.view.open.as_ref().map(|open| &open.items) else {
                    return;
                };
                let queue = items.iter().skip(start).cloned().collect();
                self.play_imported(queue, video, effects);
            }
            ExternalCmd::PlayRelease { playlist, video } => {
                let open = self.view.open.as_ref().filter(|open| {
                    open.playlist.source == playlist.source && open.playlist.id == playlist.id
                });
                if let Some(Load::Ready(items)) = open.map(|open| &open.items) {
                    let queue = items.iter().cloned().collect();
                    self.play_imported(queue, video, effects);
                } else {
                    // Opened (or already on its way): it plays when this opening's tracks arrive.
                    self.open_playlist(playlist, false, effects);
                    self.play_on_open = Some((self.ticket, video));
                }
            }
            ExternalCmd::PlayItems { items, start } => {
                let queue = items.iter().skip(start).take(LISTED).cloned().collect();
                self.play_imported(queue, false, effects);
            }
            ExternalCmd::PlayArtistTop { artist, start, video } => {
                let Some(Load::Ready(extras)) = self.view.artists.get(&artist) else { return };
                let queue = extras.top.iter().skip(start).cloned().collect();
                self.play_imported(queue, video, effects);
            }
            ExternalCmd::PlaySource { source, id, video } => {
                self.play_one(Importing::Source(source, id), video, effects);
            }
            ExternalCmd::Prefetch { source, id } => {
                self.prefetch(Importing::Source(source, id), now, effects)
            }
            ExternalCmd::PlayArchive { identifier } => {
                self.play_one(Importing::Archive(identifier), false, effects);
            }
            ExternalCmd::PlayVideoLink { url } => {
                let Some(link) = crate::import_link::video_link(&url) else {
                    let message = "Link non valido".to_owned();
                    self.raise(ExternalEvent::PlayFailed(AppError::Api {
                        status: 400,
                        code: "invalid_link".into(),
                        message,
                    }));
                    return;
                };
                self.play_one(Importing::Source(SourceKind::YouTube, link.id), false, effects);
                self.imports.link_pick = Some(self.imports.picks);
            }
            ExternalCmd::ImportLink { url, save_as } => {
                let url = url.trim().to_owned();
                if url.is_empty() {
                    return;
                }
                self.ticket += 1;
                Self::run(effects, Job::Link { api: self.api(), ticket: self.ticket, url, save_as });
            }
        }
    }

    pub(crate) fn fire(&mut self, timer: Timer, _now: Instant, _effects: &mut Vec<Effect>) {
        match timer {
            // The passing that follows restarts the import from the same track.
            Timer::Resume => {
                self.imports.paused = false;
                self.publish_imports();
            }
        }
    }

    // ---------- Open playlist ----------

    fn open_playlist(&mut self, playlist: SourcePlaylist, force: bool, effects: &mut Vec<Effect>) {
        let same = !force
            && self.view.open.as_ref().is_some_and(|open| {
                open.playlist.source == playlist.source
                    && open.playlist.id == playlist.id
                    && !open.items.needs_load()
            });
        if same {
            return;
        }
        self.ticket += 1;
        let (source, id) = (playlist.source, playlist.id.clone());
        let link = playlist.link_service().map(|_| self.link_url(&id));
        let unmatched = Arc::from(Vec::new());
        self.view_mut().open = Some(OpenPlaylist { playlist, items: Load::Loading, unmatched });
        if source == SourceKind::Spotify {
            let client = self.spotify.clone().or_else(|| {
                if id != spotify::LIKED && id != spotify::TOP { self.public_spotify.clone() } else { None }
            });
            match client {
                Some(client) => {
                    let ticket = self.ticket;
                    Self::run(effects, Job::SpotifySet { client, ticket, id, fresh: force });
                }
                None => {
                    if let Some(open) = &mut self.view_mut().open {
                        open.items = Load::Failed(spotify::not_connected());
                    }
                }
            }
            return;
        }
        match link {
            // A playlist from a link opens again by asking the server for the link again.
            Some(Some(url)) => {
                Self::run(effects, Job::Link { api: self.api(), ticket: self.ticket, url, save_as: None });
            }
            Some(None) => {
                if let Some(open) = &mut self.view_mut().open {
                    open.items = Load::Failed(AppError::InvalidResponse);
                }
            }
            None => Self::run(effects, Job::Playlist { api: self.api(), ticket: self.ticket, source, id }),
        }
    }

    /// The link a playlist imported from a link came from, if it is remembered.
    fn link_url(&self, id: &str) -> Option<String> {
        self.link_urls.iter().rev().find(|(known, _)| known == id).map(|(_, url)| url.clone())
    }

    fn remember_link(&mut self, id: String, url: String) {
        self.link_urls.retain(|(known, _)| *known != id);
        self.link_urls.push_back((id, url));
        while self.link_urls.len() > LINK_URLS {
            self.link_urls.pop_front();
        }
    }

    /// A playlist link has been read: it opens (if no other opening came after) and, with
    /// `save_as`, it is saved with the tracks the catalogue has.
    fn link_arrived(
        &mut self,
        ticket: u64,
        url: String,
        save_as: Option<Uuid>,
        result: Result<Box<ImportedPlaylist>, AppError>,
    ) {
        let current = ticket == self.ticket;
        let imported = match result {
            Ok(imported) => *imported,
            Err(err) => {
                if current
                    && let Some(open) =
                        self.view_mut().open.as_mut().filter(|open| matches!(open.items, Load::Loading))
                {
                    open.items = Load::Failed(err.clone());
                }
                if save_as.is_some() {
                    self.raise(ExternalEvent::LinkFailed(err));
                }
                return;
            }
        };
        self.remember_link(imported.id.clone(), url);
        let playlist = imported.sheet();
        let name = config::clean_name(&playlist.title);
        let (total, partial) = (imported.total, imported.partial);
        let items: Arc<[SourceItem]> = Arc::from(imported.items);
        let unmatched: Arc<[UnmatchedItem]> = Arc::from(imported.unmatched);
        if current {
            let open = OpenPlaylist {
                playlist,
                items: Load::Ready(Arc::clone(&items)),
                unmatched: Arc::clone(&unmatched),
            };
            self.view_mut().open = Some(open);
        }
        let Some(id) = save_as else { return };
        self.raise(ExternalEvent::LinkResolved { name: name.clone(), found: items.len(), total, partial });
        if items.is_empty() {
            return;
        }
        if !unmatched.is_empty() {
            self.imports.unmatched.insert(id, unmatched.len());
        }
        self.saves.push(Save { id, name, items });
    }

    // ---------- Imports ----------

    /// Imports the first track at once, even if another import is in progress: whoever pressed play
    /// does not wait in the line. The others enter the queue afterwards, one at a time.
    fn play_imported(&mut self, mut queue: VecDeque<SourceItem>, video: bool, effects: &mut Vec<Effect>) {
        let Some(first) = queue.pop_front() else { return };
        let imports = &mut self.imports;
        imports.queue = queue;
        imports.start_queue = false;
        imports.refused = 0;
        imports.video = video;
        imports.picks += 1;
        let play = imports.picks;
        imports.starting = Some((play, first.clone()));
        let key = Importing::Source(first.source, first.id.clone());
        // Already resolved (pressed or prefetched before): it starts now, the line resumes with the rest.
        if let Some(track) = self.linked(&key, video) {
            self.started(play, Ok(Box::new(DiscoverImport { album: None, tracks: vec![track] })), effects);
            self.publish_imports();
            return;
        }
        Self::run(effects, self.import_job(ImportTarget::Start(play), key, Some(&first), video));
        self.publish_imports();
    }

    /// The job that brings `key` into the catalog: a Spotify track is matched first. `item` is its
    /// sheet, when the caller has it.
    fn import_job(
        &self,
        target: ImportTarget,
        key: Importing,
        item: Option<&SourceItem>,
        video: bool,
    ) -> Job {
        let item = match &key {
            Importing::Source(SourceKind::Spotify, id) => item.or_else(|| self.spotify_items.get(id)),
            _ => None,
        };
        match item {
            Some(item) => {
                let item = Box::new(item.clone());
                Job::Match { api: self.api(), target, item, matches: Arc::clone(&self.matches), video }
            }
            None => Job::Import { api: self.api(), target, key, video },
        }
    }

    /// The server track `key` became in this session, if it can stand in for a new import: with `video`
    /// only one that has its clip.
    fn linked(&self, key: &Importing, video: bool) -> Option<Track> {
        self.view.links.track(key).filter(|track| !video || track.has_video).cloned()
    }

    /// Resolves `key` in the background ([`ExternalCmd::Prefetch`]) with in-flight cap, per-key
    /// cooldown, sliding-window burst limit, and 429 pause.
    fn prefetch(&mut self, key: Importing, now: Instant, effects: &mut Vec<Effect>) {
        while self
            .imports
            .prefetch_recent
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= PREFETCH_WINDOW)
        {
            self.imports.prefetch_recent.pop_front();
        }
        while self
            .imports
            .prefetch_seen
            .front()
            .is_some_and(|(_, at)| now.saturating_duration_since(*at) >= PREFETCH_KEY_COOLDOWN)
        {
            self.imports.prefetch_seen.pop_front();
        }
        if self.imports.prefetch_cooldown_until.is_some_and(|until| now < until) {
            return;
        }
        self.imports.prefetch_cooldown_until = None;

        let imports = &self.imports;
        let busy = imports.prefetching.iter().chain(&imports.on_the_way).any(|(_, known)| *known == key);
        let recently_attempted = imports.prefetch_seen.iter().any(|(known, _)| *known == key);
        if self.api.is_err()
            || imports.paused
            || busy
            || recently_attempted
            || imports.prefetching.len() >= PREFETCH_MAX
            || imports.prefetch_recent.len() >= PREFETCH_PER_WINDOW
            || self.view.links.track(&key).is_some()
        {
            return;
        }
        self.imports.prefetches += 1;
        let number = self.imports.prefetches;
        self.imports.prefetching.push((number, key.clone()));
        self.imports.prefetch_recent.push_back(now);
        if self.imports.prefetch_seen.len() >= PREFETCH_COOLDOWN_ENTRIES {
            self.imports.prefetch_seen.pop_front();
        }
        self.imports.prefetch_seen.push_back((key.clone(), now));
        Self::run(effects, self.import_job(ImportTarget::Prefetch(number), key, None, false));
    }

    /// A prefetch's reply: the track is linked, and if it was pressed meanwhile it plays now.
    fn prefetched(&mut self, number: u64, result: Result<Box<DiscoverImport>, AppError>, now: Instant) {
        let Some(at) = self.imports.prefetching.iter().position(|(known, _)| *known == number) else {
            return;
        };
        let (_, key) = self.imports.prefetching.remove(at);
        if rate_limited(&result) {
            let wait = self
                .api
                .as_ref()
                .ok()
                .and_then(ApiClient::take_retry_after)
                .unwrap_or(RATE_LIMIT_PAUSE)
                .max(RATE_LIMIT_PAUSE);
            self.imports.prefetch_cooldown_until = Some(now + wait);
        }
        let warm_id = if self.imports.clicking.as_ref().is_some_and(|(_, k)| *k == key) {
            None
        } else {
            result.as_ref().ok().and_then(|imported| imported.tracks.first()).map(|track| track.id)
        };
        self.arrived(key, result);
        if let Some(track_id) = warm_id {
            self.playback.push(PlaybackCmd::Warm(track_id));
        }
        self.publish_imports();
    }

    /// Imports a track pressed in the search and plays it. The last press wins.
    fn play_one(&mut self, key: Importing, video: bool, effects: &mut Vec<Effect>) {
        let current = self.imports.picks;
        if matches!(&self.imports.clicking, Some((pick, pressed)) if *pick == current && *pressed == key) {
            return;
        }
        self.imports.picks += 1;
        let pick = self.imports.picks;
        self.imports.clicking = Some((pick, key.clone()));
        // Resolved before (pressed earlier or prefetched): it plays at once, no request.
        if let Some(track) = self.linked(&key, video) {
            self.arrived(key, Ok(Box::new(DiscoverImport { album: None, tracks: vec![track] })));
            self.publish_imports();
            return;
        }
        // On its way, as a prefetch or an earlier press: that reply plays it, no second request.
        let mut coming = self.imports.prefetching.iter().chain(&self.imports.on_the_way);
        if coming.any(|(_, known)| *known == key) {
            self.publish_imports();
            return;
        }
        if self.imports.on_the_way.len() >= PRESSED {
            self.imports.on_the_way.pop_front();
        }
        self.imports.on_the_way.push_back((pick, key.clone()));
        Self::run(effects, self.import_job(ImportTarget::Click(pick), key, None, video));
        self.publish_imports();
    }

    /// The reply to the press numbered `pick`.
    fn answered(&mut self, pick: u64, result: Result<Box<DiscoverImport>, AppError>) {
        let Some(at) = self.imports.on_the_way.iter().position(|(known, _)| *known == pick) else {
            return;
        };
        if let Some((_, key)) = self.imports.on_the_way.remove(at) {
            self.arrived(key, result);
        }
    }

    /// A song asked for has come: it is linked and, if the listener is waiting for it, it plays.
    fn arrived(&mut self, key: Importing, result: Result<Box<DiscoverImport>, AppError>) {
        if let Ok(imported) = &result
            && let Some(first) = imported.tracks.first()
        {
            self.link(key.clone(), first);
        }
        if matches!(&self.imports.clicking, Some((_, pressed)) if *pressed == key) {
            self.clicked(result);
        }
    }

    /// The import stops for [`RATE_LIMIT_PAUSE`]: the track stays the first to be imported.
    fn pause(&mut self, effects: &mut Vec<Effect>) {
        self.imports.paused = true;
        effects.push(Effect::Timer { key: TimerKey::External(Timer::Resume), after: RATE_LIMIT_PAUSE });
    }

    fn imported(
        &mut self,
        target: ImportTarget,
        result: Result<Box<DiscoverImport>, AppError>,
        now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        if let Err(AppError::Api { code, .. }) = &result
            && is_missing_code(code)
            && let Some(key) = self.asked_by(&target)
        {
            Arc::make_mut(&mut self.view_mut().missing).put(key, now);
        }
        match target {
            ImportTarget::Click(pick) => self.answered(pick, result),
            ImportTarget::Prefetch(number) => self.prefetched(number, result, now),
            ImportTarget::Start(play) => self.started(play, result, effects),
            ImportTarget::Queue | ImportTarget::Playlist(_) => {
                // A reply that is not the one in progress (the queue has been changed) is ignored.
                if !matches!(&self.imports.in_flight, Some((current, ..)) if *current == target) {
                    return;
                }
                let Some((_, source, id)) = self.imports.in_flight.take() else { return };
                if rate_limited(&result) {
                    self.pause(effects);
                    return;
                }
                let track = first_track(result);
                match target {
                    ImportTarget::Playlist(playlist) => {
                        // The playlist changes in the library, and the passing says whether it has finished.
                        self.landed.push(Landed { playlist, source, id, track });
                    }
                    _ => self.imported_to_queue(source, &id, track),
                }
            }
        }
    }

    /// The song of the official catalogue (or of another source) an import in progress is for.
    fn asked_by(&self, target: &ImportTarget) -> Option<Importing> {
        let imports = &self.imports;
        let key = match target {
            ImportTarget::Click(pick) => {
                imports.on_the_way.iter().find(|(known, _)| known == pick).map(|(_, key)| key.clone())
            }
            ImportTarget::Prefetch(number) => {
                imports.prefetching.iter().find(|(known, _)| known == number).map(|(_, key)| key.clone())
            }
            ImportTarget::Start(play) => imports
                .starting
                .as_ref()
                .filter(|(current, _)| current == play)
                .map(|(_, item)| Importing::Source(item.source, item.id.clone())),
            ImportTarget::Queue | ImportTarget::Playlist(_) => imports
                .in_flight
                .as_ref()
                .filter(|(current, ..)| current == target)
                .map(|(_, source, id)| Importing::Source(*source, id.clone())),
        };
        key.filter(|key| matches!(key, Importing::Source(..)))
    }

    /// The song waited for has arrived: it starts, with all the tracks the item brought.
    fn clicked(&mut self, result: Result<Box<DiscoverImport>, AppError>) {
        let Some((pick, key)) = self.imports.clicking.take() else { return };
        let song = matches!(key, Importing::Source(..));
        // Whoever listens has chosen something else in the meantime: the last choice wins.
        if pick != self.imports.picks {
            return;
        }
        match result {
            Ok(imported) if !imported.tracks.is_empty() => {
                let tracks: Arc<[Track]> = Arc::from(imported.tracks);
                self.raise(ExternalEvent::Imported(Arc::clone(&tracks)));
                // The catalog has changed: Home and Library reload at the next visit.
                self.catalog.push(CatalogCmd::Changed);
                self.playback.push(PlaybackCmd::Play { tracks, start: 0 });
            }
            Ok(_) => self.raise(ExternalEvent::NothingToPlay),
            Err(err) if self.imports.link_pick == Some(pick) => {
                self.raise(ExternalEvent::PlayFailed(video_link_failure(err)));
            }
            Err(err) => self.raise(ExternalEvent::PlayFailed(if song { song_failure(err) } else { err })),
        }
    }

    /// The first track of "Riproduci" has arrived: it starts, and the line resumes with the rest of the queue.
    fn started(
        &mut self,
        play: u64,
        result: Result<Box<DiscoverImport>, AppError>,
        effects: &mut Vec<Effect>,
    ) {
        // A more recent choice has taken its place.
        if !matches!(&self.imports.starting, Some((current, _)) if *current == play) {
            return;
        }
        let Some((_, item)) = self.imports.starting.take() else { return };
        if rate_limited(&result) {
            // The first of the queue comes back: it starts when the line resumes, after the pause.
            self.imports.queue.push_front(item);
            self.imports.start_queue = true;
            self.pause(effects);
            return;
        }
        let track = match result {
            Ok(imported) => imported.tracks.into_iter().next(),
            Err(err) if self.imports.queue.is_empty() => {
                self.raise(ExternalEvent::PlayFailed(song_failure(err)));
                return;
            }
            Err(_) => None,
        };
        let Some(track) = track else {
            // Not available: the next one that arrives starts.
            self.imports.start_queue = true;
            if !self.imports.queue.is_empty() {
                self.raise(ExternalEvent::Skipped { title: item.title });
            }
            return;
        };
        self.link(Importing::Source(item.source, item.id), &track);
        self.raise(ExternalEvent::Imported(Arc::from(vec![track.clone()])));
        self.catalog.push(CatalogCmd::Changed);
        self.playback.push(PlaybackCmd::Play { tracks: Arc::from(vec![track]), start: 0 });
    }

    /// A track of the "Riproduci" queue has arrived: in the queue, or replacing it if the first was missing.
    fn imported_to_queue(&mut self, source: SourceKind, id: &str, track: Option<Track>) {
        let imports = &mut self.imports;
        // "Riproduci" pressed again in the meantime: the queue is another one.
        if !imports.queue.front().is_some_and(|item| item.source == source && item.id == id) {
            return;
        }
        imports.queue.pop_front();
        let Some(track) = track else {
            imports.refused += 1;
            if imports.start_queue && imports.refused >= REFUSED_AT_START {
                // Nothing of the list comes, and nothing plays: it is said once, and the server is left alone.
                imports.queue.clear();
                imports.start_queue = false;
                self.raise(ExternalEvent::PlayFailed(AppError::Api {
                    status: 422,
                    code: "not_found".to_owned(),
                    message: "Nessuna fonte ha questi brani adesso. Riprova tra qualche minuto.".to_owned(),
                }));
            }
            return;
        };
        imports.refused = 0;
        self.link(Importing::Source(source, id.to_owned()), &track);
        let start = std::mem::take(&mut self.imports.start_queue);
        self.raise(ExternalEvent::Imported(Arc::from(vec![track.clone()])));
        if start {
            self.catalog.push(CatalogCmd::Changed);
            self.playback.push(PlaybackCmd::Play { tracks: Arc::from(vec![track]), start: 0 });
        } else {
            self.playback.push(PlaybackCmd::Enqueue(Box::new(track)));
        }
    }

    /// Redoes the part of the view that concerns the imports, if it has changed.
    fn publish_imports(&mut self) {
        let imports = &self.imports;
        let next = ImportsView {
            queued: imports.queue.len(),
            play: imports.clicking.as_ref().map(|(_, key)| key.clone()),
            start: imports.starting.as_ref().map(|(_, item)| Importing::Source(item.source, item.id.clone())),
            step: imports.in_flight.as_ref().map(|(_, source, id)| Importing::Source(*source, id.clone())),
            paused: imports.paused,
        };
        if self.view.imports != next {
            self.view_mut().imports = next;
        }
    }

    // ---------- Artists' sheets ----------

    /// Puts the sheet at the end of the use list; returns the sheets that go out to make room.
    fn touch(&mut self, id: Uuid) -> Vec<Uuid> {
        self.recency.retain(|seen| *seen != id);
        self.recency.push_back(id);
        let mut evicted = Vec::new();
        while self.recency.len() > ARTIST_EXTRAS {
            evicted.extend(self.recency.pop_front());
        }
        evicted
    }

    /// Puts the sheet in the view and lets the oldest go out beyond the limit.
    fn put_artist(&mut self, id: Uuid, load: Load<ArtistExtras>) {
        let evicted = self.touch(id);
        let artists = Arc::make_mut(&mut self.view_mut().artists);
        artists.insert(id, load);
        for old in evicted {
            artists.remove(&old);
        }
    }

    /// The artist's "Altro di …" sheet, once per session: if it is already ready or on its way it does
    /// nothing (an error is retried at the next chance).
    fn ensure_artist(&mut self, id: Uuid, name: String, effects: &mut Vec<Effect>) {
        if matches!(self.view.artists.get(&id), Some(load) if !load.needs_load()) {
            self.touch(id);
            return;
        }
        self.put_artist(id, Load::Loading);
        Self::run(effects, Job::Artist { api: self.api(), id, name });
    }

    fn artist_arrived(&mut self, id: Uuid, result: Result<Box<MetaArtistPage>, AppError>) {
        let extras = result.map(|page| ArtistExtras {
            artist: page.artist,
            top: Arc::from(page.top),
            albums: Arc::from(page.albums),
        });
        // A followed artist without a photo takes the one from the official catalog.
        if let Ok(extras) = &extras
            && let Some(photo) = &extras.artist.image_url
        {
            self.library.push(LibraryCmd::SetFollowedCover {
                id,
                cover_url: Some(photo.clone()),
                only_if_missing: true,
            });
        }
        self.put_artist(id, Load::of(extras));
    }

    fn raise(&mut self, event: ExternalEvent) {
        self.events += 1;
        let raised = ExternalRaised { seq: self.events, event };
        let events = Arc::make_mut(&mut self.view_mut().events);
        events.push_back(raised);
        while events.len() > EVENTS {
            events.pop_front();
        }
    }

    // ---------- Replies ----------

    pub(crate) fn done(&mut self, done: Done, now: Instant, effects: &mut Vec<Effect>) {
        match done {
            Done::Playlist { ticket, source, result } => {
                if let Ok(page) = &result
                    && source == SourceKind::Spotify
                {
                    let read = page.items.iter().map(|item| (item.id.clone(), item.clone()));
                    self.spotify_items.extend(read);
                }
                // A reply for a superseded opening, or for another source, is ignored.
                if ticket != self.ticket {
                    return;
                }
                let Some(open) = self.view.open.as_ref().filter(|open| open.playlist.source == source) else {
                    return;
                };
                let items: Load<Arc<[SourceItem]>> = match result {
                    Ok(page) if page.id == open.playlist.id => Load::Ready(Arc::from(page.items)),
                    Ok(_) => return,
                    Err(err) => Load::Failed(err),
                };
                let waiting = self.play_on_open.filter(|(on, _)| *on == ticket).map(|(_, video)| video);
                if waiting.is_some() {
                    self.play_on_open = None;
                }
                match (&items, waiting) {
                    (Load::Ready(tracks), Some(video)) => {
                        let queue = tracks.iter().cloned().collect();
                        self.play_imported(queue, video, effects);
                    }
                    (Load::Failed(err), Some(_)) => self.raise(ExternalEvent::PlayFailed(err.clone())),
                    _ => {}
                }
                if let Some(open) = &mut self.view_mut().open {
                    open.items = items;
                }
            }
            Done::Imported { target, result } => {
                self.imported(target, result, now, effects);
                self.publish_imports();
            }
            Done::Artist { id, result } => self.artist_arrived(id, result),
            Done::Link { ticket, url, save_as, result } => self.link_arrived(ticket, url, save_as, result),
        }
    }
}

impl Job {
    pub(crate) async fn run(self) -> Done {
        match self {
            Self::Playlist { api, ticket, source, id } => {
                let result = match api {
                    Ok(api) => api.source_playlist(source, &id).await.map(Box::new),
                    Err(err) => Err(err),
                };
                Done::Playlist { ticket, source, result }
            }
            Self::Import { api, target, key, video } => {
                let result = match (api, &key) {
                    (Ok(api), Importing::Archive(identifier)) => api.import_item(identifier).await,
                    (Ok(api), Importing::Source(source, id)) => api.import_source(*source, id, video).await,
                    (Err(err), _) => Err(err),
                };
                Done::Imported { target, result: result.map(Box::new) }
            }
            Self::Artist { api, id, name } => {
                let result = match api {
                    Ok(api) => api.meta_artist_named(&name).await.map(Box::new),
                    Err(err) => Err(err),
                };
                Done::Artist { id, result }
            }
            Self::Link { api, ticket, url, save_as } => {
                let result = match api {
                    Ok(api) => api.import_playlist_link(&url).await.map(Box::new),
                    Err(err) => Err(err),
                };
                Done::Link { ticket, url, save_as, result }
            }
            Self::SpotifySet { client, ticket, id, fresh } => {
                let source = SourceKind::Spotify;
                let result = client.set(&id, fresh).await.map(|items| {
                    let (title, owner) = (String::new(), String::new());
                    Box::new(SourcePlaylistPage { source, id, title, owner, items })
                });
                Done::Playlist { ticket, source, result }
            }
            Self::Match { api, target, item, matches, video } => {
                let result = match api {
                    Ok(api) => import_matched(&api, &matches, &item, video).await,
                    Err(err) => Err(err),
                };
                Done::Imported { target, result: result.map(Box::new) }
            }
        }
    }

    /// If the job is lost, the outcome is a network error: the domain does not keep waiting (a
    /// playlist does not stay "in caricamento" forever, and the import line goes on).
    pub(crate) fn lost(&self) -> Done {
        match self {
            Self::Playlist { ticket, source, .. } => {
                Done::Playlist { ticket: *ticket, source: *source, result: lost() }
            }
            Self::Import { target, .. } => Done::Imported { target: *target, result: lost() },
            Self::Artist { id, .. } => Done::Artist { id: *id, result: lost() },
            Self::Link { ticket, url, save_as, .. } => {
                Done::Link { ticket: *ticket, url: url.clone(), save_as: *save_as, result: lost() }
            }
            Self::SpotifySet { ticket, .. } => {
                Done::Playlist { ticket: *ticket, source: SourceKind::Spotify, result: lost() }
            }
            Self::Match { target, .. } => Done::Imported { target: *target, result: lost() },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::fixtures::track;
    use crate::command::Command;
    use crate::config::{Config, Playlist};
    use crate::snapshot::Snapshot;
    use crate::state::catalog::CatalogView;
    use crate::state::{CoreState, Input};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn item(id: &str) -> SourceItem {
        SourceItem {
            source: SourceKind::Deezer,
            id: id.into(),
            title: format!("Brano {id}"),
            artist: "Artista".into(),
            duration_ms: Some(180_000),
            cover_url: None,
        }
    }

    fn evening() -> SourcePlaylist {
        SourcePlaylist {
            source: SourceKind::Deezer,
            id: "playlist/1".into(),
            title: "Sera".into(),
            owner: "Psytify".into(),
            cover_url: None,
            kind: "playlist".into(),
            released_on: None,
        }
    }

    fn page(playlist: &SourcePlaylist, items: Vec<SourceItem>) -> Result<Box<SourcePlaylistPage>, AppError> {
        Ok(Box::new(SourcePlaylistPage {
            source: playlist.source,
            id: playlist.id.clone(),
            title: playlist.title.clone(),
            owner: playlist.owner.clone(),
            items,
        }))
    }

    fn imported(tracks: Vec<Track>) -> Result<Box<DiscoverImport>, AppError> {
        Ok(Box::new(DiscoverImport { album: None, tracks }))
    }

    fn one(n: u128) -> Result<Box<DiscoverImport>, AppError> {
        imported(vec![track(n)])
    }

    fn missing() -> Result<Box<DiscoverImport>, AppError> {
        Err(AppError::Api { status: 404, code: "not_found".into(), message: "Non trovato".into() })
    }

    fn limited() -> Result<Box<DiscoverImport>, AppError> {
        Err(AppError::Api { status: 429, code: "rate_limited".into(), message: "Troppe richieste".into() })
    }

    /// The state of the whole core with a fake clock that is moved by hand: the domain runs with the
    /// others, as in the real core, because the next step of a playlist depends on the library.
    struct Rig {
        state: CoreState,
        now: Instant,
    }

    impl Rig {
        fn new() -> Self {
            Self { state: CoreState::default(), now: Instant::now() }
        }

        fn with(config: Config) -> Self {
            Self { state: CoreState::new(config, None, 1), now: Instant::now() }
        }

        fn input(&mut self, input: Input) -> Vec<Effect> {
            self.state.apply(input, self.now)
        }

        fn cmd(&mut self, command: ExternalCmd) -> Vec<Effect> {
            self.input(Input::Command(Command::External(command)))
        }

        fn library(&mut self, command: LibraryCmd) -> Vec<Effect> {
            self.input(Input::Command(Command::library(command)))
        }

        fn done(&mut self, done: Done) -> Vec<Effect> {
            self.input(Input::Done(effect::Done::External(done)))
        }

        /// An import finished; `target` is that of the job asked for.
        fn imported(
            &mut self,
            target: ImportTarget,
            result: Result<Box<DiscoverImport>, AppError>,
        ) -> Vec<Effect> {
            self.done(Done::Imported { target, result })
        }

        fn fire(&mut self) -> Vec<Effect> {
            self.input(Input::Timer(TimerKey::External(Timer::Resume)))
        }

        fn wait(&mut self, by: Duration) {
            self.now += by;
        }

        fn view(&self) -> Arc<ExternalView> {
            Arc::clone(&self.state.external.view)
        }

        /// The events, from the oldest.
        fn events(&self) -> Vec<ExternalEvent> {
            self.view().events.iter().map(|raised| raised.event.clone()).collect()
        }

        /// The tracks in the listening queue, in order.
        fn queue(&self) -> Vec<Uuid> {
            self.state.playback.view.queue.tracks_in_order().into_iter().map(|t| t.id).collect()
        }

        /// Whoever listens starts these tracks (the queue is theirs).
        fn play(&mut self, tracks: Vec<Track>) {
            self.input(Input::Command(Command::Playback(PlaybackCmd::Play {
                tracks: tracks.into(),
                start: 0,
            })));
        }

        fn playlist(&self, id: Uuid) -> Option<Playlist> {
            self.state.library.view.playlists.iter().find(|p| p.id == id).cloned()
        }

        /// Opens the playlist "Sera" with these tracks.
        fn open(&mut self, items: Vec<SourceItem>) {
            let playlist = evening();
            self.cmd(ExternalCmd::OpenPlaylist(playlist.clone()));
            let ticket = self.state.external.ticket;
            self.done(Done::Playlist { ticket, source: playlist.source, result: page(&playlist, items) });
        }

        /// Opens and saves the playlist "Sera": returns the playlist and the save's effects.
        fn save(&mut self, items: Vec<SourceItem>) -> (Uuid, Vec<Effect>) {
            self.open(items);
            let playlist = id(100);
            let effects = self.cmd(ExternalCmd::SavePlaylist { id: playlist });
            (playlist, effects)
        }
    }

    fn jobs(effects: &[Effect]) -> Vec<&Job> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Run(effect::Job::External(job)) => Some(job),
                _ => None,
            })
            .collect()
    }

    /// The imports asked for: where they go, what, with the music video or not.
    fn imports(effects: &[Effect]) -> Vec<(ImportTarget, Importing, bool)> {
        jobs(effects)
            .into_iter()
            .filter_map(|job| match job {
                Job::Import { target, key, video, .. } => Some((*target, key.clone(), *video)),
                _ => None,
            })
            .collect()
    }

    fn deezer(id: &str) -> Importing {
        Importing::Source(SourceKind::Deezer, id.into())
    }

    fn timers(effects: &[Effect]) -> Vec<Duration> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Timer { key: TimerKey::External(Timer::Resume), after } => Some(*after),
                _ => None,
            })
            .collect()
    }

    // ---------- Imports of a saved playlist ----------

    /// `imports_run_one_at_a_time`, and the correction of BACKLOG 8: the final notice agrees in number.
    #[test]
    fn imports_run_one_at_a_time() {
        let mut rig = Rig::new();
        let (playlist, effects) = rig.save(vec![item("a"), item("b"), item("c")]);
        let target = ImportTarget::Playlist(playlist);
        assert_eq!(imports(&effects), [(target, deezer("a"), false)]);
        assert_eq!(
            rig.events().last().and_then(ExternalEvent::message),
            Some("«Sera» è nella libreria: i 3 brani arrivano uno alla volta.".into())
        );
        assert!(rig.view().importing(SourceKind::Deezer, "a"));
        assert!(!rig.view().opening(SourceKind::Deezer, "a"), "nobody pressed it");
        assert_eq!(rig.playlist(playlist).map(|p| p.pending.len()), Some(3));

        // Another entry, whichever, does not start a second request.
        assert!(imports(&rig.library(LibraryCmd::MarkNewsSeen)).is_empty(), "una richiesta alla volta");

        assert_eq!(imports(&rig.imported(target, one(1))), [(target, deezer("b"), false)]);
        assert!(
            rig.view().importing(SourceKind::Deezer, "b") && !rig.view().importing(SourceKind::Deezer, "a")
        );
        assert_eq!(
            imports(&rig.imported(target, missing())),
            [(target, deezer("c"), false)],
            "un brano non trovato non ferma gli altri"
        );
        assert!(imports(&rig.imported(target, one(3))).is_empty());
        assert_eq!(rig.view().imports, ImportsView::default());

        let saved = rig.playlist(playlist).expect("la playlist c'è ancora");
        assert_eq!(saved.tracks.iter().map(|t| t.id).collect::<Vec<_>>(), [id(1), id(3)]);
        assert!(saved.pending.is_empty());
        let ready = ExternalEvent::PlaylistReady { name: "Sera".into(), count: 2, failed: 1, unmatched: 0 };
        assert!(rig.events().contains(&ready), "{:?}", rig.events());
        assert_eq!(ready.message(), Some("«Sera» è pronta: 2 brani, 1 non disponibile.".into()));
    }

    /// Step 4.2 made it wait for the published view; now the playlist changes in the same round
    /// in which the track arrives, and the next starts without any frontend rereading anything: never twice
    /// the same track, never one skipped.
    #[test]
    fn the_next_import_follows_in_the_same_turn_and_never_repeats() {
        let mut rig = Rig::new();
        let (playlist, _) = rig.save(vec![item("a"), item("b")]);
        let target = ImportTarget::Playlist(playlist);
        let effects = rig.imported(target, one(1));
        assert_eq!(imports(&effects), [(target, deezer("b"), false)], "b, e solo b");
        let waiting = rig.playlist(playlist).expect("la playlist c'è");
        assert_eq!(waiting.pending.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["b"]);
        assert_eq!(waiting.tracks.iter().map(|t| t.id).collect::<Vec<_>>(), [id(1)]);
    }

    #[test]
    fn a_rate_limit_pauses_then_resumes() {
        let mut rig = Rig::new();
        let (playlist, _) = rig.save(vec![item("a"), item("b")]);
        let target = ImportTarget::Playlist(playlist);

        let effects = rig.imported(target, limited());
        assert!(imports(&effects).is_empty());
        assert_eq!(timers(&effects), [RATE_LIMIT_PAUSE], "venti secondi, con un timer del core");
        assert!(rig.view().imports.paused && rig.view().imports.step.is_none());
        assert!(imports(&rig.library(LibraryCmd::MarkNewsSeen)).is_empty(), "in pausa non parte nulla");
        assert_eq!(rig.playlist(playlist).map(|p| p.pending.len()), Some(2), "il brano resta da importare");

        // After twenty seconds it resumes, from the same track.
        rig.wait(RATE_LIMIT_PAUSE);
        let effects = rig.fire();
        assert_eq!(imports(&effects), [(target, deezer("a"), false)]);
        assert!(!rig.view().imports.paused);
    }

    /// The playlist vanished while a track was being imported: its arrival does nothing and the line passes
    /// to the other playlists.
    #[test]
    fn a_playlist_deleted_while_importing_is_skipped() {
        let mut rig = Rig::new();
        let (first, _) = rig.save(vec![item("a")]);
        rig.cmd(ExternalCmd::SavePlaylist { id: id(101) });
        assert!(imports(&rig.library(LibraryCmd::DeletePlaylist(first))).is_empty(), "a è ancora in corso");
        let effects = rig.imported(ImportTarget::Playlist(first), one(1));
        assert_eq!(imports(&effects), [(ImportTarget::Playlist(id(101)), deezer("a"), false)]);
        assert!(rig.playlist(first).is_none());
        assert!(
            !rig.events().iter().any(|e| matches!(e, ExternalEvent::PlaylistReady { .. })),
            "la playlist sparita non è «pronta»"
        );
    }

    /// At startup the playlists with tracks still to be imported resume from where they were.
    #[test]
    fn the_first_turn_resumes_a_saved_playlist_where_it_stopped() {
        let mut playlist = Playlist::new("Sera", Vec::new());
        playlist.pending = vec![item("b"), item("c")];
        let mut config = Config::default();
        config.core.playlists = vec![playlist.clone()].into();
        let mut rig = Rig::with(config);
        let effects = rig.input(Input::Start);
        assert_eq!(imports(&effects), [(ImportTarget::Playlist(playlist.id), deezer("b"), false)]);
    }

    // ---------- Listening to a playlist ----------

    #[test]
    fn listening_imports_the_first_track_at_once_and_queues_the_rest_one_by_one() {
        let mut rig = Rig::new();
        rig.open(vec![item("a"), item("b"), item("c")]);
        let effects = rig.cmd(ExternalCmd::PlayPlaylist { start: 0, video: true });
        let start = ImportTarget::Start(1);
        assert_eq!(imports(&effects), [(start, deezer("a"), true)], "il primo parte da solo");
        assert_eq!(rig.view().imports.queued, 2);
        assert!(rig.view().importing(SourceKind::Deezer, "a"));
        let home = rig.state.catalog.home_epoch();

        // The first arrives: it plays, the catalog has changed, and the line resumes with the music video.
        let effects = rig.imported(start, one(1));
        assert_eq!(rig.queue(), [id(1)]);
        assert_eq!(rig.state.catalog.home_epoch(), home + 1);
        assert_eq!(imports(&effects), [(ImportTarget::Queue, deezer("b"), true)]);
        // The others queue up, in order, one at a time.
        let effects = rig.imported(ImportTarget::Queue, one(2));
        assert_eq!(rig.queue(), [id(1), id(2)]);
        assert_eq!(imports(&effects), [(ImportTarget::Queue, deezer("c"), true)]);
        assert!(imports(&rig.imported(ImportTarget::Queue, one(3))).is_empty());
        assert_eq!(rig.queue(), [id(1), id(2), id(3)]);
        assert_eq!(rig.view().imports, ImportsView::default());
        let covers =
            rig.view().events.iter().filter(|r| matches!(r.event, ExternalEvent::Imported(_))).count();
        assert_eq!(covers, 3, "ogni brano importato dice che la sua copertina può servire");
    }

    #[test]
    fn listening_from_the_middle_skips_what_comes_before() {
        let mut rig = Rig::new();
        rig.open(vec![item("a"), item("b"), item("c")]);
        let effects = rig.cmd(ExternalCmd::PlayPlaylist { start: 1, video: false });
        assert_eq!(imports(&effects), [(ImportTarget::Start(1), deezer("b"), false)]);
        assert_eq!(rig.view().imports.queued, 1);
    }

    /// If the first is not available, the first one that arrives after it starts.
    #[test]
    fn an_unavailable_first_track_hands_the_start_to_the_next_one() {
        let mut rig = Rig::new();
        rig.open(vec![item("a"), item("b"), item("c")]);
        rig.cmd(ExternalCmd::PlayPlaylist { start: 0, video: false });
        let effects = rig.imported(ImportTarget::Start(1), missing());
        assert!(rig.queue().is_empty(), "niente suona ancora");
        assert_eq!(imports(&effects), [(ImportTarget::Queue, deezer("b"), false)]);
        let effects = rig.imported(ImportTarget::Queue, one(2));
        assert_eq!(rig.queue(), [id(2)], "b prende il posto del primo");
        assert_eq!(imports(&effects), [(ImportTarget::Queue, deezer("c"), false)]);
        rig.imported(ImportTarget::Queue, one(3));
        assert_eq!(rig.queue(), [id(2), id(3)], "c si accoda a b");
    }

    #[test]
    fn a_long_list_comes_a_few_songs_ahead_of_the_one_that_plays() {
        let mut rig = Rig::new();
        rig.open(('a'..='j').map(|c| item(&c.to_string())).collect());
        rig.cmd(ExternalCmd::PlayPlaylist { start: 0, video: false });
        let mut effects = rig.imported(ImportTarget::Start(1), one(1));
        for n in 2..=5 {
            assert_eq!(imports(&effects).len(), 1, "{n}");
            effects = rig.imported(ImportTarget::Queue, one(n));
        }
        assert!(imports(&effects).is_empty(), "four are ready: the server is left alone");
        assert_eq!((rig.queue().len(), rig.view().queued()), (5, 5));
        // One has been listened to: one more is asked for.
        let effects = rig.input(Input::Command(Command::Playback(PlaybackCmd::Next)));
        assert_eq!(imports(&effects), [(ImportTarget::Queue, deezer("f"), false)]);
    }

    #[test]
    fn songs_no_source_has_are_not_asked_for_one_after_the_other() {
        let mut rig = Rig::new();
        rig.open(('a'..='j').map(|c| item(&c.to_string())).collect());
        rig.cmd(ExternalCmd::PlayPlaylist { start: 0, video: false });
        rig.imported(ImportTarget::Start(1), one(1));
        rig.imported(ImportTarget::Queue, one(2));
        rig.imported(ImportTarget::Queue, missing());
        rig.imported(ImportTarget::Queue, missing());
        let effects = rig.imported(ImportTarget::Queue, missing());
        assert!(imports(&effects).is_empty(), "there is one to go on with");
        // The next one starts and nothing follows it: the search goes on.
        let effects = rig.input(Input::Command(Command::Playback(PlaybackCmd::Next)));
        assert_eq!(imports(&effects), [(ImportTarget::Queue, deezer("f"), false)]);
    }

    #[test]
    fn a_list_no_source_has_is_given_up_and_said_once() {
        let mut rig = Rig::new();
        rig.open(('a'..='z').map(|c| item(&c.to_string())).collect());
        rig.cmd(ExternalCmd::PlayPlaylist { start: 0, video: false });
        rig.imported(ImportTarget::Start(1), missing());
        for _ in 1..REFUSED_AT_START {
            assert_eq!(imports(&rig.imported(ImportTarget::Queue, missing())).len(), 1);
        }
        assert!(imports(&rig.imported(ImportTarget::Queue, missing())).is_empty());
        assert_eq!(rig.view().queued(), 0);
        let said = rig.events().last().and_then(ExternalEvent::message);
        assert_eq!(said, Some("Nessuna fonte ha questi brani adesso. Riprova tra qualche minuto.".into()));
    }

    #[test]
    fn a_rate_limited_first_track_waits_and_still_starts_the_queue() {
        let mut rig = Rig::new();
        rig.open(vec![item("a"), item("b")]);
        rig.cmd(ExternalCmd::PlayPlaylist { start: 0, video: false });
        let effects = rig.imported(ImportTarget::Start(1), limited());
        assert!(imports(&effects).is_empty());
        assert_eq!(timers(&effects), [RATE_LIMIT_PAUSE]);
        assert_eq!(rig.view().imports.queued, 2, "il primo è tornato in testa");
        rig.wait(RATE_LIMIT_PAUSE);
        assert_eq!(imports(&rig.fire()), [(ImportTarget::Queue, deezer("a"), false)]);
        rig.imported(ImportTarget::Queue, one(1));
        assert_eq!(rig.queue(), [id(1)], "il primo, arrivato dopo la pausa, suona");
    }

    /// A more recent "Riproduci" takes the previous one's place: the late reply does not play.
    #[test]
    fn the_last_pick_wins_over_a_late_answer() {
        let mut rig = Rig::new();
        rig.open(vec![item("a"), item("b")]);
        rig.cmd(ExternalCmd::PlayPlaylist { start: 0, video: false });
        let effects = rig.cmd(ExternalCmd::PlayPlaylist { start: 1, video: false });
        assert_eq!(imports(&effects), [(ImportTarget::Start(2), deezer("b"), false)]);
        rig.imported(ImportTarget::Start(1), one(1));
        assert!(rig.queue().is_empty(), "la scelta superata non suona");
        rig.imported(ImportTarget::Start(2), one(2));
        assert_eq!(rig.queue(), [id(2)]);
    }

    #[test]
    fn the_top_tracks_of_an_artist_play_like_a_playlist() {
        let mut rig = Rig::new();
        assert!(
            imports(&rig.cmd(ExternalCmd::PlayArtistTop { artist: id(5), start: 0, video: false }))
                .is_empty()
        );
        let top = vec![item("t1"), item("t2")];
        rig.state.external.view_mut().artists = Arc::new(HashMap::from([(
            id(5),
            Load::Ready(ArtistExtras {
                artist: MetaArtist { id: 9, name: "Marea".into(), image_url: None, fans: 1 },
                top: Arc::from(top),
                albums: Arc::default(),
            }),
        )]));
        let effects = rig.cmd(ExternalCmd::PlayArtistTop { artist: id(5), start: 1, video: false });
        assert_eq!(imports(&effects), [(ImportTarget::Start(1), deezer("t2"), false)]);
    }

    /// A new release of the Home from the backend's list (an official album): «Riproduci» opens it and plays
    /// it from its first track as soon as its tracks arrive, through the same resolve flow as an official
    /// album of the search; an album that does not open is a notice.
    #[test]
    fn a_release_from_the_list_opens_and_plays_as_soon_as_its_tracks_arrive() {
        let mut rig = Rig::new();
        let release = SourcePlaylist {
            source: SourceKind::Deezer,
            id: "album/1158800201".into(),
            title: "Rien à prouver".into(),
            owner: "Jul".into(),
            cover_url: None,
            kind: "album".into(),
            released_on: Some("2026-12-04".into()),
        };
        let effects = rig.cmd(ExternalCmd::PlayRelease { playlist: release.clone(), video: false });
        assert!(matches!(jobs(&effects).as_slice(), [Job::Playlist { id, .. }] if id == "album/1158800201"));
        assert!(imports(&effects).is_empty(), "nothing to play before the tracks");
        let ticket = rig.state.external.ticket;
        let effects = rig.done(Done::Playlist {
            ticket,
            source: release.source,
            result: page(&release, vec![item("a1"), item("a2")]),
        });
        assert_eq!(imports(&effects), [(ImportTarget::Start(1), deezer("a1"), false)]);
        // Open and ready: it plays at once, and once only.
        let effects = rig.cmd(ExternalCmd::PlayRelease { playlist: release.clone(), video: false });
        assert_eq!(imports(&effects), [(ImportTarget::Start(2), deezer("a1"), false)]);

        let mut rig = Rig::new();
        rig.cmd(ExternalCmd::PlayRelease { playlist: release.clone(), video: false });
        let ticket = rig.state.external.ticket;
        rig.done(Done::Playlist { ticket, source: release.source, result: Err(AppError::Network) });
        assert!(rig.events().contains(&ExternalEvent::PlayFailed(AppError::Network)));
    }

    // ---------- Playing a search result ----------

    #[test]
    fn a_pressed_result_is_imported_and_played_with_all_its_tracks() {
        let mut rig = Rig::new();
        let effects =
            rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: true });
        let click = ImportTarget::Click(1);
        assert_eq!(imports(&effects), [(click, deezer("7"), true)]);
        assert!(rig.view().importing(SourceKind::Deezer, "7"));
        // The same press again asks nothing more.
        let effects =
            rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: true });
        assert!(imports(&effects).is_empty());
        let home = rig.state.catalog.home_epoch();

        rig.imported(click, imported(vec![track(1), track(2)]));
        assert_eq!(rig.queue(), [id(1), id(2)], "suona tutto ciò che l'item ha portato");
        assert_eq!(rig.state.playback.view.queue.current().map(|t| t.id), Some(id(1)));
        assert_eq!(rig.state.catalog.home_epoch(), home + 1, "il catalogo è cambiato");
        assert!(matches!(rig.events().last(), Some(ExternalEvent::Imported(tracks)) if tracks.len() == 2));
        assert_eq!(rig.view().imports, ImportsView::default());
    }

    #[test]
    fn the_last_press_wins_and_the_earlier_song_is_kept() {
        let mut rig = Rig::new();
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        let effects =
            rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "8".into(), video: false });
        assert_eq!(imports(&effects), [(ImportTarget::Click(2), deezer("8"), false)]);
        assert!(rig.view().opening(SourceKind::Deezer, "8"));
        assert!(!rig.view().opening(SourceKind::Deezer, "7"));

        // The first reply comes late: its song is linked and does not play.
        rig.imported(ImportTarget::Click(1), imported(vec![track(1)]));
        assert!(rig.queue().is_empty());
        assert!(rig.view().opening(SourceKind::Deezer, "8"));
        rig.imported(ImportTarget::Click(2), imported(vec![track(2)]));
        assert_eq!(rig.queue(), [id(2)]);

        // Pressing the first now plays it at once, without asking again.
        let effects =
            rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        assert!(imports(&effects).is_empty());
        assert_eq!(rig.queue(), [id(1)]);
    }

    #[test]
    fn a_song_pressed_again_while_it_is_on_its_way_is_not_asked_twice() {
        let mut rig = Rig::new();
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "8".into(), video: false });
        let effects =
            rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        assert!(imports(&effects).is_empty());
        rig.imported(ImportTarget::Click(1), imported(vec![track(1)]));
        assert_eq!(rig.queue(), [id(1)], "the first request answers the latest press");
        rig.imported(ImportTarget::Click(2), imported(vec![track(2)]));
        assert_eq!(rig.queue(), [id(1)]);
    }

    #[test]
    fn a_replaced_press_that_finds_nothing_marks_its_row_without_a_notice() {
        let mut rig = Rig::new();
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "8".into(), video: false });
        rig.imported(ImportTarget::Click(1), refused());
        assert!(rig.view().is_missing(SourceKind::Deezer, "7"));
        assert!(rig.events().is_empty());
        assert!(rig.view().opening(SourceKind::Deezer, "8"));
    }

    /// What the server answers when no source has a song.
    fn refused() -> Result<Box<DiscoverImport>, AppError> {
        Err(AppError::Api { status: 422, code: "validation_failed".into(), message: "licence".into() })
    }

    /// A song that no source has says so on its row, however it was asked for, until it is found.
    #[test]
    fn a_song_that_is_not_to_be_found_is_remembered_until_it_comes() {
        let mut rig = Rig::new();
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        rig.imported(ImportTarget::Click(1), refused());
        assert!(rig.view().is_missing(SourceKind::Deezer, "7"));
        assert!(!rig.view().is_missing(SourceKind::Deezer, "8"));
        let said = rig.events().last().and_then(ExternalEvent::message).unwrap_or_default();
        assert!(said.contains("Nessuna fonte"), "about the song, not about its licence: {said}");
        // Asked again, it comes.
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        rig.imported(ImportTarget::Click(2), one(70));
        assert!(!rig.view().is_missing(SourceKind::Deezer, "7"));
        // A server that does not answer is no news about the song.
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "9".into(), video: false });
        rig.imported(ImportTarget::Click(3), Err(AppError::Network));
        assert!(!rig.view().is_missing(SourceKind::Deezer, "9"));

        let mut remembered = Missing::default();
        let t0 = Instant::now();
        remembered.put(deezer("1"), t0);
        assert!(remembered.has(&deezer("1"), t0 + MISSING_FOR / 2));
        assert!(!remembered.has(&deezer("1"), t0 + MISSING_FOR), "it is about now");
        for n in 0..=MISSING {
            remembered.put(deezer(&n.to_string()), t0);
        }
        assert_eq!(remembered.0.len(), MISSING);
    }

    /// In a list the next song starts, and the listener knows why; a list with nothing else says it could not play.
    #[test]
    fn a_pressed_song_that_is_missing_gives_way_to_the_next_with_a_word() {
        let mut rig = Rig::new();
        let items: Arc<[SourceItem]> = Arc::from(vec![item("a"), item("b")]);
        rig.cmd(ExternalCmd::PlayItems { items: Arc::clone(&items), start: 0 });
        rig.imported(ImportTarget::Start(1), refused());
        let title = items[0].title.clone();
        assert_eq!(rig.events().last(), Some(&ExternalEvent::Skipped { title }));
        assert!(rig.view().is_missing(SourceKind::Deezer, "a"));
        rig.imported(ImportTarget::Queue, one(2));
        assert_eq!(rig.queue(), [id(2)]);

        rig.cmd(ExternalCmd::PlayItems { items: Arc::from(vec![item("c")]), start: 0 });
        rig.imported(ImportTarget::Start(2), refused());
        assert!(matches!(rig.events().last(), Some(ExternalEvent::PlayFailed(_))));
    }

    /// A row of the catalogue finds the server track it became, whichever way it was imported.
    #[test]
    fn every_import_remembers_the_server_track_it_became() {
        let mut rig = Rig::new();
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        rig.imported(ImportTarget::Click(1), one(70));
        assert_eq!(rig.view().links.track(&deezer("7")).map(|t| t.id), Some(id(70)));

        rig.open(vec![item("a"), item("b")]);
        rig.cmd(ExternalCmd::PlayPlaylist { start: 0, video: false });
        rig.imported(ImportTarget::Start(2), one(1));
        rig.imported(ImportTarget::Queue, missing());
        assert_eq!(rig.view().links.track(&deezer("a")).map(|t| t.id), Some(id(1)));
        assert_eq!(rig.view().links.track(&deezer("b")), None, "not available: no link");

        rig.cmd(ExternalCmd::PlayArchive { identifier: "marea".into() });
        rig.imported(ImportTarget::Click(3), one(9));
        assert_eq!(rig.view().links.track(&Importing::Archive("marea".into())).map(|t| t.id), Some(id(9)));

        let mut links = ImportLinks::default();
        for n in 0..=LINKS {
            links.put(deezer(&n.to_string()), &track(n as u128));
        }
        assert_eq!(links.track(&deezer("0")), None, "the oldest goes past the limit");
        assert!(links.track(&deezer(&LINKS.to_string())).is_some());
    }

    #[test]
    fn an_archive_item_is_imported_by_identifier() {
        let mut rig = Rig::new();
        let effects = rig.cmd(ExternalCmd::PlayArchive { identifier: "marea-live".into() });
        assert_eq!(
            imports(&effects),
            [(ImportTarget::Click(1), Importing::Archive("marea-live".into()), false)]
        );
        assert!(rig.view().importing_archive("marea-live") && !rig.view().importing_archive("altro"));
        assert!(!rig.view().importing(SourceKind::Deezer, "marea-live"), "un item di Archive non è un brano");
    }

    #[test]
    fn a_prefetched_result_plays_at_once_when_pressed() {
        let mut rig = Rig::new();
        let effects = rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "7".into() });
        assert_eq!(imports(&effects), [(ImportTarget::Prefetch(1), deezer("7"), false)]);
        // The same row again, or while it is on its way: no second request.
        assert!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "7".into() }))
                .is_empty()
        );
        rig.imported(ImportTarget::Prefetch(1), one(7));
        assert!(rig.queue().is_empty(), "a prefetch never plays on its own");
        assert_eq!(rig.view().links.track(&deezer("7")).map(|t| t.id), Some(id(7)));

        let effects =
            rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        assert!(imports(&effects).is_empty(), "already resolved: no request");
        assert_eq!(rig.queue(), [id(7)]);
        assert_eq!(rig.view().imports, ImportsView::default());
    }

    #[test]
    fn a_press_during_its_prefetch_waits_for_that_reply() {
        let mut rig = Rig::new();
        rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "7".into() });
        let effects =
            rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        assert!(imports(&effects).is_empty(), "the prefetch in flight serves the press");
        assert!(rig.view().opening(SourceKind::Deezer, "7"), "the row shows it is opening");
        rig.imported(ImportTarget::Prefetch(1), one(7));
        assert_eq!(rig.queue(), [id(7)]);
        assert_eq!(rig.view().imports, ImportsView::default());
    }

    #[test]
    fn prefetches_are_capped_and_a_failed_one_is_quiet() {
        let mut rig = Rig::new();
        rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "1".into() });
        rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "2".into() });
        let third = rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "3".into() });
        assert!(imports(&third).is_empty(), "at most PREFETCH_MAX at a time");
        rig.imported(ImportTarget::Prefetch(1), missing());
        assert!(rig.events().is_empty(), "a failed prefetch raises nothing");
        assert!(rig.view().links.track(&deezer("1")).is_none());
        let again = rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "3".into() });
        assert_eq!(imports(&again), [(ImportTarget::Prefetch(3), deezer("3"), false)]);
    }

    #[test]
    fn a_failed_or_empty_import_is_an_event_and_frees_the_next_press() {
        let mut rig = Rig::new();
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        rig.imported(ImportTarget::Click(1), missing());
        assert!(matches!(rig.events().last(), Some(ExternalEvent::PlayFailed(AppError::Api { .. }))));
        assert!(rig.queue().is_empty());
        assert_eq!(rig.view().imports, ImportsView::default());

        rig.cmd(ExternalCmd::PlayArchive { identifier: "vuoto".into() });
        rig.imported(ImportTarget::Click(2), imported(Vec::new()));
        let last = rig.events().last().cloned();
        assert_eq!(last, Some(ExternalEvent::NothingToPlay));
        assert_eq!(
            last.and_then(|event| event.message()),
            Some("Questo contenuto non ha brani da ascoltare.".into())
        );
        assert!(rig.queue().is_empty());
        assert!(
            !imports(&rig.cmd(ExternalCmd::PlaySource {
                source: SourceKind::Deezer,
                id: "9".into(),
                video: false
            }))
            .is_empty(),
            "dopo la risposta si può premere di nuovo"
        );
    }

    #[test]
    fn a_pasted_video_link_imports_the_video_and_plays_it() {
        let mut rig = Rig::new();
        let effects =
            rig.cmd(ExternalCmd::PlayVideoLink { url: " https://youtu.be/oWfGOVWrueo?list=PLabc ".into() });
        let key = Importing::Source(SourceKind::YouTube, "oWfGOVWrueo".into());
        assert_eq!(imports(&effects), [(ImportTarget::Click(1), key, false)]);
        rig.imported(ImportTarget::Click(1), one(1));
        assert_eq!(rig.queue(), [id(1)]);
    }

    #[test]
    fn a_video_link_that_fails_says_why() {
        let mut rig = Rig::new();
        assert!(imports(&rig.cmd(ExternalCmd::PlayVideoLink { url: "numb linkin park".into() })).is_empty());
        assert_eq!(rig.events().last().and_then(|event| event.message()).as_deref(), Some("Link non valido"));
        let link = || ExternalCmd::PlayVideoLink { url: "https://youtu.be/oWfGOVWrueo".into() };
        rig.cmd(link());
        rig.imported(ImportTarget::Click(1), missing());
        assert_eq!(
            rig.events().last().and_then(|event| event.message()).as_deref(),
            Some("Video non disponibile")
        );
        // An old server has no route: a 404 with no code of the API.
        rig.cmd(link());
        rig.imported(
            ImportTarget::Click(2),
            Err(AppError::Api { status: 404, code: String::new(), message: "x".into() }),
        );
        assert_eq!(
            rig.events().last().and_then(|event| event.message()).as_deref(),
            Some("Il server non supporta ancora questo link")
        );
        // A search click is about a song.
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        rig.imported(ImportTarget::Click(3), missing());
        let said = rig.events().last().and_then(|event| event.message()).unwrap_or_default();
        assert!(said.starts_with("Nessuna fonte ha questo brano"), "{said}");
    }

    /// Whoever presses another while a track is being imported does not find it above: the last choice wins, and
    /// "Apro…" disappears anyway.
    #[test]
    fn a_pressed_result_loses_to_a_later_pick() {
        let mut rig = Rig::new();
        rig.open(vec![item("a")]);
        rig.cmd(ExternalCmd::PlaySource { source: SourceKind::Deezer, id: "7".into(), video: false });
        rig.cmd(ExternalCmd::PlayPlaylist { start: 0, video: false });
        rig.imported(ImportTarget::Click(1), one(7));
        assert!(rig.queue().is_empty(), "la risposta superata non suona");
        assert!(rig.view().imports.play.is_none());
        rig.imported(ImportTarget::Start(2), one(1));
        assert_eq!(rig.queue(), [id(1)]);
    }

    // ---------- Open playlist ----------

    #[test]
    fn opening_loads_once_and_late_answers_are_dropped() {
        let mut rig = Rig::new();
        let first = evening();
        let effects = rig.cmd(ExternalCmd::OpenPlaylist(first.clone()));
        let asked: Vec<_> = jobs(&effects)
            .into_iter()
            .map(|job| match job {
                Job::Playlist { ticket, source, id, .. } => (*ticket, *source, id.clone()),
                other => panic!("not a playlist job: {other:?}"),
            })
            .collect();
        assert_eq!(asked, [(1, SourceKind::Deezer, "playlist/1".to_owned())]);
        assert!(matches!(rig.view().open.as_ref().map(|o| &o.items), Some(Load::Loading)));
        assert!(jobs(&rig.cmd(ExternalCmd::OpenPlaylist(first.clone()))).is_empty(), "già in arrivo");

        // Another playlist takes the place: the first one's reply does not count.
        let second = SourcePlaylist { id: "album/2".into(), title: "Mattino".into(), ..evening() };
        rig.cmd(ExternalCmd::OpenPlaylist(second.clone()));
        rig.done(Done::Playlist {
            ticket: 1,
            source: SourceKind::Deezer,
            result: page(&first, vec![item("a")]),
        });
        assert!(matches!(rig.view().open.as_ref().map(|o| &o.items), Some(Load::Loading)));
        rig.done(Done::Playlist {
            ticket: 2,
            source: SourceKind::Deezer,
            result: page(&second, vec![item("x")]),
        });
        let open = rig.view().open.clone().expect("aperta");
        assert_eq!(open.playlist.title, "Mattino");
        assert_eq!(open.items.ready().map(|items| items.len()), Some(1));

        // Ready: reopening it does nothing.
        assert!(jobs(&rig.cmd(ExternalCmd::OpenPlaylist(second))).is_empty());
    }

    #[test]
    fn a_failed_playlist_retries_and_a_page_for_another_playlist_is_ignored() {
        let mut rig = Rig::new();
        let playlist = evening();
        rig.cmd(ExternalCmd::OpenPlaylist(playlist.clone()));
        let other = SourcePlaylist { id: "playlist/2".into(), ..evening() };
        rig.done(Done::Playlist { ticket: 1, source: SourceKind::Deezer, result: page(&other, Vec::new()) });
        assert!(matches!(rig.view().open.as_ref().map(|o| &o.items), Some(Load::Loading)), "id diverso");

        rig.done(Done::Playlist { ticket: 1, source: SourceKind::Deezer, result: Err(AppError::Timeout) });
        assert!(matches!(rig.view().open.as_ref().map(|o| &o.items), Some(Load::Failed(AppError::Timeout))));
        // "Riprova": loading again, with a new number; the old reply does not count.
        let effects = rig.cmd(ExternalCmd::RetryPlaylist);
        assert!(matches!(jobs(&effects).as_slice(), [Job::Playlist { ticket: 2, .. }]));
        rig.done(Done::Playlist { ticket: 1, source: SourceKind::Deezer, result: Err(AppError::Network) });
        assert!(matches!(rig.view().open.as_ref().map(|o| &o.items), Some(Load::Loading)));
        rig.done(Done::Playlist {
            ticket: 2,
            source: SourceKind::Deezer,
            result: page(&playlist, vec![item("a")]),
        });
        assert!(rig.view().open.as_ref().is_some_and(|o| o.items.ready().is_some()));
    }

    /// Saving: the playlist is born at once, with all the tracks "in arrivo", and a notice says so. Nothing
    /// is needed if there is no playlist ready, if it is empty or if the library is full.
    #[test]
    fn saving_creates_the_playlist_with_every_track_pending() {
        let mut rig = Rig::new();
        rig.cmd(ExternalCmd::SavePlaylist { id: id(100) });
        assert!(rig.playlist(id(100)).is_none() && rig.events().is_empty(), "nessuna playlist aperta");
        rig.open(Vec::new());
        rig.cmd(ExternalCmd::SavePlaylist { id: id(100) });
        assert!(rig.playlist(id(100)).is_none() && rig.events().is_empty(), "una playlist vuota");

        rig.open(vec![item("a"), item("b")]);
        rig.cmd(ExternalCmd::SavePlaylist { id: id(100) });
        let saved = rig.playlist(id(100)).expect("la playlist c'è");
        assert_eq!((saved.name.as_str(), saved.tracks.len(), saved.pending.len()), ("Sera", 0, 2));
        assert_eq!(rig.events(), [ExternalEvent::PlaylistSaved { name: "Sera".into(), count: 2 }]);
    }

    #[test]
    fn a_full_library_saves_nothing() {
        let mut config = Config::default();
        config.core.playlists = (0..MAX_PLAYLISTS)
            .map(|n| Playlist::new(&format!("Lista {n}"), Vec::new()))
            .collect::<Vec<_>>()
            .into();
        let mut rig = Rig::with(config);
        rig.open(vec![item("a")]);
        rig.cmd(ExternalCmd::SavePlaylist { id: id(100) });
        assert!(rig.playlist(id(100)).is_none());
        assert!(rig.events().is_empty(), "niente avviso per ciò che non è successo");
    }

    // ---------- "Altro di …" ----------

    fn extras_page(name: &str, image: Option<&str>) -> Result<Box<MetaArtistPage>, AppError> {
        Ok(Box::new(MetaArtistPage {
            artist: MetaArtist { id: 9, name: name.into(), image_url: image.map(str::to_owned), fans: 12 },
            top: vec![item("t1")],
            albums: vec![evening()],
        }))
    }

    fn artist_page(n: u128) -> Arc<ArtistPage> {
        Arc::new(ArtistPage {
            id: id(n),
            name: format!("Artista {n}"),
            image_url: None,
            albums: Vec::new(),
            tracks: vec![track(n)],
        })
    }

    /// Shows in the catalog the page of an artist, as the catalog domain would do.
    fn show(rig: &mut Rig, page: &Arc<ArtistPage>) {
        let view =
            CatalogView { artist: Some((page.id, Load::Ready(Arc::clone(page)))), ..CatalogView::default() };
        rig.state.catalog.view = Arc::new(view);
    }

    fn artist_jobs(effects: &[Effect]) -> Vec<(Uuid, String)> {
        jobs(effects)
            .into_iter()
            .filter_map(|job| match job {
                Job::Artist { id, name, .. } => Some((*id, name.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_opened_artist_page_asks_for_its_extras_once() {
        let mut rig = Rig::new();
        let page = artist_page(5);
        show(&mut rig, &page);
        let effects = rig.library(LibraryCmd::MarkNewsSeen);
        assert_eq!(artist_jobs(&effects), [(id(5), "Artista 5".to_owned())]);
        assert!(matches!(rig.view().artist(id(5)), Some(Load::Loading)));
        assert!(artist_jobs(&rig.library(LibraryCmd::MarkNewsSeen)).is_empty(), "già in arrivo");

        rig.done(Done::Artist { id: id(5), result: extras_page("Artista 5", None) });
        let extras = rig.view().artist(id(5)).and_then(|load| load.ready().cloned()).expect("pronta");
        assert_eq!((extras.top.len(), extras.albums.len()), (1, 1));
        // The same page, or a silent update of it: nothing new to ask for.
        show(&mut rig, &artist_page(5));
        assert!(artist_jobs(&rig.library(LibraryCmd::MarkNewsSeen)).is_empty());
    }

    #[test]
    fn a_failed_extras_page_is_asked_again_when_the_page_comes_back() {
        let mut rig = Rig::new();
        let page = artist_page(5);
        show(&mut rig, &page);
        rig.library(LibraryCmd::MarkNewsSeen);
        rig.done(Done::Artist { id: id(5), result: Err(AppError::Timeout) });
        assert!(matches!(rig.view().artist(id(5)), Some(Load::Failed(AppError::Timeout))));
        assert!(
            artist_jobs(&rig.library(LibraryCmd::MarkNewsSeen)).is_empty(),
            "stessa pagina, nessun ciclo"
        );

        // The user goes elsewhere and comes back: the page reappears, and it is retried.
        rig.state.catalog.view = Arc::new(CatalogView::default());
        rig.library(LibraryCmd::MarkNewsSeen);
        show(&mut rig, &page);
        assert_eq!(artist_jobs(&rig.library(LibraryCmd::MarkNewsSeen)), [(id(5), "Artista 5".to_owned())]);
    }

    #[test]
    fn the_extras_cache_forgets_the_least_used_artist() {
        let mut rig = Rig::new();
        let total = u128::try_from(ARTIST_EXTRAS).expect("small") + 6;
        for n in 1..=total {
            show(&mut rig, &artist_page(n));
            rig.library(LibraryCmd::MarkNewsSeen);
            rig.done(Done::Artist { id: id(n), result: extras_page("x", None) });
        }
        let view = rig.view();
        assert_eq!(view.artists.len(), ARTIST_EXTRAS, "una capienza sola");
        assert!(view.artist(id(1)).is_none() && view.artist(id(6)).is_none(), "escono le più vecchie");
        assert!(view.artist(id(7)).is_some() && view.artist(id(total)).is_some());
    }

    /// The artist's sheet gives the photo to whoever follows them and has none: once, and only if it is missing.
    #[test]
    fn the_official_photo_goes_to_a_followed_artist_without_one() {
        use crate::config::taste::FollowedArtist;
        let mut rig = Rig::new();
        let followed = |n: u128, cover: Option<&str>| FollowedArtist {
            id: id(n),
            name: format!("Artista {n}"),
            cover_url: cover.map(str::to_owned),
        };
        rig.library(LibraryCmd::ToggleFollow(followed(5, None)));
        rig.library(LibraryCmd::ToggleFollow(followed(6, Some("mia.png"))));
        let cover = |rig: &Rig, n: u128| {
            rig.state.library.view.followed.iter().find(|f| f.id == id(n)).and_then(|f| f.cover_url.clone())
        };
        show(&mut rig, &artist_page(5));
        rig.library(LibraryCmd::MarkNewsSeen);
        rig.done(Done::Artist { id: id(5), result: extras_page("Artista 5", Some("ufficiale.png")) });
        assert_eq!(cover(&rig, 5).as_deref(), Some("ufficiale.png"));
        show(&mut rig, &artist_page(6));
        rig.library(LibraryCmd::MarkNewsSeen);
        rig.done(Done::Artist { id: id(6), result: extras_page("Artista 6", Some("ufficiale.png")) });
        assert_eq!(cover(&rig, 6).as_deref(), Some("mia.png"), "una foto già scelta resta");
    }

    /// At startup and at each track that starts: the artist playing and the followed ones without a photo, once.
    #[test]
    fn the_photos_of_the_playing_and_the_followed_artists_are_asked_at_start_and_per_track() {
        use crate::config::taste::FollowedArtist;
        let followed = |n: u128, cover: Option<&str>| FollowedArtist {
            id: id(n),
            name: format!("Artista {n}"),
            cover_url: cover.map(str::to_owned),
        };
        let mut config = Config::default();
        config.core.followed =
            vec![followed(10, None), followed(11, Some("c.png")), followed(12, None)].into();
        let mut rig = Rig::with(config);
        rig.play(vec![track(1)]);
        let effects = rig.input(Input::Start);
        let asked = artist_jobs(&effects);
        let ids: Vec<Uuid> = asked.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [track(1).artist.id, id(10), id(12)]);

        // Another track starts: its artist is already asked, the followed ones are not asked again.
        Arc::make_mut(&mut rig.state.playback.view).started += 1;
        assert!(artist_jobs(&rig.library(LibraryCmd::MarkNewsSeen)).is_empty());
        // A new artist playing instead is asked.
        rig.play(vec![track(2)]);
        Arc::make_mut(&mut rig.state.playback.view).started += 1;
        let ids: Vec<Uuid> =
            artist_jobs(&rig.library(LibraryCmd::MarkNewsSeen)).iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [track(2).artist.id]);
    }

    // ---------- View, events, lost jobs ----------

    /// Performance (as in 4.2-4.6): idle, or with entries that change nothing, the core does not
    /// publish; an import step is a single publish.
    #[test]
    fn idle_publishes_nothing_and_an_import_step_publishes_once() {
        let mut rig = Rig::new();
        let start = rig.state.snapshot();
        assert!(rig.state.publish(&start).is_none(), "idle");
        for _ in 0..5 {
            rig.library(LibraryCmd::MarkNewsSeen);
            rig.cmd(ExternalCmd::RetryPlaylist);
            rig.cmd(ExternalCmd::PlayPlaylist { start: 0, video: false });
            rig.cmd(ExternalCmd::SavePlaylist { id: id(100) });
        }
        assert!(rig.state.publish(&start).is_none(), "ingressi che non cambiano niente");

        // Opening is one publish, and the reply another.
        let evening = evening();
        rig.cmd(ExternalCmd::OpenPlaylist(evening.clone()));
        let opened = rig.state.publish(&start).expect("opened");
        assert_eq!(opened.versions.external, 1);
        rig.done(Done::Playlist {
            ticket: 1,
            source: SourceKind::Deezer,
            result: page(&evening, vec![item("a"), item("b")]),
        });
        let loaded = rig.state.publish(&opened).expect("loaded");
        assert_eq!((loaded.version, loaded.versions.external), (opened.version + 1, 2));
        assert!(rig.state.publish(&loaded).is_none());
        // An equal reply (the same page, opened again) changes nothing.
        rig.cmd(ExternalCmd::OpenPlaylist(evening));
        assert!(rig.state.publish(&loaded).is_none());

        // Saving: the playlist, the notice and the first import are a single snapshot.
        rig.cmd(ExternalCmd::SavePlaylist { id: id(100) });
        let saved: Snapshot = rig.state.publish(&loaded).expect("saved");
        assert_eq!(saved.version, loaded.version + 1);
        assert_eq!((saved.versions.library, saved.versions.external), (1, loaded.versions.external + 1));
        // An imported track: the playlist (in the library) and the "Apro…" row change together, once.
        let target = ImportTarget::Playlist(id(100));
        rig.imported(target, one(1));
        let step = rig.state.publish(&saved).expect("step");
        assert_eq!(step.version, saved.version + 1, "una sola pubblicazione per passo");
        assert_eq!(step.versions.library, saved.versions.library + 1);
        assert_eq!(step.versions.external, saved.versions.external + 1);
        assert_eq!(step.versions.playback, saved.versions.playback, "gli altri domini non si toccano");
        assert!(rig.state.publish(&step).is_none(), "pubblicato una volta, non si ripubblica");
    }

    #[test]
    fn the_event_list_is_bounded_and_numbers_never_repeat() {
        let mut external = External::default();
        for n in 0..EVENTS + 8 {
            external.raise(ExternalEvent::PlaylistSaved { name: "x".into(), count: n });
        }
        let view = Arc::clone(&external.view);
        assert_eq!(view.events.len(), EVENTS);
        assert_eq!(view.events.front().map(|r| r.seq), Some(9));
        assert_eq!(view.events.back().map(|r| r.seq), Some(u64::try_from(EVENTS + 8).expect("small")));
    }

    /// A lost job (panic) leaves nothing "in caricamento" and does not stop the line.
    #[test]
    fn a_lost_job_never_stalls_the_domain() {
        let mut rig = Rig::new();
        let (playlist, effects) = rig.save(vec![item("a"), item("b")]);
        let lost_import = jobs(&effects).into_iter().map(Job::lost).next().expect("un lavoro");
        let effects = rig.done(lost_import);
        assert_eq!(
            imports(&effects),
            [(ImportTarget::Playlist(playlist), deezer("b"), false)],
            "a è «non disponibile» e la fila va avanti"
        );

        rig.cmd(ExternalCmd::OpenPlaylist(SourcePlaylist { id: "playlist/9".into(), ..evening() }));
        let ticket = rig.state.external.ticket;
        let job = Job::Playlist {
            api: Err(AppError::Network),
            ticket,
            source: SourceKind::Deezer,
            id: "playlist/9".into(),
        };
        rig.done(job.lost());
        assert!(matches!(rig.view().open.as_ref().map(|o| &o.items), Some(Load::Failed(AppError::Network))));
        let job = Job::Artist { api: Err(AppError::Network), id: id(5), name: "x".into() };
        rig.done(job.lost());
        assert!(matches!(rig.view().artist(id(5)), Some(Load::Failed(AppError::Network))));
    }

    // ---------- Playlists from a link ----------

    const LINK: &str = "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M";

    fn linked(items: Vec<SourceItem>, unmatched: usize) -> Result<Box<ImportedPlaylist>, AppError> {
        let total = items.len() + unmatched;
        Ok(Box::new(ImportedPlaylist {
            id: "link/spotify/37i9dQZF1DXcBWIGoYBM5M".into(),
            title: "Hit di oggi".into(),
            owner: "Spotify".into(),
            cover_url: None,
            service: "spotify".into(),
            source_url: LINK.into(),
            total,
            partial: false,
            items,
            unmatched: (0..unmatched)
                .map(|n| UnmatchedItem {
                    position: n,
                    title: format!("Assente {n}"),
                    artist: "Nessuno".into(),
                    duration_ms: None,
                })
                .collect(),
        }))
    }

    /// The job of the link asked for: its ticket and the playlist to save as.
    fn link_job(effects: &[Effect]) -> Option<(u64, String, Option<Uuid>)> {
        jobs(effects).into_iter().find_map(|job| match job {
            Job::Link { ticket, url, save_as, .. } => Some((*ticket, url.clone(), *save_as)),
            _ => None,
        })
    }

    #[test]
    fn a_link_opens_and_saves_the_playlist_without_the_unmatched_tracks() {
        let mut rig = Rig::new();
        let playlist = id(200);
        let effects = rig.cmd(ExternalCmd::ImportLink { url: format!("  {LINK} "), save_as: Some(playlist) });
        let (ticket, url, save_as) = link_job(&effects).expect("the link is asked to the server");
        assert_eq!((url.as_str(), save_as), (LINK, Some(playlist)));

        let effects =
            rig.done(Done::Link { ticket, url, save_as, result: linked(vec![item("a"), item("b")], 1) });

        let view = rig.view();
        let open = view.open.as_ref().expect("the playlist is open");
        assert_eq!(open.playlist.link_service(), Some("Spotify"));
        assert_eq!(open.unmatched.len(), 1);
        let saved = rig.playlist(playlist).expect("saved in the library");
        assert_eq!(saved.name, "Hit di oggi");
        assert_eq!(saved.pending.len(), 2, "only the matched tracks are saved");
        assert_eq!(imports(&effects), [(ImportTarget::Playlist(playlist), deezer("a"), false)]);
        // Nothing to say while it goes well: the library's notice follows.
        let resolved =
            ExternalEvent::LinkResolved { name: "Hit di oggi".into(), found: 2, total: 3, partial: false };
        assert_eq!(resolved.message(), None);
        assert!(
            rig.events().contains(&ExternalEvent::PlaylistSaved { name: "Hit di oggi".into(), count: 2 })
        );

        rig.imported(ImportTarget::Playlist(playlist), one(1));
        rig.imported(ImportTarget::Playlist(playlist), one(2));
        let ready =
            ExternalEvent::PlaylistReady { name: "Hit di oggi".into(), count: 2, failed: 0, unmatched: 1 };
        assert!(rig.events().contains(&ready), "{:?}", rig.events());
        assert_eq!(
            ready.message().as_deref(),
            Some("«Hit di oggi» è pronta: 2 brani, 1 non trovato nel catalogo.")
        );
    }

    #[test]
    fn a_failed_link_says_why_and_saves_nothing() {
        let mut rig = Rig::new();
        let effects = rig.cmd(ExternalCmd::ImportLink { url: LINK.into(), save_as: Some(id(200)) });
        let (ticket, url, save_as) = link_job(&effects).expect("asked");
        let gone = AppError::Api { status: 404, code: "not_found".into(), message: "x".into() };
        rig.done(Done::Link { ticket, url, save_as, result: Err(gone.clone()) });
        assert!(rig.playlist(id(200)).is_none());
        let failed = ExternalEvent::LinkFailed(gone);
        assert!(failed.is_error());
        assert_eq!(
            failed.message().as_deref(),
            Some("Playlist non trovata: forse è privata o è stata eliminata.")
        );
        assert!(rig.events().contains(&failed));
        // Nothing found at all: an error notice, and no empty playlist.
        let effects = rig.cmd(ExternalCmd::ImportLink { url: LINK.into(), save_as: Some(id(201)) });
        let (ticket, url, save_as) = link_job(&effects).expect("asked");
        rig.done(Done::Link { ticket, url, save_as, result: linked(Vec::new(), 2) });
        assert!(rig.playlist(id(201)).is_none());
        let empty =
            ExternalEvent::LinkResolved { name: "Hit di oggi".into(), found: 0, total: 2, partial: false };
        assert!(empty.is_error() && rig.events().contains(&empty));
        assert!(rig.cmd(ExternalCmd::ImportLink { url: "   ".into(), save_as: None }).is_empty());
    }

    #[test]
    fn a_playlist_from_a_link_opens_again_by_asking_the_link_again() {
        let mut rig = Rig::new();
        let effects = rig.cmd(ExternalCmd::ImportLink { url: LINK.into(), save_as: None });
        let (ticket, url, save_as) = link_job(&effects).expect("asked");
        rig.done(Done::Link { ticket, url, save_as, result: linked(vec![item("a")], 0) });
        let sheet = rig.view().open.as_ref().map(|open| open.playlist.clone()).expect("open");
        assert!(rig.events().is_empty(), "without saving, no notice");

        rig.open(vec![item("x")]);
        let effects = rig.cmd(ExternalCmd::OpenPlaylist(sheet.clone()));
        let (ticket, url, save_as) = link_job(&effects).expect("the link is asked again, not /v1/meta");
        assert_eq!((url.as_str(), save_as), (LINK, None));
        assert!(rig.view().open.as_ref().is_some_and(|open| matches!(open.items, Load::Loading)));
        rig.done(Done::Link { ticket, url, save_as, result: Err(AppError::Network) });
        assert!(matches!(
            rig.view().open.as_ref().map(|open| &open.items),
            Some(Load::Failed(AppError::Network))
        ));
        assert!(rig.events().is_empty());

        // A link playlist the core no longer remembers cannot be reloaded.
        let mut fresh = Rig::new();
        let effects = fresh.cmd(ExternalCmd::OpenPlaylist(sheet));
        assert!(link_job(&effects).is_none());
        assert!(matches!(fresh.view().open.as_ref().map(|open| &open.items), Some(Load::Failed(_))));
    }

    #[test]
    fn a_long_import_says_how_far_it_is_every_ten_tracks() {
        assert_eq!(progress(0, 0, 48), (1, 48));
        assert_eq!(progress(8, 1, 39), (10, 48));
        let mut rig = Rig::new();
        let items: Vec<SourceItem> = (0..12).map(|n| item(&n.to_string())).collect();
        let (playlist, _) = rig.save(items);
        for n in 0..12 {
            rig.imported(ImportTarget::Playlist(playlist), one(n + 1));
        }
        let steps: Vec<String> = rig
            .events()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::PlaylistProgress { .. }))
            .filter_map(ExternalEvent::message)
            .collect();
        assert_eq!(steps, ["Importo 10 di 12 in «Sera»…"]);
    }

    // ---------- Notices (BACKLOG 8) ----------

    /// The numbers agree: "1 brano" and "2 brani", "1 non disponibile" and "2 non disponibili", and with
    /// a single track the playlist does not say "i 1 brani".
    #[test]
    fn the_summaries_agree_in_number() {
        assert_eq!(ready_message("Sera", 2, 1, 0), "«Sera» è pronta: 2 brani, 1 non disponibile.");
        assert_eq!(ready_message("Sera", 1, 0, 0), "«Sera» è pronta: 1 brano.");
        assert_eq!(ready_message("Sera", 1, 2, 0), "«Sera» è pronta: 1 brano, 2 non disponibili.");
        assert_eq!(ready_message("Sera", 0, 3, 0), "«Sera» è pronta: 0 brani, 3 non disponibili.");
        assert_eq!(ready_message("Sera", 12, 0, 0), "«Sera» è pronta: 12 brani.");
        assert_eq!(saved_message("Sera", 1), "«Sera» è nella libreria: il brano arriva a breve.");
        assert_eq!(saved_message("Sera", 3), "«Sera» è nella libreria: i 3 brani arrivano uno alla volta.");
    }

    #[test]
    fn only_errors_are_errors_and_covers_carry_no_message() {
        let imported = ExternalEvent::Imported(Arc::from(vec![track(1)]));
        assert_eq!((imported.message(), imported.is_error()), (None, false));
        let failed = ExternalEvent::PlayFailed(AppError::Network);
        assert_eq!(failed.message(), Some(AppError::Network.to_string()));
        assert!(failed.is_error() && ExternalEvent::NothingToPlay.is_error());
        assert!(!ExternalEvent::PlaylistSaved { name: "x".into(), count: 2 }.is_error());
    }

    #[test]
    fn hover_prefetch_burst_and_failed_key_cooldown_prevent_request_storms() {
        let mut rig = Rig::new();
        // Start 2 in flight (`PREFETCH_MAX = 2`).
        assert_eq!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "1".into() })).len(),
            1
        );
        assert_eq!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "2".into() })).len(),
            1
        );
        // Complete "1" with failure and "2" with success; "3" uses the 3rd slot in the 2s window.
        rig.imported(ImportTarget::Prefetch(1), missing());
        rig.imported(ImportTarget::Prefetch(2), one(2));
        // Re-hovering failed key "1" within 30s is deduplicated/suppressed.
        assert!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "1".into() }))
                .is_empty(),
            "failed key must stay on cooldown"
        );
        // 3rd distinct key starts within window (`PREFETCH_PER_WINDOW = 3`).
        assert_eq!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "3".into() })).len(),
            1
        );
        rig.imported(ImportTarget::Prefetch(3), one(3));
        // 4th distinct key within the same 2s window is throttled even when nothing is in flight.
        assert!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "4".into() }))
                .is_empty(),
            "burst window caps rapid sweep"
        );

        // Once the 2s window elapses, new keys can prefetch again; failed key "1" waits full 30s.
        rig.wait(PREFETCH_WINDOW);
        assert_eq!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "4".into() })).len(),
            1
        );
        assert!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "1".into() }))
                .is_empty()
        );
        rig.wait(PREFETCH_KEY_COOLDOWN);
        assert_eq!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "1".into() })).len(),
            1
        );
    }

    #[test]
    fn hover_prefetch_429_pauses_subsequent_prefetches() {
        let mut rig = Rig::new();
        assert_eq!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "1".into() })).len(),
            1
        );
        rig.imported(ImportTarget::Prefetch(1), limited());
        assert!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "2".into() }))
                .is_empty(),
            "429 must pause hover prefetches"
        );
        rig.wait(RATE_LIMIT_PAUSE);
        assert_eq!(
            imports(&rig.cmd(ExternalCmd::Prefetch { source: SourceKind::Deezer, id: "2".into() })).len(),
            1
        );
    }
}
