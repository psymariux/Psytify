//! Server Wrapped endpoint (`GET /v1/me/wrapped`).

use serde::{Deserialize, Deserializer};
use uuid::Uuid;

use super::client::ApiClient;
use super::models::Track;
use crate::error::AppError;

/// `top_track` in `GET /v1/me/wrapped` is a `Track` object on the current backend, or a string title
/// in older/minimal payloads.
fn deserialize_top_track<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|v| match v {
        serde_json::Value::String(s) => Some(s),
        serde_json::Value::Object(mut obj) => obj.remove("title").and_then(|t| t.as_str().map(str::to_owned)),
        _ => None,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ServerWrappedArtist {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub name: String,
    #[serde(default)]
    pub plays: u32,
    #[serde(default)]
    pub minutes: u64,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default, deserialize_with = "deserialize_top_track")]
    pub top_track: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ServerWrappedTrack {
    #[serde(default)]
    pub track: Option<Track>,
    #[serde(default)]
    pub id: Option<Uuid>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub plays: u32,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct ServerWrapped {
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub total_plays: u64,
    #[serde(default)]
    pub total_minutes: u64,
    #[serde(default)]
    pub unique_tracks: u32,
    #[serde(default)]
    pub unique_artists: u32,
    #[serde(default)]
    pub top_artists: Vec<ServerWrappedArtist>,
    #[serde(default)]
    pub top_tracks: Vec<ServerWrappedTrack>,
    #[serde(default)]
    pub lossless_percent: Option<f32>,
    #[serde(default)]
    pub peak_hour: Option<u8>,
    #[serde(default)]
    pub monthly_plays: Vec<u32>,
}

impl ApiClient {
    /// Fetches the signed-in user's aggregated Wrapped statistics from `GET /v1/me/wrapped`.
    pub async fn me_wrapped(&self, token: &str) -> Result<ServerWrapped, AppError> {
        self.authed::<ServerWrapped>(reqwest::Method::GET, "/v1/me/wrapped", token, &[], None)
            .await?
            .ok_or(AppError::InvalidResponse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::fixtures::track;

    #[test]
    fn server_wrapped_deserializes_with_defaults() {
        let json = serde_json::json!({
            "year": 2026,
            "total_plays": 42,
            "total_minutes": 140,
            "unique_tracks": 18,
            "unique_artists": 7,
            "top_artists": [{
                "id": "00000000-0000-0000-0000-000000000001",
                "name": "Marea",
                "plays": 12,
                "minutes": 44,
                "cover_url": "https://cdn.example/marea.jpg",
                "top_track": track(1)
            }],
            "top_tracks": [{"track": track(1), "plays": 12, "minutes": 44}],
            "lossless_percent": 82.5,
            "peak_hour": 22,
            "monthly_plays": [1, 2, 3]
        });
        let parsed: ServerWrapped = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.year, Some(2026));
        assert_eq!(parsed.total_plays, 42);
        assert_eq!(parsed.peak_hour, Some(22));
        assert_eq!(parsed.top_artists[0].top_track.as_deref(), Some("Brano 1"));
        assert_eq!(parsed.top_tracks[0].plays, 12);
    }
}
