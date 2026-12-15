//! Wire protocol messages for Psytify LAN Connect.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::Track;
use crate::connect::auth::SignedEnvelope;
use crate::player::Repeat;

/// Protocol version advertised in mDNS TXT (`v=1`) and `ServerHello`.
pub const PROTOCOL_VERSION: u16 = 1;
/// Maximum WebSocket text frame size accepted for Connect frames (2 MiB).
pub const MAX_FRAME_BYTES: usize = 2 * 1024 * 1024;
/// Maximum number of tracks included in `queue_head` of periodic `RemoteState` pushes.
pub const QUEUE_HEAD_LIMIT: usize = 24;
/// Maximum number of tracks sent in a `Transfer` handoff.
pub const MAX_TRANSFER_QUEUE: usize = 500;

/// Kind of Psytify device on the LAN.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    #[default]
    Desktop,
    Mobile,
}

impl DeviceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Mobile => "mobile",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw {
            "mobile" => Self::Mobile,
            _ => Self::Desktop,
        }
    }

    pub const fn current() -> Self {
        if cfg!(any(target_os = "android", target_os = "ios")) { Self::Mobile } else { Self::Desktop }
    }
}

/// Playback state snapshot published by a Connect target to authenticated controllers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoteState {
    pub device_id: Uuid,
    pub device_name: String,
    pub device_kind: DeviceKind,
    pub track: Option<Track>,
    pub position_ms: u64,
    pub playing: bool,
    pub loading: bool,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub queue_index: Option<usize>,
    pub queue_len: usize,
    pub queue_head: Vec<Track>,
    pub captured_at_ms: u64,
}

/// Control commands accepted by a Connect target over an authenticated session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum ControlCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Prev,
    Seek {
        position_ms: u64,
    },
    SetVolume {
        volume: f32,
    },
    SetMuted {
        muted: bool,
    },
    ToggleShuffle,
    CycleRepeat,
    PlayListAt {
        index: usize,
    },
    Transfer {
        tracks: Vec<Track>,
        index: usize,
        position_ms: u64,
        playing: bool,
    },
    /// Asks the target to hand off its full queue back to the controller and pause locally.
    PullTransfer,
}

/// Authenticated payloads sent from the Connect target back to a controller.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerPayload {
    State(Box<RemoteState>),
    TransferHandoff { tracks: Vec<Track>, index: usize, position_ms: u64, playing: bool },
    Error { message: String },
}

/// Top-level WebSocket frame on the LAN Connect socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "frame", rename_all = "snake_case")]
pub enum WireFrame {
    ServerHello {
        version: u16,
        device_id: Uuid,
        device_name: String,
        device_kind: DeviceKind,
        requires_pin: bool,
        server_nonce: String,
    },
    AuthAccount {
        client_id: Uuid,
        client_name: String,
        client_nonce: String,
        timestamp_ms: u64,
        hmac: String,
    },
    AuthPin {
        client_id: Uuid,
        client_name: String,
        client_nonce: String,
        timestamp_ms: u64,
        hmac: String,
    },
    AuthOk {
        device_id: Uuid,
        device_name: String,
    },
    AuthFailed {
        reason: String,
        locked: bool,
    },
    Envelope(SignedEnvelope),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolError {
    #[error("messaggio troppo grande")]
    TooLarge,
    #[error("formato JSON non valido")]
    InvalidJson,
}

/// Encodes a [`WireFrame`] to JSON, enforcing [`MAX_FRAME_BYTES`].
pub fn encode_frame(frame: &WireFrame) -> Result<String, ProtocolError> {
    let encoded = serde_json::to_string(frame).map_err(|_| ProtocolError::InvalidJson)?;
    if encoded.len() > MAX_FRAME_BYTES {
        return Err(ProtocolError::TooLarge);
    }
    Ok(encoded)
}

/// Decodes a [`WireFrame`] from JSON, enforcing [`MAX_FRAME_BYTES`].
pub fn decode_frame(raw: &str) -> Result<WireFrame, ProtocolError> {
    if raw.len() > MAX_FRAME_BYTES {
        return Err(ProtocolError::TooLarge);
    }
    serde_json::from_str(raw).map_err(|_| ProtocolError::InvalidJson)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::{AlbumRef, ArtistRef, Licence};
    use crate::connect::auth::{derive_account_key, open, seal};
    use std::collections::HashSet;

    fn sample_track(n: u128) -> Track {
        Track {
            id: Uuid::from_u128(n),
            title: format!("Track {n}"),
            track_no: Some(1),
            duration_ms: 210_000,
            audio_format: "flac".into(),
            downloadable: true,
            has_video: false,
            video_ready: false,
            artist: ArtistRef::new(Uuid::from_u128(100 + n), "Artist"),
            album: Some(AlbumRef { id: Uuid::from_u128(200 + n), title: "Album".into() }),
            licence: Licence { kind: "cc-by".into(), attribution: "Artist".into() },
            cover_url: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            released_on: None,
            original_released_on: None,
            popularity: None,
        }
    }

    #[test]
    fn wire_frames_and_all_control_commands_roundtrip() {
        let hello = WireFrame::ServerHello {
            version: PROTOCOL_VERSION,
            device_id: Uuid::from_u128(1),
            device_name: "Studio PC".into(),
            device_kind: DeviceKind::Desktop,
            requires_pin: false,
            server_nonce: "abc".into(),
        };
        let encoded = encode_frame(&hello).unwrap();
        assert_eq!(decode_frame(&encoded).unwrap(), hello);

        let key = derive_account_key("user_1");
        let commands = vec![
            ControlCommand::Play,
            ControlCommand::Pause,
            ControlCommand::Toggle,
            ControlCommand::Next,
            ControlCommand::Prev,
            ControlCommand::Seek { position_ms: 42_500 },
            ControlCommand::SetVolume { volume: 0.75 },
            ControlCommand::SetMuted { muted: true },
            ControlCommand::ToggleShuffle,
            ControlCommand::CycleRepeat,
            ControlCommand::PlayListAt { index: 3 },
            ControlCommand::Transfer {
                tracks: vec![sample_track(1), sample_track(2)],
                index: 1,
                position_ms: 12_345,
                playing: true,
            },
            ControlCommand::PullTransfer,
        ];
        let mut seen = HashSet::new();
        for (i, cmd) in commands.into_iter().enumerate() {
            let seq = (i + 1) as u64;
            let env = seal(&key, seq, &cmd, 1_700_000_000_000, format!("nonce-{seq}")).unwrap();
            let wire = encode_frame(&WireFrame::Envelope(env)).unwrap();
            let WireFrame::Envelope(decoded_env) = decode_frame(&wire).unwrap() else {
                return;
            };
            let decoded_cmd: ControlCommand =
                open(&key, &decoded_env, seq, 1_700_000_000_000, &mut seen).unwrap();
            assert_eq!(decoded_cmd, cmd);
        }
    }

    #[test]
    fn oversize_frame_is_rejected() {
        let huge = "x".repeat(MAX_FRAME_BYTES + 1);
        assert_eq!(decode_frame(&huge), Err(ProtocolError::TooLarge));
    }
}
