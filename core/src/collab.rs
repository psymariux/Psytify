//! Collaborative playlists client, share URL builders, and local credential store (`collab.json`).
//!
//! Credentials (`auth_token` for owner/collaborator mutations) live in `collab.json` inside the
//! core's `data_dir` (never in `config.json`), alongside `session.json`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::Track;
use crate::api::models::{AlbumRef, ArtistRef, Licence};
use crate::config;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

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
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

/// Bundle returned by the Worker endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// Persisted local binding between a local playlist and its remote collaborative copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
}

/// Error returned when contacting the collaborative share Worker.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CollabError {
    #[error("Servizio di condivisione non raggiungibile (Worker non ancora deployato o offline).")]
    Unavailable,
    #[error("Collaborazione non autorizzata o revocata dal proprietario.")]
    Unauthorized,
    #[error("{0}")]
    Rejected(String),
}

/// Builds the public share URL `https://<share_base>/p/<handle>/<playlist_id>`.
pub fn playlist_share_url(share_base_url: &str, handle: &str, playlist_id: Uuid) -> String {
    let base = config::share_base_url(share_base_url);
    let clean_handle = sanitize_handle(handle);
    format!("{base}/p/{clean_handle}/{playlist_id}")
}

/// Builds the collaborative invite URL `https://<share_base>/collab/<invite_code>`.
pub fn collab_invite_url(share_base_url: &str, invite_code: &str) -> String {
    let base = config::share_base_url(share_base_url);
    let code = invite_code.trim();
    format!("{base}/collab/{code}")
}

/// Picks a valid handle for share links and collaboration when the user is signed out or missing one.
pub fn effective_handle(profile_handle: Option<&str>) -> String {
    profile_handle.map(sanitize_handle).filter(|h| !h.is_empty()).unwrap_or_else(|| "psytify".to_owned())
}

fn sanitize_handle(raw: &str) -> String {
    let filtered: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(40)
        .collect();
    if filtered.len() >= 2 { filtered } else { "psytify".to_owned() }
}

/// Local store for collaborative playlist bindings (`<data_dir>/collab.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CollabStore {
    #[serde(default)]
    bindings: HashMap<Uuid, CollabBinding>,
}

impl CollabStore {
    pub fn file_in(dir: &Path) -> PathBuf {
        dir.join("collab.json")
    }

    pub fn load(path: Option<&Path>) -> Self {
        let Some(path) = path else { return Self::default() };
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, path: Option<&Path>) -> Result<(), String> {
        let Some(path) = path else { return Ok(()) };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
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

#[derive(Deserialize)]
struct ApiErrorBody {
    error: Option<String>,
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
}

impl CollabClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    pub async fn publish_playlist(&self, params: PublishRequest<'_>) -> Result<CollabBundle, CollabError> {
        let base = config::share_base_url(params.share_base_url);
        let url = format!("{base}/api/v1/collab/playlists");
        let payload_tracks: Vec<CollabTrack> =
            params.tracks.iter().take(500).map(CollabTrack::from).collect();
        let body = serde_json::json!({
            "id": params.playlist_id,
            "title": params.title,
            "owner_handle": sanitize_handle(params.owner_handle),
            "owner_name": params.owner_name,
            "tracks": payload_tracks,
        });
        let mut req = self.http.post(url).json(&body);
        if let Some(token) = params.existing_owner_token {
            req = req.bearer_auth(token);
        }
        send_json(req).await
    }

    pub async fn accept_invite(
        &self,
        share_base_url: &str,
        invite_code: &str,
        handle: &str,
        display_name: &str,
    ) -> Result<CollabBundle, CollabError> {
        let base = config::share_base_url(share_base_url);
        let url = format!("{base}/api/v1/collab/accept");
        let body = serde_json::json!({
            "invite_code": invite_code.trim(),
            "handle": sanitize_handle(handle),
            "display_name": display_name,
        });
        send_json(self.http.post(url).json(&body)).await
    }

    /// Fetches a playlist. Anonymous readers get it without the invite code; passing the owner's
    /// token also returns the code (the Worker never hands it to anyone else).
    pub async fn fetch_playlist(
        &self,
        share_base_url: &str,
        playlist_id: Uuid,
        token: Option<&str>,
    ) -> Result<CollabBundle, CollabError> {
        let base = config::share_base_url(share_base_url);
        let url = format!("{base}/api/v1/collab/playlists/{playlist_id}");
        let mut req = self.http.get(url);
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        send_json(req).await
    }

    pub async fn add_track(
        &self,
        share_base_url: &str,
        playlist_id: Uuid,
        token: &str,
        track: &Track,
    ) -> Result<CollabBundle, CollabError> {
        let base = config::share_base_url(share_base_url);
        let url = format!("{base}/api/v1/collab/playlists/{playlist_id}/tracks");
        let body = serde_json::json!({ "track": CollabTrack::from(track) });
        send_json(self.http.post(url).bearer_auth(token).json(&body)).await
    }

    pub async fn remove_track(
        &self,
        share_base_url: &str,
        playlist_id: Uuid,
        token: &str,
        track_id: Uuid,
    ) -> Result<CollabBundle, CollabError> {
        let base = config::share_base_url(share_base_url);
        let url = format!("{base}/api/v1/collab/playlists/{playlist_id}/tracks/{track_id}");
        send_json(self.http.delete(url).bearer_auth(token)).await
    }

    pub async fn revoke_collaborator(
        &self,
        share_base_url: &str,
        playlist_id: Uuid,
        owner_token: &str,
        handle: &str,
    ) -> Result<CollabBundle, CollabError> {
        let base = config::share_base_url(share_base_url);
        let url =
            format!("{base}/api/v1/collab/playlists/{playlist_id}/collaborators/{}", sanitize_handle(handle));
        send_json(self.http.delete(url).bearer_auth(owner_token)).await
    }

    pub async fn rotate_invite(
        &self,
        share_base_url: &str,
        playlist_id: Uuid,
        owner_token: &str,
    ) -> Result<String, CollabError> {
        let base = config::share_base_url(share_base_url);
        let url = format!("{base}/api/v1/collab/playlists/{playlist_id}/invite");
        let res: RotateInviteBody = send_json(self.http.post(url).bearer_auth(owner_token)).await?;
        Ok(res.invite_code)
    }
}

async fn send_json<T: serde::de::DeserializeOwned>(req: reqwest::RequestBuilder) -> Result<T, CollabError> {
    let response = req.send().await.map_err(|_| CollabError::Unavailable)?;
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err(CollabError::Unauthorized);
    }
    if status.as_u16() == 502 || status.as_u16() == 503 || status.as_u16() == 504 {
        return Err(CollabError::Unavailable);
    }
    let text = response.text().await.map_err(|_| CollabError::Unavailable)?;
    if !status.is_success() {
        if let Ok(err) = serde_json::from_str::<ApiErrorBody>(&text)
            && let Some(msg) = err.error
        {
            return Err(CollabError::Rejected(msg));
        }
        return Err(CollabError::Unavailable);
    }
    serde_json::from_str(&text).map_err(|_| CollabError::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::fixtures::track;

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
    fn collab_store_round_trips_on_disk() {
        let dir = std::env::temp_dir().join(format!("psytify-collab-test-{}", Uuid::new_v4()));
        let path = CollabStore::file_in(&dir);
        let local_id = Uuid::from_u128(1);
        let remote_id = Uuid::from_u128(2);
        let mut store = CollabStore::default();
        store.insert(CollabBinding {
            local_playlist_id: local_id,
            remote_playlist_id: remote_id,
            owner_handle: "mario".into(),
            invite_code: Some("INVITE99".into()),
            role: CollabRole::Owner,
            auth_token: "secret-token".into(),
            contributors: vec![CollabContributor {
                handle: "mario".into(),
                display_name: "Mario".into(),
                role: CollabRole::Owner,
                joined_at: 1000,
            }],
        });
        assert!(store.save(Some(&path)).is_ok());
        let loaded = CollabStore::load(Some(&path));
        assert_eq!(loaded, store);
        assert_eq!(loaded.find_by_remote(remote_id).map(|b| b.local_playlist_id), Some(local_id));
        let _ = std::fs::remove_dir_all(&dir);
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
            })
            .await;
        assert_eq!(res, Err(CollabError::Unavailable));
    }
}
