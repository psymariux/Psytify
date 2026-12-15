//! LAN Connect domain for the mobile UniFFI bridge (`mobile/src/connect.rs`).

use std::time::Instant;

use psytify_core::command::ConnectCmd;
use psytify_core::player::Repeat;
use psytify_core::snapshot::{ConnectDevice, ConnectView, DeviceKind, LibraryView, PinPrompt, RemoteTarget};
use uuid::Uuid;

use crate::playback::{RepeatMode, TrackItem, count, millis};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ConnectDeviceKind {
    Desktop,
    Mobile,
}

impl From<DeviceKind> for ConnectDeviceKind {
    fn from(kind: DeviceKind) -> Self {
        match kind {
            DeviceKind::Desktop => Self::Desktop,
            DeviceKind::Mobile => Self::Mobile,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectDeviceItem {
    pub id: String,
    pub name: String,
    pub kind: ConnectDeviceKind,
    pub same_account: bool,
    pub requires_pin: bool,
    pub connected: bool,
}

impl ConnectDeviceItem {
    fn of(device: &ConnectDevice) -> Self {
        Self {
            id: device.id.to_string(),
            name: device.name.clone(),
            kind: device.kind.into(),
            same_account: device.same_account,
            requires_pin: device.requires_pin,
            connected: device.connected,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectPinPrompt {
    pub device_id: String,
    pub device_name: String,
    pub error: Option<String>,
    pub locked: bool,
}

impl ConnectPinPrompt {
    fn of(prompt: &PinPrompt) -> Self {
        Self {
            device_id: prompt.device_id.to_string(),
            device_name: prompt.device_name.clone(),
            error: prompt.error.clone(),
            locked: prompt.locked,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RemotePlayback {
    pub device_id: String,
    pub device_name: String,
    pub device_kind: ConnectDeviceKind,
    pub track: Option<TrackItem>,
    pub position_ms: u64,
    pub running: bool,
    pub loading: bool,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub queue_index: Option<u32>,
    pub queue_len: u32,
    pub queue_head: Vec<TrackItem>,
    pub liked: bool,
}

impl RemotePlayback {
    fn of(target: &RemoteTarget, library: &LibraryView, now: Instant) -> Self {
        let liked =
            target.track.as_ref().is_some_and(|current| library.liked.iter().any(|t| t.id == current.id));
        Self {
            device_id: target.id.to_string(),
            device_name: target.name.clone(),
            device_kind: target.kind.into(),
            track: target.track.as_ref().map(TrackItem::of),
            position_ms: millis(target.clock.at(now)),
            running: target.playing,
            loading: target.loading,
            volume: target.volume,
            muted: target.muted,
            shuffle: target.shuffle,
            repeat: match target.repeat {
                Repeat::Off => RepeatMode::Off,
                Repeat::All => RepeatMode::All,
                Repeat::One => RepeatMode::One,
            },
            queue_index: target.queue_index.map(count),
            queue_len: count(target.queue_len),
            queue_head: target.queue_head.iter().map(TrackItem::of).collect(),
            liked,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ConnectSnapshot {
    pub version: u64,
    pub active: bool,
    pub device_name: String,
    pub local_pin: Option<String>,
    pub devices: Vec<ConnectDeviceItem>,
    pub connecting_to: Option<String>,
    pub pin_prompt: Option<ConnectPinPrompt>,
    pub target: Option<RemotePlayback>,
    pub controlled_by: Option<String>,
}

impl ConnectSnapshot {
    pub fn of(version: u64, view: &ConnectView, library: &LibraryView, now: Instant) -> Self {
        Self {
            version,
            active: view.active,
            device_name: view.this_device.name.clone(),
            local_pin: view.this_device.pin.clone(),
            devices: view.devices.iter().map(ConnectDeviceItem::of).collect(),
            connecting_to: view.connecting_to.map(|id| id.to_string()),
            pin_prompt: view.pin_prompt.as_ref().map(ConnectPinPrompt::of),
            target: view.target.as_ref().map(|target| RemotePlayback::of(target, library, now)),
            controlled_by: view.controlled_by.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ConnectAction {
    SelectDevice { id: String },
    SubmitPin { id: String, pin: String },
    CancelPin,
    RegeneratePin,
    ReturnToThisDevice,
    Disconnect,
    Refresh,
}

impl ConnectAction {
    pub fn command(self) -> Option<ConnectCmd> {
        Some(match self {
            Self::SelectDevice { id } => {
                let id = id.parse::<Uuid>().ok()?;
                ConnectCmd::SelectDevice { id, pin: None }
            }
            Self::SubmitPin { id, pin } => {
                let id = id.parse::<Uuid>().ok()?;
                ConnectCmd::SubmitPin { id, pin }
            }
            Self::CancelPin => ConnectCmd::CancelPin,
            Self::RegeneratePin => ConnectCmd::RegeneratePin,
            Self::ReturnToThisDevice => ConnectCmd::ReturnToThisDevice,
            Self::Disconnect => ConnectCmd::Disconnect,
            Self::Refresh => ConnectCmd::Refresh,
        })
    }
}
