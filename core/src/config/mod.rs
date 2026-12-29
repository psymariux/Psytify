//! The user's configuration: backend address, volume, listening quality, Clerk login, last queue and
//! local playlists. It lives in `<config_dir>/psytify/config.json` (crate `dirs`). It does not
//! contain secrets: the login's refresh token sits in `session.json`.
//!
//! The file has two parts in the same JSON object: the core's fields ([`CoreConfig`]) and all the
//! other keys ([`Config::ui`]), that is the frontends' preferences (the last screen, the panel
//! open) and what a newer version wrote. The core does not interpret them: it rereads and
//! rewrites them as they are, so a downgrade deletes nothing.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::api::{DownloadQuality, Quality, SourceItem, Track};
use crate::auth::ClerkApp;
use crate::error::AppError;
use crate::offline::SavedTrack;
use crate::player::Queue;
use crate::player::eq;
use crate::playlist_cover::PlaylistCover;
use crate::shared::Shared;

pub mod taste;
pub use taste::{FollowedArtist, PlayStat, SavedAlbum};

/// The public backend: the one the distribution builds (desktop, APK, AUR package) use by
/// default. It is not a secret: it is the address the app contacts anyway.
pub const DISTRIBUTION_API_URL: &str = "http://127.0.0.1:8080";
/// The backend of a new configuration. Debug builds use a server on one's own PC, the
/// others the public backend. `PSYTIFY_DEFAULT_API_URL` at compile time replaces it.
pub const DEFAULT_API_URL: &str = match option_env!("PSYTIFY_DEFAULT_API_URL") {
    // A variable defined but empty counts as absent.
    Some(url) if !url.is_empty() => url,
    _ if cfg!(debug_assertions) => "http://127.0.0.1:8080",
    _ => DISTRIBUTION_API_URL,
};
/// The build's Discord app (Rich Presence): the Application ID is not a secret. Empty
/// (`PSYTIFY_DEFAULT_DISCORD_APP_ID=""`), no Discord until `config.json` names one.
pub const DEFAULT_DISCORD_APP_ID: &str = match option_env!("PSYTIFY_DEFAULT_DISCORD_APP_ID") {
    Some(id) => id,
    None => "1565369762429804665",
};
/// The build's Clerk login: the instance's Frontend API. It is not a secret. It applies when
/// `config.json` does not choose another; empty (`PSYTIFY_DEFAULT_CLERK_ISSUER=""`), the login stays
/// spento.
const DEFAULT_CLERK_ISSUER: &str = match option_env!("PSYTIFY_DEFAULT_CLERK_ISSUER") {
    Some(issuer) => issuer,
    None => "https://needed-grouse-4672.clerk.accounts.dev",
};
/// Default addresses of the development builds (desktop and Android emulator). The earlier versions
/// saved them in the file even without a choice by the user: read there, they do not count as
/// scelta.
const BUILTIN_API_URLS: [&str; 2] = ["http://127.0.0.1:8080", "http://10.0.2.2:8080"];
/// Environment variable that replaces the backend without touching the file.
pub const API_URL_ENV: &str = "PSYTIFY_API_URL";
/// Environment variables that replace `clerk_issuer` and `clerk_client_id`.
pub const CLERK_ISSUER_ENV: &str = "PSYTIFY_CLERK_ISSUER";
pub const CLERK_CLIENT_ID_ENV: &str = "PSYTIFY_CLERK_CLIENT_ID";
/// Public share & collaborative playlists site (`https://sharemusic.psymariux.dev` by default).
pub const DEFAULT_SHARE_BASE_URL: &str = match option_env!("PSYTIFY_DEFAULT_SHARE_BASE_URL") {
    Some(url) if !url.is_empty() => url,
    _ => "https://sharemusic.psymariux.dev",
};
/// Environment variable that replaces `share_base_url` without touching `config.json`.
pub const SHARE_BASE_URL_ENV: &str = "PSYTIFY_SHARE_BASE_URL";
/// Loopback port for the return from the browser (GitHub, Google, Discord).
pub const DEFAULT_OAUTH_PORT: u16 = 53682;
pub const MAX_PLAYLIST_NAME: usize = 80;
/// Recently listened tracks that the app remembers.
pub const MAX_RECENT: usize = 30;
/// Local playlists at most: beyond that, the sidebar is no longer of any use.
pub const MAX_PLAYLISTS: usize = 200;

/// Local playlist: the backend has no playlists, so the app keeps a copy of the tracks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: Uuid,
    pub name: String,
    pub tracks: Vec<Track>,
    /// Tracks of a saved external playlist, still to be imported: they enter `tracks` one at a
    /// time, even after a restart.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<SourceItem>,
    /// Visible on one's own profile (to whoever is connected), with the catalog's tracks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub public: bool,
    /// The image the person chose for the playlist, kept by the server (`playlist_cover`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<PlaylistCover>,
}

impl Playlist {
    pub fn new(name: &str, tracks: Vec<Track>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: clean_name(name),
            tracks,
            pending: Vec::new(),
            public: false,
            cover: None,
        }
    }

    /// The address of the playlist's art, for every place that draws it (sidebar, library, home,
    /// the page): the person's own image if there is one, else the cover of the first track that has
    /// one. `None` leaves the frontend on its drawn cover.
    pub fn art_url(&self) -> Option<String> {
        match &self.cover {
            Some(cover) => Some(cover.art_url()),
            None => self.tracks.iter().find_map(|track| track.cover_url.clone()),
        }
    }

    pub fn contains(&self, track_id: Uuid) -> bool {
        self.tracks.iter().any(|t| t.id == track_id)
    }

    /// Adds the track at the end. `false` if it was already there: a playlist does not repeat a track.
    pub fn add(&mut self, track: Track) -> bool {
        if self.contains(track.id) {
            return false;
        }
        self.tracks.push(track);
        true
    }

    /// Removes the track at the given position. `false` if the position does not exist.
    pub fn remove_at(&mut self, index: usize) -> bool {
        if index >= self.tracks.len() {
            return false;
        }
        self.tracks.remove(index);
        true
    }
}

/// Sets or removes "mi piace". The track just liked goes to the top. Returns `true` if it is now liked.
pub fn toggle_like(liked: &mut Vec<Track>, track: Track) -> bool {
    match liked.iter().position(|t| t.id == track.id) {
        Some(at) => {
            liked.remove(at);
            false
        }
        None => {
            liked.insert(0, track);
            true
        }
    }
}

/// Deduplicates `tracks` by `id`, keeping the first (newest) occurrence.
pub fn dedup_tracks(tracks: &mut Vec<Track>) {
    let mut seen = std::collections::HashSet::with_capacity(tracks.len());
    tracks.retain(|t| seen.insert(t.id));
}

/// Deduplicates `ids`, keeping the first occurrence.
pub fn dedup_ids(ids: &mut Vec<Uuid>) {
    let mut seen = std::collections::HashSet::with_capacity(ids.len());
    ids.retain(|id| seen.insert(*id));
}

/// Records a listen: the track goes to the top and does not appear twice.
pub fn remember_listen(recent: &mut Vec<Track>, track: &Track) {
    recent.retain(|t| t.id != track.id);
    recent.insert(0, track.clone());
    recent.truncate(MAX_RECENT);
}

/// Clean playlist name: no control characters, spaces compacted, limited length.
pub fn clean_name(raw: &str) -> String {
    let collapsed = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let name: String = collapsed.chars().take(MAX_PLAYLIST_NAME).collect();
    if name.is_empty() { "Nuova playlist".into() } else { name }
}

/// All of `config.json`: the core's fields and, next to them, the keys the core does not know.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Config {
    #[serde(flatten)]
    pub core: CoreConfig,
    /// Every other key of the file: the frontends' preferences (`SettingsCmd::SaveUiPrefs`) and those
    /// of newer versions. They are rewritten as they are; none has the name of a core field
    /// ([`merge_ui`] le scarta).
    #[serde(flatten)]
    pub ui: Map<String, Value>,
}

/// The fields of `config.json` that the core knows. The interface-only preferences (the last
/// screen, the open panel, the music video in the panel, the dedicated video tab) are not
/// Where songs, albums and playlists in Search come from. Audio still comes from the Psytify
/// backend, song by song.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogSource {
    /// Spotify's web-player catalog (works even without logging in, like Rustify).
    #[default]
    Spotify,
    /// The Psytify server's built-in catalog (Deezer / server metadata).
    Server,
}

impl CatalogSource {
    pub const ALL: [Self; 2] = [Self::Spotify, Self::Server];

    pub fn label(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::Server => "Catalogo server",
        }
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The core's own configuration, kept in `config.json`. Frontends' own preferences do not go
/// here: each frontend keeps them in [`Config::ui`], with the names they always had.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoreConfig {
    /// Backend chosen by the user in the settings; `None` = the build's default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Key of the earlier versions, which always wrote the backend in use: an old address
    /// survived this way through every update. It is only read, for the migration: whoever
    /// updates from one of those versions still has it in the file (`docs/transformation/BACKLOG.md`, 2).
    #[serde(rename = "api_base_url", skip_serializing)]
    pub legacy_api: Option<String>,
    pub volume: f32,
    pub queue: Arc<Queue>,
    /// Where the current queue entry was at the last save, in milliseconds: a restart resumes it
    /// from there.
    pub position_ms: u64,
    pub playlists: Shared<Playlist>,
    /// Tracks that were given "mi piace", the most recent at the top. The backend has no users for
    /// this: like the playlists, they stay only on this computer.
    pub liked: Shared<Track>,
    /// Last tracks listened to, the most recent at the top.
    pub recent: Shared<Track>,
    /// Last search made, repeated if the last screen was "Cerca".
    pub last_query: String,
    pub quality: Quality,
    /// Download quality (`Message::Download`); from a track's menu another can be chosen.
    pub download_quality: DownloadQuality,
    /// The tracks downloaded to the device (the index of `offline.rs`), the most recent at the top: where
    /// the files are and which files they are, to play them without network.
    pub downloaded: Shared<SavedTrack>,
    /// Frontend API dell'istanza Clerk (`https://...`); vuoto = login disattivato.
    pub clerk_issuer: String,
    /// Of the OAuth application of the earlier versions' browser login: the login inside
    /// the app no longer uses it, it stays so as not to lose the value.
    pub clerk_client_id: String,
    pub oauth_port: u16,
    /// Shows on Discord what is being listened to (Rich Presence), if Discord is open on the same PC.
    pub discord_presence: bool,
    /// Application ID of the Discord app «Psytify»; empty = the build's one.
    pub discord_app_id: String,
    /// 10-band equalizer, on or off with its adjustments.
    pub equalizer: eq::Settings,
    /// Followed artists: their releases appear in «Novità».
    pub followed: Shared<FollowedArtist>,
    /// Albums saved in the library.
    pub saved_albums: Shared<SavedAlbum>,
    /// Plays per track: the most played, "i tuoi artisti" and the mixes are derived from here.
    pub stats: Shared<PlayStat>,
    /// Listening time in total, in milliseconds.
    pub listened_ms: u64,
    /// The most recent release seen in «Novità» (the track's `created_at`): what comes after
    /// is new.
    pub news_seen: String,
    /// When the queue runs out it goes on by itself with a radio from the last artist (on by default).
    pub autoplay: bool,
    /// Last searches, the most recent at the top (`remember_search`).
    pub search_history: Shared<String>,
    /// The music video of the track playing takes the cover's place when there is a suitable one (on by default;
    /// the setting «Videoclip al posto della copertina»). Off: the app asks for no video, prepares none, opens
    /// none, and shows the cover. The key keeps its first name (the owner's first request was «in place of the
    /// lyrics», D-027): renaming it would orphan every saved config for no gain.
    pub video_instead_of_lyrics: bool,
    /// Track IDs excluded from the taste profile (they still play normally).
    #[serde(default, skip_serializing_if = "Shared::is_empty")]
    pub excluded_taste_tracks: Shared<Uuid>,
    /// Playlist IDs whose tracks are excluded from the taste profile (they still play normally).
    #[serde(default, skip_serializing_if = "Shared::is_empty")]
    pub excluded_taste_playlists: Shared<Uuid>,
    /// User-chosen width of the desktop right Now panel in dp; `None` uses the automatic layout width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now_panel_width: Option<f32>,
    /// Public base URL for share links, collaborative playlists, and Discord Rich Presence buttons.
    #[serde(default = "default_share_base_url", skip_serializing_if = "is_default_share_base_url")]
    pub share_base_url: String,
    /// Interface language.
    #[serde(default)]
    pub locale: crate::locale::Locale,
    /// Where Search looks up songs, albums and playlists (Spotify by default).
    #[serde(default, skip_serializing_if = "CatalogSource::is_default")]
    pub catalog_source: CatalogSource,
}

fn default_share_base_url() -> String {
    DEFAULT_SHARE_BASE_URL.to_owned()
}

fn is_default_share_base_url(value: &str) -> bool {
    normalize_share_url(value) == DEFAULT_SHARE_BASE_URL
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            server: None,
            legacy_api: None,
            volume: 0.8,
            queue: Arc::default(),
            position_ms: 0,
            playlists: Shared::default(),
            liked: Shared::default(),
            recent: Shared::default(),
            last_query: String::new(),
            quality: Quality::default(),
            download_quality: DownloadQuality::default(),
            downloaded: Shared::default(),
            clerk_issuer: String::new(),
            clerk_client_id: String::new(),
            oauth_port: DEFAULT_OAUTH_PORT,
            discord_presence: true,
            discord_app_id: String::new(),
            equalizer: eq::Settings::default(),
            followed: Shared::default(),
            saved_albums: Shared::default(),
            stats: Shared::default(),
            listened_ms: 0,
            news_seen: String::new(),
            autoplay: true,
            search_history: Shared::default(),
            video_instead_of_lyrics: true,
            excluded_taste_tracks: Shared::default(),
            excluded_taste_playlists: Shared::default(),
            now_panel_width: None,
            share_base_url: default_share_base_url(),
            locale: crate::locale::Locale::default(),
            catalog_source: CatalogSource::default(),
        }
    }
}

/// The fields of [`CoreConfig`] that the library domain (`state/library.rs`) owns: they are
/// shared `Arc`s, so passing them from one domain to another does not copy the lists.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct LibraryFields {
    pub(crate) playlists: Shared<Playlist>,
    pub(crate) liked: Shared<Track>,
    pub(crate) recent: Shared<Track>,
    pub(crate) followed: Shared<FollowedArtist>,
    pub(crate) saved_albums: Shared<SavedAlbum>,
    pub(crate) stats: Shared<PlayStat>,
    pub(crate) listened_ms: u64,
    pub(crate) news_seen: String,
    pub(crate) search_history: Shared<String>,
    pub(crate) excluded_taste_tracks: Shared<Uuid>,
    pub(crate) excluded_taste_playlists: Shared<Uuid>,
}

/// The fields of [`CoreConfig`] that the playback domain (`state/playback.rs`) owns. The
/// queue is an `Arc`: passing it from one domain to another does not copy it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlaybackFields {
    pub(crate) volume: f32,
    pub(crate) queue: Arc<Queue>,
    pub(crate) position_ms: u64,
    pub(crate) quality: Quality,
    pub(crate) equalizer: eq::Settings,
    pub(crate) autoplay: bool,
}

/// The fields of [`CoreConfig`] that the downloads domain (`state/downloads.rs`) owns.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DownloadsFields {
    pub(crate) download_quality: DownloadQuality,
    pub(crate) downloaded: Shared<SavedTrack>,
}

impl CoreConfig {
    /// The download fields, for its domain.
    pub(crate) fn downloads(&self) -> DownloadsFields {
        DownloadsFields { download_quality: self.download_quality, downloaded: self.downloaded.clone() }
    }

    /// Puts the download fields back in their place.
    pub(crate) fn set_downloads(&mut self, fields: DownloadsFields) {
        self.download_quality = fields.download_quality;
        self.downloaded = fields.downloaded;
    }

    /// The playback fields, for its domain.
    pub(crate) fn playback(&self) -> PlaybackFields {
        PlaybackFields {
            volume: self.volume,
            queue: Arc::clone(&self.queue),
            position_ms: self.position_ms,
            quality: self.quality,
            equalizer: self.equalizer,
            autoplay: self.autoplay,
        }
    }

    /// Puts the playback fields back in their place.
    pub(crate) fn set_playback(&mut self, fields: PlaybackFields) {
        self.volume = fields.volume;
        self.queue = fields.queue;
        self.position_ms = fields.position_ms;
        self.quality = fields.quality;
        self.equalizer = fields.equalizer;
        self.autoplay = fields.autoplay;
    }

    /// The library fields, for its domain.
    pub(crate) fn library(&self) -> LibraryFields {
        LibraryFields {
            playlists: self.playlists.clone(),
            liked: self.liked.clone(),
            recent: self.recent.clone(),
            followed: self.followed.clone(),
            saved_albums: self.saved_albums.clone(),
            stats: self.stats.clone(),
            listened_ms: self.listened_ms,
            news_seen: self.news_seen.clone(),
            search_history: self.search_history.clone(),
            excluded_taste_tracks: self.excluded_taste_tracks.clone(),
            excluded_taste_playlists: self.excluded_taste_playlists.clone(),
        }
    }

    /// Puts the library fields back in their place.
    pub(crate) fn set_library(&mut self, fields: LibraryFields) {
        self.playlists = fields.playlists;
        self.liked = fields.liked;
        self.recent = fields.recent;
        self.followed = fields.followed;
        self.saved_albums = fields.saved_albums;
        self.stats = fields.stats;
        self.listened_ms = fields.listened_ms;
        self.news_seen = fields.news_seen;
        self.search_history = fields.search_history;
        self.excluded_taste_tracks = fields.excluded_taste_tracks;
        self.excluded_taste_playlists = fields.excluded_taste_playlists;
    }
}

/// Searches remembered at most.
pub const SEARCH_HISTORY: usize = 8;

/// Puts `query` at the top of the recent searches. While typing, the search runs several times
/// ("emi", "emin", "eminem"): a search that extends or shortens another replaces it.
/// A search worth keeping: at least one letter or digit ("," or "..." are not).
pub fn worth_remembering(query: &str) -> bool {
    query.chars().any(char::is_alphanumeric)
}

pub fn remember_search(history: &mut Vec<String>, query: &str) {
    let query = query.trim();
    if !worth_remembering(query) {
        return;
    }
    let lower = query.to_lowercase();
    history.retain(|old| {
        let old = old.to_lowercase();
        !(old.starts_with(&lower) || lower.starts_with(&old))
    });
    history.insert(0, query.to_owned());
    history.truncate(SEARCH_HISTORY);
}

impl CoreConfig {
    /// The login's Clerk instance, if configured with an https issuer.
    pub fn clerk_app(&self) -> Option<ClerkApp> {
        clerk_app_from(or_default(&self.clerk_issuer, DEFAULT_CLERK_ISSUER), self.oauth_port)
    }

    /// Repairs out-of-range values read from disk.
    fn sanitize(mut self) -> Self {
        if !self.volume.is_finite() {
            self.volume = Self::default().volume;
        }
        self.volume = self.volume.clamp(0.0, 1.0);
        Arc::make_mut(&mut self.queue).sanitize();
        // The backend written by the earlier versions stays only if it was a choice: on the phone
        // there was no way to change it, so it was always the default of a past build.
        if let Some(legacy) = self.legacy_api.take()
            && self.server.is_none()
            && !cfg!(target_os = "android")
            && !BUILTIN_API_URLS.contains(&legacy.trim().trim_end_matches('/'))
        {
            self.server = normalize_server(&legacy);
        }
        // Ports below 1024 need privileges: it goes back to the default.
        if self.oauth_port < 1024 {
            self.oauth_port = DEFAULT_OAUTH_PORT;
        }
        let playlists = self.playlists.make_mut();
        for playlist in playlists.iter_mut() {
            playlist.name = clean_name(&playlist.name);
        }
        playlists.truncate(MAX_PLAYLISTS);
        dedup_tracks(self.recent.make_mut());
        self.recent.make_mut().truncate(MAX_RECENT);
        self.followed.make_mut().truncate(taste::MAX_FOLLOWED);
        self.saved_albums.make_mut().truncate(taste::MAX_SAVED_ALBUMS);
        self.stats.make_mut().truncate(taste::MAX_STATS);
        dedup_ids(self.excluded_taste_tracks.make_mut());
        dedup_ids(self.excluded_taste_playlists.make_mut());
        self.excluded_taste_tracks.make_mut().truncate(taste::MAX_EXCLUDED);
        self.excluded_taste_playlists.make_mut().truncate(taste::MAX_EXCLUDED);
        if let Some(width) = self.now_panel_width {
            self.now_panel_width =
                if width.is_finite() { Some(width.round().clamp(260.0, 540.0)) } else { None };
        }
        self.share_base_url = normalize_share_url(&self.share_base_url);
        self
    }
}

/// Applies the `patch` preferences of a frontend to `ui`: each key replaces the saved one,
/// `null` removes it, the keys that `patch` does not name stay (also those of another frontend or
/// of a newer version). A key with the name of a core field is discarded: written twice,
/// the file would no longer be readable. It returns the new map only if something changes, so
/// whoever holds it in an `Arc` copies it only then.
pub fn merge_ui(ui: &Map<String, Value>, patch: Map<String, Value>) -> Option<Map<String, Value>> {
    let mut merged: Option<Map<String, Value>> = None;
    for (key, value) in patch {
        let current = merged.as_ref().unwrap_or(ui).get(&key);
        let changes = if value.is_null() { current.is_some() } else { current != Some(&value) };
        // A key already in the map is not the core's: it came from the file, where serde has already taken
        // its fields, or it came through here.
        if !changes || (current.is_none() && is_core_key(&key)) {
            continue;
        }
        let map = merged.get_or_insert_with(|| ui.clone());
        if value.is_null() {
            map.remove(&key);
        } else {
            map.insert(key, value);
        }
    }
    merged
}

/// `key` is the name of a field of [`CoreConfig`] (or of a key that the core only reads, such as
/// `api_base_url`). serde itself says so: with a file read holding only that key, the core takes it
/// for itself (or rejects the value) instead of leaving it among the others. So the list need not be kept by hand.
pub(crate) fn is_core_key(key: &str) -> bool {
    let mut probe = Map::new();
    probe.insert(key.to_owned(), Value::Null);
    match serde_json::from_value::<Config>(Value::Object(probe)) {
        Ok(config) => !config.ui.contains_key(key),
        Err(_) => true,
    }
}

/// A configuration field, or the build's default if it is empty.
fn or_default<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.trim().is_empty() { default } else { value }
}

/// The Clerk instance, if the issuer is a valid `https://` address.
fn clerk_app_from(issuer: &str, port: u16) -> Option<ClerkApp> {
    let issuer = issuer.trim().trim_end_matches('/');
    let valid = issuer.starts_with("https://")
        && issuer.len() > "https://".len()
        && !issuer.contains(['?', '#', ' ']);
    valid.then(|| ClerkApp { issuer: issuer.to_owned(), port, session_file: None })
}

/// Default backend chosen by whoever starts the app (Android: fixed at compile time, because on the
/// phone the backend is not at `127.0.0.1`). It applies until the user chooses another.
static DEFAULT_API: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn set_default_api_url(url: String) {
    let _ = DEFAULT_API.set(url);
}

/// The default backend of this build.
pub fn default_api_url() -> &'static str {
    DEFAULT_API.get().map_or(DEFAULT_API_URL, String::as_str)
}

/// The backend to use: the environment variable, then the user's choice, then the default.
pub fn api_url(server: Option<&str>) -> String {
    std::env::var(API_URL_ENV)
        .ok()
        .filter(|url| !url.trim().is_empty())
        .or_else(|| server.map(str::to_owned))
        .unwrap_or_else(|| default_api_url().to_owned())
}

/// Cleans the address typed by the user; empty or equal to the default means no choice.
pub fn normalize_server(input: &str) -> Option<String> {
    let url = input.trim().trim_end_matches('/');
    (!url.is_empty() && url != default_api_url()).then(|| url.to_owned())
}

/// Whether a URL points at this machine (`localhost`, `127.0.0.0/8`, `::1`): the only place where a share
/// site may speak plain `http` (a local development Worker).
pub fn is_loopback_url(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str() else { return false };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Normalizes a share site URL, falling back to [`DEFAULT_SHARE_BASE_URL`] if empty or invalid. `https`
/// is always accepted; `http` only for a loopback host (a development Worker on this machine). A base
/// with credentials, a query or a fragment is not a base.
pub fn normalize_share_url(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return DEFAULT_SHARE_BASE_URL.to_owned();
    }
    if let Ok(parsed) = reqwest::Url::parse(trimmed)
        && parsed.host_str().is_some_and(|h| !h.is_empty())
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.query().is_none()
        && parsed.fragment().is_none()
        && match parsed.scheme() {
            "https" => true,
            "http" => is_loopback_url(&parsed),
            _ => false,
        }
    {
        return trimmed.to_owned();
    }
    DEFAULT_SHARE_BASE_URL.to_owned()
}

/// Share base URL in effect: `PSYTIFY_SHARE_BASE_URL` env override, then configured `share_base_url`,
/// defaulting to [`DEFAULT_SHARE_BASE_URL`].
pub fn share_base_url(configured: &str) -> String {
    std::env::var(SHARE_BASE_URL_ENV)
        .ok()
        .map(|v| normalize_share_url(&v))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| normalize_share_url(configured))
}

// Desktop folders. Android passes its own in `CoreOptions` and never calls these.
/// The Psytify configuration folder.
pub fn dir() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("psytify"))
}

/// The cache folder (`~/.cache/psytify` on Linux): what can be fetched again, such as the covers.
pub fn cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join("psytify"))
}

/// Where the downloaded tracks end up: the user's Download folder, else the home folder.
pub fn downloads_dir() -> PathBuf {
    dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir).join("Psytify")
}

/// `config.json` in the data folder `dir`.
pub fn file_in(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

/// `config.json` in the folder of [`dir`].
pub fn path() -> Option<PathBuf> {
    dir().map(|dir| file_in(&dir))
}

/// Reads `config.json` from `path`; without a path, the defaults. A missing file gives the defaults; an
/// unreadable file is set aside as `config.json.broken` and it starts from the defaults, without
/// losing the user's data. Synchronous read: it happens once, at startup.
pub fn load(path: Option<&Path>) -> Config {
    let mut config = path.map_or_else(Config::default, load_from);
    for (var, field) in [
        (CLERK_ISSUER_ENV, &mut config.core.clerk_issuer),
        (CLERK_CLIENT_ID_ENV, &mut config.core.clerk_client_id),
    ] {
        if let Ok(value) = std::env::var(var)
            && !value.trim().is_empty()
        {
            *field = value;
        }
    }
    config
}

fn load_from(path: &Path) -> Config {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Config::default();
    };
    match serde_json::from_str::<Config>(&text) {
        Ok(config) => Config { core: config.core.sanitize(), ui: config.ui },
        Err(_) => {
            let _ = std::fs::rename(path, path.with_extension("json.broken"));
            Config::default()
        }
    }
}

/// Writes `config.json` atomically: a temporary file next to it, then the rename. An
/// interrupted write leaves the previous file intact. Only the core calls it
/// (`state::settings`), one write at a time: it is the only one that writes the file.
pub(crate) async fn write(path: &Path, core: &CoreConfig, ui: &Map<String, Value>) -> Result<(), AppError> {
    let io_error = |_| AppError::Io(path.display().to_string());
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(io_error)?;
    }
    let json = serde_json::to_vec_pretty(&Document { core, ui })
        .map_err(|_| AppError::Io(path.display().to_string()))?;
    let temp = path.with_extension("json.tmp");
    tokio::fs::write(&temp, json).await.map_err(io_error)?;
    tokio::fs::rename(&temp, path).await.map_err(io_error)
}

/// `config.json` da scrivere, in prestito: i campi del core e, nello stesso oggetto, le altre chiavi.
#[derive(Serialize)]
struct Document<'a> {
    #[serde(flatten)]
    core: &'a CoreConfig,
    #[serde(flatten)]
    ui: &'a Map<String, Value>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn typing_a_search_keeps_only_the_final_query() {
        let mut history = vec!["Daft Punk".to_string()];
        for typed in ["emi", "emin", "Eminem", "Eminem lose"] {
            super::remember_search(&mut history, typed);
        }
        assert_eq!(history, ["Eminem lose", "Daft Punk"]);
        super::remember_search(&mut history, "daft punk");
        assert_eq!(history, ["daft punk", "Eminem lose"], "the same search moves to the top");
        super::remember_search(&mut history, ",");
        assert_eq!(history, ["daft punk", "Eminem lose"], "punctuation alone is not a search");
        for n in 0..20 {
            super::remember_search(&mut history, &format!("q{n:02}x"));
        }
        assert_eq!(history.len(), super::SEARCH_HISTORY);
    }

    use super::*;
    use crate::api::models::fixtures::track;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("psytify-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Le chiavi di un oggetto JSON scritto a mano.
    fn object(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(map) => map,
            other => panic!("not an object: {other}"),
        }
    }

    #[tokio::test]
    async fn config_round_trips_through_disk() {
        let path = temp_dir().join("config.json");
        let mut core = CoreConfig { volume: 0.35, ..CoreConfig::default() };
        Arc::make_mut(&mut core.queue).replace(vec![track(1), track(2)], 1, 3);
        core.playlists.make_mut().push(Playlist::new("Sera", vec![track(3)]));
        let ui = object(serde_json::json!({"last_screen": {"kind": "library"}}));

        write(&path, &core, &ui).await.unwrap();

        assert_eq!(load_from(&path), Config { core, ui });
    }

    /// A configuration with every field different from the default, for the `config.json` test.
    fn full_config() -> Config {
        let mut core = CoreConfig {
            server: Some("https://backend.example.test".into()),
            legacy_api: None,
            volume: 0.5,
            position_ms: 42_000,
            last_query: "daft punk".into(),
            quality: Quality::Standard,
            download_quality: DownloadQuality::High,
            downloaded: vec![SavedTrack {
                track: Track { downloadable: true, ..track(6) },
                path: PathBuf::from("/home/utente/Download/Artista 0 - Brano 6.flac"),
                format: "flac".into(),
                quality: Some(DownloadQuality::Lossless),
                size: 31_457_280,
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            }]
            .into(),
            clerk_issuer: "https://clerk.example.test".into(),
            clerk_client_id: "client-id-fittizio".into(),
            oauth_port: 54000,
            discord_presence: false,
            discord_app_id: "123456789".into(),
            equalizer: eq::Settings {
                enabled: true,
                auto_eq: false,
                gains: [1.0, 2.0, 3.0, 4.0, 5.0, -1.0, -2.0, -3.0, -4.0, -5.0],
            },
            followed: vec![FollowedArtist {
                id: Uuid::from_u128(10),
                name: "Artista Uno".into(),
                cover_url: Some("https://cdn.example.test/a.jpg".into()),
            }]
            .into(),
            saved_albums: vec![SavedAlbum {
                id: Uuid::from_u128(11),
                title: "Album Uno".into(),
                artist: track(1).artist,
                cover_url: None,
            }]
            .into(),
            stats: vec![PlayStat { track: track(2), plays: 3, last_played: 1_700_000_000 }].into(),
            listened_ms: 123_456,
            news_seen: "2026-10-01T09:30:00Z".into(),
            autoplay: false,
            search_history: vec!["daft punk".to_owned(), "eminem".to_owned()].into(),
            video_instead_of_lyrics: false,
            ..CoreConfig::default()
        };
        let queue = Arc::make_mut(&mut core.queue);
        queue.replace(vec![track(1), track(2), track(3)], 1, 5);
        queue.set_shuffle(true, 9);
        queue.cycle_repeat();
        let mut playlist = Playlist::new("Sera", vec![track(3)]);
        playlist.id = Uuid::from_u128(12);
        playlist.public = true;
        playlist.pending.push(SourceItem {
            source: crate::api::SourceKind::YouTube,
            id: "id-fittizio".into(),
            title: "Da importare".into(),
            artist: "Qualcuno".into(),
            duration_ms: Some(1000),
            cover_url: None,
        });
        core.playlists.make_mut().push(playlist);
        core.liked.make_mut().push(track(4));
        core.recent.make_mut().push(track(5));
        // A frontend's preferences and a key of a future version: for the core
        // they are any keys.
        let ui = object(serde_json::json!({
            "last_screen": {"kind": "album", "id": "00000000-0000-0000-0000-000000000007"},
            "panel_open": true,
            "panel_video": false,
            "dedicated_video": true,
            "unknown_future_key": {"a": 1},
        }));
        Config { core, ui }
    }

    /// The golden file of `config.json`, in the format of the releases: every field filled in, without
    /// tokens and with fake ids. The comparison is on the JSON values (not on the bytes): the order of the fields and
    /// the spaces are not a contract. The file also carries `api_base_url`, read for the migration
    /// but never rewritten, and `unknown_future_key`, which stays as it is.
    #[tokio::test]
    async fn golden_config_json_round_trips() {
        let text = include_str!("../../tests/fixtures/config.golden.json");
        let dir = temp_dir();
        let path = dir.join("config.json");
        std::fs::write(&path, text).unwrap();

        let loaded = load_from(&path);
        assert_eq!(loaded, full_config(), "the fixture sets every field");

        write(&path, &loaded.core, &loaded.ui).await.unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut expected: Value = serde_json::from_str(text).unwrap();
        expected.as_object_mut().unwrap().remove("api_base_url");
        assert_eq!(saved, expected);
    }

    #[test]
    fn share_base_url_defaults_and_preserves_custom_override() {
        assert_eq!(CoreConfig::default().share_base_url, DEFAULT_SHARE_BASE_URL);
        assert_eq!(share_base_url(""), DEFAULT_SHARE_BASE_URL);
        assert_eq!(share_base_url("https://share.custom.dev/"), "https://share.custom.dev");
        // Plain http only for a loopback development Worker; anything else falls back to the default.
        assert_eq!(normalize_share_url("http://127.0.0.1:8787/"), "http://127.0.0.1:8787");
        assert_eq!(normalize_share_url("http://localhost:8787"), "http://localhost:8787");
        assert_eq!(normalize_share_url("http://[::1]:8787"), "http://[::1]:8787");
        assert_eq!(normalize_share_url("http://share.custom.dev"), DEFAULT_SHARE_BASE_URL);
        assert_eq!(normalize_share_url("http://10.0.0.5:8787"), DEFAULT_SHARE_BASE_URL);
        assert_eq!(normalize_share_url("https://user:pw@share.custom.dev"), DEFAULT_SHARE_BASE_URL);
        assert_eq!(normalize_share_url("ftp://share.custom.dev"), DEFAULT_SHARE_BASE_URL);
        let parsed: Config =
            serde_json::from_str(r#"{"share_base_url": "https://share.custom.dev/"}"#).unwrap();
        assert_eq!(parsed.core.share_base_url, "https://share.custom.dev/");
        let sanitized = parsed.core.sanitize();
        assert_eq!(sanitized.share_base_url, "https://share.custom.dev");
        assert!(is_core_key("share_base_url"));
    }

    #[tokio::test]
    async fn unknown_keys_survive_a_save() {
        let path = temp_dir().join("config.json");
        std::fs::write(&path, r#"{"volume": 0.4, "unknown_future_key": {"a": 1}}"#).unwrap();

        let loaded = load_from(&path);
        write(&path, &loaded.core, &loaded.ui).await.unwrap();

        // A downgrade does not delete the fields written by a newer version.
        // (`docs/transformation/BACKLOG.md`, 1).
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["unknown_future_key"], serde_json::json!({"a": 1}));
        assert_eq!(saved["volume"], 0.4_f32);
    }

    #[test]
    fn a_ui_value_from_a_newer_version_does_not_break_the_core_fields() {
        // A screen this version does not know: before, it made the whole file unreadable.
        let json = r#"{"volume": 0.3, "last_screen": {"kind": "podcasts"}}"#;
        let config: Config = serde_json::from_str(json).unwrap();
        assert_eq!(config.core.volume, 0.3);
        assert_eq!(config.ui["last_screen"], serde_json::json!({"kind": "podcasts"}));
    }

    #[test]
    fn ui_prefs_replace_their_keys_null_removes_and_the_rest_stays() {
        let ui = object(serde_json::json!({"panel_open": false, "gpui_theme": "dark", "queue_open": true}));
        let patch = object(serde_json::json!({"panel_open": true, "queue_open": null, "last_screen": "x"}));
        let merged = merge_ui(&ui, patch).expect("something changed");
        assert_eq!(
            Value::Object(merged.clone()),
            serde_json::json!({"panel_open": true, "gpui_theme": "dark", "last_screen": "x"}),
            "the other frontend's key survives"
        );
        let same = object(serde_json::json!({"panel_open": true, "queue_open": null}));
        assert_eq!(merge_ui(&merged, same), None, "nothing changes, no copy");
    }

    #[test]
    fn a_ui_pref_never_takes_the_name_of_a_core_field() {
        let patch = object(serde_json::json!({"volume": 3, "server": null, "api_base_url": "x", "own": 1}));
        let merged = merge_ui(&Map::new(), patch).expect("the frontend's own key goes in");
        assert_eq!(Value::Object(merged), serde_json::json!({"own": 1}));
        for key in ["volume", "server", "api_base_url", "queue", "search_history"] {
            assert!(is_core_key(key), "{key}");
        }
        for key in ["last_screen", "panel_open", "queue_open", "unknown_future_key"] {
            assert!(!is_core_key(key), "{key}");
        }
    }

    #[test]
    fn a_playlist_draws_its_own_image_else_the_first_cover_there_is() {
        let mut bare = track(1);
        bare.cover_url = None;
        let mut covered = track(2);
        covered.cover_url = Some("https://archive.org/c.jpg".into());
        let mut playlist = Playlist::new("Sera", vec![bare, covered]);
        assert_eq!(
            playlist.art_url().as_deref(),
            Some("https://archive.org/c.jpg"),
            "the first track with a cover"
        );
        playlist.cover = Some(PlaylistCover { url: "/v1/c/a.webp".into(), version: 2 });
        assert_eq!(playlist.art_url().as_deref(), Some("/v1/c/a.webp?v=2"), "the person's image wins");
        playlist.cover = None;
        playlist.tracks.clear();
        assert_eq!(playlist.art_url(), None);
    }

    #[test]
    fn a_playlist_image_round_trips_in_the_config_and_an_old_file_still_loads() {
        let mut playlist = Playlist::new("Sera", Vec::new());
        playlist.cover = Some(PlaylistCover { url: "/v1/c/a.webp".into(), version: 3 });
        let json = serde_json::to_value(&playlist).unwrap();
        assert_eq!(json["cover"]["url"], "/v1/c/a.webp");
        assert_eq!(serde_json::from_value::<Playlist>(json).unwrap(), playlist);
        let old = serde_json::json!({"id": playlist.id, "name": "Sera", "tracks": []});
        assert_eq!(serde_json::from_value::<Playlist>(old).unwrap().cover, None, "no field, no image");
        let plain = serde_json::to_value(Playlist::new("Senza", Vec::new())).unwrap();
        assert!(plain.get("cover").is_none(), "nothing written for a playlist without one");
    }

    #[test]
    fn a_playlist_never_repeats_a_track() {
        let mut playlist = Playlist::new("Sera", Vec::new());
        assert!(playlist.add(track(1)));
        assert!(!playlist.add(track(1)));
        assert_eq!(playlist.tracks.len(), 1);
    }

    #[test]
    fn removing_from_a_playlist_checks_the_position() {
        let mut playlist = Playlist::new("Sera", vec![track(1), track(2)]);
        assert!(!playlist.remove_at(5));
        assert!(playlist.remove_at(0));
        assert_eq!(playlist.tracks[0].id, track(2).id);
    }

    #[test]
    fn liking_twice_unlikes_and_the_newest_like_comes_first() {
        let mut liked = Vec::new();
        assert!(toggle_like(&mut liked, track(1)));
        assert!(toggle_like(&mut liked, track(2)));
        assert_eq!(liked[0].id, track(2).id);
        assert!(!toggle_like(&mut liked, track(2)));
        assert_eq!(liked.len(), 1);
    }

    #[test]
    fn a_listen_moves_the_track_to_the_front_without_repeats_and_is_capped() {
        let mut recent = Vec::new();
        for n in 1..=(MAX_RECENT as u128 + 5) {
            remember_listen(&mut recent, &track(n));
        }
        remember_listen(&mut recent, &track(40));
        assert_eq!((recent.len(), recent[0].id), (MAX_RECENT, track(40).id));
        assert_eq!(recent.iter().filter(|t| t.id == track(40).id).count(), 1);
    }

    #[test]
    fn missing_file_gives_defaults() {
        assert_eq!(load_from(&temp_dir().join("absent.json")), Config::default());
    }

    #[test]
    fn corrupted_file_is_kept_aside() {
        let dir = temp_dir();
        let path = dir.join("config.json");
        std::fs::write(&path, "{not json").unwrap();

        assert_eq!(load_from(&path), Config::default());
        assert!(dir.join("config.json.broken").exists());
    }

    #[test]
    fn out_of_range_volume_is_clamped() {
        let config = CoreConfig { volume: 4.0, ..CoreConfig::default() }.sanitize();
        assert_eq!(config.volume, 1.0);
    }

    #[test]
    fn unknown_fields_and_missing_fields_are_tolerated() {
        let config: Config = serde_json::from_str(r#"{"volume": 0.5, "future": true}"#).unwrap();
        assert_eq!((config.core.volume, config.core.server), (0.5, None));
        assert_eq!(Value::Object(config.ui), serde_json::json!({"future": true}));
    }

    #[test]
    fn a_legacy_default_address_is_not_a_choice() {
        for url in BUILTIN_API_URLS {
            let json = format!(r#"{{"api_base_url": "{url}/"}}"#);
            let config = serde_json::from_str::<CoreConfig>(&json).unwrap().sanitize();
            assert_eq!(config.server, None, "{url}");
        }
    }

    #[tokio::test]
    async fn a_legacy_custom_address_becomes_the_user_choice() {
        let path = temp_dir().join("config.json");
        std::fs::write(&path, r#"{"api_base_url": "https://music.example.org/"}"#).unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded.core.server.as_deref(), Some("https://music.example.org"));
        assert!(loaded.ui.is_empty(), "the old key is the core's, not a ui key");
        // Rewritten, the file no longer has the old key: the choice sits in `server`.
        write(&path, &loaded.core, &loaded.ui).await.unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved.get("api_base_url"), None);
        assert_eq!(saved["server"], "https://music.example.org");
    }

    #[test]
    fn no_choice_means_the_build_default() {
        let saved = serde_json::to_value(CoreConfig::default()).unwrap();
        assert_eq!(saved.get("server"), None);
        assert_eq!(normalize_server("  "), None);
        assert_eq!(normalize_server(&format!("{}/", default_api_url())), None);
        assert_eq!(normalize_server(" http://10.0.0.5:8080/ ").as_deref(), Some("http://10.0.0.5:8080"));
    }

    #[test]
    fn clerk_login_is_off_without_issuer() {
        // An empty issuer turns the login off; `CoreConfig::default()` instead takes the build's one.
        assert_eq!(clerk_app_from("", DEFAULT_OAUTH_PORT), None);
    }

    #[test]
    fn clerk_app_requires_https_issuer() {
        let config = CoreConfig {
            clerk_issuer: "http://x.clerk.accounts.dev".into(),
            clerk_client_id: "abc".into(),
            ..CoreConfig::default()
        };
        assert_eq!(config.clerk_app(), None);
    }

    #[test]
    fn clerk_app_trims_the_issuer() {
        let config = CoreConfig {
            clerk_issuer: " https://x.clerk.accounts.dev/ ".into(),
            clerk_client_id: "abc_1".into(),
            ..CoreConfig::default()
        };
        assert_eq!(config.clerk_app().map(|a| a.issuer), Some("https://x.clerk.accounts.dev".into()));
    }

    #[test]
    fn an_empty_clerk_field_takes_the_build_default() {
        assert_eq!(or_default("  ", "https://b.clerk.accounts.dev"), "https://b.clerk.accounts.dev");
        assert_eq!(or_default("https://a.clerk.accounts.dev", "https://b"), "https://a.clerk.accounts.dev");
    }

    #[test]
    fn privileged_oauth_port_falls_back_to_the_default() {
        let config = CoreConfig { oauth_port: 80, ..CoreConfig::default() };
        assert_eq!(config.sanitize().oauth_port, DEFAULT_OAUTH_PORT);
    }

    #[test]
    fn playlist_name_is_cleaned() {
        assert_eq!(clean_name("  Notte \n\t lunga  "), "Notte lunga");
    }

    #[test]
    fn empty_playlist_name_gets_a_default() {
        assert_eq!(clean_name("   "), "Nuova playlist");
    }

    #[tokio::test]
    async fn taste_exclusions_round_trip_and_omit_when_empty() {
        let default_json = serde_json::to_value(CoreConfig::default()).unwrap();
        assert!(default_json.get("excluded_taste_tracks").is_none());
        assert!(default_json.get("excluded_taste_playlists").is_none());

        let t1 = Uuid::from_u128(101);
        let p1 = Uuid::from_u128(202);
        let core = CoreConfig {
            excluded_taste_tracks: vec![t1, t1].into(),
            excluded_taste_playlists: vec![p1, p1].into(),
            ..CoreConfig::default()
        }
        .sanitize();
        assert_eq!(*core.excluded_taste_tracks, [t1]);
        assert_eq!(*core.excluded_taste_playlists, [p1]);

        let path = temp_dir().join("taste-exclusions.json");
        write(&path, &core, &Map::new()).await.unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded.core.excluded_taste_tracks, core.excluded_taste_tracks);
        assert_eq!(loaded.core.excluded_taste_playlists, core.excluded_taste_playlists);
    }

    #[test]
    fn taste_exclusion_lists_are_capped() {
        let ids = |base: u128| -> Vec<Uuid> {
            (0..taste::MAX_EXCLUDED as u128 + 10).map(|n| Uuid::from_u128(base + n)).collect()
        };
        let core = CoreConfig {
            excluded_taste_tracks: ids(1_000_000).into(),
            excluded_taste_playlists: ids(2_000_000).into(),
            ..CoreConfig::default()
        }
        .sanitize();
        assert_eq!(core.excluded_taste_tracks.len(), taste::MAX_EXCLUDED);
        assert_eq!(core.excluded_taste_playlists.len(), taste::MAX_EXCLUDED);
        assert_eq!(core.excluded_taste_tracks[0], Uuid::from_u128(1_000_000), "the newest, first, are kept");
    }

    #[tokio::test]
    async fn auto_eq_persists_when_true_and_preserves_manual_gains() {
        let default_eq = serde_json::to_value(eq::Settings::default()).unwrap();
        assert!(default_eq.get("auto_eq").is_none());

        let manual = [4.0, 3.0, 0.0, 0.0, -1.0, 0.0, 2.0, 2.0, 1.0, 0.0];
        let core = CoreConfig {
            equalizer: eq::Settings { enabled: true, auto_eq: true, gains: manual },
            ..CoreConfig::default()
        };
        let path = temp_dir().join("auto-eq.json");
        write(&path, &core, &Map::new()).await.unwrap();
        let loaded = load_from(&path);
        assert!(loaded.core.equalizer.enabled);
        assert!(loaded.core.equalizer.auto_eq);
        assert_eq!(loaded.core.equalizer.gains, manual);
    }

    #[test]
    fn now_panel_width_defaults_to_none_and_sanitizes() {
        let saved = serde_json::to_value(CoreConfig::default()).unwrap();
        assert!(saved.get("now_panel_width").is_none());

        let custom = CoreConfig { now_panel_width: Some(380.4), ..CoreConfig::default() }.sanitize();
        assert_eq!(custom.now_panel_width, Some(380.0));

        let too_small = CoreConfig { now_panel_width: Some(120.0), ..CoreConfig::default() }.sanitize();
        assert_eq!(too_small.now_panel_width, Some(260.0));

        let too_large = CoreConfig { now_panel_width: Some(900.0), ..CoreConfig::default() }.sanitize();
        assert_eq!(too_large.now_panel_width, Some(540.0));

        let bad = CoreConfig { now_panel_width: Some(f32::NAN), ..CoreConfig::default() }.sanitize();
        assert_eq!(bad.now_panel_width, None);
    }
}
