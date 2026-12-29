//! A connected account: the `sp_dc` cookie, the web player's short-lived access token (only in
//! memory), `spotify.json` (with the cached TOTP secret and GraphQL hashes), and what is read from
//! Spotify through GraphQL Pathfinder (`api-partner.spotify.com`, avoiding `api.spotify.com/v1`
//! REST 429 blocks on web-player tokens). What a set holds is kept for the session.
//!
//! Answers are read leniently: local files, podcast episodes, `null` entries and tracks without a
//! real Spotify identifier are skipped.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use crate::api::{MetaSearch, SourceItem, SourceKind, SourcePlaylist};
use crate::error::AppError;

use super::auth::{self, Credentials, NUANCE_FRESH_MS, StoredNuance, TokenError, TotpNuance, now_ms};
use super::{
    Endpoints, LIKED, SpotifyAccount, SpotifyLibrary, SpotifySet, TOP, clean_cookie, error, invalid_cookie,
    not_connected, offline, rate_limited, signed_out,
};

/// The page size for library and album queries.
const PAGE: usize = 50;
/// The page size for `fetchPlaylist`.
const PLAYLIST_PAGE: usize = 100;
/// Past this a list is cut: an answer that always promises another page must not be followed forever.
const MAX_ITEMS: usize = 20_000;
/// Total attempts for a transient 429, 5xx or network error (one try plus two retries).
const MAX_ATTEMPTS: usize = 3;
/// Initial retry backoff; doubles on the second retry (400 ms, 800 ms).
const INITIAL_BACKOFF: Duration = Duration::from_millis(400);
/// A longer `Retry-After` is not waited out: it is returned to the caller right away.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(3);
/// An access token is renewed this long before it expires.
const TOKEN_MARGIN_MS: u64 = 30_000;

/// Current persisted-query hashes; used first for zero-scrape cold start and refreshed from
/// `open.spotify.com` automatically whenever Spotify rotates a hash (HTTP 412 / `Invalid query
/// hash` / `PersistedQueryNotFound`).
fn static_hash(operation: &str) -> Option<&'static str> {
    match operation {
        "profileAttributes" => Some("08ffb4730af3746e04a8301396f20875dbbce10c75243803091a9274eacc8ac0"),
        "userTopContent" => Some("61b7353d3625780022dbc63d459eb64cd609e7e5e2a820f9160d65030efe2e15"),
        "getAlbum" => Some("0b6ce3511e1b02e4a40fa95440f992acbe85080eb308af9194322d708fc1914f"),
        "fetchPlaylist" => Some("5c94045b048151be305a86df3e5c339309cbe07082e2f7975dbf14b055b06e6b"),
        "fetchLibraryTracks" => Some("087278b20b743578a6262c2b0b4bcd20d879c503cc359a2285baf083ef944240"),
        "libraryV3" => Some("83c39c86ce0bd2f045ba068154ef1bf7a75483951fa1c7f1bf28a77b9540f38c"),
        "searchDesktop" => Some("dd4baf2c2759133c5422531bda654eadd8363589991778e0496abb8b9d9a40bc"),
        "searchTracks" => Some("b02683192a98dde7966b5e6655a79eeb62713eab703eda9902c932818dd52751"),
        "searchAlbums" => Some("202cb3305e31e5a0767ba7925f28bd728cf8f8b0217e6da43909056071cd70e9"),
        "searchArtists" => Some("7bf95d754fdbe32c8b161fbbe54d1ae50974900df4dce4c8f1afcbcad153224d"),
        "searchPlaylists" => Some("d520014e748f9ea44f7707d8df1819867ac1205e8b7f3e28f22fe5fc858921b1"),
        _ => None,
    }
}

/// Writes and removals of `spotify.json`, one at a time, shared by every account of the session.
pub(crate) type FileLock = Arc<tokio::sync::Mutex<()>>;

/// A connected account. Cloning it is cheap; `Debug` prints nothing.
#[derive(Clone)]
pub(crate) struct Client(Arc<Inner>);

struct Inner {
    http: reqwest::Client,
    endpoints: Endpoints,
    /// Normalized `sp_dc` cookie value; `None` for anonymous public reads (search, public albums/playlists).
    sp_dc: Option<String>,
    account: SpotifyAccount,
    file: Option<PathBuf>,
    lock: FileLock,
    /// The access token and its expiration timestamp (epoch ms).
    tokens: tokio::sync::Mutex<Option<(String, u64)>>,
    /// Serializes scraping the web-player bundle when hashes are missing.
    hash_refresh: tokio::sync::Mutex<()>,
    /// Cached TOTP secret and GraphQL hashes, persisted in `spotify.json`.
    cache: Mutex<Cache>,
    /// Disconnected or replaced: it makes no more requests and writes nothing.
    closed: AtomicBool,
    /// Spotify refused the saved cookie.
    expired: AtomicBool,
    /// The tracks of the sets read in this session.
    memory: Mutex<HashMap<String, Arc<[SourceItem]>>>,
}

#[derive(Default, Clone)]
struct Cache {
    nuance: Option<StoredNuance>,
    hashes: HashMap<String, String>,
    pack: Option<String>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Client([redacted])")
    }
}

impl PartialEq for Client {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// `spotify.json`.
#[derive(Serialize, Deserialize)]
struct Stored {
    sp_dc: String,
    account_id: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nuance: Option<StoredNuance>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    hashes: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pack: Option<String>,
}

impl Client {
    fn new(
        http: reqwest::Client,
        endpoints: Endpoints,
        sp_dc: Option<String>,
        account: SpotifyAccount,
        access: Option<(String, u64)>,
        cache: Cache,
        storage: (Option<PathBuf>, FileLock),
    ) -> Self {
        let (file, lock) = storage;
        Self(Arc::new(Inner {
            http,
            endpoints,
            sp_dc,
            account,
            file,
            lock,
            tokens: tokio::sync::Mutex::new(access),
            hash_refresh: tokio::sync::Mutex::new(()),
            cache: Mutex::new(cache),
            closed: AtomicBool::new(false),
            expired: AtomicBool::new(false),
            memory: Mutex::default(),
        }))
    }

    /// An anonymous web-player client for public catalog reads (search, albums, public playlists)
    /// without signing in.
    pub(crate) fn anonymous(endpoints: Endpoints) -> Result<Self, AppError> {
        let http = auth::http(&endpoints)?;
        let account = SpotifyAccount { id: String::new(), name: String::new() };
        Ok(Self::new(http, endpoints, None, account, None, Cache::default(), (None, FileLock::default())))
    }

    /// Exchanges the `sp_dc` cookie for a web-player access token (reusing a pre-warmed TOTP
    /// nuance when available so sign-in finishes in one round-trip) and asks Spotify who the
    /// account is. Nothing is written to disk yet ([`Client::persist`]).
    pub(crate) async fn connect_with_nuance(
        endpoints: Endpoints,
        cookie: String,
        cached_nuance: Option<StoredNuance>,
        file: Option<PathBuf>,
        lock: FileLock,
    ) -> Result<Self, AppError> {
        let sp_dc = clean_cookie(&cookie).ok_or_else(invalid_cookie)?;
        let http = auth::http(&endpoints)?;
        let mut cache = Cache { nuance: cached_nuance.clone(), ..Cache::default() };
        let (credentials, fresh_nuance) =
            fetch_token(&http, &endpoints, Some(&sp_dc), cached_nuance).await.map_err(|err| match err {
                TokenError::Rejected(err) | TokenError::Other(err) => err,
            })?;
        if let Some(nuance) = fresh_nuance {
            cache.nuance = Some(nuance);
        }
        // Read the profile via GraphQL Pathfinder (`profileAttributes`) instead of REST `/v1/me`,
        // which Spotify permanently rate-limits (HTTP 429) for web-player tokens.
        let access = Some((credentials.access_token, credentials.expiration_ms));
        let probe = Self::new(
            http.clone(),
            endpoints.clone(),
            Some(sp_dc.clone()),
            SpotifyAccount { id: String::new(), name: String::new() },
            access,
            cache,
            (None, FileLock::default()),
        );
        let gql = probe.gql_post(json!({}), "profileAttributes").await?;
        let profile = &gql["data"]["me"]["profile"];
        let id = text(&profile["username"])
            .or_else(|| {
                profile["uri"].as_str().and_then(|uri| uri.rsplit(':').next()).filter(|s| !s.is_empty())
            })
            .or_else(|| text(&profile["accountId"]))
            .ok_or(AppError::InvalidResponse)?;
        let name = text(&profile["name"]).unwrap_or(id);
        let account = SpotifyAccount { id: id.to_owned(), name: name.to_owned() };
        let final_access = probe.0.tokens.lock().await.clone();
        let final_cache = probe.0.cache.lock().map(|guard| guard.clone()).unwrap_or_default();
        Ok(Self::new(http, endpoints, Some(sp_dc), account, final_access, final_cache, (file, lock)))
    }

    /// Returns the currently cached TOTP nuance if still fresh, so another client (or login) can
    /// reuse it without re-fetching.
    pub(crate) fn cached_nuance(&self) -> Option<StoredNuance> {
        self.0
            .cache
            .lock()
            .ok()
            .and_then(|cache| cache.nuance.clone())
            .filter(|n| now_ms().saturating_sub(n.fetched_at) < NUANCE_FRESH_MS)
    }

    /// Pre-warms a fresh TOTP nuance in the background (e.g. while the listener types in the login
    /// popup), so exchanging `sp_dc` happens immediately afterward.
    pub(crate) async fn warm_nuance(endpoints: &Endpoints) -> Option<StoredNuance> {
        let http = auth::http(endpoints).ok()?;
        let (nuance, stored, _) = resolve_nuance(&http, endpoints, None).await.ok()?;
        Some(stored.unwrap_or(StoredNuance { v: nuance.v, s: nuance.s, fetched_at: now_ms() }))
    }

    /// The account saved on disk, if there is one that reads. Synchronous: done once, at startup.
    pub(crate) fn restore(endpoints: Endpoints, file: &Path, lock: FileLock) -> Option<Self> {
        let text = std::fs::read_to_string(file).ok()?;
        let stored: Stored = serde_json::from_str(&text).ok()?;
        let sp_dc = clean_cookie(&stored.sp_dc)?;
        if stored.account_id.is_empty() {
            return None;
        }
        let http = auth::http(&endpoints).ok()?;
        let account = SpotifyAccount { id: stored.account_id, name: stored.name };
        let cache = Cache { nuance: stored.nuance, hashes: stored.hashes, pack: stored.pack };
        Some(Self::new(http, endpoints, Some(sp_dc), account, None, cache, (Some(file.to_owned()), lock)))
    }

    pub(crate) fn is_authenticated(&self) -> bool {
        self.0.sp_dc.is_some()
    }

    pub(crate) fn account(&self) -> &SpotifyAccount {
        &self.0.account
    }

    /// Disconnected or replaced by another account.
    pub(crate) fn close(&self) {
        self.0.closed.store(true, Ordering::SeqCst);
    }

    fn closed(&self) -> bool {
        self.0.closed.load(Ordering::SeqCst)
    }

    /// Spotify refused the saved cookie: the file is gone and the listener has to connect again.
    pub(crate) fn expired(&self) -> bool {
        self.0.expired.load(Ordering::SeqCst)
    }

    /// The next reads go to Spotify again.
    pub(crate) fn forget_memory(&self) {
        if let Ok(mut memory) = self.0.memory.lock() {
            memory.clear();
        }
    }

    // ---------- Tokens, cache and file ----------

    /// Saves the account and cached web-player metadata. A write error only costs a new sign-in at
    /// the next start.
    pub(crate) async fn persist(&self) {
        self.write().await;
    }

    async fn write(&self) {
        let (Some(path), Some(sp_dc)) = (&self.0.file, &self.0.sp_dc) else { return };
        let _held = self.0.lock.lock().await;
        if self.closed() {
            return;
        }
        let cache = self.0.cache.lock().map(|guard| guard.clone()).unwrap_or_default();
        let stored = Stored {
            sp_dc: sp_dc.clone(),
            account_id: self.0.account.id.clone(),
            name: self.0.account.name.clone(),
            nuance: cache.nuance,
            hashes: cache.hashes,
            pack: cache.pack,
        };
        let Ok(json) = serde_json::to_vec(&stored) else { return };
        let _ = write_private(path, &json).await;
    }

    /// The access token, renewed when it is about to expire or when it is `refused`, the one Spotify
    /// has just turned down. One renewal at a time.
    async fn access(&self, refused: Option<&str>) -> Result<String, AppError> {
        let mut tokens = self.0.tokens.lock().await;
        if self.closed() {
            return Err(if self.expired() { signed_out() } else { not_connected() });
        }
        if let Some((token, expiration_ms)) = &*tokens
            && refused != Some(token.as_str())
            && now_ms().saturating_add(TOKEN_MARGIN_MS) < *expiration_ms
        {
            return Ok(token.clone());
        }
        let cached_nuance = self.0.cache.lock().ok().and_then(|cache| cache.nuance.clone());
        let (credentials, scraped_nuance) = match fetch_token(
            &self.0.http,
            &self.0.endpoints,
            self.0.sp_dc.as_deref(),
            cached_nuance,
        )
        .await
        {
            Ok(pair) => pair,
            Err(TokenError::Other(err)) => return Err(err),
            Err(TokenError::Rejected(err)) => {
                if self.0.sp_dc.is_some() {
                    // Unless it was closed meanwhile: then the file is another account's.
                    if !self.0.closed.swap(true, Ordering::SeqCst) {
                        self.0.expired.store(true, Ordering::SeqCst);
                        forget(self.0.file.clone(), Arc::clone(&self.0.lock)).await;
                    }
                    return Err(signed_out());
                }
                return Err(err);
            }
        };
        if let Some(nuance) = scraped_nuance {
            if let Ok(mut cache) = self.0.cache.lock() {
                cache.nuance = Some(nuance);
            }
            self.write().await;
        }
        let token = credentials.access_token.clone();
        *tokens = Some((credentials.access_token, credentials.expiration_ms));
        Ok(token)
    }

    async fn gql_hash(&self, operation: &str, force_scrape: bool) -> Result<String, AppError> {
        if !force_scrape {
            if let Some(hash) =
                self.0.cache.lock().ok().and_then(|cache| cache.hashes.get(operation).cloned())
            {
                return Ok(hash);
            }
            if let Some(hash) = static_hash(operation) {
                return Ok(hash.to_owned());
            }
        }
        let _guard = self.0.hash_refresh.lock().await;
        if let Some(hash) = self.0.cache.lock().ok().and_then(|cache| cache.hashes.get(operation).cloned()) {
            return Ok(hash);
        }
        self.refresh_gql_hashes(operation).await;
        if let Some(hash) = self.0.cache.lock().ok().and_then(|cache| cache.hashes.get(operation).cloned()) {
            return Ok(hash);
        }
        static_hash(operation).map(str::to_owned).ok_or(AppError::InvalidResponse)
    }

    /// Scrapes the current web-player bundle for persisted-query hashes unless this bundle was
    /// already scraped with the needed operation by this version of the core.
    async fn refresh_gql_hashes(&self, operation: &str) {
        let Ok(url) = auth::find_web_player_pack(&self.0.http, &self.0.endpoints).await else { return };
        let mark = auth::pack_mark(&url);
        let unchanged = self.0.cache.lock().ok().is_some_and(|cache| {
            cache.hashes.contains_key(operation) && cache.pack.as_deref() == Some(mark.as_str())
        });
        if unchanged {
            let touched = self.0.cache.lock().ok().is_some_and(|mut cache| {
                if let Some(nuance) = &mut cache.nuance {
                    nuance.fetched_at = now_ms();
                    true
                } else {
                    false
                }
            });
            if touched {
                self.write().await;
            }
            return;
        }
        let Ok(scraped) = auth::scrape_pack(&self.0.http, &url, Some(operation)).await else { return };
        let updated = self.0.cache.lock().ok().is_some_and(|mut cache| {
            let mut changed = false;
            if !scraped.hashes.is_empty() {
                cache.hashes.extend(scraped.hashes);
                if scraped.whole {
                    cache.pack = Some(mark);
                }
                changed = true;
            }
            if let Some(nuance) = scraped.nuance {
                cache.nuance = Some(StoredNuance { v: nuance.v, s: nuance.s, fetched_at: now_ms() });
                changed = true;
            }
            changed
        });
        if updated {
            self.write().await;
        }
    }

    async fn gql_post(&self, variables: Value, operation: &str) -> Result<Value, AppError> {
        let mut retried_hash = false;
        loop {
            let hash = self.gql_hash(operation, retried_hash).await?;
            let payload = json!({
                "variables": variables,
                "operationName": operation,
                "extensions": {
                    "persistedQuery": {
                        "version": 1,
                        "sha256Hash": hash,
                    }
                }
            });
            let token = self.access(None).await?;
            let mut reply = gql_request(&self.0.http, &self.0.endpoints, &token, &payload).await?;
            if reply.status == 401 {
                let token = self.access(Some(&token)).await?;
                reply = gql_request(&self.0.http, &self.0.endpoints, &token, &payload).await?;
            }
            if !retried_hash && is_stale_hash(reply.status, &reply.body) {
                retried_hash = true;
                if let Ok(mut cache) = self.0.cache.lock()
                    && cache.hashes.get(operation).is_none_or(|cached| cached == &hash)
                {
                    cache.hashes.remove(operation);
                    cache.pack = None;
                }
                continue;
            }
            let body = reply.body()?;
            if let Some(message) = gql_error_message(&body) {
                return Err(error(400, "spotify", message));
            }
            return Ok(body);
        }
    }

    // ---------- What is read ----------

    /// Searches Spotify's catalog via GraphQL `searchDesktop` (works anonymously or signed in).
    pub(crate) async fn search(&self, query: &str) -> Result<MetaSearch, AppError> {
        let variables = json!({
            "searchTerm": query,
            "offset": 0,
            "limit": 10,
            "numberOfTopResults": 5,
            "includeAudiobooks": false,
            "includeArtistHasConcertsField": false,
            "includePreReleases": false,
            "includeLocalConcertsField": false,
            "includeAuthors": false,
        });
        let gql = self.gql_post(variables, "searchDesktop").await?;
        let data = &gql["data"]["searchV2"];
        let tracks = search_tracks(&data["tracksV2"]);
        let mut lists = search_albums(&data["albumsV2"]);
        lists.extend(search_playlists(&data["playlists"]));
        Ok(MetaSearch { tracks, artists: Vec::new(), lists })
    }

    /// The liked songs' count, the playlists and the saved albums.
    pub(crate) async fn library(&self) -> Result<SpotifyLibrary, AppError> {
        let liked_gql = self.gql_post(json!({ "offset": 0, "limit": 1 }), "fetchLibraryTracks").await?;
        let liked = count(&liked_gql["data"]["me"]["library"]["tracks"]["totalCount"]).unwrap_or(0);
        let playlists = self.library_sets("Playlists", playlist_set).await?;
        let albums = self.library_sets("Albums", album_set).await?;
        Ok(SpotifyLibrary { liked, playlists, albums })
    }

    async fn library_sets<F>(&self, filter: &str, parse: F) -> Result<Vec<SpotifySet>, AppError>
    where
        F: Fn(&Value) -> Option<SpotifySet>,
    {
        let mut all = Vec::new();
        let mut offset = 0usize;
        loop {
            let variables = json!({
                "filters": [filter],
                "order": Value::Null,
                "textFilter": "",
                "features": ["LIKED_SONGS", "YOUR_EPISODES_V2", "PRERELEASES", "EVENTS"],
                "limit": PAGE,
                "offset": offset,
                "flatten": false,
                "expandedFolders": [],
                "folderUri": Value::Null,
                "includeFoldersWhenFlattening": true,
            });
            let gql = self.gql_post(variables, "libraryV3").await?;
            let data = &gql["data"]["me"]["libraryV3"];
            let total = count(&data["totalCount"]).unwrap_or(0);
            let Some(items) = data["items"].as_array() else { return Err(AppError::InvalidResponse) };
            let batch_len = items.len();
            all.extend(items.iter().filter_map(&parse));
            let current_offset = count(&data["pagingInfo"]["offset"]).unwrap_or(offset);
            let current_limit = count(&data["pagingInfo"]["limit"]).unwrap_or(PAGE).max(1);
            offset = current_offset.saturating_add(current_limit);
            if batch_len == 0 || offset >= total || all.len() >= MAX_ITEMS {
                return Ok(all);
            }
        }
    }

    /// The tracks of a set: `liked`, `top`, `playlist/<id>` or `album/<id>`. With `fresh` the session's
    /// memory is not used.
    pub(crate) async fn set(&self, id: &str, fresh: bool) -> Result<Vec<SourceItem>, AppError> {
        if self.closed() {
            return Err(if self.expired() { signed_out() } else { not_connected() });
        }
        let kept = self.0.memory.lock().ok().and_then(|memory| memory.get(id).cloned());
        if let Some(items) = kept.filter(|_| !fresh) {
            return Ok(items.to_vec());
        }
        let items = match id.split_once('/') {
            None if id == LIKED => {
                if !self.is_authenticated() {
                    return Err(not_connected());
                }
                self.liked_tracks().await?
            }
            None if id == TOP => {
                if !self.is_authenticated() {
                    return Err(not_connected());
                }
                self.top_tracks().await?
            }
            Some(("playlist", number)) if is_id(number) => self.playlist_tracks(number).await?,
            Some(("album", number)) if is_id(number) => self.album_tracks(number).await?,
            _ => return Err(AppError::InvalidResponse),
        };
        if let Ok(mut memory) = self.0.memory.lock() {
            memory.insert(id.to_owned(), Arc::from(items.clone()));
        }
        Ok(items)
    }

    async fn top_tracks(&self) -> Result<Vec<SourceItem>, AppError> {
        for range in ["MID_TERM", "SHORT_TERM"] {
            let variables = json!({
                "includeTopArtists": false,
                "topArtistsInput": { "offset": 0, "limit": 0, "sortBy": "AFFINITY", "timeRange": range },
                "includeTopTracks": true,
                "topTracksInput": { "offset": 0, "limit": PAGE, "sortBy": "AFFINITY", "timeRange": range },
            });
            let gql = self.gql_post(variables, "userTopContent").await?;
            let tracks: Vec<SourceItem> = gql["data"]["me"]["profile"]["topTracks"]["items"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| gql_track(item.get("data").unwrap_or(item), None))
                        .collect()
                })
                .unwrap_or_default();
            if !tracks.is_empty() || range == "SHORT_TERM" {
                return Ok(tracks);
            }
        }
        Ok(Vec::new())
    }

    async fn liked_tracks(&self) -> Result<Vec<SourceItem>, AppError> {
        let mut all = Vec::new();
        let mut offset = 0usize;
        loop {
            let variables = json!({ "offset": offset, "limit": PAGE });
            let gql = self.gql_post(variables, "fetchLibraryTracks").await?;
            let data = &gql["data"]["me"]["library"]["tracks"];
            let total = count(&data["totalCount"]).unwrap_or(0);
            let Some(items) = data["items"].as_array() else { return Err(AppError::InvalidResponse) };
            let batch_len = items.len();
            all.extend(
                items
                    .iter()
                    .filter(|item| item["__typename"].as_str() == Some("UserLibraryTrackResponse"))
                    .filter_map(|item| gql_track(&item["track"], None)),
            );
            let current_offset = count(&data["pagingInfo"]["offset"]).unwrap_or(offset);
            let current_limit = count(&data["pagingInfo"]["limit"]).unwrap_or(PAGE).max(1);
            offset = current_offset.saturating_add(current_limit);
            if batch_len == 0 || offset >= total || all.len() >= MAX_ITEMS {
                return Ok(all);
            }
        }
    }

    async fn playlist_tracks(&self, id: &str) -> Result<Vec<SourceItem>, AppError> {
        let uri = format!("spotify:playlist:{id}");
        let mut all = Vec::new();
        let mut offset = 0usize;
        loop {
            let variables = json!({
                "uri": uri,
                "offset": offset,
                "limit": PLAYLIST_PAGE,
                "enableWatchFeedEntrypoint": false,
            });
            let gql = self.gql_post(variables, "fetchPlaylist").await?;
            let data = &gql["data"]["playlistV2"];
            if data.is_null() || data["__typename"].as_str() != Some("Playlist") {
                return Err(error(404, "spotify", "Su Spotify questo contenuto non c'è più."));
            }
            let total = count(&data["content"]["totalCount"]).unwrap_or(0);
            let Some(items) = data["content"]["items"].as_array() else {
                return Err(AppError::InvalidResponse);
            };
            let batch_len = items.len();
            for item in items {
                let track =
                    item.get("itemV2").or_else(|| item.get("item")).and_then(|value| value.get("data"));
                if let Some(track) = track.and_then(|value| gql_track(value, None)) {
                    all.push(track);
                }
            }
            offset = offset.saturating_add(PLAYLIST_PAGE);
            if batch_len == 0 || offset >= total || all.len() >= MAX_ITEMS {
                return Ok(all);
            }
        }
    }

    async fn album_tracks(&self, id: &str) -> Result<Vec<SourceItem>, AppError> {
        let uri = format!("spotify:album:{id}");
        let mut all = Vec::new();
        let mut offset = 0usize;
        loop {
            let variables = json!({
                "uri": uri,
                "locale": "en",
                "offset": offset,
                "limit": PAGE,
            });
            let gql = self.gql_post(variables, "getAlbum").await?;
            let data = &gql["data"]["albumUnion"];
            if data.is_null() || data["__typename"].as_str() != Some("Album") {
                return Err(error(404, "spotify", "Su Spotify questo contenuto non c'è più."));
            }
            let cover = image(&data["coverArt"]["sources"]);
            let total = count(&data["tracksV2"]["totalCount"]).unwrap_or(0);
            let Some(items) = data["tracksV2"]["items"].as_array() else {
                return Err(AppError::InvalidResponse);
            };
            let batch_len = items.len();
            for item in items {
                if let Some(track) = gql_track(&item["track"], cover.as_deref()) {
                    all.push(track);
                }
            }
            offset = offset.saturating_add(PAGE);
            if batch_len == 0 || offset >= total || all.len() >= MAX_ITEMS {
                return Ok(all);
            }
        }
    }
}

/// Resolves the TOTP secret and server time concurrently, then asks `open.spotify.com` for a
/// web-player access token. Races the fast fallback gist against the web-player bundle on a cold
/// start, retrying with the bundle if a gist nuance is ever rejected.
async fn fetch_token(
    http: &reqwest::Client,
    endpoints: &Endpoints,
    sp_dc: Option<&str>,
    cached_nuance: Option<StoredNuance>,
) -> Result<(Credentials, Option<StoredNuance>), TokenError> {
    let (nuance, server_time) = tokio::join!(
        resolve_nuance(http, endpoints, cached_nuance),
        auth::fetch_server_time(http, endpoints),
    );
    let (nuance, stored, from_gist) = nuance.map_err(TokenError::Other)?;
    let server_time = server_time.map_err(TokenError::Other)?;
    let totp = auth::generate_totp(&nuance.s, server_time).map_err(TokenError::Other)?;
    match auth::request_token(http, endpoints, sp_dc, &totp, nuance.v).await {
        Ok(credentials) => Ok((credentials, stored)),
        Err(first_err) if from_gist => {
            // If the fast gist nuance was stale, fall back to scraping the live web-player bundle once.
            let Ok(bundle_nuance) = auth::web_player_nuance(http, endpoints).await else {
                return Err(first_err);
            };
            let fresh_time = auth::fetch_server_time(http, endpoints).await.unwrap_or(server_time);
            let totp = auth::generate_totp(&bundle_nuance.s, fresh_time).map_err(TokenError::Other)?;
            let credentials = auth::request_token(http, endpoints, sp_dc, &totp, bundle_nuance.v).await?;
            let saved = StoredNuance { v: bundle_nuance.v, s: bundle_nuance.s, fetched_at: now_ms() };
            Ok((credentials, Some(saved)))
        }
        Err(err) => Err(err),
    }
}

async fn resolve_nuance(
    http: &reqwest::Client,
    endpoints: &Endpoints,
    cached: Option<StoredNuance>,
) -> Result<(TotpNuance, Option<StoredNuance>, bool), AppError> {
    if let Some(stored) = &cached
        && now_ms().saturating_sub(stored.fetched_at) < NUANCE_FRESH_MS
    {
        return Ok((TotpNuance { v: stored.v, s: stored.s.clone() }, None, false));
    }
    if let Some((nuance, from_gist)) = race_nuance(http, endpoints).await {
        let stored = StoredNuance { v: nuance.v, s: nuance.s.clone(), fetched_at: now_ms() };
        return Ok((nuance, Some(stored), from_gist));
    }
    if let Some(stored) = cached {
        return Ok((TotpNuance { v: stored.v, s: stored.s }, None, false));
    }
    Err(offline())
}

/// Runs the fast GitHub gist lookup (~150 ms) and the authoritative web-player bundle scrape
/// concurrently, returning whichever yields a valid nuance first.
async fn race_nuance(http: &reqwest::Client, endpoints: &Endpoints) -> Option<(TotpNuance, bool)> {
    let web = auth::web_player_nuance(http, endpoints);
    let gist = auth::gist_nuance(http, endpoints);
    tokio::pin!(web, gist);
    let mut web_done = false;
    let mut gist_done = false;
    while !web_done || !gist_done {
        tokio::select! {
            res = &mut web, if !web_done => {
                web_done = true;
                if let Ok(nuance) = res {
                    return Some((nuance, false));
                }
            }
            res = &mut gist, if !gist_done => {
                gist_done = true;
                if let Ok(nuance) = res {
                    return Some((nuance, true));
                }
            }
        }
    }
    None
}

// ---------- HTTP and retry ----------

struct Reply {
    status: u16,
    body: Value,
}

impl Reply {
    fn body(self) -> Result<Value, AppError> {
        let message = match self.status {
            200..=299 if self.body.is_null() => return Err(AppError::InvalidResponse),
            200..=299 => return Ok(self.body),
            401 => "Spotify ha rifiutato l'accesso: collega di nuovo l'account.",
            403 => "Spotify non permette questa operazione a questo account.",
            404 => "Su Spotify questo contenuto non c'è più.",
            429 => return Err(rate_limited()),
            500.. => "Spotify non risponde. Riprova tra poco.",
            _ => "Spotify ha rifiutato la richiesta.",
        };
        Err(error(self.status, "spotify", message))
    }
}

fn is_stale_hash(status: u16, body: &Value) -> bool {
    if status == 412 {
        return true;
    }
    let message = body.as_str().or_else(|| gql_error_message(body)).unwrap_or("");
    message.contains("PersistedQueryNotFound") || message.contains("Invalid query hash")
}

fn gql_error_message(body: &Value) -> Option<&str> {
    if let Some(first) = body["errors"].as_array().and_then(|errors| errors.first()) {
        return first["message"].as_str().filter(|m| !m.is_empty()).or(Some("Errore Spotify."));
    }
    body["error"]["message"].as_str().filter(|m| !m.is_empty())
}

async fn gql_request(
    http: &reqwest::Client,
    endpoints: &Endpoints,
    token: &str,
    payload: &Value,
) -> Result<Reply, AppError> {
    send_with_retry(|| {
        http.post(&endpoints.gql)
            .bearer_auth(token)
            .header("App-Platform", "WebPlayer")
            .header("Accept", "application/json")
            .header("Origin", "https://open.spotify.com")
            .header("Referer", "https://open.spotify.com/")
            .json(payload)
    })
    .await
}

/// Sends a request, retrying transient 429, 5xx and network errors up to [`MAX_ATTEMPTS`] times
/// with exponential backoff (400 ms, 800 ms). A `Retry-After` longer than [`MAX_RETRY_AFTER`] is
/// not waited out.
async fn send_with_retry<F>(build: F) -> Result<Reply, AppError>
where
    F: Fn() -> reqwest::RequestBuilder,
{
    let mut backoff = INITIAL_BACKOFF;
    for attempt in 0..MAX_ATTEMPTS {
        let last = attempt + 1 == MAX_ATTEMPTS;
        match build().send().await {
            Ok(response) => {
                let status = response.status().as_u16();
                let retry_after = response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|value| value.to_str().ok()?.trim().parse::<u64>().ok())
                    .map(Duration::from_secs);
                if status == 429 {
                    if let Some(wait) = retry_after
                        && wait > MAX_RETRY_AFTER
                    {
                        let body = response.json().await.unwrap_or_default();
                        return Ok(Reply { status, body });
                    }
                    if !last {
                        let wait = retry_after.unwrap_or(backoff);
                        tokio::time::sleep(wait).await;
                        backoff *= 2;
                        continue;
                    }
                } else if (500..600).contains(&status) && !last {
                    tokio::time::sleep(backoff).await;
                    backoff *= 2;
                    continue;
                }
                let body: Value = response.json().await.unwrap_or_default();
                return Ok(Reply { status, body });
            }
            Err(_) if !last => {
                tokio::time::sleep(backoff).await;
                backoff *= 2;
            }
            Err(_) => return Err(offline()),
        }
    }
    Err(offline())
}

/// Removes `spotify.json`, if there is one.
pub(crate) async fn forget(file: Option<PathBuf>, lock: FileLock) {
    let Some(path) = file else { return };
    let _held = lock.lock().await;
    let _ = tokio::fs::remove_file(&path).await;
}

/// Through a temporary file readable only by the user (0600 on Unix; on Windows the profile folder is
/// already private), then renamed over the real one.
async fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let temp = path.with_extension("json.tmp");
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&temp).await?;
    // A temporary file left behind may have had wider permissions.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600)).await?;
    }
    file.write_all(bytes).await?;
    file.sync_all().await?;
    drop(file);
    tokio::fs::rename(&temp, path).await
}

// ---------- Reading the answers ----------

/// Spotify's identifiers are letters and digits: nothing else goes into a path or URI.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn id_from_uri(uri: &str) -> Option<&str> {
    if uri.starts_with("spotify:local:") {
        return None;
    }
    uri.rsplit(':').next().filter(|id| is_id(id))
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.is_empty())
}

fn count(value: &Value) -> Option<usize> {
    value.as_u64().and_then(|n| usize::try_from(n).ok())
}

/// The highest-resolution picture Spotify offers (e.g. 640 px), otherwise the first.
fn image(images: &Value) -> Option<String> {
    let images = images.as_array()?;
    images
        .iter()
        .filter(|image| text(&image["url"]).is_some())
        .max_by_key(|image| image["width"].as_u64().unwrap_or(0))
        .or_else(|| images.first())
        .and_then(|image| text(&image["url"]))
        .map(str::to_owned)
}

/// Playlist covers in GraphQL sit under `images.items[].sources[]`.
fn nested_image(images: &Value) -> Option<String> {
    let items = images["items"].as_array()?;
    let sources: Vec<Value> = items
        .iter()
        .filter_map(|item| item["sources"].as_array())
        .flat_map(|sources| sources.iter().cloned())
        .collect();
    image(&Value::Array(sources))
}

fn first_gql_artist(value: &Value) -> Option<&str> {
    value["items"].as_array()?.iter().find_map(|artist| text(&artist["profile"]["name"]))
}

/// A GraphQL track that can be looked for in the catalogue; `None` for local files, episodes and
/// tracks without a real Spotify id.
fn gql_track(value: &Value, cover: Option<&str>) -> Option<SourceItem> {
    let (track, parent_uri) = if value.get("data").is_some_and(Value::is_object) {
        (&value["data"], value.get("uri").or_else(|| value.get("_uri")))
    } else {
        (value, None)
    };
    if let Some(kind) = track["__typename"].as_str()
        && kind != "Track"
    {
        return None;
    }
    let uri = track.get("uri").or_else(|| track.get("_uri")).or(parent_uri).and_then(Value::as_str)?;
    let id = id_from_uri(uri)?.to_owned();
    let title = text(&track["name"])?.to_owned();
    let artist = first_gql_artist(&track["artists"])
        .or_else(|| first_gql_artist(&track["firstArtist"]))
        .unwrap_or_default()
        .to_owned();
    let duration_ms = track["duration"]["totalMilliseconds"]
        .as_u64()
        .or_else(|| track["trackDuration"]["totalMilliseconds"].as_u64())
        .or_else(|| track["duration_ms"].as_u64())
        .or_else(|| track["durationMs"].as_u64());
    let cover_url = image(&track["albumOfTrack"]["coverArt"]["sources"]).or_else(|| cover.map(str::to_owned));
    Some(SourceItem { source: SourceKind::Spotify, id, title, artist, duration_ms, cover_url })
}

fn playlist_set(item: &Value) -> Option<SpotifySet> {
    if item["item"]["__typename"].as_str() != Some("PlaylistResponseWrapper")
        || item["item"]["data"]["__typename"].as_str() != Some("Playlist")
    {
        return None;
    }
    let data = &item["item"]["data"];
    let uri = item["item"]["_uri"].as_str().or_else(|| data["uri"].as_str())?;
    let id = id_from_uri(uri)?;
    let sheet = SourcePlaylist {
        source: SourceKind::Spotify,
        id: format!("playlist/{id}"),
        title: text(&data["name"]).unwrap_or("Playlist").to_owned(),
        owner: text(&data["ownerV2"]["data"]["name"]).unwrap_or_default().to_owned(),
        cover_url: nested_image(&data["images"]),
        kind: "playlist".to_owned(),
        released_on: None,
    };
    Some(SpotifySet { sheet, count: None, open: true })
}

fn album_set(item: &Value) -> Option<SpotifySet> {
    if item["item"]["__typename"].as_str() != Some("AlbumResponseWrapper")
        || item["item"]["data"]["__typename"].as_str() != Some("Album")
    {
        return None;
    }
    let data = &item["item"]["data"];
    let uri = item["item"]["_uri"].as_str().or_else(|| data["uri"].as_str())?;
    let id = id_from_uri(uri)?;
    let sheet = SourcePlaylist {
        source: SourceKind::Spotify,
        id: format!("album/{id}"),
        title: text(&data["name"])?.to_owned(),
        owner: first_gql_artist(&data["artists"]).unwrap_or_default().to_owned(),
        cover_url: image(&data["coverArt"]["sources"]),
        kind: "album".to_owned(),
        released_on: None,
    };
    Some(SpotifySet { sheet, count: None, open: true })
}

fn search_tracks(tracks_data: &Value) -> Vec<SourceItem> {
    tracks_data["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item["item"]["__typename"].as_str() == Some("TrackResponseWrapper")
                        && item["item"]["data"]["__typename"].as_str() == Some("Track")
                })
                .filter_map(|item| gql_track(&item["item"]["data"], None))
                .collect()
        })
        .unwrap_or_default()
}

fn search_albums(albums_data: &Value) -> Vec<SourcePlaylist> {
    albums_data["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item["__typename"].as_str() == Some("AlbumResponseWrapper")
                        && item["data"]["__typename"].as_str() == Some("Album")
                })
                .filter_map(|item| {
                    let data = &item["data"];
                    let uri = data["uri"].as_str()?;
                    let id = id_from_uri(uri)?;
                    let released_on = data["date"]["year"].as_u64().map(|year| year.to_string());
                    let kind =
                        text(&data["type"]).map(str::to_ascii_lowercase).unwrap_or_else(|| "album".into());
                    Some(SourcePlaylist {
                        source: SourceKind::Spotify,
                        id: format!("album/{id}"),
                        title: text(&data["name"])?.to_owned(),
                        owner: first_gql_artist(&data["artists"]).unwrap_or_default().to_owned(),
                        cover_url: image(&data["coverArt"]["sources"]),
                        kind,
                        released_on,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn search_playlists(playlists_data: &Value) -> Vec<SourcePlaylist> {
    playlists_data["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item["__typename"].as_str() == Some("PlaylistResponseWrapper")
                        && item["data"]["__typename"].as_str() == Some("Playlist")
                })
                .filter_map(|item| {
                    let data = &item["data"];
                    let uri = data["uri"].as_str()?;
                    let id = id_from_uri(uri)?;
                    Some(SourcePlaylist {
                        source: SourceKind::Spotify,
                        id: format!("playlist/{id}"),
                        title: text(&data["name"])?.to_owned(),
                        owner: text(&data["ownerV2"]["data"]["name"]).unwrap_or_default().to_owned(),
                        cover_url: nested_image(&data["images"]),
                        kind: "playlist".to_owned(),
                        released_on: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::spotify::fake::{self, ok, reply};

    const COOKIE: &str = "AQtest-cookie-1234567890";
    const TEST_BUNDLE_JS: &str = r#"x=1;ej=[{secret:'Ab9_x"z',version:7}].map(e=>e)"#;

    fn token_reply(access: &str) -> String {
        let exp = now_ms() + 3_600_000;
        ok(&format!(
            r#"{{"clientId":"c","accessToken":"{access}","accessTokenExpirationTimestampMs":{exp},"isAnonymous":false}}"#
        ))
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("psytify-spotify-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A saved account with a fresh cached nuance and no access token yet, as after a restart.
    fn saved(dir: &Path, endpoints: &Endpoints) -> Client {
        let file = dir.join("spotify.json");
        let stored = Stored {
            sp_dc: COOKIE.to_owned(),
            account_id: "me".to_owned(),
            name: "Io".to_owned(),
            nuance: Some(StoredNuance {
                v: 7,
                s: "G4ZDCMBUGUYDQMZRGE3TINBRGE3Q".to_owned(),
                fetched_at: now_ms(),
            }),
            hashes: HashMap::new(),
            pack: None,
        };
        std::fs::write(&file, serde_json::to_string(&stored).unwrap()).unwrap();
        Client::restore(endpoints.clone(), &file, FileLock::default()).expect("a saved account")
    }

    fn gql_op(request: &str) -> String {
        serde_json::from_str::<Value>(fake::body(request))
            .ok()
            .and_then(|v| v["operationName"].as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    fn gql_vars(request: &str) -> Value {
        serde_json::from_str::<Value>(fake::body(request))
            .ok()
            .map(|v| v["variables"].clone())
            .unwrap_or(Value::Null)
    }

    #[tokio::test]
    async fn connect_scrapes_nuance_exchanges_cookie_and_saves_privately() {
        let spotify = fake::start_handler(|req| match fake::path(req) {
            "/" => ok(r#"<script src="/web-player/web-player.abc123.js"></script>"#),
            "/web-player/web-player.abc123.js" => ok(TEST_BUNDLE_JS),
            "/api/server-time" => ok(r#"{"serverTime":1700000000}"#),
            "/api/token" => {
                assert!(req.contains(&format!("sp_dc={COOKIE};")));
                assert!(fake::target(req).contains("totpVer=7"));
                token_reply("access-one")
            }
            "/gql" => {
                assert!(req.to_ascii_lowercase().contains("authorization: bearer access-one"));
                assert_eq!(gql_op(req), "profileAttributes");
                ok(r#"{"data":{"me":{"profile":{"uri":"spotify:user:me","username":"me","name":"Io"}}}}"#)
            }
            _ => reply(404, "", "{}"),
        })
        .await;

        let dir = temp_dir("connect");
        let file = dir.join("spotify.json");
        let client = Client::connect_with_nuance(
            spotify.endpoints.clone(),
            format!(" sp_dc={COOKIE}; "),
            None,
            Some(file.clone()),
            FileLock::default(),
        )
        .await
        .unwrap();
        assert_eq!(client.account(), &SpotifyAccount { id: "me".into(), name: "Io".into() });
        assert_eq!(format!("{client:?}"), "Client([redacted])");

        client.persist().await;
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains(COOKIE));
        assert!(saved.contains("G4ZDCMBUGUYDQMZRGE3TINBRGE3Q"));
        assert!(!saved.contains("access-one"), "the access token stays in memory");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_refused_cookie_signs_out_and_removes_the_file() {
        let spotify = fake::start_handler(|req| match fake::path(req) {
            "/api/server-time" => ok(r#"{"serverTime":1700000000}"#),
            "/api/token" => ok(r#"{"accessToken":"anon","accessTokenExpirationTimestampMs":9999999999999,"isAnonymous":true}"#),
            _ => reply(404, "", "{}"),
        })
        .await;
        let dir = temp_dir("expired");
        let client = saved(&dir, &spotify.endpoints);
        assert_eq!(client.set(LIKED, false).await, Err(signed_out()));
        assert!(client.expired());
        assert!(!dir.join("spotify.json").exists());
        assert_eq!(client.set(LIKED, false).await, Err(signed_out()));
        assert_eq!(spotify.lines().len(), 2, "no more requests after sign-out");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_401_renews_the_token_once() {
        let token_calls = Arc::new(AtomicUsize::new(0));
        let gql_calls = Arc::new(AtomicUsize::new(0));
        let tc = Arc::clone(&token_calls);
        let gc = Arc::clone(&gql_calls);
        let spotify = fake::start_handler(move |req| match fake::path(req) {
            "/api/server-time" => ok(r#"{"serverTime":1700000000}"#),
            "/api/token" => {
                let n = tc.fetch_add(1, Ordering::SeqCst);
                token_reply(if n == 0 { "old" } else { "new" })
            }
            "/gql" => {
                let n = gc.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    reply(401, "", "{}")
                } else {
                    assert!(req.to_ascii_lowercase().contains("authorization: bearer new"));
                    ok(r#"{"data":{"me":{"library":{"tracks":{"totalCount":0,"pagingInfo":{"offset":0,"limit":50},"items":[]}}}}}"#)
                }
            }
            _ => reply(404, "", "{}"),
        })
        .await;
        let dir = temp_dir("unauthorized");
        assert!(saved(&dir, &spotify.endpoints).set(LIKED, false).await.unwrap().is_empty());
        assert_eq!(token_calls.load(Ordering::SeqCst), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn library_and_sets_parse_graphql_and_paginate() {
        let spotify = fake::start_handler(|req| match fake::path(req) {
            "/api/server-time" => ok(r#"{"serverTime":1700000000}"#),
            "/api/token" => token_reply("tok"),
            "/gql" => {
                let op = gql_op(req);
                let vars = gql_vars(req);
                match op.as_str() {
                    "fetchLibraryTracks" => {
                        let offset = vars["offset"].as_u64().unwrap_or(0);
                        let limit = vars["limit"].as_u64().unwrap_or(50);
                        if limit == 1 {
                            ok(r#"{"data":{"me":{"library":{"tracks":{"totalCount":42,"pagingInfo":{"offset":0,"limit":1},"items":[]}}}}}"#)
                        } else if offset == 0 {
                            ok(r#"{"data":{"me":{"library":{"tracks":{"totalCount":2,"pagingInfo":{"offset":0,"limit":1},"items":[
                                {"__typename":"UserLibraryTrackResponse","track":{"_uri":"spotify:track:t1","data":{
                                    "__typename":"Track","name":"Uno","duration":{"totalMilliseconds":180000},
                                    "artists":{"items":[{"uri":"spotify:artist:a1","profile":{"name":"Mina"}}]},
                                    "albumOfTrack":{"uri":"spotify:album:al1","name":"Disco","coverArt":{"sources":[{"url":"https://i.scdn.co/a","width":300}]}}
                                }}}
                            ]}}}}}"#)
                        } else {
                            ok(r#"{"data":{"me":{"library":{"tracks":{"totalCount":2,"pagingInfo":{"offset":1,"limit":1},"items":[
                                {"__typename":"UserLibraryTrackResponse","track":{"_uri":"spotify:local:a:b:c:10","data":{"__typename":"Track","name":"Locale"}}},
                                {"__typename":"UserLibraryTrackResponse","track":{"_uri":"spotify:track:t2","data":{
                                    "__typename":"Track","name":"Due","duration":{"totalMilliseconds":200000},
                                    "artists":{"items":[{"uri":"spotify:artist:a2","profile":{"name":"Battisti"}}]}
                                }}}
                            ]}}}}}"#)
                        }
                    }
                    "libraryV3" => match vars["filters"][0].as_str() {
                        Some("Playlists") => ok(r#"{"data":{"me":{"libraryV3":{"totalCount":1,"pagingInfo":{"offset":0,"limit":50},"items":[
                            {"item":{"__typename":"PlaylistResponseWrapper","_uri":"spotify:playlist:p1","data":{
                                "__typename":"Playlist","name":"Mia","ownerV2":{"data":{"name":"Io"}},
                                "images":{"items":[{"sources":[{"url":"https://mosaic.scdn.co/a","width":640},{"url":"https://mosaic.scdn.co/b","width":300}]}]}
                            }}}
                        ]}}}}"#),
                        Some("Albums") => ok(r#"{"data":{"me":{"libraryV3":{"totalCount":1,"pagingInfo":{"offset":0,"limit":50},"items":[
                            {"item":{"__typename":"AlbumResponseWrapper","_uri":"spotify:album:d1","data":{
                                "__typename":"Album","name":"Disco","artists":{"items":[{"uri":"spotify:artist:a1","profile":{"name":"Mina"}}]},
                                "coverArt":{"sources":[{"url":"https://i.scdn.co/d","width":300}]}
                            }}}
                        ]}}}}"#),
                        _ => reply(400, "", "{}"),
                    },
                    "fetchPlaylist" => ok(r#"{"data":{"playlistV2":{"__typename":"Playlist","content":{"totalCount":1,"items":[
                        {"itemV2":{"data":{"__typename":"Track","uri":"spotify:track:pt1","name":"In lista",
                            "trackDuration":{"totalMilliseconds":123000},
                            "artists":{"items":[{"uri":"spotify:artist:a1","profile":{"name":"Mina"}}]}}}}
                    ]}}}}"#),
                    "getAlbum" => ok(r#"{"data":{"albumUnion":{"__typename":"Album",
                        "coverArt":{"sources":[{"url":"https://i.scdn.co/album","width":640}]},
                        "tracksV2":{"totalCount":1,"items":[
                            {"track":{"uri":"spotify:track:at1","name":"Traccia album",
                                "duration":{"totalMilliseconds":90000},
                                "artists":{"items":[{"uri":"spotify:artist:a1","profile":{"name":"Mina"}}]}}}
                        ]}}}}"#),
                    "userTopContent" => ok(r#"{"data":{"me":{"profile":{"topTracks":{"__typename":"TrackPageV2","totalCount":1,"items":[
                        {"data":{"__typename":"Track","uri":"spotify:track:top1","name":"Piu ascoltata",
                            "duration":{"totalMilliseconds":150000},
                            "artists":{"items":[{"uri":"spotify:artist:a1","profile":{"name":"Mina"}}]},
                            "albumOfTrack":{"coverArt":{"sources":[{"url":"https://i.scdn.co/top","width":640}]}}}}
                    ]}}}}}"#),
                    _ => reply(400, "", "{}"),
                }
            }
            _ => reply(404, "", "{}"),
        })
        .await;

        let dir = temp_dir("library");
        let client = saved(&dir, &spotify.endpoints);

        let library = client.library().await.unwrap();
        assert_eq!(library.liked, 42);
        assert_eq!(library.playlists.len(), 1);
        assert!(library.playlists[0].open);
        assert_eq!(library.playlists[0].sheet.id, "playlist/p1");
        assert_eq!(library.playlists[0].sheet.cover_url.as_deref(), Some("https://mosaic.scdn.co/a"));
        assert_eq!(library.albums.len(), 1);
        assert_eq!(library.albums[0].sheet.id, "album/d1");
        assert_eq!(library.albums[0].sheet.owner, "Mina");

        let liked = client.set(LIKED, false).await.unwrap();
        assert_eq!(liked.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["t1", "t2"]);
        // Kept for the session: second call does not hit Spotify.
        let before = spotify.lines().len();
        assert_eq!(client.set(LIKED, false).await.unwrap().len(), 2);
        assert_eq!(spotify.lines().len(), before);

        let playlist = client.set("playlist/p1", false).await.unwrap();
        assert_eq!(playlist.len(), 1);
        assert_eq!(playlist[0].id, "pt1");
        assert_eq!(playlist[0].duration_ms, Some(123_000));

        let album = client.set("album/d1", false).await.unwrap();
        assert_eq!(album.len(), 1);
        assert_eq!(album[0].cover_url.as_deref(), Some("https://i.scdn.co/album"));

        let top = client.set(TOP, false).await.unwrap();
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].id, "top1");
        assert_eq!(top[0].cover_url.as_deref(), Some("https://i.scdn.co/top"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn an_id_that_is_not_one_never_reaches_a_path() {
        let spotify = fake::start(Vec::new()).await;
        let dir = temp_dir("ids");
        let client = saved(&dir, &spotify.endpoints);
        for id in ["playlist/../me", "album/", "playlist/a?b=1", "altro"] {
            assert_eq!(client.set(id, false).await, Err(AppError::InvalidResponse), "{id}");
        }
        assert!(spotify.lines().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn too_fast_retries_short_waits_and_stops_on_long_retry_after() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let spotify = fake::start_handler(move |req| match fake::path(req) {
            "/api/server-time" => ok(r#"{"serverTime":1700000000}"#),
            "/api/token" => token_reply("tok"),
            "/gql" => {
                if c.fetch_add(1, Ordering::SeqCst) == 0 {
                    reply(429, "retry-after: 0\r\n", "{}")
                } else {
                    ok(r#"{"data":{"me":{"library":{"tracks":{"totalCount":0,"pagingInfo":{"offset":0,"limit":50},"items":[]}}}}}"#)
                }
            }
            _ => reply(404, "", "{}"),
        })
        .await;
        let dir = temp_dir("slow");
        saved(&dir, &spotify.endpoints).set(LIKED, false).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        let long_calls = Arc::new(AtomicUsize::new(0));
        let lc = Arc::clone(&long_calls);
        let spotify = fake::start_handler(move |req| match fake::path(req) {
            "/api/server-time" => ok(r#"{"serverTime":1700000000}"#),
            "/api/token" => token_reply("tok"),
            "/gql" => {
                lc.fetch_add(1, Ordering::SeqCst);
                reply(429, "retry-after: 30\r\n", "{}")
            }
            _ => reply(404, "", "{}"),
        })
        .await;
        let result = saved(&dir, &spotify.endpoints).set(LIKED, false).await;
        assert_eq!(result, Err(rate_limited()));
        assert_eq!(long_calls.load(Ordering::SeqCst), 1, "no retry past MAX_RETRY_AFTER");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn stale_412_hash_scrapes_fresh_hash_from_bundle_and_retries() {
        let fresh = "9".repeat(64);
        let fresh_for_gql = fresh.clone();
        let fresh_for_pack = fresh.clone();
        let gql_calls = Arc::new(AtomicUsize::new(0));
        let gc = Arc::clone(&gql_calls);
        let spotify = fake::start_handler(move |req| match fake::path(req) {
            "/api/server-time" => ok(r#"{"serverTime":1700000000}"#),
            "/api/token" => token_reply("tok"),
            "/" => ok(r#"<script src="/cdn/web-player/web-player.v2.js"></script>"#),
            "/cdn/web-player/web-player.v2.js" => {
                ok(&format!(r#"ej=[{{secret:'Ab9_x"z',version:7}}];"getAlbum","query","{fresh_for_pack}""#))
            }
            "/gql" => {
                gc.fetch_add(1, Ordering::SeqCst);
                let body = req.split_once("\r\n\r\n").map_or("", |(_, b)| b);
                let json: Value = serde_json::from_str(body).unwrap_or_default();
                let hash = json["extensions"]["persistedQuery"]["sha256Hash"].as_str().unwrap_or("");
                if hash != fresh_for_gql {
                    reply(412, "", r#""Invalid query hash""#)
                } else {
                    ok(r#"{"data":{"albumUnion":{"__typename":"Album","coverArt":{"sources":[]},"tracksV2":{"totalCount":1,"items":[
                        {"track":{"uri":"spotify:track:t9","name":"OK","duration":{"totalMilliseconds":120000},
                        "artists":{"items":[{"uri":"spotify:artist:a1","profile":{"name":"Mina"}}]}}}
                    ]}}}}"#)
                }
            }
            _ => reply(404, "", "{}"),
        })
        .await;

        let dir = temp_dir("stale412");
        let client = saved(&dir, &spotify.endpoints);
        let tracks = client.set("album/al9", true).await.expect("412 should recover via bundle scrape");
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "t9");
        assert_eq!(gql_calls.load(Ordering::SeqCst), 2, "stale 412 followed by refreshed hash");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    #[ignore = "live network check against open.spotify.com and api-partner.spotify.com"]
    async fn live_anonymous_spotify_search_and_album_read() {
        let client = Client::anonymous(Endpoints::default()).expect("anonymous client");
        let found = client.search("naruto").await.expect("live Spotify search");
        eprintln!("LIVE SPOTIFY SEARCH: {} tracks, {} lists", found.tracks.len(), found.lists.len());
        for track in found.tracks.iter().take(3) {
            eprintln!(
                "  track: {} — {} (id={}, ms={:?})",
                track.artist, track.title, track.id, track.duration_ms
            );
        }
        assert!(!found.tracks.is_empty(), "expected live Spotify tracks");
        let album = found.lists.iter().find(|list| list.id.starts_with("album/")).expect("expected album");
        let album_tracks = client.set(&album.id, true).await.expect("live Spotify album read");
        eprintln!("LIVE ALBUM {}: {} tracks", album.title, album_tracks.len());
        assert!(!album_tracks.is_empty(), "expected live album tracks");

        let playlist =
            found.lists.iter().find(|list| list.id.starts_with("playlist/")).expect("expected playlist");
        let playlist_tracks = client.set(&playlist.id, true).await.expect("live Spotify playlist read");
        eprintln!("LIVE PLAYLIST {}: {} tracks", playlist.title, playlist_tracks.len());
        assert!(!playlist_tracks.is_empty(), "expected live playlist tracks");
    }
}
