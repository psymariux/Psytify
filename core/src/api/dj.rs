//! DJ neural TTS endpoint (`POST /v1/dj/speak`).

use std::time::Duration;

use serde_json::json;

use super::client::ApiClient;
use crate::error::AppError;

/// Maximum script length accepted by `POST /v1/dj/speak`.
pub const MAX_DJ_SCRIPT_CHARS: usize = 500;
/// Longest the client waits for the synthesized voice. The DJ starts the music after much less, so a slow
/// server only wastes a request; the limit just frees it.
pub const DJ_SPEAK_TIMEOUT: Duration = Duration::from_secs(8);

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
        self.post_audio_bytes("/v1/dj/speak", token, body, DJ_SPEAK_TIMEOUT).await
    }
}
