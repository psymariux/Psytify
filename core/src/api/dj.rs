//! DJ neural TTS endpoint (`POST /v1/dj/speak`).

use serde_json::json;

use super::client::ApiClient;
use crate::error::AppError;

/// Maximum script length accepted by `POST /v1/dj/speak`.
pub const MAX_DJ_SCRIPT_CHARS: usize = 500;

impl ApiClient {
    /// Synthesizes Italian DJ commentary via `POST /v1/dj/speak`, returning raw `audio/mpeg` bytes.
    pub async fn dj_speak(&self, token: Option<&str>, text: &str, voice: &str) -> Result<Vec<u8>, AppError> {
        let clipped: String = text.trim().chars().take(MAX_DJ_SCRIPT_CHARS).collect();
        if clipped.is_empty() {
            return Err(AppError::InvalidResponse);
        }
        let body = json!({
            "text": clipped,
            "voice": voice,
        });
        self.post_audio_bytes("/v1/dj/speak", token, body).await
    }
}
