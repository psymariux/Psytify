//! Collaborative playlists client, share URL builders, and local credential store (`collab.json`).
//!
//! Credentials (`auth_token` for owner/collaborator mutations) live in `collab.json` inside the
//! core's `data_dir` (never in `config.json`), alongside `session.json`.

use std::collections::HashMap;
use std::fmt;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::Track;
use crate::api::models::{AlbumRef, ArtistRef, Licence};
use crate::config;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Everything the client agrees with the share Worker on, in one place: if the Worker names something
/// differently, this is the only block to change.
pub mod wire {
    pub const PLAYLISTS_PATH: &str = "/api/v1/collab/playlists";
    pub const ACCEPT_PATH: &str = "/api/v1/collab/accept";
    pub const INVITES_PATH: &str = "/api/v1/collab/invites";
    /// `POST <PLAYLISTS_PATH>/<id>/<REVOKE_SEGMENT>` with `{ "handle": ... }`.
    pub const REVOKE_SEGMENT: &str = "revoke";
    pub const INVITE_SEGMENT: &str = "invite";
    pub const TRACKS_SEGMENT: &str = "tracks";
    /// Body field of a republish: the last `playlist.updated_at` received.
    pub const FIELD_IF_UPDATED_AT: &str = "if_updated_at";
    pub const FIELD_HANDLE: &str = "handle";
    /// Body field of a publish and of `PATCH /p/<handle>/<slug>`: the playlist is listed on the owner's profile.
    pub const FIELD_PUBLIC: &str = "public";
    /// `GET <BY_SLUG_PATH>/<handle>/<slug>`: a playlist found by the readable part of its link.
    pub const BY_SLUG_PATH: &str = "/api/v1/collab/by-slug";
    /// `code` of the error JSON of a republish that lost a race (409) or sent no precondition (428).
    pub const CODE_PLAYLIST_CHANGED: &str = "playlist_changed";
    pub const CODE_PRECONDITION_REQUIRED: &str = "precondition_required";
    /// `code` the Worker gives a token that no active member holds (revoked, or never valid): the only
    /// answer on which a collaborator binding is dropped.
    pub const CODE_ACCESS_REVOKED: &str = "access_revoked";
    /// Largest body the Worker takes (413 above it).
    pub const MAX_BODY_BYTES: usize = 512_000;
}

/// Role of the local user on a collaborative playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollabRole {
    Owner,
    Collaborator,
}

/// An active contributor on a collaborative playlist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollabContributor {
    pub handle: String,
    pub display_name: String,
    pub role: CollabRole,
    #[serde(default)]
    pub joined_at: u64,
}

/// Track payload returned by or sent to the Worker `/api/v1/collab/...` API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollabTrack {
    pub id: Uuid,
    pub title: String,
    pub artist_id: Uuid,
    pub artist_name: String,
    #[serde(default)]
    pub album_id: Option<Uuid>,
    #[serde(default)]
    pub album_title: Option<String>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default = "default_format")]
    pub audio_format: String,
    #[serde(default)]
    pub has_video: bool,
    #[serde(default)]
    pub downloadable: bool,
    #[serde(default)]
    pub added_by_handle: Option<String>,
    #[serde(default)]
    pub added_at: u64,
}

fn default_format() -> String {
    "m4a".to_owned()
}

impl From<&Track> for CollabTrack {
    fn from(track: &Track) -> Self {
        Self {
            id: track.id,
            title: track.title.clone(),
            artist_id: track.artist.id,
            artist_name: track.artist.name.clone(),
            album_id: track.album.as_ref().map(|a| a.id),
            album_title: track.album.as_ref().map(|a| a.title.clone()),
            duration_ms: track.duration_ms,
            cover_url: track.cover_url.clone().filter(|u| crate::discord::is_public_cover(u)),
            audio_format: if track.audio_format.is_empty() {
                default_format()
            } else {
                track.audio_format.clone()
            },
            has_video: track.has_video,
            downloadable: track.downloadable,
            added_by_handle: None,
            added_at: 0,
        }
    }
}

impl From<CollabTrack> for Track {
    fn from(t: CollabTrack) -> Self {
        let album = t.album_id.map(|id| AlbumRef { id, title: t.album_title.unwrap_or_default() });
        Self {
            id: t.id,
            title: t.title,
            track_no: None,
            duration_ms: t.duration_ms,
            audio_format: t.audio_format,
            downloadable: t.downloadable,
            has_video: t.has_video,
            video_ready: false,
            artist: ArtistRef::new(t.artist_id, t.artist_name),
            album,
            licence: Licence { kind: String::new(), attribution: String::new() },
            cover_url: t.cover_url,
            created_at: String::new(),
            released_on: None,
            original_released_on: None,
            popularity: None,
        }
    }
}

/// Playlist metadata returned by the Worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollabPlaylistMeta {
    pub id: Uuid,
    pub title: String,
    pub owner_handle: String,
    pub owner_name: String,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub invite_code: Option<String>,
    /// The readable part of the public link (`/p/<handle>/<slug>`); `None` for a playlist published before
    /// slugs, whose link is still the id.
    #[serde(default)]
    pub slug: Option<String>,
    /// Listed on the owner's profile.
    #[serde(default)]
    pub public: bool,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

/// A playlist an owner chose to show on their profile (`GET /p/<handle>` as JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicPlaylist {
    pub id: Uuid,
    #[serde(default)]
    pub slug: Option<String>,
    pub title: String,
    pub owner_handle: String,
    #[serde(default)]
    pub owner_name: String,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub track_count: usize,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Deserialize)]
struct ProfilePlaylistsBody {
    #[serde(default)]
    playlists: Vec<PublicPlaylist>,
}

/// Bundle returned by the Worker endpoints.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollabBundle {
    pub playlist: CollabPlaylistMeta,
    #[serde(default)]
    pub contributors: Vec<CollabContributor>,
    #[serde(default)]
    pub tracks: Vec<CollabTrack>,
    #[serde(default)]
    pub role: Option<CollabRole>,
    #[serde(default)]
    pub auth_token: Option<String>,
}

impl fmt::Debug for CollabBundle {
    /// The token never reaches a log or a test failure.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CollabBundle")
            .field("playlist", &self.playlist)
            .field("contributors", &self.contributors)
            .field("tracks", &self.tracks.len())
            .field("role", &self.role)
            .field("auth_token", &self.auth_token.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

/// What the public invite lookup tells before anyone joins: enough to ask «Unirti a …?».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitePreview {
    pub code: String,
    pub playlist_id: Uuid,
    pub title: String,
    pub owner_handle: String,
    pub owner_name: String,
    pub track_count: usize,
    pub cover_url: Option<String>,
    /// The local playlist this device already has for it (the person joined before): no question to ask.
    pub joined_as: Option<Uuid>,
}

impl InvitePreview {
    /// «Unirti a «titolo» di @owner?»
    pub fn question(&self) -> String {
        format!("Unirti a «{}» di @{}?", self.title, self.owner_handle)
    }

    /// The line under the question.
    pub fn detail(&self) -> String {
        let tracks = match self.track_count {
            0 => "nessun brano per ora".to_owned(),
            1 => "1 brano".to_owned(),
            n => format!("{n} brani"),
        };
        format!(
            "Playlist collaborativa: {tracks}. Potrai aggiungere e togliere brani insieme a chi ne fa parte."
        )
    }

    fn from_body(code: &str, body: InvitePreviewBody) -> Self {
        let cover_url = body
            .playlist
            .cover_url
            .clone()
            .or_else(|| {
                body.tracks
                    .first()
                    .and_then(|t| t.get("cover_url"))
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
            })
            .filter(|url| url.starts_with("https://"));
        let owner_handle = if is_valid_handle(&body.playlist.owner_handle) {
            body.playlist.owner_handle.clone()
        } else {
            sanitize_handle(&body.playlist.owner_handle)
        };
        Self {
            code: code.to_owned(),
            playlist_id: body.playlist.id,
            title: config::clean_name(&body.playlist.title),
            owner_handle,
            owner_name: config::clean_name(&body.playlist.owner_name),
            track_count: body.track_count.unwrap_or(body.tracks.len()),
            cover_url,
            joined_as: None,
        }
    }
}

/// The invite lookup's answer: the playlist as the Worker serialises it (the tracks are only counted).
#[derive(Deserialize)]
struct InvitePreviewBody {
    playlist: CollabPlaylistMeta,
    #[serde(default)]
    tracks: Vec<serde_json::Value>,
    #[serde(default)]
    track_count: Option<usize>,
}

/// What a revoke gives back: the people now in, and the new invite code (the old link is dead).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RevokeOutcome {
    pub contributors: Vec<CollabContributor>,
    pub invite_code: Option<String>,
    pub updated_at: Option<u64>,
}

#[derive(Deserialize)]
struct RevokeBody {
    #[serde(default)]
    invite_code: Option<String>,
    #[serde(default)]
    playlist: Option<CollabPlaylistMeta>,
    #[serde(default)]
    contributors: Vec<CollabContributor>,
}

/// The host (with a non-default port) of a share base URL: what a token is bound to.
pub fn share_host(base_url: &str) -> String {
    let Ok(url) = reqwest::Url::parse(base_url.trim()) else { return String::new() };
    let Some(host) = url.host_str() else { return String::new() };
    let host = host.to_ascii_lowercase();
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    }
}

/// Persisted local binding between a local playlist and its remote collaborative copy.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollabBinding {
    pub local_playlist_id: Uuid,
    pub remote_playlist_id: Uuid,
    pub owner_handle: String,
    #[serde(default)]
    pub invite_code: Option<String>,
    pub role: CollabRole,
    pub auth_token: String,
    #[serde(default)]
    pub contributors: Vec<CollabContributor>,
    /// The share host this token was issued by: it is never sent anywhere else. Empty in a file written
    /// before the field existed (the store then adopts the host in use, see [`CollabStore::adopt_host`]).
    #[serde(default)]
    pub share_host: String,
    /// The `playlist.updated_at` last received, sent back as `if_updated_at` by an owner's republish.
    #[serde(default)]
    pub updated_at: u64,
    /// The readable part of the public link; empty for a binding made before slugs.
    #[serde(default)]
    pub slug: Option<String>,
    /// The playlist is listed on the owner's profile.
    #[serde(default)]
    pub public: bool,
}

impl fmt::Debug for CollabBinding {
    /// The bearer token never reaches a log or a test failure.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CollabBinding")
            .field("local_playlist_id", &self.local_playlist_id)
            .field("remote_playlist_id", &self.remote_playlist_id)
            .field("owner_handle", &self.owner_handle)
            .field("invite_code", &self.invite_code)
            .field("role", &self.role)
            .field("auth_token", &"<redacted>")
            .field("contributors", &self.contributors.len())
            .field("share_host", &self.share_host)
            .field("updated_at", &self.updated_at)
            .field("slug", &self.slug)
            .field("public", &self.public)
            .finish()
    }
}

/// Error returned when contacting the collaborative share Worker.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CollabError {
    #[error("Servizio di condivisione non raggiungibile (Worker non ancora deployato o offline).")]
    Unavailable,
    /// The Worker itself said a collaborator's access was taken away: the only answer that ends a binding.
    #[error("Il proprietario ha revocato il tuo accesso a questa playlist.")]
    Revoked,
    /// A 401/403 that is not the Worker's JSON (a firewall, an access gate): transient, nothing is lost.
    #[error("Il servizio di condivisione ha rifiutato la richiesta. Riprova tra poco.")]
    Blocked,
    /// The playlist changed on the Worker since the last copy (409) or the precondition was missing (428).
    #[error("La playlist è cambiata nel frattempo.")]
    Changed { current_updated_at: Option<u64> },
    #[error("{0}")]
    Rejected(String),
}

/// Whether `raw` is a handle the Worker takes: `^[a-zA-Z0-9](?:[a-zA-Z0-9._-]{0,38}[a-zA-Z0-9])$`, 2 to 40 characters.
pub fn is_valid_handle(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let (Some(first), Some(last)) = (bytes.first(), bytes.last()) else { return false };
    (2..=40).contains(&bytes.len())
        && first.is_ascii_alphanumeric()
        && last.is_ascii_alphanumeric()
        && bytes.iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Whether `raw` is a slug the Worker gives: lowercase words joined by single hyphens, at most 64 characters.
pub fn is_valid_slug(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 64
        && raw.split('-').all(|word| {
            !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Builds the public share URL `https://<share_base>/p/<handle>/<playlist_id>`: the link as it was before
/// playlist names. Use [`playlist_share_link`] when the slug may be known.
pub fn playlist_share_url(share_base_url: &str, handle: &str, playlist_id: Uuid) -> String {
    playlist_share_link(share_base_url, handle, None, playlist_id)
}

/// Builds the public share URL `https://<share_base>/p/<handle>/<slug>`, the playlist's name in the link, or
/// `/p/<handle>/<playlist_id>` when there is no (valid) slug: both open the same page.
pub fn playlist_share_link(
    share_base_url: &str,
    handle: &str,
    slug: Option<&str>,
    playlist_id: Uuid,
) -> String {
    let base = config::share_base_url(share_base_url);
    let clean_handle = sanitize_handle(handle);
    match slug.filter(|slug| is_valid_slug(slug)) {
        Some(slug) => format!("{base}/p/{clean_handle}/{slug}"),
        None => format!("{base}/p/{clean_handle}/{playlist_id}"),
    }
}

/// Builds the collaborative invite URL `https://<share_base>/collab/<invite_code>`.
pub fn collab_invite_url(share_base_url: &str, invite_code: &str) -> String {
    let base = config::share_base_url(share_base_url);
    let code = invite_code.trim();
    format!("{base}/collab/{code}")
}

/// The handle for share links and collaboration: the profile's if valid, otherwise this install's own
/// guest handle (`ospite-xxxxxx`, kept in `collab.json`), so that signed-out people do not all share one name.
pub fn effective_handle(profile_handle: Option<&str>, guest_handle: &str) -> String {
    profile_handle.and_then(sanitize_handle_opt).unwrap_or_else(|| guest_handle.to_owned())
}

fn sanitize_handle_opt(raw: &str) -> Option<String> {
    let filtered: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(40)
        .collect();
    let trimmed = filtered.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    is_valid_handle(trimmed).then(|| trimmed.to_owned())
}

/// A handle the Worker accepts made of `raw` (illegal characters dropped, ends trimmed), or `psytify`.
pub fn sanitize_handle(raw: &str) -> String {
    sanitize_handle_opt(raw).unwrap_or_else(|| "psytify".to_owned())
}

/// A new random guest handle: `ospite-` and 6 hex digits.
fn new_guest_handle() -> String {
    let id = Uuid::new_v4().simple().to_string();
    format!("ospite-{}", &id[..6])
}

/// Local store for collaborative playlist bindings (`<data_dir>/collab.json`).
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CollabStore {
    #[serde(default)]
    bindings: HashMap<Uuid, CollabBinding>,
    /// This install's handle while signed out.
    #[serde(default)]
    guest_handle: Option<String>,
    /// Set when the file on disk could not be read or understood: what to tell the person, once.
    #[serde(skip)]
    problem: Option<String>,
    /// The file is there but is not ours to overwrite (it could not be moved aside): saving is refused.
    #[serde(skip)]
    read_only: bool,
}

impl fmt::Debug for CollabStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CollabStore")
            .field("bindings", &self.bindings.values().collect::<Vec<_>>())
            .field("guest_handle", &self.guest_handle)
            .field("read_only", &self.read_only)
            .finish()
    }
}

impl CollabStore {
    pub fn file_in(dir: &Path) -> PathBuf {
        dir.join("collab.json")
    }

    /// Reads the store. A missing file is an empty store. A file that cannot be understood is **not**
    /// turned into an empty store that the next save would write over: it is moved to `collab.json.bak`
    /// (the bearer tokens in it stay recoverable) and [`CollabStore::take_problem`] says so; if it cannot be
    /// moved, saving is refused instead.
    pub fn load(path: Option<&Path>) -> Self {
        let Some(path) = path else { return Self::default() };
        let raw = match std::fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(_) => {
                return Self {
                    problem: Some(
                        "Non riesco a leggere i dati delle playlist collaborative: non li modifico."
                            .to_owned(),
                    ),
                    read_only: true,
                    ..Self::default()
                };
            }
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(store) => store,
            Err(_) => {
                let backup = path.with_extension("json.bak");
                if std::fs::rename(path, &backup).is_ok() {
                    Self {
                        problem: Some(
                            "I dati delle playlist collaborative erano illeggibili: ho tenuto una copia in collab.json.bak."
                                .to_owned(),
                        ),
                        ..Self::default()
                    }
                } else {
                    Self {
                        problem: Some(
                            "I dati delle playlist collaborative sono illeggibili: non li sovrascrivo."
                                .to_owned(),
                        ),
                        read_only: true,
                        ..Self::default()
                    }
                }
            }
        }
    }

    /// What went wrong while loading, once.
    pub fn take_problem(&mut self) -> Option<String> {
        self.problem.take()
    }

    /// Writes the store through a temporary file readable only by the user (0600 on Unix: it holds bearer
    /// tokens), then renames it over the real one.
    pub fn save(&self, path: Option<&Path>) -> Result<(), String> {
        let Some(path) = path else { return Ok(()) };
        if self.read_only {
            return Err("collab.json non è leggibile: non lo sovrascrivo.".to_owned());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp).map_err(|e| e.to_string())?;
        // A temporary file left by an older version may have had wider permissions.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        }
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    /// This install's guest handle, made on first use. `true` in the second place if it was just made
    /// (the caller saves).
    pub fn guest_handle(&mut self) -> (String, bool) {
        if let Some(handle) = self.guest_handle.as_deref().filter(|h| is_valid_handle(h)) {
            return (handle.to_owned(), false);
        }
        let handle = new_guest_handle();
        self.guest_handle = Some(handle.clone());
        (handle, true)
    }

    /// Gives the bindings of a file written before `share_host` existed the host in use now; `true` if
    /// anything changed.
    pub fn adopt_host(&mut self, host: &str) -> bool {
        let mut changed = false;
        for binding in self.bindings.values_mut().filter(|b| b.share_host.is_empty()) {
            binding.share_host = host.to_owned();
            changed = true;
        }
        changed
    }

    pub fn get(&self, local_playlist_id: Uuid) -> Option<&CollabBinding> {
        self.bindings.get(&local_playlist_id)
    }

    pub fn find_by_remote(&self, remote_playlist_id: Uuid) -> Option<&CollabBinding> {
        self.bindings.values().find(|b| b.remote_playlist_id == remote_playlist_id)
    }

    pub fn insert(&mut self, binding: CollabBinding) {
        self.bindings.insert(binding.local_playlist_id, binding);
    }

    pub fn remove(&mut self, local_playlist_id: Uuid) -> Option<CollabBinding> {
        self.bindings.remove(&local_playlist_id)
    }

    pub fn values(&self) -> impl Iterator<Item = &CollabBinding> {
        self.bindings.values()
    }
}

/// The Worker's JSON error body: its `error` text (Italian), sometimes a `code`.
#[derive(Deserialize)]
struct ApiErrorBody {
    error: Option<String>,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    current_updated_at: Option<u64>,
}

#[derive(Deserialize)]
struct RotateInviteBody {
    invite_code: String,
}

/// HTTP client talking to the Cloudflare Worker `/api/v1/collab/...` API.
#[derive(Debug, Clone)]
pub struct CollabClient {
    http: reqwest::Client,
}

impl Default for CollabClient {
    fn default() -> Self {
        Self::new()
    }
}

pub struct PublishRequest<'a> {
    pub share_base_url: &'a str,
    pub playlist_id: Uuid,
    pub title: &'a str,
    pub owner_handle: &'a str,
    pub owner_name: &'a str,
    pub tracks: &'a [Track],
    pub existing_owner_token: Option<&'a str>,
    /// The last `playlist.updated_at` received; sent as `if_updated_at` on a republish.
    pub if_updated_at: Option<u64>,
    /// Lists the playlist on the owner's profile (`Some(true)`) or takes it off; `None` leaves it as it is.
    pub public: Option<bool>,
}

/// A republish and what it did.
#[derive(Debug, Clone)]
pub struct Published {
    pub bundle: CollabBundle,
    /// The playlist had changed on the Worker (collaborators added tracks): the tracks that went up are the
    /// Worker's own plus the owner's that were missing there, and the local list must become them.
    pub merged: Option<Vec<Track>>,
}

impl CollabClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    fn url(share_base_url: &str, path: &str) -> String {
        format!("{}{path}", config::share_base_url(share_base_url))
    }

    pub async fn publish_playlist(&self, params: PublishRequest<'_>) -> Result<CollabBundle, CollabError> {
        let url = Self::url(params.share_base_url, wire::PLAYLISTS_PATH);
        let payload_tracks: Vec<CollabTrack> =
            params.tracks.iter().take(500).map(CollabTrack::from).collect();
        let mut body = serde_json::json!({
            "id": params.playlist_id,
            "title": params.title,
            "owner_handle": sanitize_handle(params.owner_handle),
            "owner_name": params.owner_name,
            "tracks": payload_tracks,
        });
        if let (Some(updated_at), Some(object)) = (params.if_updated_at, body.as_object_mut()) {
            object.insert(wire::FIELD_IF_UPDATED_AT.to_owned(), updated_at.into());
        }
        if let (Some(public), Some(object)) = (params.public, body.as_object_mut()) {
            object.insert(wire::FIELD_PUBLIC.to_owned(), public.into());
        }
        let mut req = json_post(self.http.post(url)).json(&body);
        if let Some(token) = params.existing_owner_token {
            req = req.bearer_auth(token);
        }
        send_json(req).await
    }

    /// The owner's republish: it carries `if_updated_at`; when the Worker says the playlist changed (or
    /// asks for the precondition) the current playlist is read, merged with the local one (the Worker's
    /// tracks are never dropped) and sent once more.
    pub async fn republish_playlist(&self, params: PublishRequest<'_>) -> Result<Published, CollabError> {
        let first = self
            .publish_playlist(PublishRequest {
                share_base_url: params.share_base_url,
                playlist_id: params.playlist_id,
                title: params.title,
                owner_handle: params.owner_handle,
                owner_name: params.owner_name,
                tracks: params.tracks,
                existing_owner_token: params.existing_owner_token,
                if_updated_at: params.if_updated_at,
                public: params.public,
            })
            .await;
        let (Err(CollabError::Changed { current_updated_at }), Some(token)) =
            (&first, params.existing_owner_token)
        else {
            return first.map(|bundle| Published { bundle, merged: None });
        };
        let current = self.fetch_playlist(params.share_base_url, params.playlist_id, Some(token)).await?;
        let mut merged: Vec<Track> = current.tracks.iter().cloned().map(Track::from).collect();
        let known: std::collections::HashSet<Uuid> = merged.iter().map(|t| t.id).collect();
        merged.extend(params.tracks.iter().filter(|t| !known.contains(&t.id)).cloned());
        let at = if current.playlist.updated_at > 0 {
            current.playlist.updated_at
        } else {
            current_updated_at.unwrap_or(0)
        };
        let bundle = self
            .publish_playlist(PublishRequest {
                share_base_url: params.share_base_url,
                playlist_id: params.playlist_id,
                title: params.title,
                owner_handle: params.owner_handle,
                owner_name: params.owner_name,
                tracks: &merged,
                existing_owner_token: Some(token),
                if_updated_at: Some(at),
                public: params.public,
            })
            .await?;
        Ok(Published { bundle, merged: Some(merged) })
    }

    /// The public lookup of an invite: what the person is asked to join. It joins nobody.
    pub async fn preview_invite(
        &self,
        share_base_url: &str,
        invite_code: &str,
    ) -> Result<InvitePreview, CollabError> {
        let code = invite_code.trim();
        let url = Self::url(share_base_url, &format!("{}/{code}", wire::INVITES_PATH));
        let body: InvitePreviewBody = send_json(self.http.get(url)).await?;
        Ok(InvitePreview::from_body(code, body))
    }

    pub async fn accept_invite(
        &self,
        share_base_url: &str,
        invite_code: &str,
        handle: &str,
        display_name: &str,
    ) -> Result<CollabBundle, CollabError> {
        let url = Self::url(share_base_url, wire::ACCEPT_PATH);
        let body = serde_json::json!({
            "invite_code": invite_code.trim(),
            "handle": sanitize_handle(handle),
            "display_name": display_name,
        });
        send_json(json_post(self.http.post(url)).json(&body)).await
    }

    /// Fetches a playlist. Anonymous readers get it without the invite code; passing the owner's
    /// token also returns the code (the Worker never hands it to anyone else).
    pub async fn fetch_playlist(
        &self,
        share_base_url: &str,
        playlist_id: Uuid,
        token: Option<&str>,
    ) -> Result<CollabBundle, CollabError> {
        let url = Self::url(share_base_url, &format!("{}/{playlist_id}", wire::PLAYLISTS_PATH));
        let mut req = self.http.get(url);
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        send_json(req).await
    }

    /// Fetches a playlist by the readable part of its link (`/p/<handle>/<slug>`).
    pub async fn fetch_playlist_by_slug(
        &self,
        share_base_url: &str,
        handle: &str,
        slug: &str,
    ) -> Result<CollabBundle, CollabError> {
        if !is_valid_handle(handle.trim()) || !is_valid_slug(slug.trim()) {
            return Err(CollabError::Rejected("Link playlist non valido.".to_owned()));
        }
        let url =
            Self::url(share_base_url, &format!("{}/{}/{}", wire::BY_SLUG_PATH, handle.trim(), slug.trim()));
        send_json(self.http.get(url)).await
    }

    /// The playlists `handle` lists on their profile, most recently changed first.
    pub async fn fetch_public_playlists(
        &self,
        share_base_url: &str,
        handle: &str,
    ) -> Result<Vec<PublicPlaylist>, CollabError> {
        if !is_valid_handle(handle.trim()) {
            return Err(CollabError::Rejected("Nome utente non valido.".to_owned()));
        }
        let url = Self::url(share_base_url, &format!("/p/{}", handle.trim()));
        let req = self
            .http
            .get(url)
            .header(reqwest::header::ACCEPT, "application/json")
            .query(&[("format", "json")]);
        let body: ProfilePlaylistsBody = send_json(req).await?;
        Ok(body.playlists)
    }

    /// Lists a playlist on the owner's profile or takes it off: `PATCH /p/<handle>/<slug-or-id>`, owner token.
    /// Gives the flag the Worker now has.
    pub async fn set_public(
        &self,
        share_base_url: &str,
        handle: &str,
        reference: &str,
        owner_token: &str,
        public: bool,
    ) -> Result<bool, CollabError> {
        #[derive(Deserialize)]
        struct Visibility {
            public: bool,
        }
        if !is_valid_handle(handle.trim()) {
            return Err(CollabError::Rejected("Nome utente non valido.".to_owned()));
        }
        let url = Self::url(share_base_url, &format!("/p/{}/{}", handle.trim(), reference.trim()));
        let body = serde_json::json!({ wire::FIELD_PUBLIC: public });
        let req = json_post(self.http.patch(url)).bearer_auth(owner_token).json(&body);
        send_json::<Visibility>(req).await.map(|v| v.public)
    }

    pub async fn add_track(
        &self,
        share_base_url: &str,
        playlist_id: Uuid,
        token: &str,
        track: &Track,
    ) -> Result<CollabBundle, CollabError> {
        let url = Self::url(
            share_base_url,
            &format!("{}/{playlist_id}/{}", wire::PLAYLISTS_PATH, wire::TRACKS_SEGMENT),
        );
        let body = serde_json::json!({ "track": CollabTrack::from(track) });
        send_json(json_post(self.http.post(url)).bearer_auth(token).json(&body)).await
    }

    pub async fn remove_track(
        &self,
        share_base_url: &str,
        playlist_id: Uuid,
        token: &str,
        track_id: Uuid,
    ) -> Result<CollabBundle, CollabError> {
        let url = Self::url(
            share_base_url,
            &format!("{}/{playlist_id}/{}/{track_id}", wire::PLAYLISTS_PATH, wire::TRACKS_SEGMENT),
        );
        send_json(json_post(self.http.delete(url)).bearer_auth(token)).await
    }

    /// Owner only: takes a collaborator out. The Worker also rotates the invite code, so the old link dies.
    pub async fn revoke_collaborator(
        &self,
        share_base_url: &str,
        playlist_id: Uuid,
        owner_token: &str,
        handle: &str,
    ) -> Result<RevokeOutcome, CollabError> {
        if !is_valid_handle(handle.trim()) {
            return Err(CollabError::Rejected("Nome utente non valido.".to_owned()));
        }
        let url = Self::url(
            share_base_url,
            &format!("{}/{playlist_id}/{}", wire::PLAYLISTS_PATH, wire::REVOKE_SEGMENT),
        );
        let body = serde_json::json!({ wire::FIELD_HANDLE: handle.trim() });
        let reply: RevokeBody =
            send_json(json_post(self.http.post(url)).bearer_auth(owner_token).json(&body)).await?;
        let updated_at = reply.playlist.as_ref().map(|p| p.updated_at).filter(|at| *at > 0);
        let invite_code =
            reply.invite_code.or_else(|| reply.playlist.and_then(|playlist| playlist.invite_code));
        Ok(RevokeOutcome { contributors: reply.contributors, invite_code, updated_at })
    }

    pub async fn rotate_invite(
        &self,
        share_base_url: &str,
        playlist_id: Uuid,
        owner_token: &str,
    ) -> Result<String, CollabError> {
        let url = Self::url(
            share_base_url,
            &format!("{}/{playlist_id}/{}", wire::PLAYLISTS_PATH, wire::INVITE_SEGMENT),
        );
        let res: RotateInviteBody =
            send_json(json_post(self.http.post(url)).bearer_auth(owner_token).json(&serde_json::json!({})))
                .await?;
        Ok(res.invite_code)
    }
}

/// Every request that changes something says it speaks JSON (the Worker answers 415 otherwise).
fn json_post(req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    req.header(reqwest::header::CONTENT_TYPE, "application/json")
}

async fn send_json<T: serde::de::DeserializeOwned>(req: reqwest::RequestBuilder) -> Result<T, CollabError> {
    let response = req.send().await.map_err(|_| CollabError::Unavailable)?;
    let status = response.status().as_u16();
    let text = response.text().await.map_err(|_| CollabError::Unavailable)?;
    classify(status, &text)
}

/// Tells the Worker's answers apart. Only the Worker's own JSON error (`{ "error": ... }`) can say a
/// collaborator was revoked; a 401/403 with any other body (a firewall page, an access gate) is
/// [`CollabError::Blocked`], which never costs a token.
fn classify<T: serde::de::DeserializeOwned>(status: u16, text: &str) -> Result<T, CollabError> {
    if matches!(status, 502..=504) {
        return Err(CollabError::Unavailable);
    }
    if (200..300).contains(&status) {
        return serde_json::from_str(text).map_err(|_| CollabError::Unavailable);
    }
    let worker_error = serde_json::from_str::<ApiErrorBody>(text).ok().and_then(|body| {
        let message = body.error.clone()?;
        Some((message, body))
    });
    let Some((message, body)) = worker_error else {
        return Err(if matches!(status, 401 | 403) {
            CollabError::Blocked
        } else {
            CollabError::Unavailable
        });
    };
    let code = body.code.as_deref().unwrap_or_default();
    if matches!(status, 409 | 428)
        && matches!(code, wire::CODE_PLAYLIST_CHANGED | wire::CODE_PRECONDITION_REQUIRED)
    {
        return Err(CollabError::Changed { current_updated_at: body.current_updated_at });
    }
    if matches!(status, 401 | 403) && code == wire::CODE_ACCESS_REVOKED {
        return Err(CollabError::Revoked);
    }
    Err(CollabError::Rejected(message))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;
    use crate::api::models::fixtures::track;

    fn binding(local: u128, remote: u128, role: CollabRole) -> CollabBinding {
        CollabBinding {
            local_playlist_id: Uuid::from_u128(local),
            remote_playlist_id: Uuid::from_u128(remote),
            owner_handle: "mario".into(),
            invite_code: Some("INVITE99".into()),
            role,
            auth_token: "secret-token".into(),
            contributors: vec![CollabContributor {
                handle: "mario".into(),
                display_name: "Mario".into(),
                role: CollabRole::Owner,
                joined_at: 1000,
            }],
            share_host: "sharemusic.psymariux.dev".into(),
            updated_at: 7,
            slug: None,
            public: false,
        }
    }

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!("psytify-collab-test-{}", Uuid::new_v4()))
    }

    #[test]
    fn the_share_link_carries_the_playlist_name_when_it_is_known_and_the_id_otherwise() {
        let id = Uuid::from_u128(42);
        assert_eq!(
            playlist_share_link("", "Mario", Some("notti-d-estate-k7qxm3"), id),
            "https://sharemusic.psymariux.dev/p/Mario/notti-d-estate-k7qxm3"
        );
        for bad in [None, Some(""), Some("Bad Slug"), Some("a--b"), Some("-a"), Some("a/../b")] {
            assert_eq!(
                playlist_share_link("", "Mario", bad, id),
                format!("https://sharemusic.psymariux.dev/p/Mario/{id}"),
                "{bad:?}"
            );
        }
        assert!(is_valid_slug("mix-2026-abc123") && !is_valid_slug("Mix") && !is_valid_slug(&"a".repeat(65)));
    }

    #[test]
    fn builds_share_and_collab_urls_with_default_and_custom_base() {
        let id = Uuid::from_u128(42);
        assert_eq!(
            playlist_share_url("", "Mario", id),
            format!("https://sharemusic.psymariux.dev/p/Mario/{id}")
        );
        assert_eq!(
            playlist_share_url("https://custom.share.test/", "bad/handle!", id),
            format!("https://custom.share.test/p/badhandle/{id}")
        );
        assert_eq!(
            collab_invite_url("https://sharemusic.psymariux.dev", "K7QXM3AB"),
            "https://sharemusic.psymariux.dev/collab/K7QXM3AB"
        );
    }

    #[test]
    fn handles_follow_the_workers_rule() {
        for ok in ["ab", "Mario", "a.b", "a_b-c", "x1", &"a".repeat(40)] {
            assert!(is_valid_handle(ok), "{ok}");
        }
        for bad in ["", "a", "-ab", "ab-", ".ab", "ab.", "a b", "a/b", "àb", &"a".repeat(41)] {
            assert!(!is_valid_handle(bad), "{bad}");
        }
        assert_eq!(sanitize_handle("  .mar/io_ "), "mario");
        assert_eq!(sanitize_handle("-x-"), "psytify");
        assert_eq!(sanitize_handle(&format!("{}-", "a".repeat(39))), "a".repeat(39));
        assert!(is_valid_handle(&sanitize_handle(&format!("{}.-.", "a".repeat(60)))));
    }

    #[test]
    fn a_signed_out_install_gets_its_own_stable_guest_handle() {
        let dir = temp_dir();
        let path = CollabStore::file_in(&dir);
        let mut store = CollabStore::load(Some(&path));
        let (handle, made) = store.guest_handle();
        assert!(made);
        assert!(handle.starts_with("ospite-") && handle.len() == "ospite-".len() + 6, "{handle}");
        assert!(handle["ospite-".len()..].bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(is_valid_handle(&handle));
        assert_eq!(store.guest_handle(), (handle.clone(), false));
        store.save(Some(&path)).unwrap();
        assert_eq!(CollabStore::load(Some(&path)).guest_handle(), (handle.clone(), false));
        // Two installs do not share a name.
        assert_ne!(CollabStore::default().guest_handle().0, CollabStore::default().guest_handle().0);

        assert_eq!(effective_handle(None, &handle), handle);
        assert_eq!(effective_handle(Some("!"), &handle), handle);
        assert_eq!(effective_handle(Some(" Mario "), &handle), "Mario");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn collab_store_round_trips_on_disk() {
        let dir = temp_dir();
        let path = CollabStore::file_in(&dir);
        let mut store = CollabStore::default();
        store.insert(binding(1, 2, CollabRole::Owner));
        assert!(store.save(Some(&path)).is_ok());
        let loaded = CollabStore::load(Some(&path));
        assert_eq!(loaded, store);
        assert_eq!(
            loaded.find_by_remote(Uuid::from_u128(2)).map(|b| b.local_playlist_id),
            Some(Uuid::from_u128(1))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn the_store_is_private_to_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir();
        let path = CollabStore::file_in(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A leftover temporary file with wide permissions must not leak the token either.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, b"old").unwrap();
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).unwrap();
        let mut store = CollabStore::default();
        store.insert(binding(1, 2, CollabRole::Owner));
        store.save(Some(&path)).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_corrupt_store_is_kept_aside_and_not_overwritten_by_an_empty_one() {
        let dir = temp_dir();
        let path = CollabStore::file_in(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, b"{ \"bindings\": { not json").unwrap();
        let mut store = CollabStore::load(Some(&path));
        assert!(store.take_problem().is_some());
        assert!(store.take_problem().is_none(), "told once");
        assert_eq!(store.values().count(), 0);
        let backup = path.with_extension("json.bak");
        assert_eq!(std::fs::read(&backup).unwrap(), b"{ \"bindings\": { not json");
        // The next save writes a fresh file; the copy stays.
        store.insert(binding(1, 2, CollabRole::Owner));
        store.save(Some(&path)).unwrap();
        assert!(backup.exists());
        assert_eq!(CollabStore::load(Some(&path)).values().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_store_that_cannot_be_read_or_moved_refuses_to_save() {
        let dir = temp_dir();
        let path = CollabStore::file_in(&dir);
        // A directory where the file should be: it is neither readable as a file nor ours to replace.
        std::fs::create_dir_all(&path).unwrap();
        let mut store = CollabStore::load(Some(&path));
        assert!(store.take_problem().is_some());
        store.insert(binding(1, 2, CollabRole::Owner));
        assert!(store.save(Some(&path)).is_err());
        assert!(path.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn debug_output_never_shows_a_token() {
        let b = binding(1, 2, CollabRole::Owner);
        let mut store = CollabStore::default();
        store.insert(b.clone());
        let bundle = CollabBundle {
            playlist: CollabPlaylistMeta {
                id: Uuid::from_u128(2),
                title: "T".into(),
                owner_handle: "mario".into(),
                owner_name: "Mario".into(),
                cover_url: None,
                invite_code: None,
                slug: None,
                public: false,
                created_at: 0,
                updated_at: 0,
            },
            contributors: Vec::new(),
            tracks: Vec::new(),
            role: Some(CollabRole::Owner),
            auth_token: Some("another-secret".into()),
        };
        let shown = format!("{b:?} {store:?} {bundle:?}");
        assert!(!shown.contains("secret-token") && !shown.contains("another-secret"), "{shown}");
        assert!(shown.contains("<redacted>"));
    }

    #[test]
    fn share_host_keeps_host_and_odd_port_only() {
        assert_eq!(share_host("https://Sharemusic.PsyMariux.dev/"), "sharemusic.psymariux.dev");
        assert_eq!(share_host("https://sharemusic.psymariux.dev:443"), "sharemusic.psymariux.dev");
        assert_eq!(share_host("http://127.0.0.1:8787"), "127.0.0.1:8787");
        assert_eq!(share_host("not a url"), "");
    }

    #[test]
    fn a_store_without_hosts_adopts_the_one_in_use() {
        let mut store = CollabStore::default();
        let mut legacy = binding(1, 2, CollabRole::Owner);
        legacy.share_host.clear();
        store.insert(legacy);
        assert!(store.adopt_host("sharemusic.psymariux.dev"));
        assert_eq!(
            store.get(Uuid::from_u128(1)).map(|b| b.share_host.as_str()),
            Some("sharemusic.psymariux.dev")
        );
        assert!(!store.adopt_host("other.test"));
    }

    #[test]
    fn collab_track_converts_cleanly_and_drops_signed_local_covers() {
        let mut t = track(1);
        t.cover_url = Some("https://backend.example/v1/cover?t=SIGNED".into());
        let ct = CollabTrack::from(&t);
        assert_eq!(ct.cover_url, None);
        let back: Track = ct.into();
        assert_eq!(back.id, t.id);
        assert_eq!(back.title, t.title);
    }

    fn worker_error(error: &str, code: Option<&str>) -> String {
        match code {
            Some(code) => serde_json::json!({ "error": error, "code": code }).to_string(),
            None => serde_json::json!({ "error": error }).to_string(),
        }
    }

    #[test]
    fn only_the_workers_own_json_can_say_access_was_revoked() {
        let by_code: Result<CollabBundle, _> = classify(403, &worker_error("x", Some("access_revoked")));
        assert_eq!(by_code.unwrap_err(), CollabError::Revoked);
        // Only the code counts, never the wording: a 403 that merely mentions a revocation keeps the binding.
        let by_text: Result<CollabBundle, _> =
            classify(403, &worker_error("Accesso non autorizzato o collaborazione revocata.", None));
        assert!(matches!(by_text.unwrap_err(), CollabError::Rejected(_)));
        // A firewall or access-gate page is not the Worker: nothing is lost.
        let waf: Result<CollabBundle, _> = classify(403, "<html><title>Attention Required</title></html>");
        assert_eq!(waf.unwrap_err(), CollabError::Blocked);
        let empty: Result<CollabBundle, _> = classify(401, "");
        assert_eq!(empty.unwrap_err(), CollabError::Blocked);
        let json_without_error: Result<CollabBundle, _> = classify(403, "{\"message\":\"Forbidden\"}");
        assert_eq!(json_without_error.unwrap_err(), CollabError::Blocked);
        // The Worker's other refusals carry its text.
        let not_owner: Result<CollabBundle, _> = classify(403, &worker_error("Solo il proprietario.", None));
        assert_eq!(not_owner.unwrap_err(), CollabError::Rejected("Solo il proprietario.".into()));
        let missing: Result<CollabBundle, _> = classify(401, &worker_error("Token mancante.", None));
        assert_eq!(missing.unwrap_err(), CollabError::Rejected("Token mancante.".into()));
        let down: Result<CollabBundle, _> = classify(503, "<html>");
        assert_eq!(down.unwrap_err(), CollabError::Unavailable);
        let odd: Result<CollabBundle, _> = classify(500, "oops");
        assert_eq!(odd.unwrap_err(), CollabError::Unavailable);
    }

    #[test]
    fn republish_conflicts_and_the_collaborator_limit_are_told_apart() {
        let stale = serde_json::json!({
            "error": "La playlist è cambiata.", "code": "playlist_changed", "current_updated_at": 99
        })
        .to_string();
        let r: Result<CollabBundle, _> = classify(409, &stale);
        assert_eq!(r.unwrap_err(), CollabError::Changed { current_updated_at: Some(99) });
        let needed = worker_error("Serve if_updated_at.", Some("precondition_required"));
        let r: Result<CollabBundle, _> = classify(428, &needed);
        assert_eq!(r.unwrap_err(), CollabError::Changed { current_updated_at: None });
        let many = worker_error("Troppi collaboratori", Some("too_many_collaborators"));
        let r: Result<CollabBundle, _> = classify(409, &many);
        assert_eq!(r.unwrap_err().to_string(), "Troppi collaboratori");
    }

    fn bundle_json(updated_at: u64, tracks: &[Track]) -> String {
        let tracks: Vec<CollabTrack> = tracks.iter().map(CollabTrack::from).collect();
        serde_json::json!({
            "playlist": {
                "id": Uuid::from_u128(5), "title": "Notte", "owner_handle": "mario", "owner_name": "Mario",
                "invite_code": "NEWCODE1", "created_at": 1, "updated_at": updated_at
            },
            "contributors": [],
            "tracks": tracks,
            "role": "owner",
        })
        .to_string()
    }

    /// A one-shot Worker on a loopback port: answers each connection with the next scripted reply and
    /// records the raw requests.
    async fn mock_worker(replies: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        tokio::spawn(async move {
            for (status, body) in replies {
                let Ok((mut socket, _)) = listener.accept().await else { return };
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buffer.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buffer).into_owned();
                    if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                        let wanted = head
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if rest.len() >= wanted {
                            break;
                        }
                    }
                }
                log.lock().unwrap().push(String::from_utf8_lossy(&buffer).into_owned());
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        (base, seen)
    }

    fn publish<'a>(base: &'a str, tracks: &'a [Track], at: Option<u64>) -> PublishRequest<'a> {
        PublishRequest {
            share_base_url: base,
            playlist_id: Uuid::from_u128(5),
            title: "Notte",
            owner_handle: "mario",
            owner_name: "Mario",
            tracks,
            existing_owner_token: Some("owner-token"),
            if_updated_at: at,
            public: None,
        }
    }

    #[tokio::test]
    async fn a_republish_sends_the_precondition_and_json_headers() {
        let local = [track(1)];
        let (base, seen) = mock_worker(vec![(200, bundle_json(12, &local))]).await;
        let client = CollabClient::new();
        let done = client.republish_playlist(publish(&base, &local, Some(10))).await.unwrap();
        assert_eq!(done.bundle.playlist.updated_at, 12);
        assert!(done.merged.is_none());
        let requests = seen.lock().unwrap();
        let first = requests[0].to_lowercase();
        assert!(first.starts_with("post /api/v1/collab/playlists "), "{first}");
        assert!(first.contains("content-type: application/json"));
        assert!(first.contains("authorization: bearer owner-token"));
        assert!(first.contains("\"if_updated_at\":10"), "{first}");
    }

    #[tokio::test]
    async fn a_changed_playlist_is_read_merged_and_republished_once_without_dropping_collaborator_tracks() {
        let local = [track(1), track(2)];
        let remote = [track(2), track(9)];
        let stale =
            serde_json::json!({"error": "cambiata", "code": "playlist_changed", "current_updated_at": 30})
                .to_string();
        let (base, seen) = mock_worker(vec![
            (409, stale),
            (200, bundle_json(30, &remote)),
            (200, bundle_json(31, &[track(2), track(9), track(1)])),
        ])
        .await;
        let done = CollabClient::new().republish_playlist(publish(&base, &local, Some(10))).await.unwrap();
        let ids: Vec<Uuid> = done.merged.unwrap().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![track(2).id, track(9).id, track(1).id]);
        assert_eq!(done.bundle.playlist.updated_at, 31);
        let requests = seen.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests[1].to_lowercase().starts_with("get /api/v1/collab/playlists/"));
        assert!(requests[1].to_lowercase().contains("authorization: bearer owner-token"));
        assert!(requests[2].contains("\"if_updated_at\":30"), "{}", requests[2]);
        assert!(requests[2].contains(&track(9).id.to_string()), "collaborator track kept");
    }

    #[tokio::test]
    async fn a_second_conflict_is_an_error_not_a_loop() {
        let local = [track(1)];
        let stale = serde_json::json!({"error": "cambiata", "code": "playlist_changed"}).to_string();
        let (base, seen) =
            mock_worker(vec![(409, stale.clone()), (200, bundle_json(30, &local)), (409, stale)]).await;
        let err = CollabClient::new().republish_playlist(publish(&base, &local, Some(10))).await.unwrap_err();
        assert!(matches!(err, CollabError::Changed { .. }));
        assert_eq!(seen.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn revoke_posts_the_handle_and_returns_the_rotated_invite() {
        let reply = serde_json::json!({
            "playlist": {
                "id": Uuid::from_u128(5), "title": "Notte", "owner_handle": "mario", "owner_name": "Mario",
                "invite_code": "ROTATED9", "updated_at": 40
            },
            "contributors": [],
            "invite_code": "ROTATED9",
        })
        .to_string();
        let (base, seen) = mock_worker(vec![(200, reply)]).await;
        let out = CollabClient::new()
            .revoke_collaborator(&base, Uuid::from_u128(5), "owner-token", "Luca")
            .await
            .unwrap();
        assert_eq!(out.invite_code.as_deref(), Some("ROTATED9"));
        assert_eq!(out.updated_at, Some(40));
        let request = seen.lock().unwrap()[0].to_lowercase();
        assert!(
            request.starts_with(&format!("post /api/v1/collab/playlists/{}/revoke ", Uuid::from_u128(5)))
        );
        assert!(request.contains("content-type: application/json"));
        assert!(request.contains("{\"handle\":\"luca\"}"));
        let bad = CollabClient::new().revoke_collaborator(&base, Uuid::from_u128(5), "t", "no/pe").await;
        assert!(matches!(bad, Err(CollabError::Rejected(_))));
    }

    #[tokio::test]
    async fn the_invite_preview_reads_the_public_lookup_without_a_token() {
        let (base, seen) = mock_worker(vec![(200, bundle_json(5, &[track(1), track(2)]))]).await;
        let preview = CollabClient::new().preview_invite(&base, " INVITE42 ").await.unwrap();
        assert_eq!(preview.title, "Notte");
        assert_eq!(preview.owner_handle, "mario");
        assert_eq!(preview.track_count, 2);
        assert_eq!(preview.question(), "Unirti a «Notte» di @mario?");
        let request = seen.lock().unwrap()[0].to_lowercase();
        assert!(request.starts_with("get /api/v1/collab/invites/invite42 "), "{request}");
        assert!(!request.contains("authorization"));
    }

    #[tokio::test]
    async fn client_returns_graceful_error_when_worker_is_unreachable() {
        let client = CollabClient::new();
        let res = client
            .publish_playlist(PublishRequest {
                share_base_url: "http://127.0.0.1:9",
                playlist_id: Uuid::from_u128(1),
                title: "Test",
                owner_handle: "mario",
                owner_name: "Mario",
                tracks: &[],
                existing_owner_token: None,
                if_updated_at: None,
                public: None,
            })
            .await;
        assert_eq!(res, Err(CollabError::Unavailable));
    }
    #[tokio::test]
    async fn the_public_playlists_of_a_profile_are_read_as_json_and_a_playlist_is_made_public_with_a_patch() {
        let list = serde_json::json!({
            "handle": "mario",
            "playlists": [{
                "id": Uuid::from_u128(5), "slug": "notte-k7qxm3", "title": "Notte",
                "owner_handle": "mario", "owner_name": "Mario", "cover_url": null,
                "track_count": 4, "updated_at": 9, "path": "/p/mario/notte-k7qxm3"
            }]
        })
        .to_string();
        let (base, seen) = mock_worker(vec![
            (200, list),
            (
                200,
                serde_json::json!({ "id": Uuid::from_u128(5), "slug": "notte-k7qxm3", "public": true })
                    .to_string(),
            ),
        ])
        .await;
        let client = CollabClient::new();
        let playlists = client.fetch_public_playlists(&base, "mario").await.unwrap();
        assert_eq!(playlists.len(), 1);
        assert_eq!((playlists[0].slug.as_deref(), playlists[0].track_count), (Some("notte-k7qxm3"), 4));
        assert!(client.fetch_public_playlists(&base, "a/b").await.is_err());

        assert!(client.set_public(&base, "mario", "notte-k7qxm3", "owner-token", true).await.unwrap());
        let requests = seen.lock().unwrap();
        assert!(requests[0].starts_with("GET /p/mario?format=json "), "{}", requests[0]);
        assert!(requests[0].to_lowercase().contains("accept: application/json"));
        assert!(requests[1].starts_with("PATCH /p/mario/notte-k7qxm3 "), "{}", requests[1]);
        assert!(requests[1].contains("\"public\":true"));
        assert!(requests[1].to_lowercase().contains("authorization: bearer owner-token"));
        assert!(requests[1].to_lowercase().contains("content-type: application/json"));
    }

    #[tokio::test]
    async fn a_publish_says_whether_the_playlist_is_public_only_when_asked_and_a_name_link_is_fetched_by_slug()
     {
        let local = [track(1)];
        let (base, seen) =
            mock_worker(vec![(200, bundle_json(12, &local)), (200, bundle_json(12, &local))]).await;
        let client = CollabClient::new();
        client
            .publish_playlist(PublishRequest { public: Some(true), ..publish(&base, &local, Some(10)) })
            .await
            .unwrap();
        client.fetch_playlist_by_slug(&base, "mario", "notte-k7qxm3").await.unwrap();
        assert!(client.fetch_playlist_by_slug(&base, "mario", "Not Valid").await.is_err());
        let requests = seen.lock().unwrap().clone();
        assert!(requests[0].contains("\"public\":true"), "{}", requests[0]);
        assert!(requests[1].starts_with("GET /api/v1/collab/by-slug/mario/notte-k7qxm3 "), "{}", requests[1]);
        let (base, seen) = mock_worker(vec![(200, bundle_json(12, &local))]).await;
        client.publish_playlist(publish(&base, &local, Some(10))).await.unwrap();
        assert!(!seen.lock().unwrap()[0].contains("\"public\""));
    }
}
